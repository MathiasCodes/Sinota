use std::ops::Range;

use crate::core::config::{BorderStyle, TableConfig, TableOverflowMode};
use crate::core::format::DisplayMapping;
use unicode_width::UnicodeWidthStr;

use super::{TableAlignment, TableAnalysis, TableRow, TableRowRole};
use clipping::{clip_cell_fragment, split_cell_fragment_lines};

mod clipping;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RenderedTableRow {
    pub text: String,
    pub display_to_raw: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CellFragment {
    text: String,
    display_to_raw: Vec<usize>,
    raw_start: usize,
    raw_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClippedCellFragment {
    text: String,
    display_to_raw: Vec<usize>,
    width: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TableBorderChars {
    vertical: char,
    horizontal: char,
    intersection: char,
    left_intersection: char,
    right_intersection: char,
}

pub(super) fn build_rendered_table_rows(
    mapping: &DisplayMapping,
    analysis: &TableAnalysis,
    table_config: &TableConfig,
    available_width: usize,
) -> std::collections::HashMap<usize, Vec<RenderedTableRow>> {
    let mut out = std::collections::HashMap::new();

    for segment in &analysis.segments {
        let mut all_rows = Vec::with_capacity(2 + segment.body_rows.len());
        all_rows.push(&segment.header);
        all_rows.push(&segment.delimiter);
        for row in &segment.body_rows {
            all_rows.push(row);
        }
        if all_rows.is_empty() {
            continue;
        }

        let column_count = all_rows[0].cells.len();
        if column_count == 0 {
            continue;
        }

        let mut fragments_per_row: Vec<Vec<CellFragment>> = Vec::with_capacity(all_rows.len());
        let min_column_width = table_config.min_column_width.max(1);
        let mut preferred_widths = vec![min_column_width; column_count];

        for row in &all_rows {
            let mut row_fragments = Vec::with_capacity(column_count);
            for (idx, cell) in row.cells.iter().enumerate() {
                let fragment = extract_cell_fragment(mapping, cell.byte_range.clone());
                let width = if matches!(row.role, TableRowRole::Delimiter) {
                    0
                } else {
                    UnicodeWidthStr::width(fragment.text.as_str())
                };
                if width > preferred_widths[idx] {
                    preferred_widths[idx] = width;
                }
                row_fragments.push(fragment);
            }
            fragments_per_row.push(row_fragments);
        }

        let Some(column_widths) =
            fit_rendered_column_widths(&preferred_widths, table_config, available_width)
        else {
            continue;
        };

        for (row_idx, row) in all_rows.iter().enumerate() {
            let rendered = render_table_row(
                row,
                &fragments_per_row[row_idx],
                &segment.alignments,
                &column_widths,
                table_config,
            );
            out.insert(row.byte_range.start, rendered);
        }
    }

    out
}

fn table_fixed_overhead(column_count: usize, table_config: &TableConfig) -> usize {
    if column_count == 0 {
        return 0;
    }

    let inter_column_separators = column_count.saturating_sub(1);
    let outer_borders = if use_outer_border(table_config) { 2 } else { 0 };
    let total_padding =
        column_count * (table_config.cell_padding_left + table_config.cell_padding_right);

    inter_column_separators + outer_borders + total_padding
}

pub(crate) fn fit_rendered_column_widths(
    preferred_widths: &[usize],
    table_config: &TableConfig,
    available_width: usize,
) -> Option<Vec<usize>> {
    let min_column_width = table_config.min_column_width.max(1);
    let fixed_overhead = table_fixed_overhead(preferred_widths.len(), table_config);
    let available_content_width = available_width.saturating_sub(fixed_overhead);
    fit_column_widths(preferred_widths, min_column_width, available_content_width)
}

fn fit_column_widths(
    preferred_widths: &[usize],
    min_column_width: usize,
    available_content_width: usize,
) -> Option<Vec<usize>> {
    let column_count = preferred_widths.len();
    if column_count == 0 {
        return Some(Vec::new());
    }

    let minimum_total = min_column_width * column_count;
    if minimum_total > available_content_width {
        return None;
    }

    let preferred_total: usize = preferred_widths.iter().sum();
    if preferred_total <= available_content_width {
        return Some(preferred_widths.to_vec());
    }

    let reduce_needed = preferred_total.saturating_sub(available_content_width);
    let extras: Vec<usize> = preferred_widths
        .iter()
        .map(|w| w.saturating_sub(min_column_width))
        .collect();
    let extra_total: usize = extras.iter().sum();
    if extra_total < reduce_needed || extra_total == 0 {
        return None;
    }

    let mut reductions = vec![0usize; column_count];
    let mut reduced = 0usize;
    for idx in 0..column_count {
        let base = reduce_needed * extras[idx] / extra_total;
        reductions[idx] = base;
        reduced += base;
    }

    let mut remaining = reduce_needed.saturating_sub(reduced);
    if remaining > 0 {
        let mut order: Vec<(usize, usize)> = (0..column_count)
            .map(|idx| (idx, (reduce_needed * extras[idx]) % extra_total))
            .collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        while remaining > 0 {
            let mut progressed = false;
            for (idx, _) in &order {
                let max_for_column = extras[*idx];
                if reductions[*idx] < max_for_column {
                    reductions[*idx] += 1;
                    remaining -= 1;
                    progressed = true;
                    if remaining == 0 {
                        break;
                    }
                }
            }
            if !progressed {
                break;
            }
        }
    }

    let widths: Vec<usize> = preferred_widths
        .iter()
        .zip(reductions.iter())
        .map(|(w, r)| w.saturating_sub(*r).max(min_column_width))
        .collect();
    let total: usize = widths.iter().sum();
    if total > available_content_width {
        return None;
    }
    Some(widths)
}

fn extract_cell_fragment(mapping: &DisplayMapping, raw_cell: Range<usize>) -> CellFragment {
    let raw_start = raw_cell.start;
    let raw_end = raw_cell.end;
    let start = *mapping
        .raw_to_display
        .get(raw_start)
        .unwrap_or(&mapping.display_text.len());
    let end = *mapping
        .raw_to_display
        .get(raw_end)
        .unwrap_or(&mapping.display_text.len());
    let (start, end) = if end < start {
        (start, start)
    } else {
        (start, end)
    };

    CellFragment {
        text: mapping.display_text[start..end].to_string(),
        display_to_raw: mapping.display_to_raw[start..end].to_vec(),
        raw_start,
        raw_end,
    }
}

fn render_table_row(
    row: &TableRow,
    fragments: &[CellFragment],
    alignments: &[TableAlignment],
    column_widths: &[usize],
    table_config: &TableConfig,
) -> Vec<RenderedTableRow> {
    if matches!(row.role, TableRowRole::Delimiter) {
        return render_delimiter_row(row, fragments, column_widths, table_config);
    }

    let border = table_border_chars(table_config.border_style);
    let use_outer = use_outer_border(table_config);
    let use_inner_vertical = use_inner_vertical(table_config);
    let mut cell_lines = Vec::with_capacity(fragments.len());
    let mut max_lines = 1usize;
    for (idx, fragment) in fragments.iter().enumerate() {
        let col_width = *column_widths.get(idx).unwrap_or(&0);
        let lines = split_cell_fragment_lines(fragment, col_width, table_config.overflow_mode);
        max_lines = max_lines.max(lines.len());
        cell_lines.push(lines);
    }

    let mut out = Vec::with_capacity(max_lines);
    for line_idx in 0..max_lines {
        let mut text = String::new();
        let mut display_to_raw = Vec::new();

        if use_outer {
            append_char_with_raw(
                &mut text,
                &mut display_to_raw,
                border.vertical,
                row.byte_range.start,
            );
        }

        for (idx, fragment) in fragments.iter().enumerate() {
            let alignment = alignments.get(idx).copied().unwrap_or(TableAlignment::None);
            let col_width = *column_widths.get(idx).unwrap_or(&0);
            let line_fragment =
                cell_lines[idx]
                    .get(line_idx)
                    .cloned()
                    .unwrap_or(ClippedCellFragment {
                        text: String::new(),
                        display_to_raw: Vec::new(),
                        width: 0,
                    });
            let content_width = line_fragment.width;
            let remaining = col_width.saturating_sub(content_width);

            let (align_left, align_right) = if line_idx == 0 {
                match alignment {
                    TableAlignment::Right => (remaining, 0),
                    TableAlignment::Center => (remaining / 2, remaining - (remaining / 2)),
                    TableAlignment::Left | TableAlignment::None => (0, remaining),
                }
            } else {
                (0, remaining)
            };

            append_spaces(
                &mut text,
                &mut display_to_raw,
                table_config.cell_padding_left + align_left,
                fragment.raw_start,
            );
            text.push_str(&line_fragment.text);
            display_to_raw.extend_from_slice(&line_fragment.display_to_raw);
            append_spaces(
                &mut text,
                &mut display_to_raw,
                table_config.cell_padding_right + align_right,
                fragment.raw_end,
            );

            let is_last = idx + 1 == fragments.len();
            if !is_last {
                if use_inner_vertical {
                    append_char_with_raw(
                        &mut text,
                        &mut display_to_raw,
                        border.vertical,
                        fragment.raw_end,
                    );
                } else {
                    text.push(' ');
                    display_to_raw.push(fragment.raw_end);
                }
            } else if use_outer {
                append_char_with_raw(
                    &mut text,
                    &mut display_to_raw,
                    border.vertical,
                    fragment.raw_end,
                );
            }
        }

        out.push(RenderedTableRow {
            text,
            display_to_raw,
        });
    }

    out
}

fn render_delimiter_row(
    row: &TableRow,
    fragments: &[CellFragment],
    column_widths: &[usize],
    table_config: &TableConfig,
) -> Vec<RenderedTableRow> {
    if !use_inner_horizontal(table_config) {
        let empty: Vec<CellFragment> = fragments
            .iter()
            .map(|cell| CellFragment {
                text: String::new(),
                display_to_raw: Vec::new(),
                raw_start: cell.raw_start,
                raw_end: cell.raw_end,
            })
            .collect();
        let alignments = vec![TableAlignment::None; empty.len()];
        return render_table_row_content(row, &empty, &alignments, column_widths, table_config);
    }

    let border = table_border_chars(table_config.border_style);
    let use_outer = use_outer_border(table_config);
    let use_inner_vertical = use_inner_vertical(table_config);
    let mut text = String::new();
    let mut display_to_raw = Vec::new();

    if use_outer {
        append_char_with_raw(
            &mut text,
            &mut display_to_raw,
            border.left_intersection,
            row.byte_range.start,
        );
    }

    for (idx, fragment) in fragments.iter().enumerate() {
        let col_width = *column_widths.get(idx).unwrap_or(&0);
        let total_width =
            table_config.cell_padding_left + col_width + table_config.cell_padding_right;
        for _ in 0..total_width {
            append_char_with_raw(
                &mut text,
                &mut display_to_raw,
                border.horizontal,
                fragment.raw_start,
            );
        }

        let is_last = idx + 1 == fragments.len();
        if !is_last {
            if use_inner_vertical {
                append_char_with_raw(
                    &mut text,
                    &mut display_to_raw,
                    border.intersection,
                    fragment.raw_end,
                );
            } else {
                append_char_with_raw(
                    &mut text,
                    &mut display_to_raw,
                    border.horizontal,
                    fragment.raw_end,
                );
            }
        } else if use_outer {
            append_char_with_raw(
                &mut text,
                &mut display_to_raw,
                border.right_intersection,
                fragment.raw_end,
            );
        }
    }

    vec![RenderedTableRow {
        text,
        display_to_raw,
    }]
}

fn render_table_row_content(
    row: &TableRow,
    fragments: &[CellFragment],
    alignments: &[TableAlignment],
    column_widths: &[usize],
    table_config: &TableConfig,
) -> Vec<RenderedTableRow> {
    let border = table_border_chars(table_config.border_style);
    let use_outer = use_outer_border(table_config);
    let use_inner_vertical = use_inner_vertical(table_config);
    let mut text = String::new();
    let mut display_to_raw = Vec::new();

    if use_outer {
        append_char_with_raw(
            &mut text,
            &mut display_to_raw,
            border.vertical,
            row.byte_range.start,
        );
    }

    for (idx, fragment) in fragments.iter().enumerate() {
        let alignment = alignments.get(idx).copied().unwrap_or(TableAlignment::None);
        let col_width = *column_widths.get(idx).unwrap_or(&0);
        let clipped = clip_cell_fragment(fragment, col_width, TableOverflowMode::Ellipsis);
        let content_width = clipped.width;
        let remaining = col_width.saturating_sub(content_width);

        let (align_left, align_right) = match alignment {
            TableAlignment::Right => (remaining, 0),
            TableAlignment::Center => (remaining / 2, remaining - (remaining / 2)),
            TableAlignment::Left | TableAlignment::None => (0, remaining),
        };

        append_spaces(
            &mut text,
            &mut display_to_raw,
            table_config.cell_padding_left + align_left,
            fragment.raw_start,
        );
        text.push_str(&clipped.text);
        display_to_raw.extend_from_slice(&clipped.display_to_raw);
        append_spaces(
            &mut text,
            &mut display_to_raw,
            table_config.cell_padding_right + align_right,
            fragment.raw_end,
        );

        let is_last = idx + 1 == fragments.len();
        if !is_last {
            if use_inner_vertical {
                append_char_with_raw(
                    &mut text,
                    &mut display_to_raw,
                    border.vertical,
                    fragment.raw_end,
                );
            } else {
                text.push(' ');
                display_to_raw.push(fragment.raw_end);
            }
        } else if use_outer {
            append_char_with_raw(
                &mut text,
                &mut display_to_raw,
                border.vertical,
                fragment.raw_end,
            );
        }
    }

    vec![RenderedTableRow {
        text,
        display_to_raw,
    }]
}

fn table_border_chars(style: BorderStyle) -> TableBorderChars {
    match style {
        BorderStyle::Double => TableBorderChars {
            vertical: '║',
            horizontal: '═',
            intersection: '╬',
            left_intersection: '╠',
            right_intersection: '╣',
        },
        BorderStyle::Single => TableBorderChars {
            vertical: '│',
            horizontal: '─',
            intersection: '┼',
            left_intersection: '├',
            right_intersection: '┤',
        },
        BorderStyle::Rounded => TableBorderChars {
            vertical: '│',
            horizontal: '─',
            intersection: '┼',
            left_intersection: '├',
            right_intersection: '┤',
        },
        BorderStyle::None => TableBorderChars {
            vertical: ' ',
            horizontal: ' ',
            intersection: ' ',
            left_intersection: ' ',
            right_intersection: ' ',
        },
    }
}

fn use_outer_border(table_config: &TableConfig) -> bool {
    table_config.outer_border && !matches!(table_config.border_style, BorderStyle::None)
}

fn use_inner_vertical(table_config: &TableConfig) -> bool {
    table_config.inner_vertical && !matches!(table_config.border_style, BorderStyle::None)
}

fn use_inner_horizontal(table_config: &TableConfig) -> bool {
    table_config.inner_horizontal && !matches!(table_config.border_style, BorderStyle::None)
}

fn append_spaces(text: &mut String, display_to_raw: &mut Vec<usize>, count: usize, raw_pos: usize) {
    for _ in 0..count {
        text.push(' ');
        display_to_raw.push(raw_pos);
    }
}

fn append_char_with_raw(
    text: &mut String,
    display_to_raw: &mut Vec<usize>,
    ch: char,
    raw_pos: usize,
) {
    text.push(ch);
    for _ in 0..ch.len_utf8() {
        display_to_raw.push(raw_pos);
    }
}

#[cfg(test)]
mod tests;
