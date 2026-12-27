// Page lifecycle command implementations (Initiative 56)
//
// This module implements core rename/delete execution semantics,
// including rename target validation, global link-target rewrites,
// and delete strategy handling.

use crate::core::config::DeleteStrategy;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageOrigin};
use crate::core::format::find_markdown_image_targets_in_block;
use crate::core::index::BlockLinks;
use crate::core::logging::LogLevel;
use crate::core::mounts::load_workspace_mounts_cached;
use crate::core::page_link_rewrite::rewrite_page_link_targets;
use crate::core::page_name_validation::validate_rename_target;
use crate::core::persistence::{
    PageFile, PersistenceError, SaveConflictKind, adopt_written_file, detect_page_conflict,
    differs_in_case_only, disconnected_folder, page_file_path, page_file_path_for_page,
    read_unchanged_page_file, write_markdown_file_atomically, written_file_signature,
};
use crate::core::view_mode::{StreamCursorContext, ViewMode, parse_journal_date};
use crate::core::view_state::ViewTarget;
use crate::log_event;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::history_rename::map_stored_offset;
use super::types::CommandFailureReason;
use super::{CommandExecutor, CommandResult, EditorMode, InvalidationSet};

/// Failure of a page-file delete, with the strategy step that failed.
#[derive(Debug)]
pub(super) struct DeleteFileError {
    /// True when the system trash move failed (not a configured hard delete).
    pub(super) trash_failed: bool,
    pub(super) cause: std::io::Error,
}

pub(super) fn delete_file_with_strategy_and_trash<F>(
    file_path: &Path,
    delete_strategy: &DeleteStrategy,
    trash_delete: F,
) -> Result<(), DeleteFileError>
where
    F: FnOnce(&Path) -> std::io::Result<()>,
{
    match delete_strategy {
        DeleteStrategy::HardDelete => {
            std::fs::remove_file(file_path).map_err(|cause| DeleteFileError {
                trash_failed: false,
                cause,
            })
        }
        // Never fall back to permanent deletion when the trash fails.
        DeleteStrategy::SystemTrashAuto => {
            trash_delete(file_path).map_err(|cause| DeleteFileError {
                trash_failed: true,
                cause,
            })
        }
    }
}

pub(super) fn system_trash_delete(path: &Path) -> std::io::Result<()> {
    trash::delete(path).map_err(std::io::Error::other)
}

impl CommandExecutor {
    /// Whether the file at the path of the page is its own. A page which was
    /// never saved owns it only if it holds what a save would write; rename and
    /// delete leave any other file alone (spec/96-file-reload.md section 4.3).
    fn page_owns_its_file(
        &mut self,
        page_key: &crate::core::document::PageKey,
        workspace_dir: &Path,
    ) -> bool {
        adopt_written_file(
            &mut self.document,
            page_key,
            workspace_dir,
            &self.persistence_config,
        );
        self.document
            .get_page(page_key)
            .is_some_and(|page| page.file_signature.is_some())
    }

    /// Whether moving the page away loses nothing: its file holds the agreed
    /// base, or there is none (spec/96-file-reload.md section 4.3).
    fn source_is_unchanged(
        &mut self,
        page_key: &crate::core::document::PageKey,
        workspace_dir: &Path,
    ) -> bool {
        adopt_written_file(
            &mut self.document,
            page_key,
            workspace_dir,
            &self.persistence_config,
        );
        let Some(page) = self.document.get_page(page_key) else {
            // The plan rejects the page.
            return true;
        };
        page_file_path_for_page(page, workspace_dir, &self.persistence_config, false)
            .is_ok_and(|path| !holds_unknown_content(page, &path))
    }

    fn source_changed_failure(&self, page_key: &crate::core::document::PageKey) -> CommandResult {
        let page_name = self
            .document
            .get_page(page_key)
            .map_or_else(|| page_key.as_str().to_string(), |p| p.display_name.clone());
        log_event!(
            LogLevel::Warn,
            "PAGE_MOVE_SOURCE_CHANGED",
            "page" => page_key.as_str()
        );
        CommandResult::failure_with_cause(CommandFailureReason::MoveSourceChanged, page_name)
    }

    fn move_failure(&self, changed: Option<crate::core::document::PageKey>) -> CommandResult {
        match changed {
            Some(page_key) => self.source_changed_failure(&page_key),
            None => CommandResult::failure(),
        }
    }

    pub(super) fn execute_open_rename_page_dialog(&mut self) -> CommandResult {
        CommandResult::failure()
    }

