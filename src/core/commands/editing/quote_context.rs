//! Contexts in which typing `"` or `'` keeps the straight character even with
//! `editor.smart_quotes` active (`spec/190-typographic-quotes.md` §5).
//!
//! The definitions follow §5 for the text before the cursor while the user is
//! still typing: an open fence runs to the block end, and `{{` or `[[` without
//! a closer on the same logical line stay open to the line end. They are
//! independent of the renderer's parsers, which only recognise complete
//! constructs.

use super::super::executor::CommandExecutor;
use crate::core::code_block::{CodeOccurrenceKind, code_occurrences};

impl CommandExecutor {
    /// Whether the cursor of the current edit position is in an excluded
    /// context of `spec/190` §5.
    pub(super) fn cursor_in_quote_excluded_context(&self) -> bool {
        let Some(cursor) = self.editor_mode.cursor() else {
            return false;
        };
        let Some(block) = self.document.get_block(&cursor.block_id) else {
            return false;
        };
        is_excluded_quote_context(&block.text_content(), cursor.byte_offset)
    }
}

/// Whether byte `offset` of the block `text` lies in an excluded context.
fn is_excluded_quote_context(text: &str, offset: usize) -> bool {
    let offset = offset.min(text.len());
    if !text.is_char_boundary(offset) {
        return false;
    }

    // Macros and queries: a block whose text starts with `{{` is excluded
    // as a whole.
    if text.starts_with("{{") {
        return true;
    }
    if in_fenced_code(text, offset) || in_inline_code(text, offset) {
        return true;
    }

    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line_end = text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index);
    let line = &text[line_start..line_end];
    let column = offset - line_start;

    is_property_line(line)
        || inside_delimiters(line, column, "{{", "}}")
        || inside_delimiters(line, column, "[[", "]]")
        || in_markdown_link_destination(line, column)
}

/// Code block: a logical line after an opening fence line up to and including
/// the closing fence line, or to the block end when unclosed. The opening
/// fence line itself is not excluded.
fn in_fenced_code(text: &str, offset: usize) -> bool {
    let mut open = false;
    let mut line_start = 0;
    for line in text.split('\n') {
        let line_end = line_start + line.len();
        let is_fence = line.trim_start().starts_with("```");
        if offset <= line_end {
            return open;
        }
        if is_fence {
            open = !open;
        }
        line_start = line_end + 1;
    }
    false
}

/// Inline code: between the opening and the closing backtick of a span.
fn in_inline_code(text: &str, offset: usize) -> bool {
    code_occurrences(text).iter().any(|occurrence| {
        occurrence.kind == CodeOccurrenceKind::Inline
            && occurrence.full_range.start < offset
            && offset < occurrence.full_range.end
    })
}

/// Property line (`spec/95` §3.1): after optional leading whitespace a
/// non-empty key of characters that are neither whitespace nor `:`, then `::`,
/// then a space or the line end.
fn is_property_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let key_len = trimmed
        .find(|c: char| c.is_whitespace() || c == ':')
        .unwrap_or(trimmed.len());
    key_len > 0
        && trimmed[key_len..]
            .strip_prefix("::")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// After an `open` marker and before the next `close` marker on the logical
/// line, or after an unclosed `open` marker until the line end.
fn inside_delimiters(line: &str, column: usize, open: &str, close: &str) -> bool {
    let mut search_from = 0;
    while let Some(relative) = line[search_from..].find(open) {
        let content_start = search_from + relative + open.len();
        if content_start > column {
            return false;
        }
        match line[content_start..].find(close) {
            Some(relative_end) => {
                let content_end = content_start + relative_end;
                if column <= content_end {
                    return true;
                }
                search_from = content_end + close.len();
            }
            None => return true,
        }
    }
    false
}

/// Markdown link or image destination: after the `](` of a link whose label
/// opens on the same logical line and before its closing `)`. A destination
/// without a closing `)` is not a link.
fn in_markdown_link_destination(line: &str, column: usize) -> bool {
    let bytes = line.as_bytes();
    (0..bytes.len().saturating_sub(1)).any(|bracket| {
        let destination_start = bracket + 2;
        bytes[bracket] == b']'
            && bytes[bracket + 1] == b'('
            && destination_start <= column
            && has_opening_bracket(bytes, bracket)
            && link_destination_end(bytes, destination_start)
                .is_some_and(|close_paren| column <= close_paren)
    })
}

/// Whether the `]` at `close_bracket` closes a `[` earlier on the line,
/// counting nested brackets.
fn has_opening_bracket(bytes: &[u8], close_bracket: usize) -> bool {
    let mut depth = 0usize;
    for &byte in bytes[..close_bracket].iter().rev() {
        match byte {
            b']' => depth += 1,
            b'[' if depth == 0 => return true,
            b'[' => depth -= 1,
            _ => {}
        }
    }
    false
}

/// Index of the `)` closing a destination that starts at `start` (spec 60
/// §4.4.3): the first `>` followed by `)` for an angle-bracket destination,
/// otherwise the `)` that balances nested parentheses.
fn link_destination_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start).copied() == Some(b'<') {
        let relative = bytes[start + 1..]
            .iter()
            .position(|&byte| byte == b'<' || byte == b'>')?;
        let close_angle = start + 1 + relative;
        return (bytes[close_angle] == b'>' && bytes.get(close_angle + 1).copied() == Some(b')'))
            .then_some(close_angle + 1);
    }

    let mut depth = 0usize;
    for (index, &byte) in bytes.iter().enumerate().skip(start) {
        match byte {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(index),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}
