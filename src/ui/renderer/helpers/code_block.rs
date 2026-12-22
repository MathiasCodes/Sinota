use crate::core::config::{BorderStyle, VisualConfig};
use crate::ui::renderer::CodeBlockRole;
use crate::ui::renderer::types::{
    ParentFocusConnector, ParentFocusConnectorKind, VisualRow, VisualRowKind,
};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

use super::write_segment;

pub(super) fn get_border_chars(style: BorderStyle) -> (char, char, char, char, char, char) {
    match style {
        BorderStyle::Single => ('┌', '┐', '└', '┘', '─', '│'),
        BorderStyle::Double => ('╔', '╗', '╚', '╝', '═', '║'),
        BorderStyle::Rounded => ('╭', '╮', '╰', '╯', '─', '│'),
        BorderStyle::None => (' ', ' ', ' ', ' ', ' ', ' '),
    }
}

pub(super) fn get_border_style(config: &VisualConfig) -> Style {
    Style::default().fg(config.code_block.border_color.unwrap_or(Color::DarkGray))
}

pub(super) fn calculate_indent_and_bullet(
    depth: usize,
    line_index: usize,
    bullet_prefix: &str,
    config: &VisualConfig,
) -> (String, String, usize) {
    let indent = " ".repeat(depth * config.indent_width);
    let bullet_width = UnicodeWidthStr::width(bullet_prefix);
    let bullet = if line_index == 0 {
        bullet_prefix.to_string()
    } else {
        " ".repeat(bullet_width)
    };
    let total_width = indent.len() + UnicodeWidthStr::width(bullet.as_str());
    (indent, bullet, total_width)
}

pub(super) fn calculate_row_base_style(
    selected: bool,
    code_block_role: Option<CodeBlockRole>,
    config: &VisualConfig,
) -> Style {
    let mut style = Style::default();
    if let Some(fg) = config.effective_text_color() {
        style = style.fg(fg);
    }

    if selected {
        style.bg(config.selection_bg)
    } else if matches!(code_block_role, Some(CodeBlockRole::Content)) {
        if let Some(bg) = config.code_block.background_color {
            style.bg(bg)
        } else {
            style.bg(Color::Reset)
        }
    } else {
        style
    }
}

pub(super) fn should_confine_code_block_background(
    code_block_role: Option<CodeBlockRole>,
    config: &VisualConfig,
) -> bool {
    matches!(code_block_role, Some(CodeBlockRole::Content))
        && config.code_block.background_color.is_some()
}