    pub(super) fn execute_confirm_rename_page(&mut self, new_name: String) -> CommandResult {
        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key.clone(),
            ViewMode::JournalStream { .. }
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        let current_page = match self.document.get_page(&current_page_key).cloned() {
            Some(page) => page,
            None => return CommandResult::failure(),
        };
        if matches!(current_page.origin, PageOrigin::LocalJournal) {
            return CommandResult::failure();
        }

        let validation = match validate_rename_target(&self.document, &current_page_key, &new_name)
        {
            Ok(validation) => validation,
            Err(error) => {
                self.set_status_error(error.message());
                return CommandResult::failure();
            }
        };

        let workspace_dir = self.workspace_dir.clone();
        if let Some(workspace_dir) = &workspace_dir {
            // Before the folder of the new path is created.
            if disconnected_folder(
                &self.document,
                &current_page,
                workspace_dir,
                &self.persistence_config,
            )
            .is_some()
            {
                return CommandResult::failure();
            }
            let old_path = match page_file_path_for_page(
                &current_page,
                workspace_dir,
                &self.persistence_config,
                false,
            ) {
                Ok(path) => path,
                Err(_) => return CommandResult::failure(),
            };

            let mut renamed_page_preview = current_page.clone();
            renamed_page_preview.key = validation.canonical_key.clone();
            renamed_page_preview.display_name = new_name.clone();
            renamed_page_preview.rename_file_to_display_name();
            let new_path = match page_file_path_for_page(
                &renamed_page_preview,
                workspace_dir,
                &self.persistence_config,
                true,
            ) {
                Ok(path) => path,
                Err(_) => return CommandResult::failure(),
            };

            if old_path != new_path && old_path.exists() {
                // Where case is ignored, a new spelling names the page's own
                // file. A link would replace the file it leads to.
                let is_own_file =
                    !old_path.is_symlink() && differs_in_case_only(&old_path, &new_path);
                if new_path.exists() && !is_own_file {
                    return CommandResult::failure();
                }
                // The file keeps its content and modification time, so the
                // agreed base stays valid for the new path. Reading it again
                // would adopt a change made outside which is not loaded yet.
                if self.page_owns_its_file(&current_page_key, workspace_dir)
                    && std::fs::rename(&old_path, &new_path).is_err()
                {
                    return CommandResult::failure();
                }
            }
        }

        if self.document.get_page(&current_page_key).is_none() {
            return CommandResult::failure();
        }

        let renamed_key = match self
            .document
            .rename_page(&current_page_key, new_name.clone())
        {
            Some(key) => key,
            None => return CommandResult::failure(),
        };

        if renamed_key != validation.canonical_key {
            return CommandResult::failure();
        }

        let mut reindexed_links = Vec::new();
        let mut rewritten_blocks = HashMap::new();
        let block_ids: Vec<_> = self.document.blocks().map(|block| block.id).collect();
        for block_id in block_ids {
            let Some(block) = self.document.get_block(&block_id) else {
                continue;
            };
            let original = block.text.to_string();
            let Some(rewrite) = rewrite_page_link_targets(&original, &current_page_key, &new_name)
            else {
                continue;
            };

            if let Some(block_mut) = self.document.get_block_mut(&block_id) {
                let len = block_mut.text_len_bytes();
                block_mut.delete_text(0, len);
                block_mut.insert_text(0, &rewrite.text);
            }

            map_stored_offset(&mut self.editor_mode, |id| {
                (id == block_id).then_some(&rewrite)
            });
            if self
                .editor_mode
                .cursor()
                .is_some_and(|cursor| cursor.block_id == block_id)
            {
                self.editor_mode.clear_char_selection();
            }

            if let Some(updated_block) = self.document.get_block(&block_id) {
                reindexed_links.push((
                    block_id,
                    BlockLinks::from_text_with_schemes(
                        &updated_block.text_content(),
                        updated_block.revision,
                        &self.link_schemes,
                    ),
                ));
            }
            rewritten_blocks.insert(block_id, rewrite);
        }

        self.view_state_store
            .remap_single_page_target(&current_page_key, &renamed_key);
        self.navigation_history
            .remap_single_page_target(&current_page_key, &renamed_key);
        self.pane_state
            .remap_single_page_target(&current_page_key, &renamed_key);
        self.rename_page_in_history(
            &current_page_key,
            &renamed_key,
            &new_name,
            &rewritten_blocks,
        );
        {
            let mut index = self.link_index.borrow_mut();
            index.remap_page_registration(&current_page_key, &renamed_key, new_name.clone());
            for (block_id, links) in reindexed_links {
                let indexed =
                    !crate::core::templates::is_in_template_subtree(&self.document, block_id);
                index.set_block_links_with_membership(block_id, links, indexed);
            }
        }
        self.view_mode = ViewMode::single_page(renamed_key.clone());

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        invalidations.add_page(current_page_key.clone());
        // Affected pages are marked as changed, so that their files are saved
        // with the new links.
        invalidations.add_page(renamed_key);
        invalidations.extend_pages(rewritten_blocks.keys().filter_map(|block_id| {
            let page = self.document.find_page_of_block(block_id)?;
            Some(page.key.clone())
        }));
        CommandResult::success(invalidations)
    }

    pub(crate) fn deletable_current_page(&self) -> bool {
        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key.clone(),
            ViewMode::JournalStream { .. } => {
                if let StreamCursorContext::Backlinks { host_page_key } =
                    &self.stream_cursor_context
                {
                    host_page_key.clone()
                } else {
                    let Some(active_block_id) = self.active_block_id() else {
                        return false;
                    };
                    let Some(page) = self.document.find_page_of_block(&active_block_id) else {
                        return false;
                    };
                    page.key.clone()
                }
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return false,
        };

        current_page_key.as_str() != crate::core::document::PageKey::from_name("default").as_str()
            && self.document.get_page(&current_page_key).is_some()
            && self.workspace_dir.is_some()
    }

    pub(super) fn execute_open_delete_page_dialog(&mut self) -> CommandResult {
        CommandResult::failure()
    }

    pub(super) fn execute_open_move_page_to_workspace_dialog(&mut self) -> CommandResult {
        CommandResult::failure()
    }

