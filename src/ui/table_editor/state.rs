use std::ops::Range;

use crate::ui::text_width::terminal_safe_text_width;

use crate::core::commands::table_editor::{TableEditorData, serialize_table_to_markdown};
use crate::core::config::TableConfig;
use crate::core::document::BlockId;
use crate::ui::renderer::fit_rendered_column_widths;
use crate::ui::text_input::SingleLineTextInputState;

#[derive(Debug, Clone)]
pub struct TableEditorState {
    pub data: TableEditorData,
    table_config: TableConfig,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub editing: bool,
    pub(crate) edit_input: SingleLineTextInputState,
    pub column_widths: Vec<usize>,
    pub(crate) body_scroll_offset: usize,
    last_known_terminal_height: usize,
    open: bool,
}

impl TableEditorState {
    pub fn open(mut data: TableEditorData, table_config: TableConfig) -> Self {
        sanitize_multiline_cells(&mut data.headers);
        for row in &mut data.rows {
            sanitize_multiline_cells(row);
        }

        let mut state = Self {
            data,
            table_config,
            cursor_row: 0,
            cursor_col: 0,
            editing: false,
            edit_input: SingleLineTextInputState::new(),
            column_widths: Vec::new(),
            body_scroll_offset: 0,
            last_known_terminal_height: 0,
            open: true,
        };
        state.recompute_column_widths();
        state
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn enter_cell_edit(&mut self) {
        self.editing = true;
        self.edit_input.set_value(self.active_cell().to_string());
    }

    pub fn cancel_cell_edit(&mut self) {
        self.editing = false;
        self.edit_input.clear();
    }

    pub fn confirm_cell_edit(&mut self) {
        if !self.editing {
            return;
        }

        *self.active_cell_mut() = self.edit_input.value().to_string();
        self.cancel_cell_edit();
        self.recompute_column_widths();
    }

    pub fn insert_char(&mut self, ch: char) {
        if !self.editing {
            return;
        }

        self.edit_input.insert_char(ch);
    }

    pub fn delete_backward(&mut self) {
        if !self.editing {
            return;
        }

        self.edit_input.backspace();
    }

    pub fn delete_forward(&mut self) {
        if !self.editing {
            return;
        }

        self.edit_input.delete();
    }

    pub fn move_cell_cursor_left(&mut self) {
        if self.editing {
            self.edit_input.move_left();
        }
    }

    pub fn move_cell_cursor_right(&mut self) {
        if !self.editing {
            return;
        }

        self.edit_input.move_right();
    }

    pub fn cancel(&mut self) {
        self.editing = false;
        self.edit_input.clear();
        self.open = false;
    }

    pub fn close(&mut self) -> (BlockId, Range<usize>, String) {
        self.editing = false;
        self.edit_input.clear();
        self.open = false;

        let serialized =
            serialize_table_to_markdown(&self.data.headers, &self.data.alignments, &self.data.rows);

        (
            self.data.block_id,
            self.data.table_segment_byte_range.clone(),
            serialized,
        )
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
        self.ensure_active_row_visible();
    }

    pub fn move_down(&mut self) {
        let last_row = self.last_row_index();
        if self.cursor_row < last_row {
            self.cursor_row += 1;
        }
        self.ensure_active_row_visible();
    }

    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        }
    }

    pub fn move_right(&mut self) {
        let last_col = self.last_col_index();
        if self.cursor_col < last_col {
            self.cursor_col += 1;
        }
    }

    pub fn next_cell(&mut self) {
        let last_col = self.last_col_index();
        if self.cursor_col < last_col {
            self.cursor_col += 1;
            return;
        }

        let last_row = self.last_row_index();
        if self.cursor_row < last_row {
            self.cursor_row += 1;
            self.cursor_col = 0;
            self.ensure_active_row_visible();
            return;
        }

        self.data
            .rows
            .push(vec![String::new(); self.column_count()]);
        self.cursor_row += 1;
        self.cursor_col = 0;
        self.recompute_column_widths();
        self.ensure_active_row_visible();
    }

    pub fn prev_cell(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
            return;
        }

        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.last_col_index();
        }
        self.ensure_active_row_visible();
    }

    pub(crate) fn all_rows(&self) -> impl Iterator<Item = &[String]> {
        std::iter::once(self.data.headers.as_slice())
            .chain(self.data.rows.iter().map(Vec::as_slice))
    }

    pub(crate) fn column_count(&self) -> usize {
        self.data.headers.len().max(1)
    }

    pub(crate) fn last_col_index(&self) -> usize {
        self.column_count().saturating_sub(1)
    }

    pub(crate) fn last_row_index(&self) -> usize {
        self.data.rows.len()
    }

    pub(crate) fn set_terminal_height(&mut self, terminal_height: usize) {
        self.last_known_terminal_height = terminal_height;
        self.ensure_active_row_visible();
    }

    pub(crate) fn edit_input_state(&self) -> &SingleLineTextInputState {
        &self.edit_input
    }

    pub(crate) fn body_viewport_rows_for_height(&self, terminal_height: usize) -> usize {
        self.data.rows.len().min(terminal_height.saturating_sub(4))
    }

    pub(crate) fn visible_body_row_range_for_height(
        &self,
        terminal_height: usize,
    ) -> std::ops::Range<usize> {
        let visible_rows = self.body_viewport_rows_for_height(terminal_height);
        let start = self.corrected_body_scroll_offset_for_height(terminal_height);
        let end = (start + visible_rows).min(self.data.rows.len());
        start..end
    }

    pub(crate) fn recompute_column_widths(&mut self) {
        let min_column_width = self.table_config.min_column_width.max(1);
        let column_count = self.column_count();
        let mut preferred_widths = vec![min_column_width; column_count];

        for row in self.all_rows() {
            for (idx, cell) in row.iter().enumerate() {
                preferred_widths[idx] =
                    preferred_widths[idx].max(terminal_safe_text_width(cell.as_str()));
            }
        }

        self.column_widths = fit_rendered_column_widths(
            &preferred_widths,
            &self.table_config,
            self.data.available_width as usize,
        )
        .unwrap_or_else(|| vec![min_column_width; column_count]);
        self.ensure_active_row_visible();
    }

    fn active_cell(&self) -> &str {
        if self.cursor_row == 0 {
            self.data
                .headers
                .get(self.cursor_col)
                .map(String::as_str)
                .unwrap_or("")
        } else {
            self.data
                .rows
                .get(self.cursor_row - 1)
                .and_then(|row| row.get(self.cursor_col))
                .map(String::as_str)
                .unwrap_or("")
        }
    }

    fn active_cell_mut(&mut self) -> &mut String {
        if self.cursor_row == 0 {
            self.data
                .headers
                .get_mut(self.cursor_col)
                .expect("header cell for active column")
        } else {
            self.data
                .rows
                .get_mut(self.cursor_row - 1)
                .and_then(|row| row.get_mut(self.cursor_col))
                .expect("body cell for active cursor")
        }
    }

    pub(crate) fn ensure_active_row_visible(&mut self) {
        self.body_scroll_offset =
            self.corrected_body_scroll_offset_for_height(self.last_known_terminal_height);
    }

    fn corrected_body_scroll_offset_for_height(&self, terminal_height: usize) -> usize {
        let visible_rows = self.body_viewport_rows_for_height(terminal_height);
        if visible_rows == 0 {
            return 0;
        }

        let max_offset = self.data.rows.len().saturating_sub(visible_rows);
        let mut offset = self.body_scroll_offset.min(max_offset);

        if self.cursor_row > 0 {
            let active_body_row = self.cursor_row - 1;
            if active_body_row < offset {
                offset = active_body_row;
            } else if active_body_row >= offset + visible_rows {
                offset = active_body_row + 1 - visible_rows;
            }
        }

        offset.min(max_offset)
    }
}

fn sanitize_multiline_cells(cells: &mut [String]) {
    for cell in cells {
        *cell = clip_multiline_cell(cell);
    }
}

fn clip_multiline_cell(cell: &str) -> String {
    let first_break = cell.find(['\n', '\r']);
    let Some(first_break) = first_break else {
        return cell.to_string();
    };
    let first_line = &cell[..first_break];
    if first_line.is_empty() && cell.is_empty() {
        return String::new();
    }

    format!("{first_line}…")
}
