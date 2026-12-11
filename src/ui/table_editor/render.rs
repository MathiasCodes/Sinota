use crate::ui::text_width::{terminal_safe_text_width, truncate_to_width_with_ellipsis};
use ratatui::prelude::*;
use ratatui::style::{Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::core::commands::table_editor::TableAlignment;
use crate::core::config::{AppConfig, BorderStyle};

use super::TableEditorState;

const CELL_PADDING: usize = 1;

pub(crate) fn table_editor_overlay_area(area: Rect, state: &TableEditorState) -> Rect {
    let grid_width = state
        .column_widths
        .iter()
        .sum::<usize>()
        .saturating_add(state.column_count().saturating_sub(1))
        .saturating_add(state.column_count() * (CELL_PADDING * 2));
    let title_width = terminal_safe_text_width("Table Editor");
    let dialog_width = (grid_width.max(title_width) + 2).min(area.width as usize);

    let grid_height = 1usize + 1 + state.data.rows.len();
    let dialog_height = (grid_height + 2).min(area.height as usize);

    Rect {
        x: area.x + area.width.saturating_sub(dialog_width as u16) / 2,
        y: area.y + area.height.saturating_sub(dialog_height as u16) / 2,
        width: dialog_width as u16,
        height: dialog_height as u16,
    }
}

pub(crate) fn render_table_editor_overlay(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    state: &TableEditorState,
) {
    let overlay_area = table_editor_overlay_area(area, state);
    if overlay_area.width < 4 || overlay_area.height < 4 {
        return;
    }

    frame.render_widget(Clear, overlay_area);

    let frame_block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(overlay_border_style(config))
        .title("Table Editor");
    let inner_area = frame_block.inner(overlay_area);
    frame.render_widget(frame_block, overlay_area);

    if inner_area.width == 0 || inner_area.height == 0 {
        return;
    }

    let grid_lines = build_grid_lines(
        state,
        config,
        inner_area.width as usize,
        area.height as usize,
    );
    frame.render_widget(Paragraph::new(grid_lines), inner_area);

    if state.editing
        && let Some(cursor) = edit_cursor_position(overlay_area, state, area.height as usize)
        && let Some(cell) = frame.buffer_mut().cell_mut(cursor)
    {
        cell.set_style(table_editor_cursor_style(config));
    }
}

fn table_editor_cursor_style(config: &AppConfig) -> Style {
    let cursor_bg = config.visual.effective_cursor_color();
    Style::default()
        .fg(contrasting_cursor_foreground(cursor_bg))
        .bg(cursor_bg)
}

fn contrasting_cursor_foreground(bg: Color) -> Color {
    match bg {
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
            let luminance = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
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
            } else if index >= 16 {
                let cube = index - 16;
                let to_component = |value: u8| match value {
                    0 => 0,
                    1 => 95,
                    2 => 135,
                    3 => 175,
                    4 => 215,
                    _ => 255,
                };
                let r = to_component(cube / 36);
                let g = to_component((cube % 36) / 6);
                let b = to_component(cube % 6);
                contrasting_cursor_foreground(Color::Rgb(r, g, b))
            } else if index <= 7 {
                Color::White
            } else {
                Color::Black
            }
        }
        Color::Reset => Color::Black,
    }
}

fn build_grid_lines(
    state: &TableEditorState,
    config: &AppConfig,
    max_width: usize,
    terminal_height: usize,
) -> Vec<Line<'static>> {
    if max_width == 0 {
        return Vec::new();
    }

    let mut lines = Vec::new();
    lines.push(build_table_row_line(state, config, 0, max_width));
    lines.push(Line::from(horizontal_rule(max_width)));

    for body_row_index in state.visible_body_row_range_for_height(terminal_height) {
        lines.push(build_table_row_line(
            state,
            config,
            body_row_index + 1,
            max_width,
        ));
    }

    lines
}

fn build_table_row_line(
    state: &TableEditorState,
    config: &AppConfig,
    row_index: usize,
    max_width: usize,
) -> Line<'static> {
    let mut spans = Vec::new();
    for col_index in 0..state.column_count() {
        if col_index > 0 {
            spans.push(Span::raw("│"));
        }

        let cell_text = display_cell_text(state, row_index, col_index);
        let clipped = clip_to_width(&cell_text, state.column_widths[col_index]);
        let header_style = header_cell_style(config);
        let active_style = active_cell_style(config, state, row_index, col_index);
        let cell_style = if row_index == 0 {
            header_style.patch(active_style)
        } else {
            active_style
        };
        let display_text = align_cell_text(
            &clipped,
            state.column_widths[col_index],
            cell_alignment(state, row_index, col_index),
        );

        spans.push(Span::styled(" ".repeat(CELL_PADDING), cell_style));
        spans.push(Span::styled(display_text, cell_style));
        spans.push(Span::styled(" ".repeat(CELL_PADDING), cell_style));
    }

    let rendered_width: usize = spans
        .iter()
        .map(|span| terminal_safe_text_width(span.content.as_ref()))
        .sum();
    if rendered_width < max_width {
        spans.push(Span::raw(" ".repeat(max_width - rendered_width)));
    }

    Line::from(spans)
}

