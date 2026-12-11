use ratatui::prelude::*;
use ratatui::style::{Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::core::config::{AppConfig, BorderStyle};
use crate::ui::text_input::SingleLineTextInputState;
use crate::ui::text_width::terminal_safe_text_width;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn responsive_overlay_rect(
    area: Rect,
    width_percent: u16,
    height_percent: u16,
    min_width: u16,
    min_height: u16,
) -> Rect {
    let width = (((area.width as u32 * width_percent as u32) / 100) as u16)
        .max(min_width.min(area.width))
        .min(area.width);
    let height = (((area.height as u32 * height_percent as u32) / 100) as u16)
        .max(min_height.min(area.height))
        .min(area.height);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

pub(crate) fn overlay_border_set(config: &AppConfig) -> border::Set {
    match config.visual.overlays.border_style {
        BorderStyle::None | BorderStyle::Single => border::PLAIN,
        BorderStyle::Double => border::DOUBLE,
        BorderStyle::Rounded => border::ROUNDED,
    }
}

pub(crate) fn overlay_border_style(config: &AppConfig) -> Style {
    match config.visual.overlays.border_color {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    }
}

pub(crate) fn overlay_focus_style(config: &AppConfig) -> Style {
    match config.visual.overlays.effective_focus_color() {
        Some(color) => overlay_border_style(config).fg(color),
        None => overlay_border_style(config),
    }
    .add_modifier(Modifier::BOLD)
}

pub(crate) fn overlay_text_style(config: &AppConfig) -> Style {
    match config.visual.effective_text_color() {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    }
}

pub(crate) fn overlay_cursor_style(config: &AppConfig) -> Style {
    let cursor_bg = config.visual.effective_cursor_color();
    overlay_text_style(config)
        .fg(contrasting_cursor_foreground(cursor_bg))
        .bg(cursor_bg)
}

pub(crate) fn overlay_muted_text_style(config: &AppConfig) -> Style {
    Style::default().fg(config.visual.overlays.effective_muted_text_color())
}

pub(crate) fn overlay_selection_style(config: &AppConfig) -> Style {
    Style::default()
        .fg(config
            .visual
            .overlays
            .effective_selection_foreground_color())
        .bg(config
            .visual
            .overlays
            .effective_selection_background_color())
}

pub(crate) fn overlay_focused_selection_style(config: &AppConfig) -> Style {
    overlay_selection_style(config).add_modifier(Modifier::BOLD)
}

pub(crate) fn overlay_unfocused_selection_style(config: &AppConfig) -> Style {
    overlay_selection_style(config).add_modifier(Modifier::DIM)
}

pub(crate) fn overlay_error_style(config: &AppConfig) -> Style {
    Style::default().fg(config.visual.overlays.effective_error_color())
}

pub(crate) fn overlay_help_border_style(config: &AppConfig, focused: bool) -> Style {
    if focused {
        overlay_focus_style(config)
    } else {
        overlay_border_style(config)
    }
}

pub(crate) fn overlay_help_text_style(config: &AppConfig, focused: bool) -> Style {
    if focused {
        overlay_text_style(config)
    } else {
        overlay_muted_text_style(config)
    }
}

pub(crate) fn overlay_section_header_style(config: &AppConfig) -> Style {
    overlay_muted_text_style(config).add_modifier(Modifier::BOLD)
}

pub(crate) fn overlay_placeholder_style(config: &AppConfig) -> Style {
    overlay_muted_text_style(config)
}

pub(crate) fn overlay_meta_text_style(config: &AppConfig) -> Style {
    overlay_muted_text_style(config).add_modifier(Modifier::ITALIC)
}

pub(crate) fn overlay_title_line(config: &AppConfig, title: impl Into<String>) -> Line<'static> {
    let mut style = overlay_border_style(config);
    if let Some(color) = config.visual.overlays.effective_title_color() {
        style = style.fg(color);
    }
    Line::styled(title.into(), style)
}

pub(crate) fn render_single_line_overlay_input(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    title: impl Into<String>,
    input: &SingleLineTextInputState,
    focused: bool,
) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(if focused {
            overlay_focus_style(config)
        } else {
            overlay_border_style(config)
        })
        .title(overlay_title_line(config, title.into()));

    let inner = block.inner(area);
    frame.render_widget(
        Paragraph::new(build_single_line_overlay_input_line(
            input,
            inner.width as usize,
            config,
        ))
        .block(block)
        .style(overlay_text_style(config)),
        area,
    );
}

pub(crate) fn build_single_line_overlay_input_line(
    input: &SingleLineTextInputState,
    width: usize,
    config: &AppConfig,
) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }

    let layout = single_line_input_layout(input, width);
    let text_style = overlay_text_style(config);
    let cursor_style = overlay_cursor_style(config);

    let mut spans = Vec::new();

    if !layout.before_cursor.is_empty() {
        spans.push(Span::styled(layout.before_cursor, text_style));
    }

    spans.push(Span::styled(layout.cursor_cell, cursor_style));

    if !layout.after_cursor.is_empty() {
        spans.push(Span::styled(layout.after_cursor, text_style));
    }

    Line::from(spans)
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

