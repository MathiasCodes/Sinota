// Public API for future features
#![allow(dead_code)]

// Text module
//
// Responsibilities:
// - Per-block text buffer abstraction
// - Grapheme-aware cursor stepping utilities
// - Split/merge primitives over buffers
//
// Selected approach: Rope-based buffer per block (v0.1)
//
// Primary spec:
// - spec/30-text-buffer.md

use ropey::Rope;

mod grapheme;

/// Text buffer abstraction backed by a Rope
#[derive(Debug, Clone)]
pub struct TextBuffer {
    rope: Rope,
}

impl TextBuffer {
    /// Create a new empty text buffer
    pub fn new() -> Self {
        TextBuffer { rope: Rope::new() }
    }

    /// Create a text buffer from a string
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        TextBuffer {
            rope: Rope::from_str(s),
        }
    }

    /// Get the length in bytes
    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    /// Check if the buffer is empty
    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }

    /// Insert text at the given byte offset
    pub fn insert(&mut self, byte_offset: usize, text: &str) {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_rope_insert();

        let char_idx = self.rope.byte_to_char(byte_offset);
        self.rope.insert(char_idx, text);
    }

    /// Delete a range of bytes
    pub fn delete(&mut self, start_byte: usize, end_byte: usize) {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_rope_delete();

        let start_char = self.rope.byte_to_char(start_byte);
        let end_char = self.rope.byte_to_char(end_byte);
        self.rope.remove(start_char..end_char);
    }

    /// Get the text as a string
    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        self.rope.to_string()
    }

    /// Get a slice of the text
    pub fn slice(&self, start_byte: usize, end_byte: usize) -> String {
        let start_char = self.rope.byte_to_char(start_byte);
        let end_char = self.rope.byte_to_char(end_byte);
        self.rope.slice(start_char..end_char).to_string()
    }

    /// Count matching characters at the start of two buffers.
    ///
    /// Comparison stops at the first mismatch or once `max_chars` are matched.
    pub fn matching_prefix_chars(&self, other: &Self, max_chars: usize) -> usize {
        self.rope
            .chars()
            .zip(other.rope.chars())
            .take(max_chars)
            .take_while(|(left, right)| left == right)
            .count()
    }

    /// Check whether two buffers contain exactly the same text.
    pub fn text_eq(&self, other: &Self) -> bool {
        self.rope == other.rope
    }

    /// Move one grapheme to the left from the given byte offset
    /// Returns None if already at the start of the buffer
    /// Always returns a valid grapheme boundary (never inside UTF-8 sequence)
    pub fn grapheme_step_left(&self, byte_offset: usize) -> Option<usize> {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_grapheme_step_left();

        grapheme::grapheme_step_left(self, byte_offset)
    }

    /// Move one grapheme to the right from the given byte offset
    /// Returns None if already at the end of the buffer
    /// Always returns a valid grapheme boundary (never inside UTF-8 sequence)
    pub fn grapheme_step_right(&self, byte_offset: usize) -> Option<usize> {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_grapheme_step_right();

        grapheme::grapheme_step_right(self, byte_offset)
    }

    /// Get the byte offset of the start of the grapheme cluster containing the given byte offset
    /// This ensures the byte offset is always at a grapheme boundary
    pub fn grapheme_boundary(&self, byte_offset: usize) -> usize {
        grapheme::grapheme_boundary(self, byte_offset)
    }

    /// Get the byte offset of the start of the Unicode character containing the
    /// given byte offset, limited to the length of the buffer
    pub fn char_boundary(&self, byte_offset: usize) -> usize {
        let char_idx = self
            .rope
            .byte_to_char(byte_offset.min(self.rope.len_bytes()));
        self.rope.char_to_byte(char_idx)
    }

    /// Split the buffer at the given byte offset
    /// Returns a new TextBuffer containing the text from byte_offset to the end
    /// The current buffer is modified to contain only the text from 0 to byte_offset
    ///
    /// This operation is efficient with ropes - it doesn't copy the entire buffer.
    /// The rope's internal structure is reused where possible.
    ///
    /// # Arguments
    /// * `byte_offset` - The byte offset at which to split (should be at a grapheme boundary)
    ///
    /// # Returns
    /// A new TextBuffer containing the right segment (from byte_offset to end)
    ///
    /// # Example
    /// ```
    /// use sinota::core::text::TextBuffer;
    ///
    /// let mut buffer = TextBuffer::from_str("Hello, World!");
    /// let right = buffer.split_at(7); // Split after "Hello, "
    /// assert_eq!(buffer.to_string(), "Hello, ");
    /// assert_eq!(right.to_string(), "World!");
    /// ```
    pub fn split_at(&mut self, byte_offset: usize) -> TextBuffer {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_rope_split();

        let total_bytes = self.len_bytes();

        // Handle edge cases
        if byte_offset == 0 {
            // Split at start: return entire buffer, leave self empty
            let right = self.rope.clone();
            self.rope = Rope::new();
            return TextBuffer { rope: right };
        }

        if byte_offset >= total_bytes {
            // Split at or past end: return empty buffer, leave self unchanged
            return TextBuffer::new();
        }

        // Convert byte offset to char index for rope operations
        let char_idx = self.rope.byte_to_char(byte_offset);

        // Split the rope at the char index
        // This is efficient - rope reuses internal nodes where possible
        let right_rope = self.rope.split_off(char_idx);

        TextBuffer { rope: right_rope }
    }

    /// Merge another buffer into this one by appending its content
    /// The other buffer's content is appended to the end of this buffer
    ///
    /// This operation is efficient with ropes - it doesn't copy the entire buffers.
    /// The rope's internal structure is reused where possible.
    ///
    /// # Arguments
    /// * `other` - The TextBuffer to merge into this one
    ///
    /// # Example
    /// ```
    /// use sinota::core::text::TextBuffer;
    ///
    /// let mut buffer1 = TextBuffer::from_str("Hello, ");
    /// let buffer2 = TextBuffer::from_str("World!");
    /// buffer1.merge(buffer2);
    /// assert_eq!(buffer1.to_string(), "Hello, World!");
    /// ```
    pub fn merge(&mut self, other: TextBuffer) {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_rope_merge();

        // Append the other rope to this one
        // This is efficient - rope reuses internal nodes where possible
        self.rope.append(other.rope);
    }
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