    pub(super) fn execute_confirm_delete_page(&mut self) -> CommandResult {
        let journal_stream_before = match &self.view_mode {
            ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => Some((*anchor_date, loaded_range.clone())),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => None,
        };

        let journal_scroll_top = self
            .view_state_store
            .get(&ViewTarget::JournalStream)
            .map(|state| state.scroll_top);

        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key.clone(),
            ViewMode::JournalStream { .. } => {
                if let StreamCursorContext::Backlinks { host_page_key } =
                    &self.stream_cursor_context
                {
                    host_page_key.clone()
                } else {
                    let Some(active_block_id) = self.active_block_id() else {
                        return CommandResult::failure();
                    };
                    let Some(page) = self.document.find_page_of_block(&active_block_id) else {
                        return CommandResult::failure();
                    };
                    page.key.clone()
                }
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return CommandResult::failure(),
        };

        if current_page_key.as_str()
            == crate::core::document::PageKey::from_name("default").as_str()
        {
            return CommandResult::failure();
        }

        let page = match self.document.get_page(&current_page_key) {
            Some(page) => page.clone(),
            None => return CommandResult::failure(),
        };

        let workspace_dir = match &self.workspace_dir {
            Some(path) => path.clone(),
            None => return CommandResult::failure(),
        };

        if let Some(folder) = disconnected_folder(
            &self.document,
            &page,
            &workspace_dir,
            &self.persistence_config,
        ) {
            return CommandResult::failure_with_cause(
                CommandFailureReason::DeleteFailed,
                PersistenceError::Disconnected(folder).to_string(),
            );
        }

        let file_path =
            match page_file_path_for_page(&page, &workspace_dir, &self.persistence_config, false) {
                Ok(path) => path,
                Err(_) => return CommandResult::failure(),
            };

        if self.page_owns_its_file(&current_page_key, &workspace_dir)
            && file_path.exists()
            && let Err(error) = delete_file_with_strategy_and_trash(
                &file_path,
                &self.delete_strategy,
                self.trash_delete,
            )
        {
            let reason = if error.trash_failed {
                CommandFailureReason::DeleteTrashFailed
            } else {
                CommandFailureReason::DeleteFailed
            };
            log_event!(
                LogLevel::Warn,
                "PAGE_DELETE_FAILED",
                "path" => file_path.display().to_string(),
                "trash" => error.trash_failed.to_string(),
                "error" => error.cause.to_string()
            );
            return CommandResult::failure_with_cause(reason, error.cause.to_string());
        }

        // Pruning finds steps through the blocks, so it runs before their removal.
        self.clear_history_for_page(&current_page_key);

        let mut to_remove = Vec::new();
        for root_id in &page.root_blocks {
            self.collect_subtree(*root_id, &mut to_remove);
        }
        {
            let mut index = self.link_index.borrow_mut();
            index.unregister_page(&current_page_key);
            for block_id in &to_remove {
                index.remove_block_links(block_id);
            }
        }
        self.document.release_block_ids(&to_remove);
        for block_id in to_remove.iter().rev() {
            self.document.remove_block(block_id);
            self.wrap_cache.invalidate_block(*block_id);
        }
        self.document.remove_page(&current_page_key);

        if let Some((anchor_date, loaded_range)) = journal_stream_before {
            self.view_mode = ViewMode::JournalStream {
                anchor_date,
                loaded_range: loaded_range.clone(),
            };

            if self
                .editor_mode
                .cursor()
                .and_then(|cursor| self.document.get_block(&cursor.block_id))
                .is_none()
            {
                let replacement_block = self.find_replacement_stream_block_after_delete(
                    &current_page_key,
                    parse_journal_date(current_page_key.as_str()).unwrap_or(anchor_date),
                    &loaded_range,
                );
                self.apply_post_delete_block_focus(replacement_block);
            }
            self.stream_cursor_context = StreamCursorContext::MainContent;
            // The stored stream state can still carry the deleted cursor. Save
            // the post-delete runtime focus without changing Journal context or
            // its existing scroll restoration behavior.
            self.save_current_view_state(journal_scroll_top.unwrap_or(0));
            self.reconcile_deleted_single_page_target(&current_page_key);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_viewport();
            if let Some(scroll_top) = journal_scroll_top {
                return CommandResult::success_with_scroll(invalidations, scroll_top);
            }
            return CommandResult::success(invalidations);
        }

        let fallback_key =
            if let Some(existing) = self.document.pages().next().map(|p| p.key.clone()) {
                existing
            } else {
                let page = self
                    .document
                    .get_or_create_page(crate::core::document::Page::DEFAULT_NAME.to_string())
                    .key
                    .clone();
                let block_id = self.document.create_block();
                let _ = self.document.add_root_block_to_page(&page, block_id);
                page
            };
        self.view_mode = ViewMode::single_page(fallback_key.clone());
        self.reconcile_deleted_single_page_target(&current_page_key);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(super) fn execute_confirm_move_page_to_workspace(
        &mut self,
        target_workspace_path: PathBuf,
        target_workspace_creation_confirmed: bool,
        keep_placeholder_page: bool,
        linked_page_keys: Vec<crate::core::document::PageKey>,
        placeholder_text: Option<String>,
    ) -> CommandResult {
        if keep_placeholder_page && placeholder_text.is_none() {
            return CommandResult::failure();
        }

        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key.clone(),
            ViewMode::JournalStream { .. }
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        if current_page_key.is_journal() {
            return CommandResult::failure();
        }

        if matches!(
            self.document.get_page(&current_page_key).map(|p| &p.origin),
            Some(PageOrigin::Mounted { .. })
        ) {
            return CommandResult::failure();
        }

        let current_workspace_dir = match &self.workspace_dir {
            Some(path) => path.clone(),
            None => return CommandResult::failure(),
        };

        if !target_workspace_path.exists() && !target_workspace_creation_confirmed {
            return CommandResult::failure();
        }

        for page_key in std::iter::once(&current_page_key).chain(&linked_page_keys) {
            if !self.source_is_unchanged(page_key, &current_workspace_dir) {
                return self.source_changed_failure(page_key);
            }
        }

        let move_plan = match build_move_to_workspace_plan(
            &self.document,
            &current_workspace_dir,
            &target_workspace_path,
            &self.persistence_config,
            &current_page_key,
            &linked_page_keys,
        ) {
            Ok(plan) => plan,
            Err(_) => return CommandResult::failure(),
        };
        let moved_page_keys: Vec<_> = move_plan
            .all_pages
            .iter()
            .map(|page| page.page_key.clone())
            .collect();
        let page_target_paths: HashSet<_> = move_plan
            .all_pages
            .iter()
            .map(|page| page.target_path.clone())
            .collect();
        let asset_plan = match build_move_workspace_asset_plan(
            &self.document,
            &current_workspace_dir,
            &target_workspace_path,
            &self.persistence_config,
            &moved_page_keys,
            &page_target_paths,
        ) {
            Ok(plan) => plan,
            Err(_) => return CommandResult::failure(),
        };

        // The target may be a mount of this workspace.
        if is_folder_of_disconnected_mount(
            &self.document,
            &current_workspace_dir,
            &target_workspace_path,
            &self.persistence_config,
        ) {
            return CommandResult::failure();
        }

        if ensure_target_workspace_layout(&target_workspace_path, &self.persistence_config).is_err()
        {
            return CommandResult::failure();
        }

        let mut deleted_sources = Vec::new();
        if write_move_targets(&move_plan).is_err()
            || write_move_asset_targets(&asset_plan).is_err()
            || delete_move_asset_sources(&asset_plan).is_err()
        {
            self.undo_move(
                &current_workspace_dir,
                &move_plan,
                &asset_plan,
                &deleted_sources,
            );
            return CommandResult::failure();
        }

        if keep_placeholder_page {
            if let Err(changed) = delete_move_sources(
                &self.document,
                &move_plan.linked_pages,
                &mut deleted_sources,
            ) {
                self.undo_move(
                    &current_workspace_dir,
                    &move_plan,
                    &asset_plan,
                    &deleted_sources,
                );
                return self.move_failure(changed);
            }

            let previous_document = self.document.clone();
            let previous_editor_mode = self.editor_mode.clone();
            let previous_undo_stack = self.undo_stack.clone();
            let previous_redo_stack = self.redo_stack.clone();
            // Pruning finds steps through the blocks, which the placeholder replaces.
            self.clear_history_for_page(&current_page_key);
            if self
                .replace_current_page_with_placeholder(
                    &current_page_key,
                    &move_plan.root_page.source_path,
                    placeholder_text.expect("checked above"),
                )
                .is_err()
            {
                self.document = previous_document;
                self.undo_move(
                    &current_workspace_dir,
                    &move_plan,
                    &asset_plan,
                    &deleted_sources,
                );
                self.editor_mode = previous_editor_mode;
                self.undo_stack = previous_undo_stack;
                self.redo_stack = previous_redo_stack;
                self.link_index
                    .borrow_mut()
                    .rebuild_from_document_with_schemes(&self.document, &self.link_schemes);
                if !self.source_is_unchanged(&current_page_key, &current_workspace_dir) {
                    return self.source_changed_failure(&current_page_key);
                }
                return CommandResult::failure();
            }
            remove_pages_from_document_and_state(self, &linked_page_keys);
            self.view_mode = ViewMode::single_page(current_page_key);
        } else {
            let mounted_target_origin = mounted_page_origin_for_workspace_target(
                &current_workspace_dir,
                &target_workspace_path,
                &move_plan.root_page.target_path,
            );

            if let Err(changed) =
                delete_move_sources(&self.document, &move_plan.all_pages, &mut deleted_sources)
            {
                self.undo_move(
                    &current_workspace_dir,
                    &move_plan,
                    &asset_plan,
                    &deleted_sources,
                );
                return self.move_failure(changed);
            }
            remove_pages_from_document_and_state(self, &linked_page_keys);

            if let Some(mounted_origin) = mounted_target_origin {
                let written = written_file_signature(
                    &move_plan.root_page.target_path,
                    move_plan.root_page.page_file.to_file_content().as_bytes(),
                );
                if let Some(current_page) = self.document.get_page_mut(&current_page_key) {
                    current_page.origin = mounted_origin;
                    current_page.local_path = None;
                    // The page continues with the written target, which holds
                    // all of its text.
                    current_page.mtime = Some(written.modified);
                    current_page.file_signature = Some(written);
                    current_page.last_local_save_signature = Some(written);
                    current_page.dirty = false;
                } else {
                    return CommandResult::failure();
                }
                self.view_mode = ViewMode::single_page(current_page_key);

                let mut invalidations = InvalidationSet::new();
                invalidations.add_viewport();
                return CommandResult::success(invalidations);
            }

            self.remove_page_from_document_and_state(&current_page_key);
            let history_scroll_top =
                self.restore_previous_history_target_without_current(&current_page_key);
            if history_scroll_top.is_none() {
                let fallback_key = if let Some(existing) =
                    self.document.pages().next().map(|p| p.key.clone())
                {
                    existing
                } else {
                    let page = self
                        .document
                        .get_or_create_page(crate::core::document::Page::DEFAULT_NAME.to_string())
                        .key
                        .clone();
                    let block_id = self.document.create_block();
                    let _ = self.document.add_root_block_to_page(&page, block_id);
                    page
                };
                self.view_mode = ViewMode::single_page(fallback_key);
            }

            let mut invalidations = InvalidationSet::new();
            invalidations.add_viewport();
            return if let Some(scroll_top) = history_scroll_top {
                CommandResult::success_with_scroll(invalidations, scroll_top)
            } else {
                CommandResult::success(invalidations)
            };
        }

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    fn find_replacement_stream_block_after_delete(
        &self,
        deleted_page_key: &crate::core::document::PageKey,
        preferred_date: chrono::NaiveDate,
        loaded_range: &crate::core::view_mode::DateRange,
    ) -> Option<BlockId> {
        let nearest_in_range = loaded_range
            .iter_oldest_first()
            .filter(|date| *date != preferred_date || !deleted_page_key.is_journal())
            .filter_map(|date| {
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = crate::core::document::PageKey::from_name(&page_name);
                if page_key == *deleted_page_key {
                    return None;
                }
                let page = self.document.get_page(&page_key)?;
                let first_root = self.document.displayed_root_blocks(page).first().copied()?;
                let abs_days = (date - preferred_date).num_days().abs();
                let prefer_older = date > preferred_date;
                Some(((abs_days, prefer_older), first_root))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, block_id)| block_id);

        if nearest_in_range.is_some() {
            return nearest_in_range;
        }

        self.document
            .pages()
            .find_map(|page| self.document.displayed_root_blocks(page).first().copied())
    }

    fn apply_post_delete_block_focus(&mut self, target_block_id: Option<BlockId>) {
        match (&mut self.editor_mode, target_block_id) {
            (
                super::EditorMode::Edit {
                    cursor,
                    char_selection,
                },
                Some(block_id),
            ) => {
                cursor.block_id = block_id;
                cursor.byte_offset = 0;
                cursor.set_preferred_visual_x(0);
                *char_selection = None;
            }
            (
                super::EditorMode::Select {
                    selected_block,
                    multi_block_selection,
                    ..
                },
                Some(block_id),
            ) => {
                *selected_block = Some(block_id);
                *multi_block_selection = None;
            }
            _ => {
                self.editor_mode = super::EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }
        }
    }

    fn remove_page_from_document_and_state(
        &mut self,
        current_page_key: &crate::core::document::PageKey,
    ) {
        let Some(page) = self.document.get_page(current_page_key).cloned() else {
            return;
        };

        self.clear_history_for_page(current_page_key);

        let mut to_remove = Vec::new();
        for root_id in &page.root_blocks {
            self.collect_subtree(*root_id, &mut to_remove);
        }
        {
            let mut index = self.link_index.borrow_mut();
            index.unregister_page(current_page_key);
            for block_id in &to_remove {
                index.remove_block_links(block_id);
            }
        }
        for block_id in to_remove.iter().rev() {
            self.document.remove_block(block_id);
            self.wrap_cache.invalidate_block(*block_id);
        }
        self.document.remove_page(current_page_key);
        self.reconcile_deleted_single_page_target(current_page_key);
    }

    /// Reconcile every pane-local and legacy navigation reference after a page
    /// has actually left the shared document. The fallback deliberately follows
    /// the current context when it remains valid (notably Journal Stream), and
    /// otherwise uses a surviving ordinary page.
    pub(crate) fn reconcile_deleted_single_page_target(
        &mut self,
        deleted_page_key: &crate::core::document::PageKey,
    ) {
        self.view_state_store
            .remove_single_page_target(deleted_page_key);
        self.navigation_history
            .remove_single_page_target(deleted_page_key);

        let current_target = self.current_view_target();
        let fallback = if current_target == ViewTarget::SinglePage(deleted_page_key.clone()) {
            let surviving_page = self.document.pages().next().map(|page| page.key.clone());
            if let Some(page) = surviving_page {
                ViewTarget::SinglePage(page)
            } else {
                let page = self
                    .document
                    .get_or_create_page(crate::core::document::Page::DEFAULT_NAME.to_string())
                    .key
                    .clone();
                let block_id = self.document.create_block();
                let _ = self.document.add_root_block_to_page(&page, block_id);
                ViewTarget::SinglePage(page)
            }
        } else {
            current_target
        };
        self.pane_state
            .remove_single_page_target(deleted_page_key, &fallback);
    }

    fn replace_current_page_with_placeholder(
        &mut self,
        page_key: &crate::core::document::PageKey,
        source_path: &Path,
        placeholder_text: String,
    ) -> std::io::Result<()> {
        let Some(page) = self.document.get_page(page_key).cloned() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "page not found",
            ));
        };

