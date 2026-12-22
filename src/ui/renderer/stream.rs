// Stream viewport widget for journal stream mode

use super::helpers::{
    apply_parent_focus_connector, apply_quote_accent, apply_quote_prefix_padding,
    calculate_cursor_x_position, calculate_indent_and_bullet, calculate_row_base_style,
    fill_code_block_inner_background, get_border_chars, get_border_style,
    paint_parent_focus_connector, quote_base_style, quote_row_text_and_spans,
    render_callout_header, render_code_block_footer, render_code_block_header, render_cursor_at,
    render_language_label, render_line_numbers, scroll_to_cursor_generic,
    should_confine_code_block_background, write_callout_bar, write_diagram_text, write_row_text,
    write_segment, write_text_with_spans,
};
use super::types::{DateHeaderRow, StreamVisualRow, VisualRowKind};
use crate::core::config::{BorderStyle, VisualConfig};
use crate::ui::renderer::types::QuoteRowKind;
use crate::ui::renderer::{CodeBlockRole, TableRowRole};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

/// Widget for rendering the journal stream viewport with date headers.
pub struct StreamViewportWidget<'a> {
    /// Stream visual rows to render (includes date headers)
    pub(crate) rows: Rc<[StreamVisualRow]>,
    /// Cursor position (row_index, column) if visible
    pub(crate) cursor_pos: Option<(usize, usize)>,
    /// Whether to render the cursor (false in Select/Visual modes)
    pub(crate) show_cursor: bool,
    /// First visible row (for scrolling)
    pub(crate) scroll_offset: usize,
    /// Visual configuration
    pub(crate) config: &'a VisualConfig,
}

impl<'a> StreamViewportWidget<'a> {
    /// Create a new stream viewport widget.
    pub fn new<R>(
        rows: R,
        cursor_pos: Option<(usize, usize)>,
        show_cursor: bool,
        config: &'a VisualConfig,
        scroll_offset: usize,
    ) -> Self
    where
        R: Into<Rc<[StreamVisualRow]>>,
    {
        StreamViewportWidget {
            rows: rows.into(),
            cursor_pos,
            show_cursor,
            scroll_offset,
            config,
        }
    }

    /// Update scroll offset based on available height.
    pub fn scroll_to_cursor(&mut self, available_height: usize) {
        let mut new_offset = scroll_to_cursor_generic(
            self.cursor_pos.map(|(row, _)| row),
            self.scroll_offset,
            self.rows.len(),
            available_height,
            self.config,
        );

        if available_height > 0
            && let Some((cursor_row, _)) = self.cursor_pos
            && let Some(first_content_row) = self
                .rows
                .iter()
                .position(|row| matches!(row, super::types::StreamVisualRow::Content(_)))
            && cursor_row == first_content_row
        {
            new_offset = 0;
        }

        self.scroll_offset = new_offset;
    }

    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    /// Scroll viewport by delta rows (negative = up, positive = down).
    /// Clamps to valid range [0, max_offset].
    ///
    /// # Parameters
    /// - `delta`: Number of rows to scroll (negative = up, positive = down)
    /// - `available_height`: Height of the viewport in screen rows
    pub fn scroll_by(&mut self, delta: i32, available_height: usize) {
        let new_offset = if delta < 0 {
            self.scroll_offset
                .saturating_sub(delta.unsigned_abs() as usize)
        } else {
            self.scroll_offset.saturating_add(delta as usize)
        };

        // Clamp to valid range (0 to max possible offset)
        // max_offset = total_rows - viewport_height (same as scroll_to_cursor_generic)
        let max_offset = self.rows.len().saturating_sub(available_height);
        self.scroll_offset = new_offset.min(max_offset);
    }
}

