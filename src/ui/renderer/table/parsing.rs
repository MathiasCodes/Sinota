use std::ops::Range;

use super::{TableAlignment, TableAnalysis, TableCell, TableRow, TableRowRole, TableSegment};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LineInfo {
    pub start: usize,
    pub end_no_newline: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedRow {
    cell_ranges: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedDelimiter {
    cell_ranges: Vec<Range<usize>>,
    alignments: Vec<TableAlignment>,
}

/// Analyze block-local Markdown pipe-table segments.
///
/// Recognition rules:
/// - header row + delimiter row + at least one body row
/// - delimiter columns match header column count
/// - body rows must keep the same column count
/// - malformed input is ignored (plain-text fallback)
pub fn analyze_table_segments(text: &str) -> TableAnalysis {
    let lines = collect_lines(text);
    if lines.len() < 3 {
        return TableAnalysis::default();
    }

    let mut analysis = TableAnalysis::default();
    let mut i = 0usize;

    while i + 2 < lines.len() {
        let header = parse_table_row(text, &lines[i]);
        let delimiter = parse_delimiter_row(text, &lines[i + 1]);

        let (header, delimiter) = match (header, delimiter) {
            (Some(h), Some(d)) if h.cell_ranges.len() == d.cell_ranges.len() => (h, d),
            _ => {
                i += 1;
                continue;
            }
        };

        let col_count = header.cell_ranges.len();
        let mut body_rows = Vec::new();
        let mut cursor = i + 2;

        while cursor < lines.len() {
            let Some(parsed) = parse_table_row(text, &lines[cursor]) else {
                break;
            };
            if parsed.cell_ranges.len() != col_count {
                break;
            }
            body_rows.push(TableRow {
                role: TableRowRole::Body,
                byte_range: lines[cursor].start..lines[cursor].end_no_newline,
                cells: parsed
                    .cell_ranges
                    .into_iter()
                    .map(|byte_range| TableCell { byte_range })
                    .collect(),
            });
            cursor += 1;
        }

        // Spec: table requires at least one body row; otherwise graceful fallback.
        if body_rows.is_empty() {
            i += 1;
            continue;
        }

        let header_row = TableRow {
            role: TableRowRole::Header,
            byte_range: lines[i].start..lines[i].end_no_newline,
            cells: header
                .cell_ranges
                .into_iter()
                .map(|byte_range| TableCell { byte_range })
                .collect(),
        };
        let delimiter_row = TableRow {
            role: TableRowRole::Delimiter,
            byte_range: lines[i + 1].start..lines[i + 1].end_no_newline,
            cells: delimiter
                .cell_ranges
                .into_iter()
                .map(|byte_range| TableCell { byte_range })
                .collect(),
        };

        let byte_start = header_row.byte_range.start;
        let byte_end = body_rows
            .last()
            .map(|r| r.byte_range.end)
            .unwrap_or(delimiter_row.byte_range.end);

        analysis.segments.push(TableSegment {
            byte_range: byte_start..byte_end,
            header: header_row,
            delimiter: delimiter_row,
            body_rows,
            alignments: delimiter.alignments,
        });

        i = cursor;
    }

    analysis
}

pub(super) fn collect_lines(text: &str) -> Vec<LineInfo> {
    let mut lines = Vec::new();
    let mut offset = 0usize;

    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;
        lines.push(LineInfo {
            start,
            end_no_newline: trim_line_end(text, start, end),
        });
    }

    if text.is_empty() {
        return lines;
    }

    if !text.ends_with('\n') {
        // split_inclusive keeps the last non-newline line, so nothing to add.
        return lines;
    }

    lines
}

fn trim_line_end(text: &str, start: usize, end: usize) -> usize {
    let mut end_no_newline = end;
    if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\n' {
        end_no_newline -= 1;
    }
    if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\r' {
        end_no_newline -= 1;
    }
    end_no_newline
}

fn parse_table_row(text: &str, line: &LineInfo) -> Option<ParsedRow> {
    let cells = split_pipe_cells(text, line)?;
    Some(ParsedRow { cell_ranges: cells })
}

fn parse_delimiter_row(text: &str, line: &LineInfo) -> Option<ParsedDelimiter> {
    let cell_ranges = split_pipe_cells(text, line)?;
    let mut alignments = Vec::with_capacity(cell_ranges.len());

    for range in &cell_ranges {
        let raw = &text[range.clone()];
        let alignment = parse_alignment_cell(raw)?;
        alignments.push(alignment);
    }

    Some(ParsedDelimiter {
        cell_ranges,
        alignments,
    })
}

fn split_pipe_cells(text: &str, line: &LineInfo) -> Option<Vec<Range<usize>>> {
    if line.end_no_newline <= line.start {
        return None;
    }
    let bytes = text.as_bytes();
    let line_start = line.start;
    let line_end = line.end_no_newline;

    let mut separators = Vec::new();
    for i in line_start..line_end {
        if bytes[i] != b'|' {
            continue;
        }
        if i > line_start && bytes[i - 1] == b'\\' {
            continue;
        }
        separators.push(i);
    }

    // Require at least one unescaped pipe in the logical line.
    if separators.is_empty() {
        return None;
    }

    let mut raw_cells = Vec::with_capacity(separators.len() + 1);
    let mut cur = line_start;
    for sep in &separators {
        raw_cells.push(cur..*sep);
        cur = *sep + 1;
    }
    raw_cells.push(cur..line_end);

    // If line is enclosed by outer pipes, drop those outer empty pseudo-cells.
    if separators.first() == Some(&line_start) && !raw_cells.is_empty() {
        raw_cells.remove(0);
    }
    if separators.last() == Some(&(line_end - 1)) && !raw_cells.is_empty() {
        raw_cells.pop();
    }
    if raw_cells.is_empty() {
        return None;
    }

    let mut cells = Vec::with_capacity(raw_cells.len());
    for range in raw_cells {
        let trimmed = trim_ascii_whitespace_range(text, range);
        cells.push(trimmed);
    }
    Some(cells)
}

fn trim_ascii_whitespace_range(text: &str, range: Range<usize>) -> Range<usize> {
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

fn parse_alignment_cell(cell: &str) -> Option<TableAlignment> {
    let trimmed = cell.trim();
    if trimmed.len() < 3 {
        return None;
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
        return None;
    }

    let dashes = &trimmed[content_start..content_end];
    if dashes.len() < 3 || !dashes.bytes().all(|b| b == b'-') {
        return None;
    }

    Some(match (left_colon, right_colon) {
        (true, true) => TableAlignment::Center,
        (true, false) => TableAlignment::Left,
        (false, true) => TableAlignment::Right,
        (false, false) => TableAlignment::None,
    })
}