        let mut to_remove = Vec::new();
        for root_id in &page.root_blocks {
            self.collect_subtree(*root_id, &mut to_remove);
        }

        {
            let mut index = self.link_index.borrow_mut();
            for block_id in &to_remove {
                index.remove_block_links(block_id);
            }
        }

        for root_id in &page.root_blocks {
            let _ = self.document.remove_root_block_from_page(page_key, root_id);
        }
        for block_id in to_remove.iter().rev() {
            self.document.remove_block(block_id);
            self.wrap_cache.invalidate_block(*block_id);
        }

        let placeholder_block_id = self.document.create_block_with_text(&placeholder_text);
        let _ = self
            .document
            .add_root_block_to_page(page_key, placeholder_block_id);
        if let Some(page_mut) = self.document.get_page_mut(page_key) {
            page_mut.dirty = true;
        }

        {
            let mut index = self.link_index.borrow_mut();
            let indexed = !crate::core::templates::is_in_template_subtree(
                &self.document,
                placeholder_block_id,
            );
            index.set_block_links_with_membership(
                placeholder_block_id,
                BlockLinks::from_text_with_schemes(&placeholder_text, 0, &self.link_schemes),
                indexed,
            );
        }

        if let Some(page) = self.document.get_page(page_key) {
            if holds_unknown_content(page, source_path) {
                return Err(std::io::Error::other("source file changed"));
            }
            let placeholder_page_file = PageFile::from_page_in_document(page, &self.document);
            placeholder_page_file.save_to_file(source_path)?;
            let signature = written_file_signature(
                source_path,
                placeholder_page_file.to_file_content().as_bytes(),
            );
            if let Some(page_mut) = self.document.get_page_mut(page_key) {
                page_mut.mtime = Some(signature.modified);
                page_mut.file_signature = Some(signature);
                page_mut.last_local_save_signature = Some(signature);
                page_mut.dirty = false;
            }
        }

        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(placeholder_block_id, 0),
            char_selection: None,
        };

        Ok(())
    }
}

