// Mouse command implementations
//
// This module contains command handlers for mouse interactions:
// - execute_click_to_position

use crate::core::commands::{CommandExecutor, CommandResult, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::core::view_mode::ViewMode;

use super::types::EditorMode;

impl CommandExecutor {
    /// Execute ClickToPosition command
    ///
    /// Behavior depends on current editor mode:
    /// - Edit mode: Move cursor to clicked position
    /// - Select mode: Select the clicked block
    /// - Journal Stream: Same as SinglePage (works across all days)
    ///
    /// REFACTOR2-08: Property blocks now store complete line in block.text,
    /// so no offset conversion is needed.
    pub(super) fn execute_click_to_position(
        &mut self,
        block_id: BlockId,
        char_offset: usize,
    ) -> CommandResult {
        // Verify block exists
        if self.document.get_block(&block_id).is_none() {
            return CommandResult::failure();
        }

        let mut invalidations = InvalidationSet::new();

        // Source-backed rows can resolve to a child below a collapsed ancestor.
        // Reveal it before installing the click target so the shared document
        // state and both panes remain coherent.
        // The task cockpit shows tasks and their subtrees below collapsed
        // ancestors as they are; selecting one never expands anything.
        if !matches!(self.view_mode, ViewMode::TasksOverview { .. })
            && self.expand_collapsed_ancestors_for_block(block_id)
        {
            invalidations.add_viewport();
        }

        match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                // Move cursor to clicked position
                let old_block = cursor.block_id;
                let new_cursor = Cursor::new(block_id, char_offset);

                // Invalidate old and new blocks if they differ
                if old_block != block_id {
                    invalidations.add_block(old_block);
                    invalidations.add_block(block_id);
                } else {
                    invalidations.add_block(block_id);
                }

                self.editor_mode = EditorMode::Edit {
                    cursor: new_cursor,
                    char_selection: None,
                };

                CommandResult::success(invalidations)
            }
            EditorMode::Select { selected_block, .. } => {
                let in_cockpit = matches!(self.view_mode, ViewMode::TasksOverview { .. });
                // Select the clicked block
                if let Some(old_selected) = selected_block
                    && *old_selected != block_id
                {
                    invalidations.add_block(*old_selected);
                }
                invalidations.add_block(block_id);

                self.editor_mode = EditorMode::Select {
                    selected_block: Some(block_id),
                    multi_block_selection: None,
                    table_row_selection: None,
                };

                let result = CommandResult::success(invalidations);
                // In the cockpit a click only moves the selection: it expands
                // nothing, so it neither dirties pages nor bumps generations.
                if in_cockpit {
                    result.with_shared_document_mutation(false)
                } else {
                    result
                }
            }
            EditorMode::Visual { .. } => {
                // Visual mode not yet implemented
                CommandResult::failure()
            }
        }
    }
}