pub(super) fn fill_code_block_inner_background(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: usize,
    style: Style,
) {
    if width == 0 {
        return;
    }
    let fill = " ".repeat(width);
    write_segment(buf, x, y, width, &fill, style);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_code_block_header(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    remaining_width: usize,
    language: Option<&str>,
    border_chars: (char, char, char, char, char, char),
    border_style: Style,
    show_language_label: bool,
) -> bool {
    let (top_left, top_right, _, _, horizontal, _) = border_chars;
    let mut border = String::new();
    let mut usable = remaining_width.saturating_sub(2);
    border.push(top_left);

    if show_language_label && let Some(lang) = language {
        let label_text = format!("[{}]", lang);
        let label_width = UnicodeWidthStr::width(label_text.as_str());
        if usable >= label_width + 3 {
            border.push(horizontal);
            border.push(' ');
            border.push_str(&label_text);
            border.push(' ');
            usable = usable.saturating_sub(label_width + 3);
        }
    }

    if usable > 0 {
        border.push_str(&horizontal.to_string().repeat(usable));
    }
    border.push(top_right);
    write_segment(buf, x, y, remaining_width, &border, border_style);
    true
}

/// Header row of a framed callout: the top border with symbol and label.
/// The label is dropped when it does not fit, like a code-block language label.
pub(super) fn render_callout_header(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    remaining_width: usize,
    label: Option<&str>,
    border_chars: (char, char, char, char, char, char),
    border_style: Style,
) {
    let (top_left, top_right, _, _, horizontal, _) = border_chars;
    let mut usable = remaining_width.saturating_sub(2);
    let mut head = String::new();
    head.push(top_left);
    let mut label_part = String::new();
    if let Some(label) = label.filter(|label| !label.is_empty()) {
        let label_width = super::terminal_safe_display_width(label);
        if usable >= label_width + 3 {
            head.push(horizontal);
            head.push(' ');
            label_part = label.to_string();
            usable -= label_width + 3;
        }
    }
    let mut tail = String::new();
    if !label_part.is_empty() {
        tail.push(' ');
    }
    if usable > 0 {
        tail.push_str(&horizontal.to_string().repeat(usable));
    }
    tail.push(top_right);

    let mut next_x = write_segment(buf, x, y, remaining_width, &head, border_style);
    let mut width_left = remaining_width.saturating_sub(UnicodeWidthStr::width(head.as_str()));
    if !label_part.is_empty() {
        let label_width = super::terminal_safe_display_width(&label_part);
        next_x = write_segment(
            buf,
            next_x,
            y,
            width_left,
            &label_part,
            border_style.add_modifier(Modifier::BOLD),
        );
        width_left = width_left.saturating_sub(label_width);
    }
    write_segment(buf, next_x, y, width_left, &tail, border_style);
}

pub(super) fn render_code_block_footer(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    remaining_width: usize,
    border_chars: (char, char, char, char, char, char),
    border_style: Style,
) -> bool {
    let (_, _, bottom_left, bottom_right, horizontal, _) = border_chars;
    let mut border = String::new();
    let usable = remaining_width.saturating_sub(2);
    border.push(bottom_left);
    if usable > 0 {
        border.push_str(&horizontal.to_string().repeat(usable));
    }
    border.push(bottom_right);
    write_segment(buf, x, y, remaining_width, &border, border_style);
    true
}

pub(super) fn render_line_numbers(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    available_width: usize,
    line_number: Option<usize>,
    total_lines: usize,
    row_base_style: Style,
) -> (u16, usize) {
    let num_width = total_lines.to_string().len().max(1);
    let number_str = if let Some(line_no) = line_number {
        format!("{:>width$} │ ", line_no, width = num_width)
    } else {
        format!("{:>width$} │ ", "", width = num_width)
    };

    let mut number_style = Style::default().fg(Color::DarkGray);
    number_style = number_style.patch(row_base_style);

    let num_str_width = UnicodeWidthStr::width(number_str.as_str());
    let new_x = write_segment(buf, x, y, available_width, &number_str, number_style);
    let new_available_width = available_width.saturating_sub(num_str_width);

    (new_x, new_available_width)
}

pub(super) fn render_language_label(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    available_width: usize,
    language: &str,
) -> (u16, usize) {
    let label = format!("[{}] ", language);
    let label_style = Style::default().fg(Color::DarkGray);
    let label_width = UnicodeWidthStr::width(label.as_str());
    let new_x = write_segment(buf, x, y, available_width, &label, label_style);
    let new_available_width = available_width.saturating_sub(label_width);
    (new_x, new_available_width)
}

/// Columns before the text of a framed callout content row: left border and
/// one space of inner padding. Header and footer rows hold no text.
pub(super) fn callout_frame_content_offset(row: &VisualRow) -> usize {
    if row.callout_frame_kind().is_some()
        && matches!(row.code_block_role, Some(CodeBlockRole::Content))
    {
        2
    } else {
        0
    }
}

pub(super) fn calculate_cursor_x_position(
    cursor_col: usize,
    row: &VisualRow,
    config: &VisualConfig,
) -> Option<usize> {
    if row.kind != VisualRowKind::Content {
        return None;
    }

    let indent_width = row.depth * config.indent_width;
    if let Some(columns) = row.task_table.as_deref() {
        return Some(indent_width + columns.leading_width() + columns.prefix_width() + cursor_col);
    }
    Some(
        indent_width
            + row.prefix.width()
            + super::callout_bar_width_of(row, config)
            + callout_frame_content_offset(row)
            + cursor_col,
    )
}

pub(super) fn apply_parent_focus_connector(
    indent: &mut String,
    prefix: &mut String,
    connectors: &[ParentFocusConnector],
    _depth: usize,
    config: &VisualConfig,
) {
    if connectors.is_empty() || config.indent_width == 0 {
        return;
    }

    let replace_char_at = |text: &mut String, idx: usize, ch: char| {
        let mut start = None;
        let mut end = text.len();

        for (char_idx, (byte_idx, _)) in text.char_indices().enumerate() {
            if char_idx == idx {
                start = Some(byte_idx);
            } else if char_idx == idx + 1 {
                end = byte_idx;
                break;
            }
        }

        if let Some(start) = start {
            text.replace_range(start..end, &ch.to_string());
        }
    };

    for connector in connectors {
        let parent_column = connector.column;

        match connector.kind {
            ParentFocusConnectorKind::None => {}
            ParentFocusConnectorKind::Vertical => {
                replace_char_at(indent, parent_column, '│');
            }
            ParentFocusConnectorKind::Corner => {
                replace_char_at(indent, parent_column, '╰');
                if parent_column + 1 < indent.len() {
                    replace_char_at(indent, parent_column + 1, '─');
                } else if prefix.chars().next().is_some_and(|c| !c.is_ascii_digit()) {
                    // A list number is never overwritten.
                    replace_char_at(prefix, 0, '─');
                }
            }
        }
    }
}

pub(super) fn paint_parent_focus_connector(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    connectors: &[ParentFocusConnector],
    _depth: usize,
    config: &VisualConfig,
    base_style: Style,
) {
    if connectors.is_empty() || config.indent_width == 0 {
        return;
    }

    let connector_style = base_style.fg(config.parent_focus_connector.color);

    let set_cell = |buf: &mut Buffer, cell_x: usize, symbol: &str| {
        if let Some(cell) = buf.cell_mut(((x as usize + cell_x) as u16, y)) {
            cell.set_symbol(symbol).set_style(connector_style);
        }
    };

    for connector in connectors {
        let parent_column = connector.column;

        match connector.kind {
            ParentFocusConnectorKind::None => {}
            ParentFocusConnectorKind::Vertical => set_cell(buf, parent_column, "│"),
            ParentFocusConnectorKind::Corner => {
                set_cell(buf, parent_column, "╰");
                // A list number is never overwritten.
                let holds_digit = buf
                    .cell((x.saturating_add(parent_column as u16 + 1), y))
                    .is_some_and(|cell| cell.symbol().starts_with(|c: char| c.is_ascii_digit()));
                if !holds_digit {
                    set_cell(buf, parent_column + 1, "─");
                }
            }
        }
    }
}

pub(super) fn render_cursor_at(buf: &mut Buffer, x: u16, y: u16, config: &VisualConfig) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        let cursor_bg = config.effective_cursor_color();
        let cursor_fg = match cursor_bg {
            Color::Black
            | Color::Red
            | Color::Green
            | Color::Blue
            | Color::Magenta
            | Color::Cyan
            | Color::DarkGray => Color::White,
            Color::Yellow
            | Color::Gray
            | Color::LightRed
            | Color::LightGreen
            | Color::LightYellow
            | Color::LightBlue
            | Color::LightMagenta
            | Color::LightCyan
            | Color::White => Color::Black,
            Color::Rgb(r, g, b) => {
                let luminance =
                    (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
                if luminance >= 128 {
                    Color::Black
                } else {
                    Color::White
                }
            }
            Color::Indexed(index) => {
                if index >= 232 {
                    let gray = 8 + (u16::from(index) - 232) * 10;
                    if gray >= 128 {
                        Color::Black
                    } else {
                        Color::White
                    }
                } else if index <= 15 {
                    match index {
                        0 | 1 | 2 | 4 | 5 | 6 | 8 => Color::White,
                        _ => Color::Black,
                    }
                } else {
                    let cube = index - 16;
                    let r = cube / 36;
                    let g = (cube % 36) / 6;
                    let b = cube % 6;
                    let to_level = |component: u8| -> u16 {
                        match component {
                            0 => 0,
                            _ => 55 + u16::from(component) * 40,
                        }
                    };
                    let luminance =
                        (to_level(r) * 299 + to_level(g) * 587 + to_level(b) * 114) / 1000;
                    if luminance >= 128 {
                        Color::Black
                    } else {
                        Color::White
                    }
                }
            }
            Color::Reset => Color::Black,
        };
        cell.set_style(Style::default().bg(cursor_bg).fg(cursor_fg));
    }
}
