//! Shared terminal-safe text width (spec 40 §4.3, "One width per grapheme").
//!
//! The viewport, the status bar and the table editor all measure text with
//! these functions so that padding, truncation and cursor columns agree.

use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Convert control characters to terminal-safe placeholders.
///
/// Raw control bytes (e.g. tab/escape) must never be emitted as cell symbols,
/// otherwise terminal cursor state can desync from ratatui's logical buffer.
pub(crate) fn terminal_safe_symbol(ch: char) -> char {
    if ch.is_control() { ' ' } else { ch }
}

/// Terminal-safe form of one grapheme cluster and its column width.
///
/// Control characters become a space placeholder; the width is the
/// `unicode-width` string width of the whole cluster, the same measure wrapping
/// uses.
pub(crate) fn safe_cluster(grapheme: &str) -> (Cow<'_, str>, usize) {
    let safe = if grapheme.chars().any(char::is_control) {
        Cow::Owned(grapheme.chars().map(terminal_safe_symbol).collect())
    } else {
        Cow::Borrowed(grapheme)
    };
    let width = if safe.is_ascii() {
        safe.len()
    } else {
        UnicodeWidthStr::width(safe.as_ref())
    };
    (safe, width)
}

/// Display width of a text: the sum of its terminal-safe cluster widths.
pub(crate) fn terminal_safe_text_width(text: &str) -> usize {
    text.graphemes(true).map(|g| safe_cluster(g).1).sum()
}

/// Truncate to at most `max_width` columns, appending `…` when text is cut.
///
/// Keeps whole grapheme clusters; the result, including the ellipsis, never
/// exceeds `max_width`.
pub(crate) fn truncate_to_width_with_ellipsis(text: &str, max_width: usize) -> String {
    if terminal_safe_text_width(text) <= max_width {
        return text.to_string();
    }
    let ellipsis_width = terminal_safe_text_width("…");
    if max_width < ellipsis_width {
        return String::new();
    }
    let budget = max_width - ellipsis_width;
    let mut out = String::new();
    let mut used = 0usize;
    for grapheme in text.graphemes(true) {
        let width = safe_cluster(grapheme).1;
        if used + width > budget {
            break;
        }
        out.push_str(grapheme);
        used += width;
    }
    out.push('…');
    out
}
