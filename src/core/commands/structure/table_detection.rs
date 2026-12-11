use std::ops::Range;

use crate::core::commands::types::TableRowSelection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TableLine {
    start: usize,
    end_no_newline: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MarkdownTableSegment {
    pub start: usize,
    pub end: usize,
    pub body_rows: Vec<Range<usize>>,
}

pub(in crate::core::commands) fn is_cursor_inside_markdown_table_segment(
    text: &str,
    byte_offset: usize,
) -> bool {
    markdown_table_segment_at_offset(text, byte_offset).is_some()
}

pub(crate) fn first_markdown_table_segment(text: &str) -> Option<MarkdownTableSegment> {
    collect_markdown_table_segments(text).into_iter().next()
}

pub(crate) fn markdown_table_segment_at_offset(
    text: &str,
    byte_offset: usize,
) -> Option<MarkdownTableSegment> {
    collect_markdown_table_segments(text)
        .into_iter()
        .find(|segment| byte_offset >= segment.start && byte_offset <= segment.end)
}

pub(crate) fn looks_like_markdown_table_candidate(text: &str) -> bool {
    text.as_bytes().contains(&b'|') && text.contains('\n')
}

pub(crate) fn extract_markdown_table_selection_text(
    text: &str,
    selection: &TableRowSelection,
) -> Option<String> {
    let segment = collect_markdown_table_segments(text)
        .into_iter()
        .find(|segment| segment.start == selection.table_start_offset)?;

    let mut rows = Vec::new();
    for row_index in selection.selected_row_range() {
        let row = segment.body_rows.get(row_index)?.clone();
        rows.push(text[row].to_string());
    }
    Some(rows.join("\n"))
}

pub(crate) fn markdown_table_selection_includes_line_start(
    text: &str,
    selection: &TableRowSelection,
    line_start: usize,
) -> bool {
    let Some(segment) = collect_markdown_table_segments(text)
        .into_iter()
        .find(|segment| segment.start == selection.table_start_offset)
    else {
        return false;
    };

    segment
        .body_rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.start == line_start)
        .is_some_and(|(row_index, _)| selection.selected_row_range().contains(&row_index))
}

pub(crate) fn selected_markdown_table_body_line_starts(
    text: &str,
    selection: &TableRowSelection,
) -> Option<std::collections::HashSet<usize>> {
    let table_start_offset = if selection.is_query_result_row() {
        0
    } else {
        selection.table_start_offset
    };
    let segment = collect_markdown_table_segments(text)
        .into_iter()
        .find(|segment| segment.start == table_start_offset)?;

    let mut line_starts = std::collections::HashSet::new();
    for row_index in selection.selected_row_range() {
        let row = segment.body_rows.get(row_index)?;
        line_starts.insert(row.start);
    }
    Some(line_starts)
}

fn collect_markdown_table_segments(text: &str) -> Vec<MarkdownTableSegment> {
    let lines = collect_table_lines(text);
    if lines.len() < 3 {
        return Vec::new();
    }

    let mut segments = Vec::new();
    let mut i = 0usize;
    while i + 2 < lines.len() {
        let header_cells = parse_table_row_cells(text, lines[i]);
        let delimiter_cells = parse_delimiter_cells(text, lines[i + 1]);
        let (header_cells, _delimiter_cells) = match (header_cells, delimiter_cells) {
            (Some(h), Some(d)) if h.len() == d.len() => (h, d),
            _ => {
                i += 1;
                continue;
            }
        };

        let mut cursor = i + 2;
        let mut body_rows = Vec::new();
        while cursor < lines.len() {
            let Some(body_cells) = parse_table_row_cells(text, lines[cursor]) else {
                break;
            };
            if body_cells.len() != header_cells.len() {
                break;
            }
            body_rows.push(lines[cursor].start..lines[cursor].end_no_newline);
            cursor += 1;
        }

        let Some(last_body_row) = body_rows.last() else {
            i += 1;
            continue;
        };

        segments.push(MarkdownTableSegment {
            start: lines[i].start,
            end: last_body_row.end,
            body_rows,
        });
        i = cursor;
    }

    segments
}

fn collect_table_lines(text: &str) -> Vec<TableLine> {
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;
        let mut end_no_newline = end;
        if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\n' {
            end_no_newline -= 1;
        }
        if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\r' {
            end_no_newline -= 1;
        }
        lines.push(TableLine {
            start,
            end_no_newline,
        });
    }
    lines
}

fn parse_table_row_cells(text: &str, line: TableLine) -> Option<Vec<std::ops::Range<usize>>> {
    split_pipe_cells(text, line)
}

fn parse_delimiter_cells(text: &str, line: TableLine) -> Option<Vec<std::ops::Range<usize>>> {
    let cells = split_pipe_cells(text, line)?;
    if cells
        .iter()
        .all(|range| is_valid_delimiter_cell(&text[range.clone()]))
    {
        Some(cells)
    } else {
        None
    }
}

fn split_pipe_cells(text: &str, line: TableLine) -> Option<Vec<std::ops::Range<usize>>> {
    if line.end_no_newline <= line.start {
        return None;
    }
    let bytes = text.as_bytes();
    let mut separators = Vec::new();
    for i in line.start..line.end_no_newline {
        if bytes[i] == b'|' && !(i > line.start && bytes[i - 1] == b'\\') {
            separators.push(i);
        }
    }
    if separators.is_empty() {
        return None;
    }

    let mut cells = Vec::with_capacity(separators.len() + 1);
    let mut cur = line.start;
    for sep in &separators {
        cells.push(cur..*sep);
        cur = *sep + 1;
    }
    cells.push(cur..line.end_no_newline);

    if separators.first() == Some(&line.start) && !cells.is_empty() {
        cells.remove(0);
    }
    if separators.last() == Some(&(line.end_no_newline - 1)) && !cells.is_empty() {
        cells.pop();
    }
    if cells.is_empty() {
        return None;
    }

    Some(
        cells
            .into_iter()
            .map(|range| trim_ascii_whitespace_range(text, range))
            .collect(),
    )
}

fn trim_ascii_whitespace_range(
    text: &str,
    range: std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    let bytes = text.as_bytes();
    let mut start = range.start;
    let mut end = range.end;
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    start..end
}

fn is_valid_delimiter_cell(cell: &str) -> bool {
    let trimmed = cell.trim();
    if trimmed.len() < 3 {
        return false;
    }

    let bytes = trimmed.as_bytes();
    let left_colon = bytes.first() == Some(&b':');
    let right_colon = bytes.last() == Some(&b':');
    let content_start = if left_colon { 1 } else { 0 };
    let content_end = if right_colon {
        bytes.len().saturating_sub(1)
    } else {
        bytes.len()
    };
    if content_end <= content_start {
        return false;
    }

    let dashes = &trimmed[content_start..content_end];
    dashes.len() >= 3 && dashes.bytes().all(|b| b == b'-')
}
