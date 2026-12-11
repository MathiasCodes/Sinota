// Painting of task cockpit table rows (`spec/180-task-cockpit.md` §3.4).
//
// A row is painted in two steps around its Task text: first the indentation
// and the leading cells, then, after the text, the separators and trailing
// cells. Painting the trailing cells last means the Task text can never
// overwrite them, whatever its characters measure. Cell text is painted
// grapheme by grapheme, so combining marks stay in their base cell.

use super::helpers::{write_diagram_text, write_segment};
use super::types::{TaskTableCell, TaskTableColumns};
use crate::core::config::VisualConfig;
use ratatui::buffer::Buffer;
use ratatui::style::Style;

/// Paint the indentation and leading cells of a cockpit task row.
///
/// The row is first filled with `base_style` up to the end of its last
/// column, so a selection highlight covers the whole table row. Nothing is
/// painted beyond `area_x + area_width`. Returns the x position and width of
/// the Task column, into which the caller paints the row text.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_task_table_leading(
    buf: &mut Buffer,
    area_x: u16,
    area_width: usize,
    y: u16,
    depth: usize,
    columns: &TaskTableColumns,
    base_style: Style,
    config: &VisualConfig,
) -> (u16, usize) {
    let row_end = area_x as usize + area_width;
    let indent_width = depth * config.indent_width;
    let row_width =
        indent_width + columns.leading_width() + columns.task_width + columns.trailing_width();
    let fill = " ".repeat(row_width.min(area_width));
    write_segment(buf, area_x, y, area_width, &fill, base_style);

    let mut x = area_x as usize + indent_width;
    for cell in &columns.leading {
        paint_cell(buf, x, y, row_end, cell, base_style);
        x += cell.width + 1;
    }
    let task_width = columns.task_width.min(row_end.saturating_sub(x));
    (clamp_x(x.min(row_end)), task_width)
}

/// Paint the separators and trailing cells of a cockpit task row, blank
/// cells included, over anything the row text left there.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_task_table_trailing(
    buf: &mut Buffer,
    area_x: u16,
    area_width: usize,
    y: u16,
    depth: usize,
    columns: &TaskTableColumns,
    base_style: Style,
    config: &VisualConfig,
) {
    let row_end = area_x as usize + area_width;
    let mut x = area_x as usize
        + depth * config.indent_width
        + columns.leading_width()
        + columns.task_width;
    for cell in &columns.trailing {
        // The separator and the whole cell are cleared before the cell text.
        if x >= row_end {
            return;
        }
        let blank_width = (1 + cell.width).min(row_end - x);
        write_segment(
            buf,
            clamp_x(x),
            y,
            blank_width,
            &" ".repeat(blank_width),
            base_style,
        );
        x += 1;
        paint_cell(buf, x, y, row_end, cell, base_style);
        x += cell.width;
    }
}

fn paint_cell(
    buf: &mut Buffer,
    x: usize,
    y: u16,
    row_end: usize,
    cell: &TaskTableCell,
    base_style: Style,
) {
    if x >= row_end || cell.text.is_empty() {
        return;
    }
    let available = cell.width.min(row_end - x);
    write_diagram_text(
        buf,
        clamp_x(x),
        y,
        available,
        &cell.text,
        base_style.patch(cell.style),
    );
}

fn clamp_x(x: usize) -> u16 {
    u16::try_from(x).unwrap_or(u16::MAX)
}
