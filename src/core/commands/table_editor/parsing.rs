use super::{ParsedTable, TableAlignment};
use unicode_width::UnicodeWidthStr;

pub(crate) fn parse_table_segment(text: &str) -> Option<ParsedTable> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 3 {
        return None;
    }

    let headers = parse_table_row(lines[0])?;
    let alignments = parse_alignment_row(lines[1])?;
    if headers.len() != alignments.len() {
        return None;
    }

    let mut rows = Vec::new();
    for line in lines.iter().skip(2) {
        let mut row = parse_table_row(line)?;
        if row.len() > headers.len() {
            return None;
        }
        row.resize(headers.len(), String::new());
        rows.push(row);
    }

    if rows.is_empty() {
        return None;
    }

    Some(ParsedTable {
        headers,
        alignments,
        rows,
    })
}

pub(crate) fn serialize_table_to_markdown(
    headers: &[String],
    alignments: &[TableAlignment],
    rows: &[Vec<String>],
) -> String {
    if headers.is_empty() {
        return String::new();
    }

    let column_count = headers.len();
    let escaped_headers: Vec<String> = headers
        .iter()
        .map(|cell| escape_cell_content(cell))
        .collect();
    let escaped_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            (0..column_count)
                .map(|idx| {
                    escape_cell_content(row.get(idx).map(String::as_str).unwrap_or_default())
                })
                .collect()
        })
        .collect();

    let mut column_widths: Vec<usize> = escaped_headers
        .iter()
        .map(|cell| UnicodeWidthStr::width(cell.as_str()))
        .collect();

    for row in &escaped_rows {
        for (idx, cell) in row.iter().enumerate() {
            column_widths[idx] = column_widths[idx].max(UnicodeWidthStr::width(cell.as_str()));
        }
    }

    let header_line = serialize_content_row(&escaped_headers, &column_widths);
    let delimiter_line = serialize_alignment_row(alignments, &column_widths);
    let body_lines: Vec<String> = escaped_rows
        .iter()
        .map(|row| serialize_content_row(row, &column_widths))
        .collect();

    std::iter::once(header_line)
        .chain(std::iter::once(delimiter_line))
        .chain(body_lines)
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_table_row(line: &str) -> Option<Vec<String>> {
    let separators = collect_unescaped_pipe_positions(line);
    if separators.is_empty() {
        return None;
    }

    let mut cells = Vec::with_capacity(separators.len() + 1);
    let mut start = 0usize;
    for separator in separators {
        cells.push(trim_ascii_whitespace(&line[start..separator]));
        start = separator + 1;
    }
    cells.push(trim_ascii_whitespace(&line[start..]));

    if line.starts_with('|') && !cells.is_empty() {
        cells.remove(0);
    }
    if line.ends_with('|') && !cells.is_empty() {
        cells.pop();
    }
    if cells.is_empty() {
        return None;
    }

    Some(cells.into_iter().map(unescape_pipes).collect())
}

fn parse_alignment_row(line: &str) -> Option<Vec<TableAlignment>> {
    let cells = parse_table_row(line)?;
    let mut alignments = Vec::with_capacity(cells.len());

    for cell in cells {
        alignments.push(parse_alignment_cell(&cell)?);
    }

    Some(alignments)
}

fn collect_unescaped_pipe_positions(line: &str) -> Vec<usize> {
    let bytes = line.as_bytes();
    let mut positions = Vec::new();

    for idx in 0..bytes.len() {
        if bytes[idx] != b'|' {
            continue;
        }
        if idx > 0 && bytes[idx - 1] == b'\\' {
            continue;
        }
        positions.push(idx);
    }

    positions
}

fn trim_ascii_whitespace(value: &str) -> String {
    value
        .trim_matches(|ch: char| ch.is_ascii_whitespace())
        .to_string()
}

fn unescape_pipes(value: String) -> String {
    value.replace("\\|", "|")
}

fn escape_cell_content(value: &str) -> String {
    value.replace('|', "\\|")
}

fn serialize_content_row(cells: &[String], column_widths: &[usize]) -> String {
    let mut line = String::new();

    for (idx, width) in column_widths.iter().enumerate() {
        let cell = cells.get(idx).map(String::as_str).unwrap_or_default();
        line.push('|');
        line.push(' ');
        line.push_str(cell);

        let cell_width = UnicodeWidthStr::width(cell);
        let padding = width.saturating_sub(cell_width);
        line.push_str(&" ".repeat(padding));
        line.push(' ');
    }

    line.push('|');
    line
}

fn serialize_alignment_row(alignments: &[TableAlignment], column_widths: &[usize]) -> String {
    let mut line = String::new();

    for (idx, width) in column_widths.iter().enumerate() {
        line.push('|');
        line.push(' ');
        line.push_str(&alignment_marker(
            alignments.get(idx).copied().unwrap_or(TableAlignment::None),
            *width,
        ));
        line.push(' ');
    }

    line.push('|');
    line
}

fn alignment_marker(alignment: TableAlignment, content_width: usize) -> String {
    let dash_count = content_width.max(3);
    match alignment {
        TableAlignment::None => "-".repeat(dash_count),
        TableAlignment::Left => format!(":{}", "-".repeat(dash_count.saturating_sub(1))),
        TableAlignment::Right => format!("{}:", "-".repeat(dash_count.saturating_sub(1))),
        TableAlignment::Center => {
            if dash_count <= 2 {
                String::from(":-:")
            } else {
                format!(":{}:", "-".repeat(dash_count - 2))
            }
        }
    }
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
    if dashes.len() < 3 || !dashes.bytes().all(|byte| byte == b'-') {
        return None;
    }

    Some(match (left_colon, right_colon) {
        (true, true) => TableAlignment::Center,
        (true, false) => TableAlignment::Left,
        (false, true) => TableAlignment::Right,
        (false, false) => TableAlignment::None,
    })
}
