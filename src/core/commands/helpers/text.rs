// Text manipulation helpers
//
// This module contains helper methods for text operations:
// - previous_word_boundary / next_word_boundary
// - delete_word_backward_start / delete_word_forward_range
// - is_whitespace_at / whitespace_run_end

use crate::core::commands::CommandExecutor;
use unicode_segmentation::UnicodeSegmentation;

impl CommandExecutor {
    /// Find the previous word boundary (start of a non-whitespace segment) before the given offset.
    pub(in crate::core::commands) fn previous_word_boundary(
        &self,
        text: &str,
        offset: usize,
    ) -> Option<usize> {
        let mut last_word_start: Option<usize> = None;
        for (idx, segment) in text.split_word_bound_indices() {
            if idx >= offset {
                break;
            }
            if !segment.chars().all(char::is_whitespace) {
                last_word_start = Some(idx);
            }
        }
        last_word_start
    }

    /// Find the next word boundary (start of a non-whitespace segment) at or after the offset.
    pub(in crate::core::commands) fn next_word_boundary(
        &self,
        text: &str,
        offset: usize,
    ) -> Option<usize> {
        for (idx, segment) in text.split_word_bound_indices() {
            if idx <= offset {
                continue;
            }
            if !segment.chars().all(char::is_whitespace) {
                return Some(idx);
            }
        }
        None
    }

    /// Determine deletion start for DeleteWordBackward at given offset.
    /// Uses the same Unicode word boundaries as `previous_word_boundary`, so a
    /// whitespace run before the cursor is deleted together with the preceding
    /// word segment. Returns block start when only whitespace precedes the offset.
    pub(in crate::core::commands) fn delete_word_backward_start(
        &self,
        text: &str,
        offset: usize,
    ) -> Option<usize> {
        if offset == 0 {
            return None;
        }
        Some(self.previous_word_boundary(text, offset).unwrap_or(0))
    }

    /// Determine deletion range for DeleteWordForward from offset.
    /// Returns (start, end) byte indices to delete. Includes whitespace if cursor is on whitespace.
    pub(in crate::core::commands) fn delete_word_forward_range(
        &self,
        text: &str,
        offset: usize,
    ) -> Option<(usize, usize)> {
        if offset >= text.len() {
            return None;
        }
        let segments: Vec<(usize, &str)> = text.split_word_bound_indices().collect();
        let len = text.len();
        let is_ws = |s: &str| s.chars().all(char::is_whitespace);

        // Find segment containing offset (or immediately preceding)
        let mut idx = None;
        for (i, &(start, seg)) in segments.iter().enumerate() {
            let end = start + seg.len();
            if offset < end {
                idx = Some(i);
                break;
            }
        }
        let i = idx?;
        let (start, seg) = segments[i];

        if is_ws(seg) {
            // Delete whitespace plus following word (if any)
            let mut end = len;
            for &(s2, seg2) in segments.iter().skip(i + 1) {
                if !is_ws(seg2) {
                    end = s2 + seg2.len();
                    break;
                }
            }
            Some((start, end))
        } else {
            // Inside word: delete to next word boundary (start of next non-ws segment)
            let mut end = len;
            for &(s2, seg2) in segments.iter().skip(i + 1) {
                if !is_ws(seg2) {
                    end = s2;
                    break;
                }
            }
            Some((offset, end))
        }
    }

    /// Check if grapheme at or immediately before offset is whitespace.
    pub(in crate::core::commands) fn is_whitespace_at(&self, text: &str, offset: usize) -> bool {
        let graphemes: Vec<(usize, &str)> = text.grapheme_indices(true).collect();
        for i in 0..graphemes.len() {
            let (start, g) = graphemes[i];
            let end = if i + 1 < graphemes.len() {
                graphemes[i + 1].0
            } else {
                text.len()
            };
            if offset <= end && offset > start {
                return g.chars().all(char::is_whitespace);
            }
        }
        false
    }

    /// Find the end (byte offset) of the whitespace run containing the position just before offset.
    pub(in crate::core::commands) fn whitespace_run_end(
        &self,
        text: &str,
        offset: usize,
    ) -> Option<usize> {
        let graphemes: Vec<(usize, &str)> = text.grapheme_indices(true).collect();
        for i in 0..graphemes.len() {
            let (start, g) = graphemes[i];
            let end = if i + 1 < graphemes.len() {
                graphemes[i + 1].0
            } else {
                text.len()
            };
            if offset <= end && offset > start {
                if !g.chars().all(char::is_whitespace) {
                    return Some(offset);
                }
                // move forward through whitespace run
                let mut j = i;
                while j + 1 < graphemes.len() && graphemes[j + 1].1.chars().all(char::is_whitespace)
                {
                    j += 1;
                }
                let run_end = if j + 1 < graphemes.len() {
                    graphemes[j + 1].0
                } else {
                    text.len()
                };
                return Some(run_end);
            }
        }
        None
    }
}