pub(crate) fn single_line_overlay_cursor_offset(
    input: &SingleLineTextInputState,
    width: usize,
) -> usize {
    single_line_input_layout(input, width).cursor_offset
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SingleLineInputLayout {
    before_cursor: String,
    cursor_cell: String,
    after_cursor: String,
    cursor_offset: usize,
}

fn single_line_input_layout(
    input: &SingleLineTextInputState,
    width: usize,
) -> SingleLineInputLayout {
    let value = input.value();
    if value.is_empty() {
        return SingleLineInputLayout {
            before_cursor: String::new(),
            cursor_cell: " ".to_string(),
            after_cursor: String::new(),
            cursor_offset: 0,
        };
    }

    let cursor_byte = value
        .char_indices()
        .nth(input.cursor())
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    let clusters: Vec<(&str, usize)> = value
        .graphemes(true)
        .map(|g| (g, terminal_safe_text_width(g)))
        .collect();
    let mut offset = 0usize;
    let mut cursor_idx = clusters.len();
    for (i, (g, _)) in clusters.iter().enumerate() {
        if offset >= cursor_byte {
            cursor_idx = i;
            break;
        }
        offset += g.len();
    }
    let cursor_width = clusters.get(cursor_idx).map_or(1, |(_, w)| (*w).max(1));

    // Choose the first visible cluster so that the cursor cell fits.
    let mut start = 0usize;
    let mut used: usize = clusters[..cursor_idx]
        .iter()
        .map(|(_, w)| *w)
        .sum::<usize>()
        + cursor_width;
    while start < cursor_idx && used > width {
        used -= clusters[start].1;
        start += 1;
    }

    let before_cursor: String = clusters[start..cursor_idx]
        .iter()
        .map(|(g, _)| *g)
        .collect();
    let cursor_offset = (used - cursor_width).min(width.saturating_sub(1));
    let cursor_cell = clusters
        .get(cursor_idx)
        .map_or_else(|| " ".to_string(), |(g, _)| (*g).to_string());

    let mut remaining = width.saturating_sub(used);
    let mut after_cursor = String::new();
    for (g, w) in clusters.iter().skip(cursor_idx + 1) {
        if *w > remaining {
            break;
        }
        remaining -= *w;
        after_cursor.push_str(g);
    }

    SingleLineInputLayout {
        before_cursor,
        cursor_cell,
        after_cursor,
        cursor_offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_line_input_layout_keeps_end_cursor_visible_with_placeholder_cell() {
        let input = SingleLineTextInputState::with_value("abcdef".to_string());
        let layout = single_line_input_layout(&input, 4);

        assert_eq!(layout.before_cursor, "def");
        assert_eq!(layout.cursor_cell, " ");
        assert_eq!(layout.after_cursor, "");
        assert_eq!(layout.cursor_offset, 3);
    }

    #[test]
    fn single_line_input_layout_clips_left_side_when_cursor_moves_into_middle() {
        let mut input = SingleLineTextInputState::with_value("abcdef".to_string());
        input.move_left();
        input.move_left();
        let layout = single_line_input_layout(&input, 4);

        assert_eq!(layout.before_cursor, "bcd");
        assert_eq!(layout.cursor_cell, "e");
        assert_eq!(layout.after_cursor, "");
        assert_eq!(layout.cursor_offset, 3);
    }

    #[test]
    fn single_line_input_layout_cursor_cell_is_whole_cluster() {
        let mut input = SingleLineTextInputState::with_value("ae\u{301}b".to_string());
        input.move_left();
        input.move_left();
        let layout = single_line_input_layout(&input, 10);

        assert_eq!(layout.before_cursor, "a");
        assert_eq!(layout.cursor_cell, "e\u{301}");
        assert_eq!(layout.after_cursor, "b");
        assert_eq!(layout.cursor_offset, 1);
    }

    #[test]
    fn single_line_input_layout_fits_wide_characters_by_display_width() {
        let input = SingleLineTextInputState::with_value("a\u{4e2d}\u{6587}\u{5b57}".to_string());
        let layout = single_line_input_layout(&input, 5);

        assert_eq!(layout.before_cursor, "\u{6587}\u{5b57}");
        assert_eq!(layout.cursor_cell, " ");
        assert_eq!(layout.cursor_offset, 4);

        let mut input = input;
        input.move_home();
        let layout = single_line_input_layout(&input, 4);
        assert_eq!(layout.cursor_cell, "a");
        assert_eq!(layout.after_cursor, "\u{4e2d}");
    }

    #[test]
    fn overlay_input_line_uses_global_text_color_for_cursor() {
        let mut config = AppConfig::default();
        config.visual.text_color = Some(Color::Green);

        let input = SingleLineTextInputState::with_value("abc".to_string());
        let line = build_single_line_overlay_input_line(&input, 5, &config);

        assert_eq!(line.spans[1].content.as_ref(), " ");
        assert_eq!(line.spans[1].style.fg, Some(Color::White));
        assert_eq!(line.spans[1].style.bg, Some(Color::Green));
    }
}