struct MoveWorkspacePage {
    page_key: crate::core::document::PageKey,
    page_file: PageFile,
    source_path: PathBuf,
    target_path: PathBuf,
}

struct MoveToWorkspacePlan {
    root_page: MoveWorkspacePage,
    linked_pages: Vec<MoveWorkspacePage>,
    all_pages: Vec<MoveWorkspacePage>,
}

#[derive(Clone)]
struct MoveWorkspaceAssetTransfer {
    source_path: PathBuf,
    target_path: PathBuf,
}

struct MoveWorkspaceAssetPlan {
    transfers: Vec<MoveWorkspaceAssetTransfer>,
    delete_source_paths: Vec<PathBuf>,
}

#[derive(Clone, Copy)]
enum WorkspaceAssetBase {
    Root,
    Pages,
    Journals,
}

struct ResolvedWorkspaceAssetReference {
    source_path: PathBuf,
    target_path: PathBuf,
}

fn ensure_target_workspace_layout(
    workspace_dir: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
) -> std::io::Result<()> {
    std::fs::create_dir_all(workspace_dir)?;
    std::fs::create_dir_all(workspace_dir.join(&persistence_config.journal_directory))?;
    std::fs::create_dir_all(workspace_dir.join(&persistence_config.pages_directory))?;
    std::fs::create_dir_all(workspace_dir.join(".sinota").join("log"))?;
    Ok(())
}