impl<'a> Widget for StreamViewportWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let height = area.height as usize;
        let width = area.width as usize;
        let border_enabled = !matches!(self.config.code_block.border_style, BorderStyle::None);
        let border_chars = get_border_chars(self.config.code_block.border_style);
        let border_style = get_border_style(self.config);

        // NOTE: scroll_to_cursor() is called in main.rs before render()
        // Do NOT call it here, as it would override manual scrolling (e.g., mouse wheel)

        // Render visible rows
        let mut last_block: Option<crate::core::document::BlockId> = None;
        for (screen_row, stream_row) in self
            .rows
            .iter()
            .skip(self.scroll_offset)
            .take(height)
            .enumerate()
        {
            let y = area.y + screen_row as u16;

            match stream_row {
                StreamVisualRow::DateHeader {
                    text,
                    row_type,
                    alignment,
                    style,
                    ..
                } => {
                    use crate::core::config::DateHeaderAlignment;

                    // Separators always span full width, regardless of alignment
                    let display_line = if matches!(row_type, DateHeaderRow::Separator) {
                        std::iter::repeat_n(self.config.date_header.separator_char, width).collect()
                    } else {
                        // Apply alignment for date text and ASCII art
                        let text_width = UnicodeWidthStr::width(text.as_str());

                        match alignment {
                            DateHeaderAlignment::Left => {
                                // Left-aligned: text starts at left edge
                                format!("{:<width$}", text, width = width)
                            }
                            DateHeaderAlignment::Center => {
                                // Center-aligned: text centered in viewport
                                let padding = width.saturating_sub(text_width) / 2;
                                let padded_text =
                                    format!("{:>width$}", text, width = padding + text_width);
                                padded_text.chars().take(width).collect()
                            }
                            DateHeaderAlignment::Right => {
                                // Right-aligned: text ends at right edge
                                format!("{:>width$}", text, width = width)
                            }
                        }
                    };

                    // Render with configured style (or dimmed default for separators)
                    let render_style = if matches!(row_type, DateHeaderRow::Separator) {
                        if let Some(color) = &self.config.date_header.separator_color {
                            let mut separator_style = Style::default();
                            if let Some(fg) = color.to_ratatui_color() {
                                separator_style = separator_style.fg(fg);
                            }
                            separator_style
                        } else {
                            Style::default().add_modifier(Modifier::DIM)
                        }
                    } else {
                        // Use configured style, fallback to terminal default if no colors set
                        if style.fg.is_none() && style.bg.is_none() {
                            Style::default()
                        } else {
                            *style
                        }
                    };

                    buf.set_string(area.x, y, &display_line, render_style);
                }
                StreamVisualRow::Content(visual_row) => {
                    let mut row_base_style = calculate_row_base_style(
                        visual_row.selected,
                        visual_row.code_style_role(),
                        self.config,
                    );
                    if !visual_row.selected {
                        let table_overlay = table_row_overlay_style(visual_row, self.config);
                        if table_overlay != Style::default() {
                            row_base_style = row_base_style.patch(table_overlay);
                        }
                    }
                    row_base_style = quote_base_style(visual_row, row_base_style);
                    let (display_text, transformed_spans) = quote_row_text_and_spans(visual_row);
                    match visual_row.kind {
                        VisualRowKind::Spacing => {
                            paint_parent_focus_connector(
                                buf,
                                area.x,
                                y,
                                &visual_row.parent_focus_connector,
                                visual_row.depth,
                                self.config,
                                row_base_style,
                            );
                            continue;
                        }
                        VisualRowKind::ImagePlaceholder => {
                            let bullet_prefix = if visual_row.collapsed {
                                self.config.collapsed_bullet.as_str()
                            } else {
                                self.config.standard_bullet.as_str()
                            };
                            let (indent, prefix, mut prefix_width) = calculate_indent_and_bullet(
                                visual_row.depth,
                                visual_row.line_index,
                                bullet_prefix,
                                self.config,
                            );
                            let mut indent = indent;
                            let mut prefix = prefix;
                            apply_parent_focus_connector(
                                &mut indent,
                                &mut prefix,
                                &visual_row.parent_focus_connector,
                                visual_row.depth,
                                self.config,
                            );
                            apply_quote_accent(&mut indent, &mut prefix, visual_row);
                            prefix_width += apply_quote_prefix_padding(&mut prefix, visual_row);
                            let mut x = area.x;
                            let outer_row_style = if should_confine_code_block_background(
                                visual_row.code_style_role(),
                                self.config,
                            ) {
                                Style::default()
                            } else {
                                row_base_style
                            };

                            x = write_segment(buf, x, y, width, &indent, outer_row_style);
                            x = write_segment(buf, x, y, width, prefix.as_str(), outer_row_style);
                            paint_parent_focus_connector(
                                buf,
                                area.x,
                                y,
                                &visual_row.parent_focus_connector,
                                visual_row.depth,
                                self.config,
                                outer_row_style,
                            );
                            let remaining = width.saturating_sub(prefix_width);
                            write_segment(buf, x, y, remaining, &display_text, row_base_style);
                        }
                        VisualRowKind::ErrorPlaceholder => {
                            let msg_style = Style::default()
                                .fg(Color::Yellow)
                                .add_modifier(Modifier::BOLD);
                            write_segment(buf, area.x, y, width, &visual_row.text, msg_style);
                        }
                        VisualRowKind::HeadingSeparator => {
                            let mut spans = visual_row.spans.clone();
                            spans.extend(table_header_content_spans(visual_row, self.config));
                            spans.extend(table_background_spans(visual_row, self.config));
                            spans.extend(table_border_spans(visual_row, self.config));

                            if visual_row.line_index == 0 {
                                let full_width_text = if display_text.chars().count() < width {
                                    let fill_char = display_text.chars().next().unwrap_or(' ');
                                    fill_char.to_string().repeat(width)
                                } else {
                                    display_text.to_string()
                                };
                                let mut full_width_spans = spans.clone();
                                for span in &mut full_width_spans {
                                    if span.start == 0 {
                                        span.end = full_width_text.len();
                                    }
                                }
                                write_text_with_spans(
                                    buf,
                                    area.x,
                                    y,
                                    width,
                                    &full_width_text,
                                    &full_width_spans,
                                    row_base_style,
                                );
                                paint_parent_focus_connector(
                                    buf,
                                    area.x,
                                    y,
                                    &visual_row.parent_focus_connector,
                                    visual_row.depth,
                                    self.config,
                                    row_base_style,
                                );
                            } else {
                                let bullet_prefix = if visual_row.collapsed {
                                    self.config.collapsed_bullet.as_str()
                                } else {
                                    self.config.standard_bullet.as_str()
                                };
                                let (indent, prefix, mut prefix_width) =
                                    calculate_indent_and_bullet(
                                        visual_row.depth,
                                        1,
                                        bullet_prefix,
                                        self.config,
                                    );
                                let mut indent = indent;
                                let mut prefix = prefix;
                                apply_parent_focus_connector(
                                    &mut indent,
                                    &mut prefix,
                                    &visual_row.parent_focus_connector,
                                    visual_row.depth,
                                    self.config,
                                );
                                apply_quote_accent(&mut indent, &mut prefix, visual_row);
                                prefix_width += apply_quote_prefix_padding(&mut prefix, visual_row);

                                let mut x = area.x;
                                x = write_segment(buf, x, y, width, &indent, row_base_style);
                                x = write_segment(
                                    buf,
                                    x,
                                    y,
                                    width,
                                    prefix.as_str(),
                                    row_base_style,
                                );
                                paint_parent_focus_connector(
                                    buf,
                                    area.x,
                                    y,
                                    &visual_row.parent_focus_connector,
                                    visual_row.depth,
                                    self.config,
                                    row_base_style,
                                );
                                let remaining = width.saturating_sub(prefix_width);
                                write_text_with_spans(
                                    buf,
                                    x,
                                    y,
                                    remaining,
                                    &display_text,
                                    &spans,
                                    row_base_style,
                                );
                            }
                        }
                        VisualRowKind::DerivedDuration => {
                            let indent =
                                " ".repeat(visual_row.depth * self.config.indent_width + 2);
                            let x = write_segment(buf, area.x, y, width, &indent, row_base_style);
                            write_text_with_spans(
                                buf,
                                x,
                                y,
                                width.saturating_sub(indent.len()),
                                &visual_row.text,
                                &visual_row.spans,
                                row_base_style,
                            );
                        }
                        VisualRowKind::Content | VisualRowKind::MermaidDiagram => {
                            let is_first_row_of_block = last_block != Some(visual_row.block_id);
                            last_block = Some(visual_row.block_id);
                            let outer_row_style = if should_confine_code_block_background(
                                visual_row.code_style_role(),
                                self.config,
                            ) {
                                Style::default()
                            } else {
                                row_base_style
                            };

                            // Calculate indentation and bullet prefix
                            let line_index = if visual_row.quote_kind == QuoteRowKind::Attribution {
                                1
                            } else if is_first_row_of_block {
                                0
                            } else {
                                1
                            };
                            let bullet_prefix = if visual_row.collapsed {
                                self.config.collapsed_bullet.as_str()
                            } else {
                                self.config.standard_bullet.as_str()
                            };
                            let (indent, prefix, mut prefix_width) = calculate_indent_and_bullet(
                                visual_row.depth,
                                line_index,
                                bullet_prefix,
                                self.config,
                            );
                            let mut indent = indent;
                            let mut prefix = prefix;
                            apply_parent_focus_connector(
                                &mut indent,
                                &mut prefix,
                                &visual_row.parent_focus_connector,
                                visual_row.depth,
                                self.config,
                            );
                            apply_quote_accent(&mut indent, &mut prefix, visual_row);
                            prefix_width += apply_quote_prefix_padding(&mut prefix, visual_row);

                            let mut x = area.x;
                            x = write_segment(buf, x, y, width, &indent, outer_row_style);
                            x = write_segment(buf, x, y, width, prefix.as_str(), outer_row_style);
                            let (bar_x, bar_width) = write_callout_bar(
                                buf,
                                x,
                                y,
                                width,
                                visual_row,
                                self.config,
                                outer_row_style,
                            );
                            x = bar_x;
                            prefix_width += bar_width;
                            paint_parent_focus_connector(
                                buf,
                                area.x,
                                y,
                                &visual_row.parent_focus_connector,
                                visual_row.depth,
                                self.config,
                                outer_row_style,
                            );
                            let remaining = width.saturating_sub(prefix_width);
                            let content_x = x;

                            if visual_row.kind == VisualRowKind::MermaidDiagram {
                                write_diagram_text(
                                    buf,
                                    content_x,
                                    y,
                                    remaining,
                                    &display_text,
                                    row_base_style,
                                );
                                continue;
                            }

                            // Frame of the row: the callout's own style for a framed
                            // callout, the code-block style otherwise.
                            let callout_frame = visual_row.callout_frame_kind();
                            let (border_enabled, border_chars, border_style) = match callout_frame {
                                Some(kind) => {
                                    let callout = self.config.callouts.get(kind);
                                    (
                                        true,
                                        get_border_chars(callout.border_style),
                                        Style::default().fg(callout.color),
                                    )
                                }
                                None => (border_enabled, border_chars, border_style),
                            };

                            // Skip placeholder header/footer rows when border is disabled
                            if matches!(
                                visual_row.code_block_role,
                                Some(CodeBlockRole::Header) | Some(CodeBlockRole::Footer)
                            ) && !border_enabled
                            {
                                continue;
                            }

                            // Render code block borders (frame)
                            if matches!(visual_row.code_block_role, Some(CodeBlockRole::Header))
                                && border_enabled
                            {
                                if callout_frame.is_some() {
                                    render_callout_header(
                                        buf,
                                        content_x,
                                        y,
                                        remaining,
                                        visual_row.code_block_language.as_deref(),
                                        border_chars,
                                        border_style,
                                    );
                                    continue;
                                }
                                let label = if self.config.code_block.show_language_label {
                                    visual_row.code_block_language.as_deref()
                                } else {
                                    None
                                };
                                render_code_block_header(
                                    buf,
                                    content_x,
                                    y,
                                    remaining,
                                    label,
                                    border_chars,
                                    border_style,
                                    self.config.code_block.show_language_label,
                                );
                                continue;
                            } else if matches!(
                                visual_row.code_block_role,
                                Some(CodeBlockRole::Footer)
                            ) && border_enabled
                            {
                                render_code_block_footer(
                                    buf,
                                    content_x,
                                    y,
                                    remaining,
                                    border_chars,
                                    border_style,
                                );
                                continue;
                            }

                            // Optional line numbers (only when enabled and present)
                            let mut inner_x = content_x;
                            let mut available_width = remaining;
                            let mut right_border_x: Option<u16> = None;
                            let mut trailing_padding_x: Option<u16> = None;

                            if matches!(visual_row.code_block_role, Some(CodeBlockRole::Content))
                                && border_enabled
                                && available_width > 0
                            {
                                let (_, _, _, _, _, vertical) = border_chars;
                                let vert = vertical.to_string();
                                write_segment(buf, inner_x, y, 1, &vert, border_style);
                                if available_width > 1 {
                                    right_border_x = Some(inner_x + available_width as u16 - 1);
                                }
                                if available_width >= 2 {
                                    if should_confine_code_block_background(
                                        visual_row.code_style_role(),
                                        self.config,
                                    ) {
                                        fill_code_block_inner_background(
                                            buf,
                                            inner_x + 1,
                                            y,
                                            available_width.saturating_sub(2),
                                            row_base_style,
                                        );
                                    }
                                    inner_x += 1;
                                    available_width = available_width.saturating_sub(2);
                                } else {
                                    available_width = 0;
                                }
                                if available_width > 0 {
                                    write_segment(buf, inner_x, y, 1, " ", row_base_style);
                                    inner_x += 1;
                                    available_width = available_width.saturating_sub(1);
                                }
                                if available_width > 0 {
                                    trailing_padding_x = Some(inner_x + available_width as u16 - 1);
                                    available_width = available_width.saturating_sub(1);
                                }
                            }

                            if matches!(visual_row.code_block_role, Some(CodeBlockRole::Content))
                                && !border_enabled
                                && should_confine_code_block_background(
                                    visual_row.code_style_role(),
                                    self.config,
                                )
                            {
                                fill_code_block_inner_background(
                                    buf,
                                    content_x,
                                    y,
                                    remaining,
                                    row_base_style,
                                );
                            }

                            if self.config.code_block.show_line_numbers
                                && let Some(total) = visual_row.code_total_lines
                            {
                                let (new_x, new_width) = render_line_numbers(
                                    buf,
                                    inner_x,
                                    y,
                                    available_width,
                                    visual_row.code_line_number,
                                    total,
                                    row_base_style,
                                );
                                inner_x = new_x;
                                available_width = new_width;
                            }

                            // Optional language label on first content line
                            if self.config.code_block.show_language_label
                                && !border_enabled
                                && visual_row.code_line_number == Some(1)
                                && matches!(
                                    visual_row.code_block_role,
                                    Some(CodeBlockRole::Content)
                                )
                                && let Some(lang) = &visual_row.code_block_language
                            {
                                let (new_x, new_width) =
                                    render_language_label(buf, inner_x, y, available_width, lang);
                                inner_x = new_x;
                                available_width = new_width;
                            }

                            let mut spans = transformed_spans.clone();
                            spans.extend(table_header_content_spans(visual_row, self.config));
                            spans.extend(table_background_spans(visual_row, self.config));
                            spans.extend(table_border_spans(visual_row, self.config));
                            write_row_text(
                                buf,
                                inner_x,
                                y,
                                available_width,
                                &display_text,
                                &spans,
                                visual_row,
                                row_base_style,
                                self.config,
                            );

                            if let Some(pad_x) = trailing_padding_x {
                                write_segment(buf, pad_x, y, 1, " ", row_base_style);
                            }

                            if let Some(right_x) = right_border_x {
                                let (_, _, _, _, _, vertical) = border_chars;
                                let vert = vertical.to_string();
                                write_segment(buf, right_x, y, 1, &vert, border_style);
                            }
                        }
                    }
                }
                StreamVisualRow::BacklinksHeader {
                    text,
                    style,
                    is_section_header,
                } => {
                    // Render backlinks header (section header or source page header)
                    let display_line: String = text.chars().take(width).collect();
                    let render_style = if *is_section_header {
                        // Section header: use provided style (typically bold)
                        *style
                    } else {
                        // Source page header: use provided style (typically italic)
                        *style
                    };
                    buf.set_string(area.x, y, &display_line, render_style);
                }
                StreamVisualRow::BacklinksSpacing => {
                    // Empty spacing row - render nothing
                }
            }
        }

        // Render cursor if visible and show_cursor is true (only on content rows)
        if self.show_cursor
            && let Some((cursor_row, cursor_col)) = self.cursor_pos
            && cursor_row >= self.scroll_offset
            && cursor_row < self.scroll_offset + height
        {
            let screen_row = cursor_row - self.scroll_offset;
            let y = area.y + screen_row as u16;

            if let Some(StreamVisualRow::Content(row)) = self.rows.get(cursor_row)
                && let Some(cursor_x) = calculate_cursor_x_position(cursor_col, row, self.config)
            {
                let cursor_x = cursor_x.min(width.saturating_sub(1));

                if (area.x as usize + cursor_x) < (area.x as usize + width) {
                    let x = area.x + cursor_x as u16;
                    render_cursor_at(buf, x, y, self.config);
                }
            }
        }
    }
}

