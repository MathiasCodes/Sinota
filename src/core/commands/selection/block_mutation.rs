use crate::core::clipboard;
use crate::core::commands::helpers::structure::collect_subtree_ids;
use crate::core::commands::{Command, CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::logging::LogLevel;
use crate::core::view_mode::{StreamCursorContext, ViewMode};
use crate::log_event;
use std::collections::HashSet;

impl CommandExecutor {
    /// Delete a block and all its descendants (helper for execute_delete_selection_subtree)
    pub(in crate::core::commands) fn delete_block_subtree(
        &mut self,
        block_id: BlockId,
    ) -> (InvalidationSet, Vec<BlockId>) {
        // Capture state for transaction
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        // Collect ids to delete (block + descendants)
        let mut to_delete = Vec::new();
        self.collect_subtree(block_id, &mut to_delete);
        let affected_pages = self.affected_pages_for_blocks(&to_delete);

        // Remove blocks
        for bid in to_delete.iter().rev() {
            self.remove_block_from_document(*bid);
        }

        let recreated_blocks = self.ensure_pages_have_root_blocks(&affected_pages);

        self.wrap_cache.invalidate_block(block_id);
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        for bid in to_delete {
            inv.add_block(bid);
        }
        for &block_id in &recreated_blocks {
            inv.add_block(block_id);
        }

        self.record_transaction(Command::DeleteSelectionSubtree, before_state, before_mode);
        (inv, recreated_blocks)
    }

    /// Delete selected block and its subtree
    pub(in crate::core::commands) fn execute_delete_selection_subtree(&mut self) -> CommandResult {
        let Some(selected) = self.editor_mode.selected_block() else {
            return CommandResult::success(InvalidationSet::new());
        };

        // BEV-9: In BlockExcerpt view, the root block cannot be deleted (spec §10.2).
        // Instead, clear its text and children, keeping an empty root block in place.
        if let ViewMode::BlockExcerpt { root_block_id, .. } = &self.view_mode
            && selected == *root_block_id
        {
            return self.clear_excerpt_root_block(*root_block_id);
        }

        // Find fallback selection: next visible block after the deleted subtree,
        // else previous visible block before the subtree, else none.
        let subtree_tail = self.deepest_last_descendant(selected).unwrap_or(selected);
        let fallback = match &self.view_mode {
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => self
                .next_block_in_page(subtree_tail)
                .or_else(|| self.previous_block_in_page(selected)),
            ViewMode::JournalStream { .. } => self
                .next_block_in_stream(subtree_tail)
                .or_else(|| self.previous_block_in_stream(selected)),
        };

        let (invalidations, recreated_blocks) = self.delete_block_subtree(selected);
        let fallback = fallback
            .or_else(|| recreated_blocks.first().copied())
            .or_else(|| self.first_block_in_view());

        // Update selection to fallback (or None if no fallback)
        self.editor_mode = EditorMode::Select {
            selected_block: fallback,
            multi_block_selection: None,
            table_row_selection: None,
        };
        CommandResult::success(invalidations)
    }

    /// Recursively collect a block and all its descendants
    pub(in crate::core::commands) fn collect_subtree(
        &self,
        block_id: BlockId,
        out: &mut Vec<BlockId>,
    ) {
        collect_subtree_ids(&self.document, block_id, out);
    }

    pub(in crate::core::commands) fn remove_block_from_document(&mut self, block_id: BlockId) {
        if let Some(page) = self
            .document
            .find_page_of_block(&block_id)
            .map(|p| p.key.clone())
            && let Some(page_mut) = self.document.get_page_mut(&page)
        {
            page_mut.root_blocks.retain(|id| id != &block_id);
        }
        self.document.remove_block(&block_id);
    }

    pub(in crate::core::commands) fn affected_pages_for_blocks(
        &self,
        block_ids: &[BlockId],
    ) -> Vec<PageKey> {
        let mut seen = HashSet::new();
        let mut pages = Vec::new();

        for block_id in block_ids {
            if let Some(page_key) = self
                .document
                .find_page_of_block(block_id)
                .map(|page| page.key.clone())
                && seen.insert(page_key.clone())
            {
                pages.push(page_key);
            }
        }

        pages
    }

    pub(in crate::core::commands) fn ensure_pages_have_root_blocks(
        &mut self,
        page_keys: &[PageKey],
    ) -> Vec<BlockId> {
        let mut recreated = Vec::new();

        for page_key in page_keys {
            let needs_root = self
                .document
                .get_page(page_key)
                .map(|page| self.document.displayed_root_blocks(page).is_empty())
                .unwrap_or(false);
            if !needs_root {
                continue;
            }

            let block_id = self.document.create_block();
            if self.document.add_root_block_to_page(page_key, block_id) {
                recreated.push(block_id);
            }
        }

        recreated
    }

    pub(in crate::core::commands) fn sanitize_editor_mode_after_mutation(&mut self) -> bool {
        use std::collections::HashMap;

        let view_order = self.blocks_in_view_order();
        let index_map: HashMap<BlockId, usize> = view_order
            .iter()
            .copied()
            .enumerate()
            .map(|(idx, id)| (id, idx))
            .collect();

        let fallback_from = |reference_ids: &[BlockId]| -> Option<BlockId> {
            if view_order.is_empty() {
                return None;
            }
            let mut min_idx: Option<usize> = None;
            let mut max_idx: Option<usize> = None;
            for id in reference_ids {
                if let Some(&idx) = index_map.get(id) {
                    min_idx = Some(min_idx.map_or(idx, |current| current.min(idx)));
                    max_idx = Some(max_idx.map_or(idx, |current| current.max(idx)));
                }
            }
            if let (Some(min_idx), Some(max_idx)) = (min_idx, max_idx) {
                if max_idx + 1 < view_order.len() {
                    return Some(view_order[max_idx + 1]);
                }
                if min_idx > 0 {
                    return Some(view_order[min_idx - 1]);
                }
            }
            view_order.first().copied()
        };

        let mut changed = false;

        match &mut self.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                if self.document.get_block(&cursor.block_id).is_none() {
                    if let Some(fallback) = fallback_from(&[]) {
                        let preferred_visual_x = cursor.preferred_visual_x;
                        *cursor = Cursor::new(fallback, 0);
                        cursor.preferred_visual_x = preferred_visual_x;
                        *char_selection = None;
                        changed = true;
                    } else {
                        self.editor_mode = EditorMode::Select {
                            selected_block: None,
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        changed = true;
                    }
                }
            }
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                let mut selection_invalid = false;
                if let Some(selection) = multi_block_selection.as_ref()
                    && selection
                        .selected_block_ids
                        .iter()
                        .any(|id| self.document.get_block(id).is_none())
                {
                    selection_invalid = true;
                }

                if selection_invalid {
                    *multi_block_selection = None;
                    changed = true;
                }

                if let Some(selection) = multi_block_selection.as_ref() {
                    let anchor = selection.anchor_block_id;
                    if (selected_block.is_none()
                        || selected_block
                            .map(|id| !selection.selected_block_ids.contains(&id))
                            .unwrap_or(true))
                        && self.document.get_block(&anchor).is_some()
                    {
                        *selected_block = Some(anchor);
                        changed = true;
                    }
                }

                if let Some(selected) = *selected_block
                    && self.document.get_block(&selected).is_none()
                {
                    *selected_block = None;
                    changed = true;
                }

                if selected_block.is_none() {
                    let reference_ids: Vec<BlockId> = multi_block_selection
                        .as_ref()
                        .map(|selection| selection.selected_block_ids.clone())
                        .unwrap_or_default();
                    let fallback = fallback_from(&reference_ids);
                    if *selected_block != fallback {
                        *selected_block = fallback;
                        changed = true;
                    }
                }
            }
            EditorMode::Visual { anchor, .. } => {
                if self.document.get_block(&anchor.block_id).is_none() {
                    let fallback = fallback_from(&[]);
                    self.editor_mode = EditorMode::Select {
                        selected_block: fallback,
                        multi_block_selection: None,
                        table_row_selection: None,
                    };
                    changed = true;
                }
            }
        }

        if self.ensure_visible_selection() {
            changed = true;
        }

        changed
    }

    pub fn ensure_visible_selection(&mut self) -> bool {
        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return false;
        }
        let target = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => selected_block.or_else(|| {
                multi_block_selection
                    .as_ref()
                    .map(|selection| selection.anchor_block_id)
            }),
            EditorMode::Visual { .. } => None,
        };

        let Some(block_id) = target else {
            return false;
        };

        if matches!(
            (
                &self.view_mode,
                self.single_page_cursor_context,
                &self.stream_cursor_context
            ),
            (
                ViewMode::JournalStream { .. },
                _,
                StreamCursorContext::Backlinks { .. }
            ) | (
                ViewMode::SinglePage(_),
                crate::core::view_mode::SinglePageCursorContext::Backlinks,
                _
            )
        ) {
            return false;
        }

        let Some(ancestor) = self.nearest_collapsed_ancestor(block_id) else {
            return false;
        };

        match &mut self.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                let preferred_visual_x = cursor.preferred_visual_x;
                *cursor = Cursor::new(ancestor, 0);
                cursor.preferred_visual_x = preferred_visual_x;
                *char_selection = None;
            }
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                *selected_block = Some(ancestor);
                *multi_block_selection = None;
            }
            EditorMode::Visual { .. } => {}
        }

        true
    }

    fn nearest_collapsed_ancestor(&self, block_id: BlockId) -> Option<BlockId> {
        // Blocks above an excerpt root are not shown, so they hide nothing.
        let top = match self.view_mode {
            ViewMode::BlockExcerpt { root_block_id, .. } => Some(root_block_id),
            _ => None,
        };
        let mut current = block_id;
        loop {
            if Some(current) == top {
                return None;
            }
            let block = self.document.get_block(&current)?;
            let parent_id = block.parent?;
            let parent = self.document.get_block(&parent_id)?;
            if parent.collapsed {
                return Some(parent_id);
            }
            current = parent_id;
        }
    }

    /// Expand all collapsed ancestors of `block_id`.
    ///
    /// Returns true if at least one ancestor was expanded.
    pub fn expand_collapsed_ancestors_for_block(&mut self, block_id: BlockId) -> bool {
        self.expand_collapsed_ancestors_up_to(block_id, None)
    }

    /// Expand collapsed ancestors of `block_id`, stopping after `limit`
    /// (inclusive) when given.
    pub(in crate::core::commands) fn expand_collapsed_ancestors_up_to(
        &mut self,
        block_id: BlockId,
        limit: Option<BlockId>,
    ) -> bool {
        let mut ancestors = Vec::new();
        let mut current = block_id;

        while let Some(block) = self.document.get_block(&current) {
            if Some(current) == limit {
                break;
            }
            let Some(parent_id) = block.parent else {
                break;
            };
            ancestors.push(parent_id);
            current = parent_id;
        }

        let mut changed = false;
        for ancestor_id in ancestors.into_iter().rev() {
            // Taking a block mutably counts as a change of the workspace.
            if self
                .document
                .get_block(&ancestor_id)
                .is_some_and(|ancestor| ancestor.collapsed)
                && let Some(ancestor) = self.document.get_block_mut(&ancestor_id)
            {
                ancestor.collapsed = false;
                changed = true;
            }
        }

        if changed
            && let Some(page_key) = self
                .document
                .find_page_of_block(&block_id)
                .map(|page| page.key.clone())
        {
            self.document.mark_page_dirty(&page_key);
        }

        changed
    }
    pub(in crate::core::commands) fn execute_copy_block_reference(&mut self) -> CommandResult {
        // Get the active block ID (works in both Edit and Select modes)
        let block_id = match self.active_block_id() {
            Some(id) => id,
            None => return CommandResult::failure(),
        };

        // Promote ID to permanent (idempotent - safe to call multiple times)
        if !self.document.promote_block_id(&block_id) {
            return CommandResult::failure();
        }

        // Format block reference for clipboard: ((block-id))
        let block_ref = format!("(({}))", block_id);

        // Copy to clipboard (LINK-9)
        // Errors are logged but don't fail the command (ID promotion still succeeded)
        if let Err(error) = clipboard::set_text(&block_ref) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "copy_block_reference",
                "error" => error.message()
            );
        }

        // Mark document as dirty (ID promotion requires save)
        // This is handled by the persistence layer

        // Return a block invalidation so autosave timing observes this mutation.
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);
        CommandResult::success(invalidations)
    }
}
