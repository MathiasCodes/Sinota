// Public API for future features
#![allow(dead_code)]

// Cursor module
//
// Responsibilities:
// - Maintain cursor state (block_id, byte_offset, preferred_visual_x)
// - Provide movement helpers that rely on text/grapheme stepping and visual mapping
//
// Primary specs:
// - spec/20-editor-interaction.md
// - spec/40-rendering-pipeline.md

use crate::core::document::BlockId;

/// Cursor state
#[derive(Debug, Clone, PartialEq)]
pub struct Cursor {
    /// The block containing the cursor
    pub block_id: BlockId,

    /// Byte offset within the block's text
    pub byte_offset: usize,

    /// Preferred visual X position for vertical movement
    /// This is maintained across vertical movements to preserve column position
    pub preferred_visual_x: Option<usize>,
}

impl Cursor {
    /// Create a new cursor at the given block and offset
    pub fn new(block_id: BlockId, byte_offset: usize) -> Self {
        Cursor {
            block_id,
            byte_offset,
            preferred_visual_x: None,
        }
    }

    /// Update the cursor position
    pub fn set_position(&mut self, block_id: BlockId, byte_offset: usize) {
        self.block_id = block_id;
        self.byte_offset = byte_offset;
    }

    /// Set the preferred visual X position (used for vertical movement)
    pub fn set_preferred_visual_x(&mut self, x: usize) {
        self.preferred_visual_x = Some(x);
    }

    /// Clear the preferred visual X position (used for horizontal movement)
    pub fn clear_preferred_visual_x(&mut self) {
        self.preferred_visual_x = None;
    }

    /// Move cursor horizontally within the same block
    /// This clears preferred_visual_x as per spec (horizontal movement updates it)
    ///
    /// Note: The actual visual x calculation requires the rendering pipeline,
    /// which will be implemented in Phase G. For now, we just clear it.
    pub fn move_horizontal(&mut self, new_byte_offset: usize) {
        self.byte_offset = new_byte_offset;
        // Horizontal movement clears preferred_visual_x
        // It will be recalculated by the rendering pipeline when needed
        self.preferred_visual_x = None;
    }

    /// Move cursor to a different block
    /// This also clears preferred_visual_x
    pub fn move_to_block(&mut self, block_id: BlockId, byte_offset: usize) {
        self.block_id = block_id;
        self.byte_offset = byte_offset;
        // Cross-block horizontal movement clears preferred_visual_x
        self.preferred_visual_x = None;
    }

    /// Move cursor vertically (preserves preferred_visual_x)
    /// The byte_offset should be calculated by the rendering pipeline
    /// based on preferred_visual_x
    pub fn move_vertical(&mut self, new_byte_offset: usize, visual_x: usize) {
        self.byte_offset = new_byte_offset;
        // Vertical movement preserves or updates preferred_visual_x
        if self.preferred_visual_x.is_none() {
            self.preferred_visual_x = Some(visual_x);
        }
    }

    /// Move cursor vertically to a different block
    pub fn move_vertical_to_block(
        &mut self,
        block_id: BlockId,
        byte_offset: usize,
        visual_x: usize,
    ) {
        self.block_id = block_id;
        self.byte_offset = byte_offset;
        // Vertical movement preserves or updates preferred_visual_x
        if self.preferred_visual_x.is_none() {
            self.preferred_visual_x = Some(visual_x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cursor_creation() {
        let block_id = BlockId::new();
        let cursor = Cursor::new(block_id, 0);

        assert_eq!(cursor.block_id, block_id);
        assert_eq!(cursor.byte_offset, 0);
        assert_eq!(cursor.preferred_visual_x, None);
    }

    #[test]
    fn test_cursor_set_position() {
        let block_id1 = BlockId::new();
        let block_id2 = BlockId::new();
        let mut cursor = Cursor::new(block_id1, 0);

        cursor.set_position(block_id2, 10);
        assert_eq!(cursor.block_id, block_id2);
        assert_eq!(cursor.byte_offset, 10);
    }

    #[test]
    fn test_preferred_visual_x() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        assert_eq!(cursor.preferred_visual_x, None);

        cursor.set_preferred_visual_x(5);
        assert_eq!(cursor.preferred_visual_x, Some(5));

        cursor.clear_preferred_visual_x();
        assert_eq!(cursor.preferred_visual_x, None);
    }

    // ===== Phase B3: Cursor state structure tests =====

    #[test]
    fn test_move_horizontal_clears_preferred_visual_x() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        // Set preferred_visual_x
        cursor.set_preferred_visual_x(10);
        assert_eq!(cursor.preferred_visual_x, Some(10));

        // Horizontal movement should clear it
        cursor.move_horizontal(5);
        assert_eq!(cursor.byte_offset, 5);
        assert_eq!(cursor.preferred_visual_x, None);
    }

    #[test]
    fn test_move_horizontal_updates_offset() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        cursor.move_horizontal(10);
        assert_eq!(cursor.byte_offset, 10);
        assert_eq!(cursor.block_id, block_id);
    }