fn table_row_overlay_style(
    visual_row: &crate::ui::renderer::types::VisualRow,
    config: &VisualConfig,
) -> Style {
    if !config.table.enabled {
        return Style::default();
    }
    let _ = visual_row;
    Style::default()
}

fn table_header_content_spans(
    visual_row: &crate::ui::renderer::types::VisualRow,
    config: &VisualConfig,
) -> Vec<crate::ui::renderer::types::VisualSpan> {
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

fn table_background_spans(
    visual_row: &crate::ui::renderer::types::VisualRow,
    config: &VisualConfig,
) -> Vec<crate::ui::renderer::types::VisualSpan> {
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

    vec![crate::ui::renderer::types::VisualSpan {
        start: 0,
        end: visual_row.text.len(),
        style: Style::default().bg(bg),
    }]
}

fn table_border_spans(
    visual_row: &crate::ui::renderer::types::VisualRow,
    config: &VisualConfig,
) -> Vec<crate::ui::renderer::types::VisualSpan> {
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
            spans.push(crate::ui::renderer::types::VisualSpan {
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
            | '╠'
            | '╣'
    )
}

fn non_border_spans(text: &str, style: Style) -> Vec<crate::ui::renderer::types::VisualSpan> {
    let mut spans = Vec::new();
    let mut run_start = None;

    for (idx, ch) in text.char_indices() {
        if is_table_border_char(ch) {
            if let Some(start) = run_start.take() {
                spans.push(crate::ui::renderer::types::VisualSpan {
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
        spans.push(crate::ui::renderer::types::VisualSpan {
            start,
            end: text.len(),
            style,
        });
    }

    spans
}

fn interior_table_spans(text: &str, style: Style) -> Vec<crate::ui::renderer::types::VisualSpan> {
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

    vec![crate::ui::renderer::types::VisualSpan { start, end, style }]
}
