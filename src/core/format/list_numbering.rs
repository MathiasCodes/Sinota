//! Recognition and layout of numbered lists (`spec/194-numbered-lists.md`
//! §2 to §4).

use crate::core::markdown::parser::structure::update_fenced_code_state;
use unicode_width::UnicodeWidthStr;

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
