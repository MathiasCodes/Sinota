use crate::core::commands::EditorMode;
use crate::core::view_mode::StreamCursorContext;
use crate::ui::renderer::types::{StreamVisualRow, VisualRow, VisualRowKind};

use super::ViewportRenderer;

impl<'a> ViewportRenderer<'a> {
    pub(super) fn stream_context_matches(&self, row_context: &StreamCursorContext) -> bool {
        &self.stream_cursor_context == row_context
    }

    pub(super) fn map_stream_cursor_in_rows(
        &mut self,
        rows: &[StreamVisualRow],
        start_idx: usize,
        row_context: &StreamCursorContext,
        cursor_pos: &mut Option<(usize, usize)>,
    ) {
        if !self.stream_context_matches(row_context) {
            return;
        }

        match self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                for (offset, row) in rows[start_idx..].iter().enumerate() {
                    let StreamVisualRow::Content(content_row) = row else {
                        continue;
                    };
                    if cursor.block_id != content_row.block_id {
                        continue;
                    }

                    let wrapped = match self.get_or_wrap_block(content_row.block_id) {
                        Ok(w) => w,
                        Err(_) => continue,
                    };

                    if content_row.line_index >= wrapped.rows.len() {
                        continue;
                    }
                    let wrapped_row = &wrapped.rows[content_row.line_index];
                    if cursor.byte_offset < wrapped_row.start_byte
                        || cursor.byte_offset > wrapped_row.end_byte
                    {
                        continue;
                    }

                    let text_before = &wrapped.text[wrapped_row.start_byte..cursor.byte_offset];
                    let col =
                        crate::ui::renderer::helpers::terminal_safe_display_width(text_before);
                    *cursor_pos = Some((start_idx + offset, col));
                    break;
                }
            }
            EditorMode::Select { selected_block, .. } => {
                let Some(selected) = selected_block else {
                    return;
                };
                for (offset, row) in rows[start_idx..].iter().enumerate() {
                    let StreamVisualRow::Content(content_row) = row else {
                        continue;
                    };
                    if *selected == content_row.block_id
                        && ((content_row.selected && content_row.table_row_role.is_some())
                            || content_row.line_index == 0)
                    {
                        *cursor_pos = Some((start_idx + offset, 0));
                        break;
                    }
                }
            }
            EditorMode::Visual { .. } => {}
        }
    }

    /// Find cursor position in visual coordinates (row_index, column)
    /// Returns (visual_row_index_in_list, column) where row_index is 0-based
    pub fn find_cursor_position(&mut self, rows: &[VisualRow]) -> Option<(usize, usize)> {
        let cursor = match self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => return None,
        };
        let cursor_block = cursor.block_id;
        let cursor_offset = cursor.byte_offset;

        let wrapped = match self.get_or_wrap_block(cursor_block) {
            Ok(w) => w,
            Err(_) => return None,
        };
        let (line_in_block, column) = match wrapped.byte_offset_to_visual_pos(cursor_offset) {
            Ok(v) => v,
            Err(_) => return None,
        };

        let mut found_row_idx = None;
        for (idx, row) in rows.iter().enumerate() {
            if row.kind == VisualRowKind::Content
                && row.block_id == cursor_block
                && row.line_index == line_in_block
            {
                found_row_idx = Some(idx);
                break;
            }
        }

        found_row_idx.map(|row_idx| (row_idx, column))
    }
}