fn build_move_to_workspace_plan(
    document: &crate::core::document::Document,
    current_workspace_dir: &Path,
    target_workspace_path: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
    current_page_key: &crate::core::document::PageKey,
    linked_page_keys: &[crate::core::document::PageKey],
) -> std::io::Result<MoveToWorkspacePlan> {
    let mut seen_page_keys = HashSet::new();
    let mut target_paths = HashSet::new();

    let root_page = build_move_workspace_page(
        document,
        current_workspace_dir,
        target_workspace_path,
        persistence_config,
        current_page_key,
    )?;
    seen_page_keys.insert(current_page_key.clone());
    target_paths.insert(root_page.target_path.clone());

    let mut linked_pages = Vec::with_capacity(linked_page_keys.len());
    for page_key in linked_page_keys {
        let page = document
            .get_page(page_key)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "page not found"))?;
        if page_key.is_journal()
            || matches!(page.origin, PageOrigin::Mounted { .. })
            || !seen_page_keys.insert(page_key.clone())
        {
            return Err(std::io::Error::other("invalid linked page move set"));
        }

        let page = build_move_workspace_page(
            document,
            current_workspace_dir,
            target_workspace_path,
            persistence_config,
            page_key,
        )?;
        if !target_paths.insert(page.target_path.clone()) {
            return Err(std::io::Error::other("conflicting move target"));
        }
        linked_pages.push(page);
    }

    let mut all_pages = Vec::with_capacity(linked_pages.len() + 1);
    all_pages.push(MoveWorkspacePage {
        page_key: root_page.page_key.clone(),
        page_file: root_page.page_file.clone(),
        source_path: root_page.source_path.clone(),
        target_path: root_page.target_path.clone(),
    });
    all_pages.extend(linked_pages.iter().map(|page| MoveWorkspacePage {
        page_key: page.page_key.clone(),
        page_file: page.page_file.clone(),
        source_path: page.source_path.clone(),
        target_path: page.target_path.clone(),
    }));

    Ok(MoveToWorkspacePlan {
        root_page,
        linked_pages,
        all_pages,
    })
}

fn build_move_workspace_page(
    document: &crate::core::document::Document,
    current_workspace_dir: &Path,
    target_workspace_path: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
    page_key: &crate::core::document::PageKey,
) -> std::io::Result<MoveWorkspacePage> {
    let page = document
        .get_page(page_key)
        .cloned()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "page not found"))?;

    if matches!(page.origin, PageOrigin::Mounted { .. }) {
        return Err(std::io::Error::other(
            "mounted pages cannot be moved to workspace",
        ));
    }
    if let Some(folder) =
        disconnected_folder(document, &page, current_workspace_dir, persistence_config)
    {
        return Err(std::io::Error::other(PersistenceError::Disconnected(
            folder,
        )));
    }

    let source_path =
        page_file_path_for_page(&page, current_workspace_dir, persistence_config, false)?;
    let target_path = page_file_path(
        &page.key,
        &page.display_name,
        target_workspace_path,
        persistence_config,
        false,
    )?;

    if source_path == target_path || target_path.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "move target already exists",
        ));
    }

    Ok(MoveWorkspacePage {
        page_key: page.key.clone(),
        page_file: PageFile::from_page_in_document(&page, document),
        source_path,
        target_path,
    })
}

