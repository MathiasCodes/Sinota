use super::super::executor::CommandExecutor;
use super::super::types::{CommandResult, InvalidationSet};
use crate::core::document::BlockId;
use crate::core::format::end_before_numbering_line;

/// Result of a word navigation operation
///
/// Used by the MoveWord* commands only: the target can be in another block,
/// which a character selection must never enter.
#[derive(Debug, Clone, Copy)]
pub(in crate::core::commands) enum WordNavResult {
    /// Moved within the same block to the given offset
    WithinBlock { offset: usize },
    /// Moved to a different block
    CrossBlock { block_id: BlockId, offset: usize },
    /// No movement possible (at document boundary)
    NoMove,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn find_word_left(
        &self,
        block_id: BlockId,
        byte_offset: usize,
    ) -> WordNavResult {
        // Try move within block
        if byte_offset > 0
            && let Some(block) = self.document.get_block(&block_id)
        {
            let text = block.text.to_string();
            if let Some(prev) = self.previous_word_boundary(&text, byte_offset) {
                return WordNavResult::WithinBlock { offset: prev };
            }
        }

        // At start or no previous boundary: jump to end of previous block if any
        if let Some(prev_block_id) = self.previous_block_in_page(block_id)
            && let Some(prev_block) = self.document.get_block(&prev_block_id)
        {
            let new_offset = end_before_numbering_line(&prev_block.text_content());
            return WordNavResult::CrossBlock {
                block_id: prev_block_id,
                offset: new_offset,
            };
        }

        WordNavResult::NoMove
    }

    /// Find the next word boundary to the right
    ///
    /// Returns `WordNavResult` indicating where to move the cursor.
    pub(in crate::core::commands) fn find_word_right(
        &self,
        block_id: BlockId,
        byte_offset: usize,
    ) -> WordNavResult {
        if let Some(block) = self.document.get_block(&block_id) {
            let text_len = block.text.len_bytes();
            if byte_offset < text_len {
                let text = block.text.to_string();
                if let Some(next) = self.next_word_boundary(&text, byte_offset) {
                    return WordNavResult::WithinBlock { offset: next };
                }

                // No next word boundary; move to end of block
                return WordNavResult::WithinBlock { offset: text_len };
            }
        }

        // Try jump to start of next block
        if let Some(next_block_id) = self.next_block_in_page(block_id) {
            return WordNavResult::CrossBlock {
                block_id: next_block_id,
                offset: 0,
            };
        }

        WordNavResult::NoMove
    }

    pub(in crate::core::commands) fn execute_move_word_left(&mut self) -> CommandResult {
        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(block_id, &mut invalidations);

        // Use helper to find target position
        match self.find_word_left(block_id, byte_offset) {
            WordNavResult::WithinBlock { offset } => {
                let (_line, x) = match self.visual_pos_for(block_id, offset) {
                    Some(pos) => pos,
                    None => return CommandResult::failure(),
                };

                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = block_id;
                cursor.byte_offset = offset;
                cursor.set_preferred_visual_x(x);
                CommandResult::success(invalidations)
            }
            WordNavResult::CrossBlock {
                block_id: target_block_id,
                offset,
            } => {
                let (_line, x) = match self.visual_pos_for(target_block_id, offset) {
                    Some(pos) => pos,
                    None => return CommandResult::failure(),
                };

                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = target_block_id;
                cursor.byte_offset = offset;
                cursor.set_preferred_visual_x(x);
                CommandResult::success(invalidations)
            }
            WordNavResult::NoMove => CommandResult::success(invalidations),
        }
    }

    pub(in crate::core::commands) fn execute_move_word_right(&mut self) -> CommandResult {
        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(block_id, &mut invalidations);

        // Use helper to find target position
        match self.find_word_right(block_id, byte_offset) {
            WordNavResult::WithinBlock { offset } => {
                let (_line, x) = match self.visual_pos_for(block_id, offset) {
                    Some(pos) => pos,
                    None => return CommandResult::failure(),
                };

                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = block_id;
                cursor.byte_offset = offset;
                cursor.set_preferred_visual_x(x);
                CommandResult::success(invalidations)
            }
            WordNavResult::CrossBlock {
                block_id: target_block_id,
                offset,
            } => {
                let (_line, x) = match self.visual_pos_for(target_block_id, offset) {
                    Some(pos) => pos,
                    None => return CommandResult::failure(),
                };

                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = target_block_id;
                cursor.byte_offset = offset;
                cursor.set_preferred_visual_x(x);
                CommandResult::success(invalidations)
            }
            WordNavResult::NoMove => CommandResult::success(invalidations),
        }
    }
}
