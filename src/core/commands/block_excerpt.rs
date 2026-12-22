// Block Excerpt command implementations (Initiative 144)
//
// Responsibilities:
// - Open the Block Excerpt view for the selected/cursor block
// - Source page resolution and mode switch
//
// Spec: spec/144-block-excerpt-view.md §4

use super::executor::CommandExecutor;
use super::types::{CommandResult, InvalidationSet};
use super::{DeletedBlockEntry, TransactionDelta};
use crate::core::commands::types::Command;
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::core::view_mode::ViewMode;

impl CommandExecutor {
    /// Open a Block Excerpt view focused on the currently selected or cursor block.
    ///
    /// Spec §4: Available in `SinglePage` and `JournalStream` views. Resolves the
    /// source page via `find_page_of_block()` (spec §4.3), pushes the current view
    /// to navigation history, then switches to `ViewMode::BlockExcerpt` in Select
    /// mode with the root block selected (spec §4.5).
    ///
    /// Returns failure if:
    /// - The current view is not `SinglePage` or `JournalStream` (spec §3.3).
    /// - No block is focused (no cursor in Edit mode, no selected block in Select mode).
    /// - The block does not exist in the document or has no owning page.
    pub(super) fn execute_open_block_excerpt(&mut self) -> CommandResult {
        // Guard: only available in SinglePage and JournalStream views (spec §4.2).
        // BlockExcerpt, TasksOverview, NamespaceTarget, TagTarget,
        // PropertyKeyTarget, PropertyValueTarget are all excluded (spec §3.3).
        match &self.view_mode {
            ViewMode::SinglePage(_) | ViewMode::JournalStream { .. } => {}
            _ => return CommandResult::failure(),
        }

        // Resolve the focused block from the current editor mode.
        // Edit mode → cursor block; Select mode → selected block.
        let root_block_id = match self.editor_mode.cursor_block_id() {
            Some(block_id) => block_id,
            None => match self.editor_mode.selected_block() {
                Some(block_id) => block_id,
                None => return CommandResult::failure(),
            },
        };

        // Verify the block exists in the document.
        if self.document.get_block(&root_block_id).is_none() {
            return CommandResult::failure();
        }

        // Resolve source page via find_page_of_block (spec §4.3).
        // This correctly handles backlink blocks in JournalStream — the owning
        // page is the backlink's source page, not the journal day page.
        let source_page = match self.document.find_page_of_block(&root_block_id) {
            Some(page) => page.key.clone(),
            None => return CommandResult::failure(),
        };

        // Push current view to navigation history before switching.
        self.push_to_navigation_history();

        // Switch to BlockExcerpt view in Select mode with root block selected (spec §4.5).
        self.view_mode = ViewMode::block_excerpt(source_page, root_block_id);
        self.editor_mode = super::types::EditorMode::Select {
            selected_block: Some(root_block_id),
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    /// Handle `DeleteSelectionSubtree` when the selected block is the excerpt root.
    ///
    /// Spec §10.2: The root block cannot be removed from the excerpt. Instead:
    /// - All children (and their subtrees) are deleted.
    /// - The root block's text is cleared, leaving an empty block.
    /// - The cursor is placed in Edit mode on the now-empty root block.
    /// - No warning is displayed.
    ///
    /// Uses a dedicated `ExcerptRootClear` transaction delta that is self-inverting
    /// via children existence heuristic (avoids the `DeleteBlocks` first-block-exists
    /// bug where the still-alive root block would be incorrectly deleted on undo).
    pub(super) fn clear_excerpt_root_block(&mut self, root_block_id: BlockId) -> CommandResult {
        let before_mode = self.editor_mode.clone();

        // Snapshot root text before clearing.
        let old_root_text = self
            .document
            .get_block(&root_block_id)
            .map(|b| b.text.clone())
            .unwrap_or_default();

        // Build DeletedBlockEntry list for children BEFORE deleting them.
        let child_ids: Vec<BlockId> = self
            .document
            .get_block(&root_block_id)
            .map(|b| b.children.clone())
            .unwrap_or_default();

        let mut to_delete: Vec<BlockId> = Vec::new();
        for child_id in child_ids {
            self.collect_subtree(child_id, &mut to_delete);
        }

        let children_entries: Vec<DeletedBlockEntry> = to_delete
            .iter()
            .filter_map(|&block_id| {
                let block = self.document.get_block(&block_id)?;
                let parent = block.parent;
                let index_in_parent = parent.and_then(|pid| {
                    self.document
                        .get_block(&pid)
                        .and_then(|p| p.children.iter().position(|&id| id == block_id))
                });
                let (page_key, index_in_roots, total_roots_on_page) = if parent.is_none() {
                    self.document
                        .find_page_of_block(&block_id)
                        .and_then(|page| {
                            let idx = page.root_blocks.iter().position(|&id| id == block_id)?;
                            Some((page.key.clone(), idx, page.root_blocks.len()))
                        })
                        .map(|(pk, idx, total)| (Some(pk), Some(idx), Some(total)))
                        .unwrap_or((None, None, None))
                } else {
                    (None, None, None)
                };
                Some(DeletedBlockEntry {
                    block: block.clone(),
                    parent,
                    index_in_parent,
                    page_key,
                    index_in_roots,
                    total_roots_on_page,
                })
            })
            .collect();

        // Now delete the children from the document.
        for bid in to_delete.iter().rev() {
            self.remove_block_from_document(*bid);
        }

        // Clear the root block's text (keep the block itself).
        if let Some(block) = self.document.get_block_mut(&root_block_id) {
            let len = block.text.len_bytes();
            if len > 0 {
                block.text.delete(0, len);
            }
            block.revision += 1;
        }

        // Move to Edit mode on the now-empty root block.
        self.editor_mode = super::types::EditorMode::Edit {
            cursor: Cursor::new(root_block_id, 0),
            char_selection: None,
        };
        self.wrap_cache.invalidate_block(root_block_id);

        // Record with dedicated ExcerptRootClear delta.
        let delta = TransactionDelta::ExcerptRootClear {
            root_block_id,
            old_root_text,
            children: children_entries,
        };
        self.record_transaction_with_delta(Command::DeleteSelectionSubtree, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    /// Check whether the excerpt root block still exists in the document.
    ///
    /// Called after external file events (reload, deletion) to detect when the
    /// root block has been removed by an external editor or file-system change.
    /// If the root block is gone:
    /// - Show a warning alert (spec §10.2, BEV-9).
    /// - Close the excerpt via `NavigateBack`; if history is empty, fall back to
    ///   `SinglePage(source_page)` or, if that page is also gone, the today journal.
    ///
    /// Returns `true` if the excerpt was closed (caller should invalidate viewport).
    pub fn check_excerpt_root_validity(&mut self) -> bool {
        let (source_page, root_block_id) = match &self.view_mode {
            ViewMode::BlockExcerpt {
                source_page,
                root_block_id,
            } => (source_page.clone(), *root_block_id),
            _ => return false,
        };

        // Root block still exists — nothing to do.
        if self.document.get_block(&root_block_id).is_some() {
            return false;
        }

        // Root block is gone — close the excerpt with a warning.
        let warning = rust_i18n::t!("excerpt.alert.root_deleted").to_string();
        self.set_status_warning(warning);

        // Try NavigateBack first.
        let back_result = self.execute_navigate_back();
        if back_result.success {
            return true;
        }

        // No history — fall back to source page if it still exists.
        if self.document.get_page(&source_page).is_some() {
            self.view_mode = ViewMode::single_page(source_page.clone());
            if let Some(first_block) = self
                .document
                .get_page(&source_page)
                .and_then(|p| self.document.displayed_root_blocks(p).first().copied())
            {
                self.editor_mode = super::types::EditorMode::Select {
                    selected_block: Some(first_block),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }
        } else {
            // Source page is also gone — open today's journal.
            let _ = self.execute(Command::OpenTodayJournal);
        }

        true
    }
}
