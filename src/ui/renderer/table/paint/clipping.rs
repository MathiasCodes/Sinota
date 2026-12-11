use super::{CellFragment, ClippedCellFragment};
use crate::core::config::TableOverflowMode;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) fn clip_cell_fragment(
    fragment: &CellFragment,
    col_width: usize,
    mode: TableOverflowMode,
) -> ClippedCellFragment {
    if col_width == 0 {
        return ClippedCellFragment {
            text: String::new(),
            display_to_raw: Vec::new(),
            width: 0,
        };
    }

    let full_width = UnicodeWidthStr::width(fragment.text.as_str());
    if full_width <= col_width {
        return ClippedCellFragment {
            text: fragment.text.clone(),
            display_to_raw: fragment.display_to_raw.clone(),
            width: full_width,
        };
    }

    match mode {
        TableOverflowMode::Ellipsis => ellipsize_cell_fragment(fragment, col_width),
        TableOverflowMode::Wrap => ClippedCellFragment {
            text: fragment.text.clone(),
            display_to_raw: fragment.display_to_raw.clone(),
            width: full_width,
        },
    }
}

pub(super) fn split_cell_fragment_lines(
    fragment: &CellFragment,
    col_width: usize,
    mode: TableOverflowMode,
) -> Vec<ClippedCellFragment> {
    match mode {
        TableOverflowMode::Ellipsis => vec![clip_cell_fragment(fragment, col_width, mode)],
        TableOverflowMode::Wrap => wrap_cell_fragment_lines(fragment, col_width),
    }
}

pub(super) fn wrap_cell_fragment_lines(
    fragment: &CellFragment,
    col_width: usize,
) -> Vec<ClippedCellFragment> {
    if col_width == 0 {
        return vec![ClippedCellFragment {
            text: String::new(),
            display_to_raw: Vec::new(),
            width: 0,
        }];
    }

    let text = fragment.text.as_str();
    if text.is_empty() {
        return vec![ClippedCellFragment {
            text: String::new(),
            display_to_raw: Vec::new(),
            width: 0,
        }];
    }

    let mut out = Vec::new();
    let mut start = 0usize;
    while start < text.len() {
        let remaining = &text[start..];
        let end_rel = if UnicodeWidthStr::width(remaining) <= col_width {
            remaining.len()
        } else {
            let candidate = first_wrap_line_end(remaining, col_width);
            if candidate > 0 {
                candidate
            } else {
                first_grapheme_end(remaining)
            }
        };
        let end = start + end_rel;
        let line_text = &text[start..end];
        let line_map = fragment.display_to_raw[start..end].to_vec();
        out.push(ClippedCellFragment {
            text: line_text.to_string(),
            display_to_raw: line_map,
            width: UnicodeWidthStr::width(line_text),
        });

        start = skip_leading_whitespace(text, end);
    }

    if out.is_empty() {
        out.push(ClippedCellFragment {
            text: String::new(),
            display_to_raw: Vec::new(),
            width: 0,
        });
    }
    out
}

pub(super) fn first_wrap_line_end(text: &str, max_width: usize) -> usize {
    if max_width == 0 || text.is_empty() {
        return 0;
    }

    let mut used = 0usize;
    let mut last_fit_end = 0usize;
    let mut last_ws_end: Option<usize> = None;

    for (idx, grapheme) in text.grapheme_indices(true) {
        let g_width = UnicodeWidthStr::width(grapheme);
        if used + g_width > max_width {
            if let Some(ws_end) = last_ws_end {
                let trimmed = trim_whitespace_end(text, ws_end);
                if trimmed > 0 {
                    return trimmed;
                }
            }
            return last_fit_end;
        }

        used += g_width;
        last_fit_end = idx + grapheme.len();
        if grapheme.chars().all(char::is_whitespace) {
            last_ws_end = Some(last_fit_end);
        }
    }

    text.len()
}

fn ellipsize_cell_fragment(fragment: &CellFragment, col_width: usize) -> ClippedCellFragment {
    if col_width == 0 {
        return ClippedCellFragment {
            text: String::new(),
            display_to_raw: Vec::new(),
            width: 0,
        };
    }
    if col_width == 1 {
        return ClippedCellFragment {
            text: "…".to_string(),
            display_to_raw: vec![fragment.raw_end; '…'.len_utf8()],
            width: 1,
        };
    }

    let prefix_end = prefix_end_for_width(fragment.text.as_str(), col_width - 1);
    let mut text = fragment.text[..prefix_end].to_string();
    let mut display_to_raw = fragment.display_to_raw[..prefix_end].to_vec();
    text.push('…');
    for _ in 0..'…'.len_utf8() {
        display_to_raw.push(fragment.raw_end);
    }

    ClippedCellFragment {
        text,
        display_to_raw,
        width: col_width,
    }
}

fn prefix_end_for_width(text: &str, max_width: usize) -> usize {
    if max_width == 0 {
        return 0;
    }

    let mut used = 0usize;
    let mut end = 0usize;
    for (idx, grapheme) in text.grapheme_indices(true) {
        let g_width = UnicodeWidthStr::width(grapheme);
        if used + g_width > max_width {
            break;
        }
        used += g_width;
        end = idx + grapheme.len();
    }
    end
}

fn trim_whitespace_end(text: &str, mut end: usize) -> usize {
    while end > 0 {
        let ch = text[..end]
            .chars()
            .next_back()
            .expect("slice ending on a char boundary must have a previous char");
        if ch.is_whitespace() {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn first_grapheme_end(text: &str) -> usize {
    text.graphemes(true).next().map_or(0, str::len)
}

fn skip_leading_whitespace(text: &str, mut start: usize) -> usize {
    while start < text.len() {
        let ch = text[start..]
            .chars()
            .next()
            .expect("slice start at valid UTF-8 boundary");
        if ch.is_whitespace() {
            start += ch.len_utf8();
        } else {
            break;
        }
    }
    start
}
