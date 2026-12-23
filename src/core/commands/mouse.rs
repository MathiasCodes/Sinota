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
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        let text = block.text_content();

        let mut invalidations = InvalidationSet::new();

        // Source-backed rows can resolve to a child below a collapsed ancestor.
        // Reveal it before installing the click target so the shared document
        // state and both panes remain coherent.
        // The task cockpit shows tasks and their subtrees below collapsed
        // ancestors as they are; selecting one never expands anything.
        let expanded = !matches!(self.view_mode, ViewMode::TasksOverview { .. })
            && self.expand_collapsed_ancestors_for_block(block_id);
        if expanded {
            invalidations.add_viewport();
        }

        match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                // Move cursor to clicked position
                let old_block = cursor.block_id;
                // Keep the cursor inside the text and on a character boundary.
                let mut offset = char_offset.min(text.len());
                while !text.is_char_boundary(offset) {
                    offset -= 1;
                }
                let new_cursor = Cursor::new(block_id, offset);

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

                // A click only mutates shared state when it expanded a
                // collapsed ancestor (which already marked its page dirty).
                CommandResult::success(invalidations).with_shared_document_mutation(expanded)
            }
            EditorMode::Select { selected_block, .. } => {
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

                // A click only moves the selection unless it expanded a
                // collapsed ancestor; the cockpit never expands.
                CommandResult::success(invalidations).with_shared_document_mutation(expanded)
            }
            EditorMode::Visual { .. } => {
                // Visual mode not yet implemented
                CommandResult::failure()
            }
        }
    }
}
