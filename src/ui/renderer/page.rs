// Page viewport widget for single-page mode

use super::helpers::{
    apply_parent_focus_connector, apply_quote_accent, apply_quote_prefix_padding,
    calculate_cursor_x_position, calculate_indent_and_bullet, calculate_row_base_style,
    fill_code_block_inner_background, get_border_chars, get_border_style,
    paint_parent_focus_connector, quote_base_style, quote_row_text_and_spans,
    render_callout_header, render_code_block_footer, render_code_block_header, render_cursor_at,
    render_language_label, render_line_numbers, scroll_to_cursor_generic,
    should_confine_code_block_background, write_callout_bar, write_diagram_text, write_row_text,
    write_segment, write_text_with_span_overrides, write_text_with_spans,
};
use super::task_table::{paint_task_table_leading, paint_task_table_trailing};
use super::types::{PageHeaderRow, PageVisualRow, QuoteRowKind, VisualRowKind};
use crate::core::config::{BorderStyle, VisualConfig};
use crate::core::document::BlockId;

#[derive(Clone)]
pub(crate) struct DurationOverride {
    pub(crate) display: String,
    pub(crate) warning: bool,
}
use crate::ui::renderer::{CodeBlockRole, TableRowRole};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

/// Widget for rendering the single-page viewport with page headers.
pub struct PageViewportWidget<'a> {
    /// Page visual rows to render (includes page headers)
    pub(crate) rows: Rc<[PageVisualRow]>,
    /// Cursor position (row_index, column) if visible
    pub(crate) cursor_pos: Option<(usize, usize)>,
    /// Whether to render the cursor (false in Select/Visual modes)
    pub(crate) show_cursor: bool,
    /// First visible row (for scrolling)
    pub(crate) scroll_offset: usize,
    /// Visual configuration
    pub(crate) config: &'a VisualConfig,
    /// Optional source block selected in a virtual, read-only projection.
    pub(crate) selected_block: Option<BlockId>,
    duration_overrides: std::collections::HashMap<BlockId, DurationOverride>,
}

impl<'a> PageViewportWidget<'a> {
    /// Create a new page viewport widget.
    pub fn new<R>(
        rows: R,
        cursor_pos: Option<(usize, usize)>,
        show_cursor: bool,
        config: &'a VisualConfig,
        scroll_offset: usize,
    ) -> Self
    where
        R: Into<Rc<[PageVisualRow]>>,
    {
        PageViewportWidget {
            rows: rows.into(),
            cursor_pos,
            show_cursor,
            scroll_offset,
            config,
            selected_block: None,
            duration_overrides: std::collections::HashMap::new(),
        }
    }

    pub fn set_duration_overrides(
        &mut self,
        overrides: impl IntoIterator<Item = (BlockId, String, bool)>,
    ) {
        self.duration_overrides = overrides
            .into_iter()
            .map(|(block_id, display, warning)| (block_id, DurationOverride { display, warning }))
            .collect();
    }

    pub fn set_selected_block(&mut self, selected_block: Option<BlockId>) {
        self.selected_block = selected_block;
    }

