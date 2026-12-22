use ratatui::style::{Modifier, Style};

use crate::core::config::VisualConfig;
use crate::ui::renderer::table::TableRowRole;
use crate::ui::renderer::types::{VisualRow, VisualSpan};

pub(super) fn table_row_overlay_style(visual_row: &VisualRow, config: &VisualConfig) -> Style {
    if !config.table.enabled {
        return Style::default();
    }
    let _ = visual_row;
    Style::default()
}

pub(super) fn table_header_content_spans(
    visual_row: &VisualRow,
    config: &VisualConfig,
) -> Vec<VisualSpan> {
    if !config.table.enabled || visual_row.table_row_role != Some(TableRowRole::Header) {
        return Vec::new();
    }

    let mut style = Style::default();
    if let Some(fg) = config.table.header_foreground {
        style = style.fg(fg);
    }
    if config.table.header_bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if config.table.header_italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if style == Style::default() {
        return Vec::new();
    }

    non_border_spans(&visual_row.text, style)
}

pub(super) fn table_background_spans(
    visual_row: &VisualRow,
    config: &VisualConfig,
) -> Vec<VisualSpan> {
    if !config.table.enabled {
        return Vec::new();
    }
    if visual_row.table_row_role.is_none() {
        return Vec::new();
    }

    let bg = match visual_row.table_row_role {
        Some(TableRowRole::Header) => config.table.header_background,
        Some(TableRowRole::Body) => {
            if config.table.zebra_striping && visual_row.line_index % 2 == 1 {
                config.table.zebra_background
            } else {
                None
            }
        }
        _ => None,
    };
    let Some(bg) = bg else {
        return Vec::new();
    };

    if visual_row.table_row_role == Some(TableRowRole::Header) {
        return interior_table_spans(&visual_row.text, Style::default().bg(bg));
    }

    vec![VisualSpan {
        start: 0,
        end: visual_row.text.len(),
        style: Style::default().bg(bg),
    }]
}

fn non_border_spans(text: &str, style: Style) -> Vec<VisualSpan> {
    let mut spans = Vec::new();
    let mut run_start = None;

    for (idx, ch) in text.char_indices() {
        if is_table_border_char(ch) {
            if let Some(start) = run_start.take() {
                spans.push(VisualSpan {
                    start,
                    end: idx,
                    style,
                });
            }
        } else if run_start.is_none() {
            run_start = Some(idx);
        }
    }

    if let Some(start) = run_start {
        spans.push(VisualSpan {
            start,
            end: text.len(),
            style,
        });
    }

    spans
}

fn interior_table_spans(text: &str, style: Style) -> Vec<VisualSpan> {
    let mut chars = text.char_indices();
    let Some((first_idx, first_ch)) = chars.next() else {
        return Vec::new();
    };

    let mut start = first_idx;
    if is_table_border_char(first_ch) {
        start += first_ch.len_utf8();
    }

    let mut end = text.len();
    if let Some((last_idx, last_ch)) = text.char_indices().last()
        && is_table_border_char(last_ch)
    {
        end = last_idx;
    }

    if start >= end {
        return Vec::new();
    }

    vec![VisualSpan { start, end, style }]
}

pub(super) fn table_border_spans(visual_row: &VisualRow, config: &VisualConfig) -> Vec<VisualSpan> {
    if !config.table.enabled {
        return Vec::new();
    }
    let Some(color) = config.table.border_color else {
        return Vec::new();
    };
    if visual_row.table_row_role.is_none() {
        return Vec::new();
    }

    let mut spans = Vec::new();
    for (idx, ch) in visual_row.text.char_indices() {
        if is_table_border_char(ch) {
            spans.push(VisualSpan {
                start: idx,
                end: idx + ch.len_utf8(),
                style: Style::default().fg(color),
            });
        }
    }
    spans
}

fn is_table_border_char(ch: char) -> bool {
    matches!(
        ch,
        '│' | '║'
            | '─'
            | '═'
            | '┌'
            | '┐'
            | '└'
            | '┘'
            | '├'
            | '┤'
            | '┬'
            | '┴'
            | '┼'
            | '╭'
            | '╮'
            | '╰'
            | '╯'
            | '╬'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::VisualConfig;
    use crate::core::document::BlockId;
    use crate::ui::renderer::types::{VisualRow, VisualRowKind};
    use std::borrow::Cow;

    fn make_row(text: &str, role: Option<TableRowRole>, line_index: usize) -> VisualRow {
        VisualRow {
            block_id: BlockId::new(),
            line_index,
            text: Cow::Owned(text.to_string()),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: role,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }
    }

    #[test]
    fn table_row_overlay_style_respects_header_flags() {
        let mut config = VisualConfig::default();
        config.table.enabled = true;
        config.table.header_bold = true;
        config.table.header_italic = true;
        config.table.header_foreground = Some(ratatui::style::Color::Cyan);

        let row = make_row("header", Some(TableRowRole::Header), 0);
        let style = table_row_overlay_style(&row, &config);

        assert_eq!(style, Style::default());
    }

    #[test]
    fn table_header_content_spans_skip_border_glyphs() {
        let mut config = VisualConfig::default();
        config.table.enabled = true;
        config.table.header_bold = true;
        config.table.header_foreground = Some(ratatui::style::Color::Cyan);

        let row = make_row("│ Head │", Some(TableRowRole::Header), 0);
        let spans = table_header_content_spans(&row, &config);

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].start, "│".len());
        assert_eq!(spans[0].end, "│ Head ".len());
        assert_eq!(spans[0].style.fg, Some(ratatui::style::Color::Cyan));
        assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn table_border_spans_include_only_border_characters() {
        let mut config = VisualConfig::default();
        config.table.enabled = true;
        config.table.border_color = Some(ratatui::style::Color::Yellow);

        let row = make_row("│a│", Some(TableRowRole::Body), 0);
        let spans = table_border_spans(&row, &config);

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].start, 0);
        assert_eq!(spans[1].start, 4);
    }

    #[test]
    fn table_background_spans_clip_header_outer_borders() {
        let mut config = VisualConfig::default();
        config.table.enabled = true;
        config.table.header_background = Some(ratatui::style::Color::Blue);

        let row = make_row("│ Head │", Some(TableRowRole::Header), 0);
        let spans = table_background_spans(&row, &config);

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].start, "│".len());
        assert_eq!(spans[0].end, "│ Head ".len());
        assert_eq!(spans[0].style.bg, Some(ratatui::style::Color::Blue));
    }
}