fn build_move_workspace_asset_plan(
    document: &crate::core::document::Document,
    current_workspace_dir: &Path,
    target_workspace_path: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
    moved_page_keys: &[crate::core::document::PageKey],
    page_target_paths: &HashSet<PathBuf>,
) -> std::io::Result<MoveWorkspaceAssetPlan> {
    let moved_page_key_set: HashSet<_> = moved_page_keys.iter().cloned().collect();
    let current_workspace_canonical = current_workspace_dir.canonicalize()?;

    let mut source_to_targets: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();
    for page_key in moved_page_keys {
        for reference in collect_workspace_asset_references_for_page(
            document,
            page_key,
            &current_workspace_canonical,
            target_workspace_path,
            persistence_config,
        )? {
            source_to_targets
                .entry(reference.source_path)
                .or_default()
                .insert(reference.target_path);
        }
    }

    let mut referenced_by_remaining_pages = HashSet::new();
    for page in document.pages() {
        if moved_page_key_set.contains(&page.key) {
            continue;
        }
        for reference in collect_workspace_asset_references_for_page(
            document,
            &page.key,
            &current_workspace_canonical,
            target_workspace_path,
            persistence_config,
        )? {
            referenced_by_remaining_pages.insert(reference.source_path);
        }
    }

    let mut seen_target_paths = page_target_paths.clone();
    let mut transfers = Vec::new();
    let mut delete_source_paths = Vec::new();
    for (source_path, target_paths) in source_to_targets {
        let mut sorted_target_paths: Vec<_> = target_paths.into_iter().collect();
        sorted_target_paths.sort();
        for target_path in &sorted_target_paths {
            if !seen_target_paths.insert(target_path.clone()) || target_path.exists() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "move asset target already exists",
                ));
            }
            transfers.push(MoveWorkspaceAssetTransfer {
                source_path: source_path.clone(),
                target_path: target_path.clone(),
            });
        }
        if !referenced_by_remaining_pages.contains(&source_path) {
            delete_source_paths.push(source_path);
        }
    }

    Ok(MoveWorkspaceAssetPlan {
        transfers,
        delete_source_paths,
    })
}

fn collect_workspace_asset_references_for_page(
    document: &crate::core::document::Document,
    page_key: &crate::core::document::PageKey,
    current_workspace_canonical: &Path,
    target_workspace_path: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
) -> std::io::Result<Vec<ResolvedWorkspaceAssetReference>> {
    let mut references = Vec::new();
    for block in document.blocks_for_page(page_key) {
        let text = block.text_content();
        // Collect every image reference regardless of configured link schemes.
        for target in find_markdown_image_targets_in_block(
            &text,
            crate::core::config::LinkSchemeTable::built_in(),
        ) {
            if let Some(reference) = resolve_workspace_asset_reference(
                &target,
                current_workspace_canonical,
                target_workspace_path,
                persistence_config,
            )? {
                references.push(reference);
            }
        }
    }
    Ok(references)
}

fn resolve_workspace_asset_reference(
    target: &str,
    current_workspace_canonical: &Path,
    target_workspace_path: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
) -> std::io::Result<Option<ResolvedWorkspaceAssetReference>> {
    if target.is_empty() || target.contains("://") {
        return Ok(None);
    }

    let raw_path = Path::new(target);
    if raw_path.is_absolute() {
        return Ok(None);
    }

    let candidates = [
        (
            WorkspaceAssetBase::Root,
            current_workspace_canonical.join(raw_path),
        ),
        (
            WorkspaceAssetBase::Pages,
            current_workspace_canonical
                .join(&persistence_config.pages_directory)
                .join(raw_path),
        ),
        (
            WorkspaceAssetBase::Journals,
            current_workspace_canonical
                .join(&persistence_config.journal_directory)
                .join(raw_path),
        ),
    ];

    for (base, candidate_path) in candidates {
        if !candidate_path.is_file() {
            continue;
        }
        let source_path = candidate_path.canonicalize()?;
        if !source_path.starts_with(current_workspace_canonical) {
            return Ok(None);
        }

        let target_base = match base {
            WorkspaceAssetBase::Root => target_workspace_path.to_path_buf(),
            WorkspaceAssetBase::Pages => {
                target_workspace_path.join(&persistence_config.pages_directory)
            }
            WorkspaceAssetBase::Journals => {
                target_workspace_path.join(&persistence_config.journal_directory)
            }
        };
        let target_path = normalize_joined_path(&target_base, raw_path);
        return Ok(Some(ResolvedWorkspaceAssetReference {
            source_path,
            target_path,
        }));
    }

    Ok(None)
}