    /// Update scroll offset based on available height.
    pub fn scroll_to_cursor(&mut self, available_height: usize) {
        self.scroll_offset = scroll_to_cursor_generic(
            self.cursor_pos.map(|(row, _)| row),
            self.scroll_offset,
            self.rows.len(),
            available_height,
            self.config,
        );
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

impl<'a> Widget for PageViewportWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let height = area.height as usize;
        let width = area.width as usize;
        let rewritten_rows = rewrap_compact_detail_groups(
            &self.rows,
            &self.duration_overrides,
            width,
            self.scroll_offset,
            height,
            self.config,
        );
        let (render_rows, original_indices, scroll_offset): (
            &[PageVisualRow],
            Option<&[usize]>,
            usize,
        ) = match rewritten_rows.as_ref() {
            Some(rewrap) => (
                &rewrap.rows,
                Some(&rewrap.original_indices),
                rewrap.adjusted_offset,
            ),
            None => (&self.rows, None, self.scroll_offset),
        };
        let border_enabled = !matches!(self.config.code_block.border_style, BorderStyle::None);
        let border_chars = get_border_chars(self.config.code_block.border_style);
        let border_style = get_border_style(self.config);

        // NOTE: scroll_to_cursor() is called in main.rs before render()
        // Do NOT call it here, as it would override manual scrolling (e.g., mouse wheel)

        // Render visible rows
        let mut last_block: Option<crate::core::document::BlockId> = None;
        for (screen_row, page_row) in render_rows
            .iter()
            .skip(scroll_offset)
            .take(height)
            .enumerate()
        {
            let y = area.y + screen_row as u16;

            match page_row {
                PageVisualRow::PageHeader {
                    text,
                    row_type,
                    alignment,
                    style,
                    ..
                } => {
                    use crate::core::config::PageHeaderAlignment;

                    // Separators always span full width, regardless of alignment
                    let display_line = if matches!(row_type, PageHeaderRow::Separator) {
                        std::iter::repeat_n(self.config.page_header.separator_char, width).collect()
                    } else if matches!(row_type, PageHeaderRow::Spacing) {
                        // Spacing rows are empty
                        String::new()
                    } else {
                        // Apply alignment for page text and ASCII art
                        let text_width = UnicodeWidthStr::width(text.as_str());

                        match alignment {
                            PageHeaderAlignment::Left => {
                                // Left-aligned: text starts at left edge
                                format!("{:<width$}", text, width = width)
                            }
                            PageHeaderAlignment::Center => {
                                // Center-aligned: text centered in viewport
                                let padding = width.saturating_sub(text_width) / 2;
                                let padded_text =
                                    format!("{:>width$}", text, width = padding + text_width);
                                padded_text.chars().take(width).collect()
                            }
                            PageHeaderAlignment::Right => {
                                // Right-aligned: text ends at right edge
                                format!("{:>width$}", text, width = width)
                            }
                        }
                    };

                    // Render with configured style (or dimmed default for separators)
                    let render_style = if matches!(row_type, PageHeaderRow::Separator) {
                        if let Some(color) = &self.config.page_header.separator_color {
                            let mut separator_style = Style::default();
                            if let Some(fg) = color.to_ratatui_color() {
                                separator_style = separator_style.fg(fg);
                            }
                            separator_style
                        } else {
                            Style::default().fg(Color::DarkGray)
                        }
                    } else if matches!(row_type, PageHeaderRow::Spacing) {
                        Style::default()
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
                PageVisualRow::Property { text, style, .. } => {
                    // Render property row with configured style
                    // Properties are left-aligned and span full width
                    let display_line = format!("{:<width$}", text, width = width);
                    buf.set_string(area.x, y, &display_line, *style);
                }
                PageVisualRow::PropertySeparator { text, style } => {
                    // Render separator row between properties and content
                    // This row is not selectable (cursor skips over it)
                    let display_line = format!("{:<width$}", text, width = width);
                    buf.set_string(area.x, y, &display_line, *style);
                }
                PageVisualRow::Content(visual_row) => {
                    // Cockpit child rows are never highlighted, even when a nested
                    // task's own block is the selected one.
                    let selected = visual_row.selected
                        || (self.selected_block == Some(visual_row.block_id)
                            && !visual_row.is_cockpit_child_row());
                    let mut row_base_style = calculate_row_base_style(
                        selected,
                        visual_row.code_style_role(),
                        self.config,
                    );
                    if !selected {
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
                            let bullet_prefix = visual_row.prefix.text();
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
                            // A cockpit row keeps its cells; the error stays in
                            // the Task column.
                            let (x, max_width) = match visual_row.task_table.as_deref() {
                                Some(columns) => {
                                    let (task_x, task_width) = paint_task_table_leading(
                                        buf,
                                        area.x,
                                        width,
                                        y,
                                        visual_row.depth,
                                        columns,
                                        row_base_style,
                                        self.config,
                                    );
                                    let prefix_x = write_segment(
                                        buf,
                                        task_x,
                                        y,
                                        task_width,
                                        &columns.prefix,
                                        row_base_style,
                                    );
                                    (
                                        prefix_x,
                                        task_width.saturating_sub(usize::from(prefix_x - task_x)),
                                    )
                                }
                                None => (area.x, width),
                            };
                            write_segment(buf, x, y, max_width, &visual_row.text, msg_style);
                        }
                        VisualRowKind::HeadingSeparator => 'separator: {
                            let mut spans = visual_row.spans.clone();
                            spans.extend(table_header_content_spans(visual_row, self.config));
                            spans.extend(table_background_spans(visual_row, self.config));
                            spans.extend(table_border_spans(visual_row, self.config));

                            // A horizontal rule in a cockpit child subtree stays
                            // in the Task column, behind its number if it has one.
                            if let Some(columns) = visual_row.task_table.as_deref() {
                                let (task_x, task_width) = paint_task_table_leading(
                                    buf,
                                    area.x,
                                    width,
                                    y,
                                    visual_row.depth,
                                    columns,
                                    row_base_style,
                                    self.config,
                                );
                                let prefix = if visual_row.prefix.is_number() {
                                    columns.prefix.clone()
                                } else {
                                    " ".repeat(columns.prefix_width())
                                };
                                let x = write_segment(
                                    buf,
                                    task_x,
                                    y,
                                    task_width,
                                    &prefix,
                                    row_base_style,
                                );
                                write_text_with_spans(
                                    buf,
                                    x,
                                    y,
                                    task_width.saturating_sub(usize::from(x - task_x)),
                                    &display_text,
                                    &spans,
                                    row_base_style,
                                );
                                break 'separator;
                            }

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
                                let bullet_prefix = visual_row.prefix.text();
                                let (indent, prefix, mut prefix_width) =
                                    calculate_indent_and_bullet(
                                        visual_row.depth,
                                        visual_row.separator_prefix_line(),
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
                            let indent = " ".repeat(
                                visual_row.depth * self.config.indent_width
                                    + visual_row.prefix.width(),
                            );
                            let x = write_segment(buf, area.x, y, width, &indent, row_base_style);
                            // Wrapped fragments are painted exactly as prepared. A
                            // block-wide override would repeat the whole value on every
                            // physical row; stale source rows are rebuilt instead.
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
                        VisualRowKind::Content | VisualRowKind::MermaidDiagram => 'content: {
                            let is_first_row_of_block = last_block != Some(visual_row.block_id);
                            // Cockpit table rows carry their own prefix; they must not
                            // hide the bullet of a plain row of the same block that
                            // follows (a nested task below its ancestor's subtree).
                            if visual_row.task_table.is_none() {
                                last_block = Some(visual_row.block_id);
                            }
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
                            let (content_x, remaining) = if let Some(columns) =
                                visual_row.task_table.as_deref()
                            {
                                // Cockpit table rows: fixed cells instead of a bullet,
                                // row text confined to the Task column.
                                let (task_x, task_width) = paint_task_table_leading(
                                    buf,
                                    area.x,
                                    width,
                                    y,
                                    visual_row.depth,
                                    columns,
                                    outer_row_style,
                                    self.config,
                                );
                                // Bullet and subtree indentation of the Task column.
                                let prefix_x = write_segment(
                                    buf,
                                    task_x,
                                    y,
                                    task_width,
                                    &columns.prefix,
                                    outer_row_style,
                                );
                                let task_width = task_width
                                    .saturating_sub(usize::from(prefix_x.saturating_sub(task_x)));
                                let padding =
                                    apply_quote_prefix_padding(&mut String::new(), visual_row)
                                        .min(task_width);
                                (prefix_x + padding as u16, task_width - padding)
                            } else {
                                let bullet_prefix = visual_row.prefix.text();
                                let (indent, prefix, mut prefix_width) =
                                    calculate_indent_and_bullet(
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
                                x = write_segment(
                                    buf,
                                    x,
                                    y,
                                    width,
                                    prefix.as_str(),
                                    outer_row_style,
                                );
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
                                (x, width.saturating_sub(prefix_width))
                            };

                            if visual_row.kind == VisualRowKind::MermaidDiagram {
                                write_diagram_text(
                                    buf,
                                    content_x,
                                    y,
                                    remaining,
                                    &display_text,
                                    row_base_style,
                                );
                                break 'content;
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
                                break 'content;
                            }

                            // Render code block borders (frame) when active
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
                                    break 'content;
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
                                break 'content;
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
                                break 'content;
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
                    // Cockpit cells right of the Task column are painted after the
                    // row text, so text can never overwrite them.
                    if let Some(columns) = visual_row.task_table.as_deref() {
                        let mut columns = columns.clone();
                        if visual_row.line_index == 0
                            && !columns.is_child()
                            && let Some(value) = self.duration_overrides.get(&visual_row.block_id)
                            && let Some(time) = columns.trailing.get_mut(1)
                        {
                            // A width-changing duration refresh invalidates the cockpit's
                            // cached visual rows before paint, rebuilding the header and
                            // every task row from one shared layout. Never resize trailing
                            // cells after Task text has already been wrapped and painted.
                            time.text = value.display.clone();
                            time.style = if value.warning {
                                Style::default().fg(Color::Yellow)
                            } else {
                                Style::default().fg(self.config.time_tracking.running_color)
                            };
                        }
                        let outer_row_style = if should_confine_code_block_background(
                            visual_row.code_style_role(),
                            self.config,
                        ) {
                            Style::default()
                        } else {
                            row_base_style
                        };
                        paint_task_table_trailing(
                            buf,
                            area.x,
                            width,
                            y,
                            visual_row.depth,
                            &columns,
                            outer_row_style,
                            self.config,
                        );
                    }
                }
                PageVisualRow::BacklinksHeader {
                    text,
                    style,
                    is_section_header: _,
                } => {
                    let row_index = self.scroll_offset + screen_row;
                    let selected = self.cursor_pos.map(|(row, _)| row) == Some(row_index);
                    // Render backlinks header (section header or source page header)
                    let display_line: String = text.chars().take(width).collect();
                    let render_style = if selected {
                        calculate_row_base_style(true, None, self.config).patch(*style)
                    } else {
                        *style
                    };
                    buf.set_string(area.x, y, &display_line, render_style);
                }
                PageVisualRow::StyledBacklinksHeader {
                    text, style, spans, ..
                } => {
                    let visible_index = scroll_offset + screen_row;
                    let row_index =
                        original_indices.map_or(visible_index, |indices| indices[visible_index]);
                    let selected = self.cursor_pos.map(|(row, _)| row) == Some(row_index);
                    let render_style = if selected {
                        calculate_row_base_style(true, None, self.config).patch(*style)
                    } else {
                        *style
                    };
                    write_text_with_span_overrides(
                        buf,
                        area.x,
                        y,
                        width,
                        text,
                        spans,
                        render_style,
                    );
                }
                PageVisualRow::BacklinksSpacing => {
                    // Empty spacing row - render nothing
                }
            }
        }

        // Render cursor if visible and show_cursor is true (only on content rows)
        if self.show_cursor
            && let Some((cursor_row, cursor_col)) = self.cursor_pos
            && cursor_row >= self.scroll_offset
            && cursor_row < self.scroll_offset.saturating_add(height)
        {
            let screen_row = cursor_row - self.scroll_offset;
            let y = area.y + screen_row as u16;

            if let Some(PageVisualRow::Content(row)) = self.rows.get(cursor_row)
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

pub(crate) struct CompactDetailRewrap {
    pub(crate) rows: Vec<PageVisualRow>,
    pub(crate) original_indices: Vec<usize>,
    pub(crate) adjusted_offset: usize,
    pub(crate) start: usize,
    pub(crate) range_end: usize,
}

pub(crate) fn rewrap_compact_detail_groups(
    rows: &[PageVisualRow],
    overrides: &std::collections::HashMap<BlockId, DurationOverride>,
    width: usize,
    scroll_offset: usize,
    viewport_height: usize,
    config: &VisualConfig,
) -> Option<CompactDetailRewrap> {
    let visible_end = scroll_offset
        .saturating_add(viewport_height)
        .min(rows.len());
    let visible_owners = rows[scroll_offset.min(rows.len())..visible_end]
        .iter()
        .filter_map(compact_detail_identity)
        .map(|(owner, _)| owner)
        .filter(|owner| overrides.contains_key(owner))
        .collect::<std::collections::HashSet<_>>();
    if visible_owners.is_empty() {
        return None;
    }
    let mut start = scroll_offset.min(rows.len());
    if let Some((owner, detail)) = rows.get(start).and_then(compact_detail_identity)
        && overrides.contains_key(&owner)
    {
        while start > 0
            && rows.get(start - 1).and_then(compact_detail_identity) == Some((owner, detail))
        {
            start -= 1;
        }
    }
    let visible_end = scroll_offset
        .saturating_add(viewport_height)
        .min(rows.len());
    let mut range_end = visible_end.saturating_add(viewport_height).min(rows.len());
    while range_end < rows.len()
        && range_end > start
        && same_compact_detail(rows.get(range_end - 1), rows.get(range_end))
    {
        range_end += 1;
    }
    let mut output = Vec::with_capacity(range_end.saturating_sub(start));
    let mut original_indices = Vec::with_capacity(range_end.saturating_sub(start));
    let mut index = start;
    let mut adjusted_offset = scroll_offset.saturating_sub(start);
    while index < range_end {
        let (owner, detail) = match &rows[index] {
            PageVisualRow::StyledBacklinksHeader {
                task_owner: Some(owner),
                compact_detail: Some(detail),
                ..
            } => (*owner, detail.clone()),
            _ => {
                output.push(rows[index].clone());
                original_indices.push(index);
                index += 1;
                continue;
            }
        };
        let mut group_end = index + 1;
        while group_end < rows.len()
            && matches!(&rows[group_end], PageVisualRow::StyledBacklinksHeader {
                task_owner: Some(next_owner), compact_detail: Some(next_detail),
                ..
            } if *next_owner == owner && next_detail == &detail)
        {
            group_end += 1;
        }
        let Some(replacement) = overrides
            .get(&owner)
            .filter(|_| visible_owners.contains(&owner))
        else {
            output.extend(rows[index..group_end].iter().cloned());
            original_indices.extend(index..group_end);
            index = group_end;
            continue;
        };
        let (first_text, first_style) = match &rows[index] {
            PageVisualRow::StyledBacklinksHeader { text, style, .. } => (text, *style),
            _ => unreachable!(),
        };
        let prefix_len = first_text.bytes().take_while(|byte| *byte == b' ').count();
        let mut full_spans = Vec::new();
        let mut detail_offset = 0;
        for row in &rows[index..group_end] {
            if let PageVisualRow::StyledBacklinksHeader { text, spans, .. } = row {
                let line = &text[prefix_len.min(text.len())..];
                full_spans.extend(
                    spans
                        .iter()
                        .filter(|span| span.end > prefix_len)
                        .map(|span| crate::ui::renderer::types::VisualSpan {
                            start: detail_offset + span.start.saturating_sub(prefix_len),
                            end: detail_offset + span.end.saturating_sub(prefix_len),
                            style: span.style,
                        }),
                );
                detail_offset += line.len();
            }
        }
        let Some((replace_start, replace_end)) =
            rows[index..group_end].iter().find_map(|row| match row {
                PageVisualRow::StyledBacklinksHeader {
                    compact_time_range: Some(range),
                    ..
                } => Some(*range),
                _ => None,
            })
        else {
            output.extend(rows[index..group_end].iter().cloned());
            original_indices.extend(index..group_end);
            index = group_end;
            continue;
        };
        let mut changed_detail = detail.clone();
        changed_detail.replace_range(replace_start..replace_end, &replacement.display);
        let delta = replacement.display.len() as isize - (replace_end - replace_start) as isize;
        let replacement_style = if replacement.warning {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(config.time_tracking.running_color)
        };
        let mut changed_spans = Vec::new();
        for mut span in full_spans {
            if span.start >= replace_end {
                span.start = span.start.saturating_add_signed(delta);
                span.end = span.end.saturating_add_signed(delta);
                changed_spans.push(span);
            } else if span.start < replace_start {
                span.end = replace_start;
                if span.start < span.end {
                    changed_spans.push(span);
                }
            }
        }
        let styled_start = if replacement.warning {
            replace_start
        } else {
            replace_start + usize::from(replacement.display.starts_with("> ")) * 2
        };
        let changed_time_range = (replace_start, replace_start + replacement.display.len());
        if styled_start < replace_start + replacement.display.len() {
            changed_spans.push(crate::ui::renderer::types::VisualSpan {
                start: styled_start,
                end: replace_start + replacement.display.len(),
                style: replacement_style,
            });
        }
        let wrapped = crate::ui::renderer::wrap_detail_with_spans(
            &changed_detail,
            &changed_spans,
            width.saturating_sub(prefix_len).max(1),
        );
        let replacement_rows_start = output.len();
        let mut wrapped_offset = 0;
        for (line, mut spans) in wrapped {
            let line_start = wrapped_offset;
            let line_end = line_start + line.len();
            let row_time_range = (replace_start < line_end
                && replace_start + replacement.display.len() > line_start)
                .then_some(changed_time_range);
            wrapped_offset = line_end;
            if changed_detail.as_bytes().get(wrapped_offset) == Some(&b'\n') {
                wrapped_offset += 1;
            }
            for span in &mut spans {
                span.start += prefix_len;
                span.end += prefix_len;
            }
            output.push(PageVisualRow::StyledBacklinksHeader {
                text: format!("{}{line}", " ".repeat(prefix_len)),
                style: first_style,
                spans,
                is_section_header: false,
                task_owner: Some(owner),
                compact_detail: Some(changed_detail.clone()),
                compact_time_range: row_time_range,
            });
            original_indices.push(index);
        }
        if group_end <= scroll_offset {
            adjusted_offset = adjusted_offset.saturating_add_signed(
                (output.len() - replacement_rows_start) as isize - (group_end - index) as isize,
            );
        } else if index < scroll_offset {
            adjusted_offset = replacement_rows_start
                + (scroll_offset - index).min(output.len() - replacement_rows_start - 1);
        }
        index = group_end;
    }
    let adjusted_offset = adjusted_offset.min(output.len().saturating_sub(1));
    Some(CompactDetailRewrap {
        rows: output,
        original_indices,
        adjusted_offset,
        start,
        range_end,
    })
}

fn same_compact_detail(left: Option<&PageVisualRow>, right: Option<&PageVisualRow>) -> bool {
    match (
        left.and_then(compact_detail_identity),
        right.and_then(compact_detail_identity),
    ) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

fn compact_detail_identity(row: &PageVisualRow) -> Option<(BlockId, &str)> {
    match row {
        PageVisualRow::StyledBacklinksHeader {
            task_owner: Some(owner),
            compact_detail: Some(detail),
            ..
        } => Some((*owner, detail)),
        _ => None,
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
