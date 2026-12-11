use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SingleLineTextInputState {
    value: String,
    cursor: usize,
}

impl SingleLineTextInputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_value(value: String) -> Self {
        let cursor = value.chars().count();
        Self { value, cursor }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    pub fn set_value(&mut self, value: String) {
        self.cursor = value.chars().count();
        self.value = value;
    }

    pub fn insert_char(&mut self, ch: char) {
        let byte_index = byte_index_for_char_pos(&self.value, self.cursor);
        self.value.insert(byte_index, ch);
        let inserted_end = byte_index + ch.len_utf8();
        let boundary = boundary_at_or_after(&self.value, inserted_end);
        self.cursor = self.value[..boundary].chars().count();
    }

    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }

        let end = byte_index_for_char_pos(&self.value, self.cursor);
        let start = previous_boundary(&self.value, end);
        self.value.replace_range(start..end, "");
        self.cursor = self.value[..start].chars().count();
        true
    }

    pub fn delete(&mut self) -> bool {
        let start = byte_index_for_char_pos(&self.value, self.cursor);
        if start >= self.value.len() {
            return false;
        }

        let end = next_boundary(&self.value, start);
        self.value.replace_range(start..end, "");
        true
    }

    pub fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }

        let at = byte_index_for_char_pos(&self.value, self.cursor);
        let start = previous_boundary(&self.value, at);
        self.cursor = self.value[..start].chars().count();
        true
    }

    pub fn move_right(&mut self) -> bool {
        let at = byte_index_for_char_pos(&self.value, self.cursor);
        if at >= self.value.len() {
            return false;
        }

        let end = next_boundary(&self.value, at);
        self.cursor = self.value[..end].chars().count();
        true
    }

    pub fn move_home(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }

        self.cursor = 0;
        true
    }

    pub fn move_end(&mut self) -> bool {
        let end = self.value.chars().count();
        if self.cursor == end {
            return false;
        }

        self.cursor = end;
        true
    }
}

fn byte_index_for_char_pos(text: &str, char_pos: usize) -> usize {
    text.char_indices()
        .nth(char_pos)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len())
}

fn previous_boundary(text: &str, byte_index: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(idx, _)| idx)
        .take_while(|idx| *idx < byte_index)
        .last()
        .unwrap_or(0)
}

fn next_boundary(text: &str, byte_index: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(idx, g)| idx + g.len())
        .find(|end| *end > byte_index)
        .unwrap_or(text.len())
}

fn boundary_at_or_after(text: &str, byte_index: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(idx, g)| idx + g.len())
        .find(|end| *end >= byte_index)
        .unwrap_or(text.len())
}