fn normalize_joined_path(base: &Path, relative: &Path) -> PathBuf {
    use std::path::Component;

    let mut normalized = PathBuf::new();
    for component in base.components().chain(relative.components()) {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn write_move_targets(pages: &MoveToWorkspacePlan) -> std::io::Result<()> {
    for page in &pages.all_pages {
        page.page_file.save_to_file(&page.target_path)?;
    }
    Ok(())
}

fn write_move_asset_targets(assets: &MoveWorkspaceAssetPlan) -> std::io::Result<()> {
    for transfer in &assets.transfers {
        copy_asset(&transfer.source_path, &transfer.target_path)?;
    }
    Ok(())
}

/// Copy an image completely or not at all, and flush it to the disk, as the
/// original is deleted afterwards.
fn copy_asset(source: &Path, target: &Path) -> std::io::Result<()> {
    let permissions = std::fs::metadata(source)?.permissions();
    write_markdown_file_atomically(target, &std::fs::read(source)?)?;
    std::fs::set_permissions(target, permissions)
}

/// Whether the file at `path` holds something a move must not remove: content
/// other than the agreed base of `page`, or some which cannot be read.
fn holds_unknown_content(page: &crate::core::document::Page, path: &Path) -> bool {
    matches!(
        detect_page_conflict(page, path),
        Some(SaveConflictKind::Modified | SaveConflictKind::Unreadable)
    )
}

/// The file of a page which a move has probably deleted, with its content.
struct DeletedSource {
    page_key: crate::core::document::PageKey,
    path: PathBuf,
    content: Vec<u8>,
}

/// Delete the files of the moved pages and note them in `deleted`, also when a
/// later one fails. Each file is compared again before: it may have changed while
/// the targets were written. The error is the page whose file changed, if that
/// was the cause.
fn delete_move_sources(
    document: &crate::core::document::Document,
    pages: &[MoveWorkspacePage],
    deleted: &mut Vec<DeletedSource>,
) -> Result<(), Option<crate::core::document::PageKey>> {
    for page in pages {
        let changed = || Some(page.page_key.clone());
        let loaded = document.get_page(&page.page_key).ok_or_else(changed)?;
        let content = match read_unchanged_page_file(loaded, &page.source_path) {
            Ok(Some(content)) => content,
            Ok(None) | Err(SaveConflictKind::Deleted) => continue,
            Err(SaveConflictKind::Modified | SaveConflictKind::Unreadable) => {
                return Err(changed());
            }
        };
        // Noted first: a deletion can take effect and still report an error, for
        // example on a network share.
        deleted.push(DeletedSource {
            page_key: page.page_key.clone(),
            path: page.source_path.clone(),
            content,
        });
        std::fs::remove_file(&page.source_path).map_err(|_| None)?;
    }
    Ok(())
}

/// Delete the images used by no other page. Each is compared with its copy
/// before: another program may have saved it since.
fn delete_move_asset_sources(assets: &MoveWorkspaceAssetPlan) -> std::io::Result<()> {
    for source_path in &assets.delete_source_paths {
        let content = match std::fs::read(source_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            content => content?,
        };
        for transfer in &assets.transfers {
            if transfer.source_path == *source_path
                && std::fs::read(&transfer.target_path)? != content
            {
                return Err(std::io::Error::other("image changed during the move"));
            }
        }
        std::fs::remove_file(source_path)?;
    }
    Ok(())
}

impl CommandExecutor {
    /// Take back a failed move: bring back the deleted files, then remove what
    /// was written to the target. A file there stays while its source is missing,
    /// because it may be the only copy, and its page counts as unsaved again.
    fn undo_move(
        &mut self,
        workspace_dir: &Path,
        pages: &MoveToWorkspacePlan,
        assets: &MoveWorkspaceAssetPlan,
        deleted: &[DeletedSource],
    ) {
        // The drive would hide whatever is written into the folder left behind.
        let disconnected = self
            .document
            .get_page(&pages.root_page.page_key)
            .and_then(|page| {
                disconnected_folder(
                    &self.document,
                    page,
                    workspace_dir,
                    &self.persistence_config,
                )
            })
            .is_some();
        // Another program may have written the file since; that version counts.
        let restore = |path: &Path, write: &dyn Fn() -> std::io::Result<()>| {
            let restored = if disconnected {
                Err(std::io::ErrorKind::NotFound.into())
            } else if path.exists() {
                Ok(())
            } else {
                write()
            };
            if let Err(error) = &restored {
                log_event!(
                    LogLevel::Error,
                    "MOVE_SOURCE_RESTORE_FAILED",
                    "path" => path.display().to_string(),
                    "error" => error.to_string()
                );
            }
            restored.is_ok()
        };

        let mut missing_assets = HashSet::new();
        for transfer in &assets.transfers {
            let source = &transfer.source_path;
            let copy = || copy_asset(&transfer.target_path, source);
            if assets.delete_source_paths.contains(source)
                && !missing_assets.contains(source)
                && !restore(source, &copy)
            {
                missing_assets.insert(source.clone());
            }
        }
        for transfer in &assets.transfers {
            if !missing_assets.contains(&transfer.source_path) {
                let _ = std::fs::remove_file(&transfer.target_path);
            }
        }

        let mut missing_pages = HashSet::new();
        for source in deleted {
            // The former content is still the agreed base of the page.
            let write = || write_markdown_file_atomically(&source.path, &source.content);
            if !restore(&source.path, &write) {
                missing_pages.insert(&source.page_key);
            }
        }
        for page in &pages.all_pages {
            if missing_pages.contains(&page.page_key) {
                self.document.mark_page_dirty(&page.page_key);
            } else {
                let _ = std::fs::remove_file(&page.target_path);
            }
        }
    }
}

fn is_folder_of_disconnected_mount(
    document: &crate::core::document::Document,
    current_workspace_dir: &Path,
    folder: &Path,
    persistence_config: &crate::core::config::PersistenceConfig,
) -> bool {
    let Ok(mounts) = load_workspace_mounts_cached(current_workspace_dir) else {
        return false;
    };
    // A missing folder has no canonical path.
    let canonical = folder.canonicalize().ok();
    let Some(mount) = mounts
        .into_iter()
        .find(|mount| mount.path == folder || Some(&mount.path) == canonical.as_ref())
    else {
        return false;
    };
    // Any page of the mount tells: the check looks at all of them.
    document
        .pages()
        .find(|page| {
            matches!(&page.origin, PageOrigin::Mounted { mount_alias, .. }
                if *mount_alias == mount.alias)
        })
        .is_some_and(|page| {
            disconnected_folder(document, page, current_workspace_dir, persistence_config).is_some()
        })
}

fn mounted_page_origin_for_workspace_target(
    current_workspace_dir: &Path,
    target_workspace_path: &Path,
    moved_page_target_path: &Path,
) -> Option<PageOrigin> {
    let target_canonical = target_workspace_path.canonicalize().ok()?;
    let mounts = load_workspace_mounts_cached(current_workspace_dir).ok()?;
    let mount = mounts.into_iter().find(|mount| {
        mount.path.canonicalize().ok().as_ref() == Some(&target_canonical)
            || mount.path == target_workspace_path
    })?;
    let relative_path = moved_page_target_path
        .strip_prefix(target_workspace_path)
        .ok()?
        .to_path_buf();
    Some(PageOrigin::Mounted {
        mount_alias: mount.alias,
        relative_path,
    })
}

fn remove_pages_from_document_and_state(
    executor: &mut CommandExecutor,
    page_keys: &[crate::core::document::PageKey],
) {
    for page_key in page_keys {
        executor.remove_page_from_document_and_state(page_key);
    }
}

#[cfg(test)]
#[path = "tests/move_changed_source_tests.rs"]
mod move_changed_source_tests;