fn display_cell_text(state: &TableEditorState, row_index: usize, col_index: usize) -> String {
    let raw_text =
        if state.editing && row_index == state.cursor_row && col_index == state.cursor_col {
            state.edit_input_state().value()
        } else if row_index == 0 {
            state
                .data
                .headers
                .get(col_index)
                .map(String::as_str)
                .unwrap_or("")
        } else {
            state
                .data
                .rows
                .get(row_index - 1)
                .and_then(|row| row.get(col_index))
                .map(String::as_str)
                .unwrap_or("")
        };

    let mut lines = raw_text.lines();
    let first_line = lines.next().unwrap_or("");
    if lines.next().is_some() {
        format!("{}…", first_line)
    } else {
        first_line.to_string()
    }
}

fn horizontal_rule(width: usize) -> String {
    "─".repeat(width)
}

fn cell_alignment(state: &TableEditorState, row_index: usize, col_index: usize) -> TableAlignment {
    if state.editing && row_index == state.cursor_row && col_index == state.cursor_col {
        return TableAlignment::Left;
    }

    state
        .data
        .alignments
        .get(col_index)
        .copied()
        .unwrap_or(TableAlignment::None)
}

fn header_cell_style(config: &AppConfig) -> Style {
    let mut style = Style::default();
    if let Some(color) = config.visual.table.header_foreground {
        style = style.fg(color);
    }
    if let Some(color) = config.visual.table.header_background {
        style = style.bg(color);
    }
    if config.visual.table.header_bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if config.visual.table.header_italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    style
}

fn active_cell_style(
    config: &AppConfig,
    state: &TableEditorState,
    row_index: usize,
    col_index: usize,
) -> Style {
    if row_index == state.cursor_row && col_index == state.cursor_col {
        Style::default().bg(config.visual.selection_bg)
    } else {
        Style::default()
    }
}

fn edit_cursor_position(
    overlay_area: Rect,
    state: &TableEditorState,
    terminal_height: usize,
) -> Option<(u16, u16)> {
    let inner_x = overlay_area.x + 1;
    let inner_y = overlay_area.y + 1;
    let row_y = if state.cursor_row == 0 {
        inner_y
    } else {
        let visible_body_rows = state.visible_body_row_range_for_height(terminal_height);
        let active_body_row = state.cursor_row - 1;
        if !visible_body_rows.contains(&active_body_row) {
            return None;
        }
        inner_y + 2 + (active_body_row - visible_body_rows.start) as u16
    };
    let col_offset = state
        .column_widths
        .iter()
        .take(state.cursor_col)
        .map(|width| width + (CELL_PADDING * 2) + 1)
        .sum::<usize>();
    let cell_x = inner_x + col_offset as u16 + CELL_PADDING as u16;
    let prefix = state
        .edit_input_state()
        .value()
        .chars()
        .take(state.edit_input_state().cursor())
        .collect::<String>();
    let cursor_offset =
        terminal_safe_text_width(prefix.as_str()).min(state.column_widths[state.cursor_col]);
    Some((cell_x + cursor_offset as u16, row_y))
}

fn clip_to_width(text: &str, max_width: usize) -> String {
    truncate_to_width_with_ellipsis(text, max_width)
}

fn pad_to_width(text: &str, target_width: usize) -> String {
    let width = terminal_safe_text_width(text);
    if width >= target_width {
        return text.to_string();
    }
    format!("{}{}", text, " ".repeat(target_width - width))
}

fn align_cell_text(text: &str, target_width: usize, alignment: TableAlignment) -> String {
    let width = terminal_safe_text_width(text);
    if width >= target_width {
        return text.to_string();
    }

    let missing = target_width - width;
    match alignment {
        TableAlignment::None | TableAlignment::Left => pad_to_width(text, target_width),
        TableAlignment::Right => format!("{}{}", " ".repeat(missing), text),
        TableAlignment::Center => {
            let left = missing / 2;
            let right = missing - left;
            format!("{}{}{}", " ".repeat(left), text, " ".repeat(right))
        }
    }
}

fn overlay_border_set(config: &AppConfig) -> border::Set {
    match config.visual.overlays.border_style {
        BorderStyle::None | BorderStyle::Single => border::PLAIN,
        BorderStyle::Double => border::DOUBLE,
        BorderStyle::Rounded => border::ROUNDED,
    }
}

fn overlay_border_style(config: &AppConfig) -> Style {
    match config.visual.overlays.border_color {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    }
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    const CLUSTERS: [&str; 4] = ["e\u{0301}", "❤\u{fe0f}", "👍🏽", "👨‍👩‍👧"];

    #[test]
    fn clip_to_width_keeps_whole_clusters_within_max_width() {
        for cluster in CLUSTERS {
            let text = format!("ab{cluster}{cluster}cd");
            for max_width in 0..=terminal_safe_text_width(&text) + 1 {
                let clipped = clip_to_width(&text, max_width);
                assert!(
                    terminal_safe_text_width(&clipped) <= max_width,
                    "{clipped:?} exceeds {max_width}"
                );
                let body = clipped.strip_suffix('…').unwrap_or(&clipped);
                assert!(
                    text.starts_with(body),
                    "{clipped:?} is not a prefix of {text:?}"
                );
                // Only whole clusters and plain letters remain.
                let rest = body.replace(cluster, "");
                assert!(rest.chars().all(|c| "abcd".contains(c)), "{clipped:?}");
            }
        }
    }

    #[test]
    fn clip_to_width_leaves_fitting_and_plain_text_unchanged() {
        assert_eq!(clip_to_width("abc", 3), "abc");
        assert_eq!(clip_to_width("abcdef", 4), "abc…");
        assert_eq!(clip_to_width("漢字", 3), "漢…");
        assert_eq!(clip_to_width("abc", 1), "…");
        assert_eq!(clip_to_width("abc", 0), "");
    }
}
