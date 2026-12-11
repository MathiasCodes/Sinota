use chrono::NaiveDate;

#[derive(Debug, Clone)]
pub struct TaskDueDialogState {
    pub source_page: crate::core::document::PageKey,
    pub source_block: crate::core::document::BlockId,
    pub original_text: String,
    pub task_label: String,
    pub input: String,
    pub cursor: usize,
    pub linked: bool,
    pub has_due: bool,
    pub remove_focused: bool,
}

impl TaskDueDialogState {
    pub fn valid_date(&self) -> Option<NaiveDate> {
        let date = NaiveDate::parse_from_str(&self.input, "%Y-%m-%d").ok()?;
        (date.format("%Y-%m-%d").to_string() == self.input).then_some(date)
    }

    pub fn insert_char(&mut self, ch: char) {
        if !ch.is_ascii_digit() && ch != '-' {
            return;
        }
        self.input.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let previous = self.input[..self.cursor]
            .char_indices()
            .last()
            .map_or(0, |(index, _)| index);
        self.input.remove(previous);
        self.cursor = previous;
    }

    pub fn insert_text(&mut self, text: &str) {
        for ch in text.chars() {
            self.insert_char(ch);
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor = self.input[..self.cursor]
                .char_indices()
                .last()
                .map_or(0, |(index, _)| index);
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.input.len() {
            self.cursor += self.input[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.input.len();
    }

    pub fn validation_message_key(&self) -> &'static str {
        if self.input.is_empty() {
            "dialogs.task_due.format_hint"
        } else if self.valid_date().is_some() {
            "dialogs.task_due.valid_date"
        } else {
            "dialogs.task_due.invalid_date"
        }
    }
}