    #[test]
    fn test_move_to_block_clears_preferred_visual_x() {
        let block_id1 = BlockId::new();
        let block_id2 = BlockId::new();
        let mut cursor = Cursor::new(block_id1, 0);

        // Set preferred_visual_x
        cursor.set_preferred_visual_x(15);
        assert_eq!(cursor.preferred_visual_x, Some(15));

        // Moving to different block should clear it
        cursor.move_to_block(block_id2, 5);
        assert_eq!(cursor.block_id, block_id2);
        assert_eq!(cursor.byte_offset, 5);
        assert_eq!(cursor.preferred_visual_x, None);
    }

    #[test]
    fn test_move_vertical_preserves_preferred_visual_x() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        // Set preferred_visual_x
        cursor.set_preferred_visual_x(10);

        // Vertical movement should preserve it
        cursor.move_vertical(20, 10);
        assert_eq!(cursor.byte_offset, 20);
        assert_eq!(cursor.preferred_visual_x, Some(10));
    }

    #[test]
    fn test_move_vertical_sets_preferred_visual_x_if_none() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        // No preferred_visual_x initially
        assert_eq!(cursor.preferred_visual_x, None);

        // Vertical movement should set it
        cursor.move_vertical(10, 7);
        assert_eq!(cursor.byte_offset, 10);
        assert_eq!(cursor.preferred_visual_x, Some(7));
    }

    #[test]
    fn test_move_vertical_to_block_preserves_preferred_visual_x() {
        let block_id1 = BlockId::new();
        let block_id2 = BlockId::new();
        let mut cursor = Cursor::new(block_id1, 0);

        // Set preferred_visual_x
        cursor.set_preferred_visual_x(12);

        // Vertical movement to different block should preserve it
        cursor.move_vertical_to_block(block_id2, 8, 12);
        assert_eq!(cursor.block_id, block_id2);
        assert_eq!(cursor.byte_offset, 8);
        assert_eq!(cursor.preferred_visual_x, Some(12));
    }

    #[test]
    fn test_move_vertical_to_block_sets_preferred_visual_x_if_none() {
        let block_id1 = BlockId::new();
        let block_id2 = BlockId::new();
        let mut cursor = Cursor::new(block_id1, 0);

        // No preferred_visual_x initially
        assert_eq!(cursor.preferred_visual_x, None);

        // Vertical movement to different block should set it
        cursor.move_vertical_to_block(block_id2, 15, 9);
        assert_eq!(cursor.block_id, block_id2);
        assert_eq!(cursor.byte_offset, 15);
        assert_eq!(cursor.preferred_visual_x, Some(9));
    }

    #[test]
    fn test_horizontal_then_vertical_movement() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        // Horizontal movement clears preferred_visual_x
        cursor.move_horizontal(5);
        assert_eq!(cursor.preferred_visual_x, None);

        // Vertical movement sets it
        cursor.move_vertical(10, 8);
        assert_eq!(cursor.preferred_visual_x, Some(8));

        // Another vertical movement preserves it
        cursor.move_vertical(15, 8);
        assert_eq!(cursor.preferred_visual_x, Some(8));

        // Horizontal movement clears it again
        cursor.move_horizontal(20);
        assert_eq!(cursor.preferred_visual_x, None);
    }

    #[test]
    fn test_cursor_state_consistency() {
        let block_id1 = BlockId::new();
        let block_id2 = BlockId::new();
        let mut cursor = Cursor::new(block_id1, 0);

        // Initial state
        assert_eq!(cursor.block_id, block_id1);
        assert_eq!(cursor.byte_offset, 0);
        assert_eq!(cursor.preferred_visual_x, None);

        // Set position directly
        cursor.set_position(block_id2, 10);
        assert_eq!(cursor.block_id, block_id2);
        assert_eq!(cursor.byte_offset, 10);
        // set_position doesn't affect preferred_visual_x
        assert_eq!(cursor.preferred_visual_x, None);

        // Set preferred_visual_x
        cursor.set_preferred_visual_x(5);
        assert_eq!(cursor.preferred_visual_x, Some(5));

        // set_position still doesn't clear it
        cursor.set_position(block_id1, 20);
        assert_eq!(cursor.preferred_visual_x, Some(5));
    }

    #[test]
    fn test_multiple_horizontal_movements() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        cursor.set_preferred_visual_x(10);

        // Multiple horizontal movements should keep clearing preferred_visual_x
        cursor.move_horizontal(1);
        assert_eq!(cursor.preferred_visual_x, None);

        cursor.set_preferred_visual_x(10);
        cursor.move_horizontal(2);
        assert_eq!(cursor.preferred_visual_x, None);

        cursor.set_preferred_visual_x(10);
        cursor.move_horizontal(3);
        assert_eq!(cursor.preferred_visual_x, None);
    }

    #[test]
    fn test_multiple_vertical_movements() {
        let block_id = BlockId::new();
        let mut cursor = Cursor::new(block_id, 0);

        // First vertical movement sets preferred_visual_x
        cursor.move_vertical(10, 5);
        assert_eq!(cursor.preferred_visual_x, Some(5));

        // Subsequent vertical movements preserve it
        cursor.move_vertical(20, 5);
        assert_eq!(cursor.preferred_visual_x, Some(5));

        cursor.move_vertical(30, 5);
        assert_eq!(cursor.preferred_visual_x, Some(5));
    }
}
