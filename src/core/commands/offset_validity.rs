//! Validity of byte offsets in Edit mode (`spec/20-editor-interaction.md`
//! §2.3.3 and §2.4). An offset is only meaningful for the text it was taken
//! from, and that text can change between storing and using it.

use super::{CommandExecutor, EditorMode};
use crate::core::document::Document;
use crate::core::text::TextBuffer;

/// Cursor offset of a stored view: the block start if it is out of range, the
/// start of its grapheme if it lies inside one.
pub(super) fn stored_cursor_offset(text: &TextBuffer, byte_offset: usize) -> usize {
    if byte_offset > text.len_bytes() {
        0
    } else {
        text.grapheme_boundary(byte_offset)
    }
}

/// Reduce a restored editor mode to what a stored view may bring back: the
/// cursor, without a character selection.
pub(super) fn restore_stored_cursor(document: &Document, mode: &mut EditorMode) {
    mode.clear_char_selection();
    if let Some(cursor) = mode.cursor_mut()
        && let Some(block) = document.get_block(&cursor.block_id)
    {
        cursor.byte_offset = stored_cursor_offset(&block.text, cursor.byte_offset);
    }
}

impl CommandExecutor {
    /// Put the cursor on a character boundary within its block's text and drop
    /// a character selection whose anchor is not on one. Returns whether the
    /// editor mode changed.
    ///
    /// Grapheme boundaries are not enforced here: text typed character by
    /// character can join the text behind the cursor until it is complete.
    pub(in crate::core::commands) fn normalize_edit_offsets(&mut self) -> bool {
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return false;
        };
        let Some(block) = self.document.get_block(&cursor.block_id) else {
            return false;
        };
        let text = &block.text;
        let mut changed = false;

        if char_selection.as_ref().is_some_and(|selection| {
            text.char_boundary(selection.anchor_offset) != selection.anchor_offset
        }) {
            *char_selection = None;
            changed = true;
        }

        // `char_boundary` also limits an offset to the text length.
        let byte_offset = text.char_boundary(cursor.byte_offset);
        if byte_offset != cursor.byte_offset {
            cursor.byte_offset = byte_offset;
            cursor.clear_preferred_visual_x();
            changed = true;
        }

        changed
    }
}
