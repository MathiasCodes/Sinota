use crate::core::commands::table_editor::TableAlignment;

use super::TableEditorState;

impl TableEditorState {
    pub fn insert_row_below(&mut self) {
        let insert_index = if self.cursor_row == 0 {
            0
        } else {
            self.cursor_row
        };
        self.data
            .rows
            .insert(insert_index, vec![String::new(); self.column_count()]);
        self.cursor_row = insert_index + 1;
        self.recompute_column_widths();
        self.ensure_active_row_visible();
    }

    pub fn insert_row_above(&mut self) {
        let insert_index = self.cursor_row.saturating_sub(1);
        self.data
            .rows
            .insert(insert_index, vec![String::new(); self.column_count()]);
        self.cursor_row = insert_index + 1;
        self.recompute_column_widths();
        self.ensure_active_row_visible();
    }

    pub fn delete_row(&mut self) {
        if self.cursor_row == 0 || self.data.rows.len() <= 1 {
            return;
        }

        let row_index = self.cursor_row - 1;
        self.data.rows.remove(row_index);
        self.cursor_row = self.cursor_row.min(self.last_row_index());
        self.recompute_column_widths();
        self.ensure_active_row_visible();
    }

    pub fn move_row_up(&mut self) {
        if self.cursor_row <= 1 {
            return;
        }

        let row_index = self.cursor_row - 1;
        self.data.rows.swap(row_index, row_index - 1);
        self.cursor_row -= 1;
        self.ensure_active_row_visible();
    }

    pub fn move_row_down(&mut self) {
        if self.cursor_row == 0 {
            return;
        }

        let row_index = self.cursor_row - 1;
        if row_index + 1 >= self.data.rows.len() {
            return;
        }

        self.data.rows.swap(row_index, row_index + 1);
        self.cursor_row += 1;
        self.ensure_active_row_visible();
    }

    pub fn insert_col_right(&mut self) {
        let insert_index = self.cursor_col + 1;
        self.insert_column_at(insert_index);
        self.cursor_col = insert_index;
    }

    pub fn insert_col_left(&mut self) {
        let insert_index = self.cursor_col;
        self.insert_column_at(insert_index);
        self.cursor_col = insert_index;
    }

    pub fn delete_col(&mut self) {
        if self.column_count() <= 1 {
            return;
        }

        let col_index = self.cursor_col.min(self.last_col_index());
        self.data.headers.remove(col_index);
        self.data.alignments.remove(col_index);
        for row in &mut self.data.rows {
            row.remove(col_index);
        }

        self.cursor_col = self.cursor_col.min(self.last_col_index());
        self.recompute_column_widths();
    }

    pub fn move_col_left(&mut self) {
        if self.cursor_col == 0 {
            return;
        }

        let col_index = self.cursor_col;
        self.swap_columns(col_index, col_index - 1);
        self.cursor_col -= 1;
        self.recompute_column_widths();
    }

    pub fn move_col_right(&mut self) {
        if self.cursor_col >= self.last_col_index() {
            return;
        }

        let col_index = self.cursor_col;
        self.swap_columns(col_index, col_index + 1);
        self.cursor_col += 1;
        self.recompute_column_widths();
    }

    pub fn cycle_alignment(&mut self) {
        let alignment = self
            .data
            .alignments
            .get_mut(self.cursor_col)
            .expect("alignment for active column");
        *alignment = match *alignment {
            TableAlignment::None => TableAlignment::Left,
            TableAlignment::Left => TableAlignment::Center,
            TableAlignment::Center => TableAlignment::Right,
            TableAlignment::Right => TableAlignment::None,
        };
    }

    fn insert_column_at(&mut self, insert_index: usize) {
        self.data.headers.insert(insert_index, String::new());
        self.data
            .alignments
            .insert(insert_index, TableAlignment::None);
        for row in &mut self.data.rows {
            row.insert(insert_index, String::new());
        }
        self.recompute_column_widths();
    }

    fn swap_columns(&mut self, left: usize, right: usize) {
        self.data.headers.swap(left, right);
        self.data.alignments.swap(left, right);
        for row in &mut self.data.rows {
            row.swap(left, right);
        }
    }
}
