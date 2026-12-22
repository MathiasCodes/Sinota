//! Recognition and layout of numbered lists (`spec/194-numbered-lists.md`
//! §2 to §4).

use crate::core::markdown::parser::structure::update_fenced_code_state;
use std::borrow::Cow;
use std::ops::Range;
use unicode_width::UnicodeWidthStr;

/// The property line that numbers a list, as written by the toggle command.
pub const NUMBERING_LINE: &str = "list:: numbered";

/// Text between a number and the item text of an expanded item.
const NUMBER_MARKER: &str = ". ";

/// Whether `line` is a property line with the key `list`, and if so whether
/// its value marks a numbered list (`spec/95-persistence.md` §3.1).
pub fn list_property_line(line: &str) -> Option<bool> {
    let (key, tail) = line.trim().split_once("::")?;
    if !key.eq_ignore_ascii_case("list") || !(tail.is_empty() || tail.starts_with(' ')) {
        return None;
    }
    Some(tail.trim().eq_ignore_ascii_case("numbered"))
}

/// Zero-based logical line index (as counted by `str::lines`) of the line
/// that numbers the children of a block with this `text`.
///
/// Only continuation lines outside fenced snippets count, and the last
/// `list::` line decides.
pub fn effective_numbering_line(text: &str) -> Option<usize> {
    let mut fenced = false;
    let mut last = None;
    for (line_index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if fenced || trimmed.starts_with("```") {
            fenced = update_fenced_code_state(fenced, trimmed);
        } else if line_index > 0
            && let Some(numbered) = list_property_line(trimmed)
        {
            last = Some((line_index, numbered));
        }
    }
    last.and_then(|(line_index, numbered)| numbered.then_some(line_index))
}

/// `text` with `list:: numbered` as its last property line: appended, or
/// placed before an unclosed fenced snippet (§5). `None` if the line cannot
/// take effect there, as for a snippet opened in the first line.
pub fn add_numbering_line(text: &str) -> Option<String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let mut fenced = false;
    let mut opened_at = 0;
    for (line_index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if fenced || trimmed.starts_with("```") {
            let was_fenced = fenced;
            fenced = update_fenced_code_state(fenced, trimmed);
            if fenced && !was_fenced {
                opened_at = line_index;
            }
        }
    }
    let insert_at = if fenced { opened_at } else { lines.len() };
    lines.insert(insert_at, NUMBERING_LINE);
    let updated = lines.join("\n");
    effective_numbering_line(&updated).map(|_| updated)
}

/// `text` without any of its numbering lines (§5), or `None` if it has none.
/// `list::` lines with other values stay.
pub fn remove_numbering_lines(text: &str) -> Option<String> {
    let mut fenced = false;
    let mut removed = false;
    let mut kept = Vec::new();
    for (line_index, line) in text.split('\n').enumerate() {
        let trimmed = line.trim();
        if fenced || trimmed.starts_with("```") {
            fenced = update_fenced_code_state(fenced, trimmed);
        } else if line_index > 0 && list_property_line(trimmed) == Some(true) {
            removed = true;
            continue;
        }
        kept.push(line);
    }
    removed.then(|| kept.join("\n"))
}

/// Bytes that hide the effective numbering line from a block with this `text`
/// (§4.3): the line and its line break, or for the last line the line break
/// before it, so no empty line remains.
pub fn numbering_line_range(text: &str) -> Option<Range<usize>> {
    let index = effective_numbering_line(text)?;
    let mut start = 0;
    for (line_index, line) in text.split_inclusive('\n').enumerate() {
        let end = start + line.len();
        if line_index < index {
            start = end;
            continue;
        }
        if !line.ends_with('\n') {
            // The first line never counts, so a line break precedes.
            let before = &text[..start];
            let before = before.strip_suffix('\n').unwrap_or(before);
            start = before.strip_suffix('\r').unwrap_or(before).len();
        }
        return Some(start..end);
    }
    None
}

/// `text` as if its effective numbering line were absent.
pub fn without_numbering_line(text: &str) -> Cow<'_, str> {
    match numbering_line_range(text) {
        Some(range) => Cow::Owned([&text[..range.start], &text[range.end..]].concat()),
        None => Cow::Borrowed(text),
    }
}

/// End of the text that Enter and merging treat as the block's own (§6): where
/// an effective numbering line that is the last line begins, including the line
/// break before it, otherwise the end of `text`.
pub fn end_before_numbering_line(text: &str) -> usize {
    match numbering_line_range(text) {
        Some(range) if range.end == text.len() && !text.ends_with('\n') => range.start,
        _ => text.len(),
    }
}

/// The part of `merged` that moves into `target` when the two blocks are
/// merged (§6): a trailing numbering line is dropped if `target` has one.
pub fn text_to_merge_into<'a>(target: &str, merged: &'a str) -> &'a str {
    if end_before_numbering_line(target) < target.len() {
        &merged[..end_before_numbering_line(merged)]
    } else {
        merged
    }
}

/// Cells of the marker behind a number: the wider of `. ` and the collapsed
/// bullet, so collapsing an item does not move its text.
pub fn number_marker_width(collapsed_bullet: &str) -> usize {
    UnicodeWidthStr::width(NUMBER_MARKER).max(UnicodeWidthStr::width(collapsed_bullet))
}

/// Cells of the prefix shared by all items of a list of `count` items.
pub fn number_prefix_width(count: usize, marker_width: usize) -> usize {
    decimal_digits(count) + marker_width
}

/// Prefix of the item at the 1-based `position` in a list of `count` items.
pub fn number_prefix(
    position: usize,
    count: usize,
    collapsed: bool,
    collapsed_bullet: &str,
) -> String {
    let marker = if collapsed {
        collapsed_bullet
    } else {
        NUMBER_MARKER
    };
    let padding =
        number_marker_width(collapsed_bullet).saturating_sub(UnicodeWidthStr::width(marker));
    let digits = decimal_digits(count);
    format!("{position:>digits$}{marker}{:padding$}", "")
}

fn decimal_digits(number: usize) -> usize {
    number.checked_ilog10().map_or(1, |log| log as usize + 1)
}
