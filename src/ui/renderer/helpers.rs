// Public API for future features
#![allow(dead_code)]

// Helper functions for rendering

use crate::core::config::{BorderStyle, VisualConfig};
use crate::core::format::{DisplaySpan, Span, SpanStyle};
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext};
use crate::ui::renderer::CodeBlockRole;
use crate::ui::renderer::types::{ParentFocusConnector, QuoteRowKind, VisualRow, VisualSpan};
use crate::ui::text_width::{safe_cluster, terminal_safe_text_width};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::borrow::Cow;
use syntect::highlighting::{FontStyle, Style as SyntectStyle};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod code_block;
mod row_mapping;

fn replace_cell_style(style: Style) -> Style {
    Style::reset().patch(style)
}

/// Display width using terminal-safe symbols.
///
/// Sum of grapheme-cluster widths, equal to the columns the painting helpers
/// advance. Control characters are measured as a single-space placeholder.
pub(super) fn terminal_safe_display_width(text: &str) -> usize {
    terminal_safe_text_width(text)
}

/// Write a text segment with a single style to the buffer.
pub(super) fn write_segment(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    max_width: usize,
    text: &str,
    style: Style,
) -> u16 {
    let mut used_width = 0usize;
    for grapheme in text.graphemes(true) {
        let (safe, width) = safe_cluster(grapheme);
        if width == 0 {
            continue;
        }
        if used_width + width > max_width {
            break;
        }
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(&safe).set_style(replace_cell_style(style));
        }
        x = x.saturating_add(width as u16);
        used_width += width;
    }
    x
}

/// Write text with styled spans to the buffer.
pub(super) fn write_text_with_spans(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_width: usize,
    text: &str,
    spans: &[VisualSpan],
    base_style: Style,
) {
    write_text_with_spans_impl(
        buf,
        x,
        y,
        text,
        spans,
        StyledTextOptions {
            max_width,
            base_style,
        },
    );
}

/// Write text whose inline spans override matching base-style attributes.
pub(super) fn write_text_with_span_overrides(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_width: usize,
    text: &str,
    spans: &[VisualSpan],
    base_style: Style,
) {
    write_text_with_span_overrides_impl(
        buf,
        x,
        y,
        text,
        spans,
        StyledTextOptions {
            max_width,
            base_style,
        },
    );
}

#[derive(Clone, Copy)]
struct StyledTextOptions {
    max_width: usize,
    base_style: Style,
}

fn write_text_with_spans_impl(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    text: &str,
    spans: &[VisualSpan],
    options: StyledTextOptions,
) {
    let mut sorted_spans = spans.to_vec();
    // Apply broader spans before narrower ones at the same start so specific
    // spans can override style attributes where needed.
    sorted_spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));

    let mut used_width = 0usize;
    for (byte_offset, grapheme) in text.grapheme_indices(true) {
        let (safe, width) = safe_cluster(grapheme);
        if width == 0 {
            continue;
        }
        if used_width + width > options.max_width {
            break;
        }
        // A cluster takes the style of the spans covering its first byte.
        let mut style = options.base_style;
        for span in &sorted_spans {
            if byte_offset >= span.start && byte_offset < span.end {
                style = span.style.patch(style);
            }
        }

        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(&safe).set_style(replace_cell_style(style));
        }
        x = x.saturating_add(width as u16);
        used_width += width;
    }
}

fn write_text_with_span_overrides_impl(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    text: &str,
    spans: &[VisualSpan],
    options: StyledTextOptions,
) {
    let mut sorted_spans = spans.to_vec();
    sorted_spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));

    let mut used_width = 0usize;
    for (byte_offset, grapheme) in text.grapheme_indices(true) {
        let (safe, grapheme_width) = safe_cluster(grapheme);
        if grapheme_width == 0 {
            continue;
        }
        if used_width + grapheme_width > options.max_width {
            break;
        }

        let grapheme_end = byte_offset + grapheme.len();
        let mut style = options.base_style;
        for span in &sorted_spans {
            if byte_offset < span.end && grapheme_end > span.start {
                style = style.patch(span.style);
            }
        }

        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(&safe).set_style(replace_cell_style(style));
        }
        x = x.saturating_add(grapheme_width as u16);
        used_width += grapheme_width;
    }
}

/// Paint generated diagram rows one grapheme at a time so combining marks stay
/// in the same terminal cell as their base glyph.
pub(super) fn write_diagram_text(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    max_width: usize,
    text: &str,
    style: Style,
) {
    let mut used_width = 0usize;
    for grapheme in UnicodeSegmentation::graphemes(text, true) {
        if used_width >= max_width {
            break;
        }
        let (safe, width) = safe_cluster(grapheme);
        if width == 0 {
            continue;
        }
        if used_width + width > max_width {
            break;
        }
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(&safe).set_style(replace_cell_style(style));
        }
        x = x.saturating_add(width as u16);
        used_width += width;
    }
}

/// Convert a SpanStyle to a ratatui Style.
pub(super) fn span_style_to_style(span_style: &SpanStyle, config: &VisualConfig) -> Style {
    match span_style {
        SpanStyle::Plain => Style::default(),
        SpanStyle::Italic => Style::default().add_modifier(Modifier::ITALIC),
        SpanStyle::Bold => Style::default().add_modifier(Modifier::BOLD),
        SpanStyle::BoldItalic => Style::default().add_modifier(Modifier::BOLD | Modifier::ITALIC),
        SpanStyle::Code => {
            let mut style = Style::default();
            if let Some(bg) = config.inline_code.background_color {
                style = style.bg(bg);
            }
            if let Some(fg) = config.inline_code.foreground_color {
                style = style.fg(fg);
            }
            style
        }
        SpanStyle::Highlight => Style::default().bg(Color::Yellow).fg(Color::Black),
        SpanStyle::Tag => link_style_to_style(&config.tags),
        SpanStyle::PageLink => link_style_to_style(&config.links.page),
        SpanStyle::BlockRef => link_style_to_style(&config.links.block_ref),
        SpanStyle::ExternalLink | SpanStyle::VideoEmbed => {
            link_style_to_style(&config.links.external)
        }
        SpanStyle::Image => Style::default(),
        SpanStyle::Heading(level) => {
            // Get heading config for this level
            let heading_cfg = match level {
                1 => &config.heading.h1,
                2 => &config.heading.h2,
                3 => &config.heading.h3,
                4 => &config.heading.h4,
                _ => &config.heading.h4, // Fallback to H4 for invalid levels
            };

            // Build style from config
            let mut style = Style::default();

            // Apply color
            if let Some(fg) = heading_cfg.color.to_ratatui_color() {
                style = style.fg(fg);
            }

            // Apply bold
            if heading_cfg.bold {
                style = style.add_modifier(Modifier::BOLD);
            }

            // Apply italic
            if heading_cfg.italic {
                style = style.add_modifier(Modifier::ITALIC);
            }

            style
        }
    }
}

fn link_style_to_style<T>(link_style: &T) -> Style
where
    T: LinkStyleLike,
{
    let mut style = Style::default().fg(link_style.color());

    if link_style.bold() {
        style = style.add_modifier(Modifier::BOLD);
    }
    if link_style.italic() {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if link_style.underlined() {
        style = style.add_modifier(Modifier::UNDERLINED);
    }

    style
}

trait LinkStyleLike {
    fn color(&self) -> Color;
    fn bold(&self) -> bool;
    fn italic(&self) -> bool;
    fn underlined(&self) -> bool;
}

impl LinkStyleLike for crate::core::config::PageLinkStyleConfig {
    fn color(&self) -> Color {
        self.color
    }

    fn bold(&self) -> bool {
        self.bold
    }

    fn italic(&self) -> bool {
        self.italic
    }

    fn underlined(&self) -> bool {
        self.underlined
    }
}

impl LinkStyleLike for crate::core::config::BlockRefLinkStyleConfig {
    fn color(&self) -> Color {
        self.color
    }

    fn bold(&self) -> bool {
        self.bold
    }

    fn italic(&self) -> bool {
        self.italic
    }

    fn underlined(&self) -> bool {
        self.underlined
    }
}

impl LinkStyleLike for crate::core::config::ExternalLinkStyleConfig {
    fn color(&self) -> Color {
        self.color
    }

    fn bold(&self) -> bool {
        self.bold
    }

    fn italic(&self) -> bool {
        self.italic
    }

    fn underlined(&self) -> bool {
        self.underlined
    }
}

impl LinkStyleLike for crate::core::config::TagStyleConfig {
    fn color(&self) -> Color {
        self.color
    }

    fn bold(&self) -> bool {
        self.bold
    }

    fn italic(&self) -> bool {
        self.italic
    }

    fn underlined(&self) -> bool {
        self.underlined
    }
}

/// Clip format spans to a specific row range.
pub(super) fn clip_spans_to_row(
    spans: &[Span],
    row_start: usize,
    row_end: usize,
    _display: bool,
    config: &VisualConfig,
) -> Vec<(usize, usize, Style)> {
    let mut out = Vec::new();
    for span in spans {
        if span.end_byte <= row_start || span.start_byte >= row_end {
            continue;
        }
        let start = span.start_byte.max(row_start) - row_start;
        let end = span.end_byte.min(row_end) - row_start;
        if start < end {
            out.push((start, end, span_style_to_style(&span.style, config)));
        }
    }
    out
}

/// Clip display spans to a specific row range.
pub(super) fn clip_spans_to_row_display(
    spans: &[DisplaySpan],
    row_start: usize,
    row_end: usize,
    _display: bool,
    config: &VisualConfig,
) -> Vec<(usize, usize, Style)> {
    let mut out = Vec::new();
    for span in spans {
        if span.end <= row_start || span.start >= row_end {
            continue;
        }
        let start = span.start.max(row_start) - row_start;
        let end = span.end.min(row_end) - row_start;
        if start < end {
            out.push((start, end, span_style_to_style(&span.style, config)));
        }
    }
    out
}

/// Convert a syntect style to a ratatui Style (foreground + modifiers).
pub(super) fn syntect_style_to_ratatui(style: &SyntectStyle) -> Style {
    let mut out = Style::default();
    let fg = style.foreground;
    out = out.fg(Color::Rgb(fg.r, fg.g, fg.b));

    let mut mods = Modifier::empty();
    if style.font_style.contains(FontStyle::BOLD) {
        mods |= Modifier::BOLD;
    }
    if style.font_style.contains(FontStyle::ITALIC) {
        mods |= Modifier::ITALIC;
    }
    if style.font_style.contains(FontStyle::UNDERLINE) {
        mods |= Modifier::UNDERLINED;
    }
    if !mods.is_empty() {
        out = out.add_modifier(mods);
    }
    out
}

/// Generic scroll calculation for viewport widgets.
///
/// Implements symmetric top/bottom guard behavior:
/// - Top guard: scroll when cursor enters top scrolloff band
/// - Bottom guard: scroll when cursor enters bottom scrolloff band
///
/// # Parameters
/// - `cursor_row`: Current cursor row index (None if no cursor)
/// - `scroll_offset`: Current scroll offset (first visible row)
/// - `row_count`: Total number of rows in the viewport
/// - `available_height`: Height of the viewport in screen rows
/// - `config`: Visual configuration (for scrolloff values)
///
/// # Returns
/// New scroll offset (may be unchanged if cursor is within visible area)
pub(super) fn scroll_to_cursor_generic(
    cursor_row: Option<usize>,
    scroll_offset: usize,
    row_count: usize,
    available_height: usize,
    config: &VisualConfig,
) -> usize {
    row_mapping::scroll_to_cursor_generic(
        cursor_row,
        scroll_offset,
        row_count,
        available_height,
        config,
    )
}

/// Map screen coordinates to visual row index.
///
/// Converts a screen row coordinate (from a mouse event) to a visual row index,
/// accounting for viewport area offset and scroll offset.
///
/// # Parameters
/// - `screen_row`: Screen row coordinate from mouse event (terminal coordinates)
/// - `viewport_area`: The viewport area (content area, excluding status bar/headers)
/// - `scroll_offset`: Current scroll offset (first visible row)
/// - `row_count`: Total number of visual rows available
///
/// # Returns
/// - `Some(visual_row_index)` if the screen row is within the viewport and valid
/// - `None` if the screen row is outside the viewport or out of bounds
///
/// # Algorithm
/// 1. Check if screen_row is within viewport area (viewport_area.y to viewport_area.y + viewport_area.height)
/// 2. Adjust for viewport area offset: viewport_row = screen_row - viewport_area.y
/// 3. Adjust for scroll: visual_row_index = viewport_row + scroll_offset
/// 4. Bounds check: visual_row_index < row_count
pub fn screen_to_visual_row(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    row_count: usize,
) -> Option<usize> {
    row_mapping::screen_to_visual_row(screen_row, viewport_area, scroll_offset, row_count)
}

/// Map visual column to character offset within a visual row's text.
///
/// Converts a visual column (screen coordinate) to a character offset in the visual row's text,
/// accounting for indent, bullet, and code block decorations.
///
/// # Parameters
/// - `visual_col`: Visual column coordinate (relative to viewport area, 0-based)
/// - `depth`: Nesting depth of the block
/// - `line_index`: Line index within the block (0 = first line)
/// - `code_block_role`: Optional code block role (Header, Content, Footer)
/// - `code_line_number`: Optional line number (for code block content)
/// - `code_total_lines`: Total lines in code block (for line number width calculation)
/// - `config`: Visual configuration
///
/// # Returns
/// Character offset within the visual row's text (clamped to valid range).
/// Returns 0 if click is on indent/bullet/decorations (left of text content).
///
/// # Algorithm
/// 1. Subtract indent width: `depth * indent_width`
/// 2. Subtract bullet prefix width (uses configured bullet width)
/// 3. Subtract code block decorations (line numbers, language labels, borders)
/// 4. Clamp to [0, text.len()] range
///
/// # Note
/// This function does NOT handle wrapping - it only maps within a single visual row.
/// For wrapped lines, the caller must accumulate offsets from previous visual lines.
#[allow(clippy::too_many_arguments)] // Delegates to row_mapping which needs all params for code block mapping
pub(super) fn visual_column_to_char_offset(
    visual_col: u16,
    depth: usize,
    _line_index: usize,
    bullet_prefix: &str,
    code_block_role: Option<CodeBlockRole>,
    code_line_number: Option<usize>,
    code_total_lines: Option<usize>,
    config: &VisualConfig,
) -> usize {
    row_mapping::visual_column_to_char_offset(
        visual_col,
        depth,
        _line_index,
        bullet_prefix,
        code_block_role,
        code_line_number,
        code_total_lines,
        config,
    )
}

/// Map screen coordinates to PageVisualRow index.
///
/// Converts a screen row coordinate (from a mouse event) to an index in the PageVisualRow array,
/// accounting for viewport area offset and scroll offset. This correctly handles page header rows.
///
/// # Parameters
/// - `screen_row`: Screen row coordinate from mouse event (terminal coordinates)
/// - `viewport_area`: The viewport area (content area, excluding status bar/headers)
/// - `scroll_offset`: Current scroll offset (first visible row)
/// - `page_rows`: Array of PageVisualRow (includes headers and content)
///
/// # Returns
/// - `Some(page_row_index)` if the screen row is within the viewport and valid
/// - `None` if the screen row is outside the viewport or out of bounds
pub fn screen_to_page_visual_row_index(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    page_rows: &[super::PageVisualRow],
) -> Option<usize> {
    row_mapping::screen_to_page_visual_row_index(
        screen_row,
        viewport_area,
        scroll_offset,
        page_rows,
    )
}

/// Map screen coordinates to StreamVisualRow index.
///
/// Converts a screen row coordinate (from a mouse event) to an index in the StreamVisualRow array,
/// accounting for viewport area offset and scroll offset. This correctly handles date header rows.
///
/// # Parameters
/// - `screen_row`: Screen row coordinate from mouse event (terminal coordinates)
/// - `viewport_area`: The viewport area (content area, excluding status bar/headers)
/// - `scroll_offset`: Current scroll offset (first visible row)
/// - `stream_rows`: Array of StreamVisualRow (includes headers and content)
///
/// # Returns
/// - `Some(stream_row_index)` if the screen row is within the viewport and valid
/// - `None` if the screen row is outside the viewport or out of bounds
pub fn screen_to_stream_visual_row_index(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    stream_rows: &[super::StreamVisualRow],
) -> Option<usize> {
    row_mapping::screen_to_stream_visual_row_index(
        screen_row,
        viewport_area,
        scroll_offset,
        stream_rows,
    )
}

/// Map visual row index and column to document position (block_id, line_index, char_offset_in_line).
///
/// Converts a visual row index and column to a document position, accounting for
/// indent, bullet, code block decorations, and wrapping.
///
/// # Parameters
/// - `visual_row_index`: Index into the rows array
/// - `visual_col`: Visual column coordinate (relative to viewport area, 0-based)
/// - `rows`: Array of visual rows
/// - `config`: Visual configuration
///
/// # Returns
/// `Some((block_id, line_index, char_offset_in_line))` if the visual row is a content row, where:
/// - `block_id`: The block ID of the clicked row
/// - `line_index`: The visual line index within the block (0 for first line, 1+ for wrapped lines)
/// - `char_offset_in_line`: Character offset within the visual row's text (NOT absolute block offset)
///
/// Returns `None` if:
/// - Visual row index is out of bounds
/// - Visual row is not a content row (spacing, error placeholder)
///
/// # Note
/// The returned `char_offset_in_line` is relative to the visual row's text, not the absolute
/// block text. For wrapped lines, this is the offset within that specific wrapped line.
/// The caller must use WrapCache::visual_pos_to_byte_offset(line_index, char_offset_in_line)
/// to convert this to an absolute byte offset in the block.
///
/// # Edge Cases
/// - Click on indent/bullet/decorations: Returns offset 0
/// - Click right of text: Returns offset clamped to text length
/// - Empty blocks: Returns offset 0
pub fn visual_row_to_document_position(
    visual_row_index: usize,
    visual_col: u16,
    rows: &[VisualRow],
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    row_mapping::visual_row_to_document_position(visual_row_index, visual_col, rows, config)
}

/// Map PageVisualRow and column to document position (block_id, line_index, char_offset_in_line).
///
/// Extracts document position from a PageVisualRow, accounting for indent, bullet,
/// code block decorations, and wrapping.
///
/// # Parameters
/// - `page_row`: The PageVisualRow to map
/// - `visual_col`: Visual column coordinate (relative to viewport area, 0-based)
/// - `config`: Visual configuration
///
/// # Returns
/// `Some((block_id, line_index, char_offset_in_line))` if the row is a content row, where:
/// - `block_id`: The block ID of the clicked row
/// - `line_index`: The visual line index within the block (0 for first line, 1+ for wrapped lines)
/// - `char_offset_in_line`: Character offset within this visual line (NOT absolute block offset)
///
/// Returns `None` for page header rows.
pub fn page_visual_row_to_document_position(
    page_row: &super::PageVisualRow,
    visual_col: u16,
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    row_mapping::page_visual_row_to_document_position(page_row, visual_col, config)
}

/// Map StreamVisualRow and column to document position (block_id, line_index, char_offset_in_line).
///
/// Extracts document position from a StreamVisualRow, accounting for indent, bullet,
/// code block decorations, and wrapping.
///
/// # Parameters
/// - `stream_row`: The StreamVisualRow to map
/// - `visual_col`: Visual column coordinate (relative to viewport area, 0-based)
/// - `config`: Visual configuration
///
/// # Returns
/// `Some((block_id, line_index, char_offset_in_line))` if the row is a content row, where:
/// - `block_id`: The block ID of the clicked row
/// - `line_index`: The visual line index within the block (0 for first line, 1+ for wrapped lines)
/// - `char_offset_in_line`: Character offset within this visual line (NOT absolute block offset)
///
/// Returns `None` for date header rows.
pub fn stream_visual_row_to_document_position(
    stream_row: &super::StreamVisualRow,
    visual_col: u16,
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    row_mapping::stream_visual_row_to_document_position(stream_row, visual_col, config)
}

/// Determine the stream cursor context for a content row.
///
/// Returns `None` for non-content rows or out-of-bounds indices.
pub fn stream_visual_row_context(
    stream_row_index: usize,
    stream_rows: &[super::StreamVisualRow],
) -> Option<StreamCursorContext> {
    row_mapping::stream_visual_row_context(stream_row_index, stream_rows)
}

pub fn page_visual_row_context(
    page_row_index: usize,
    page_rows: &[super::PageVisualRow],
) -> Option<SinglePageCursorContext> {
    row_mapping::page_visual_row_context(page_row_index, page_rows)
}
pub(super) fn get_border_chars(style: BorderStyle) -> (char, char, char, char, char, char) {
    code_block::get_border_chars(style)
}

pub(super) fn get_border_style(config: &VisualConfig) -> Style {
    code_block::get_border_style(config)
}

pub(super) fn calculate_indent_and_bullet(
    depth: usize,
    line_index: usize,
    bullet_prefix: &str,
    config: &VisualConfig,
) -> (String, String, usize) {
    code_block::calculate_indent_and_bullet(depth, line_index, bullet_prefix, config)
}

pub(super) fn calculate_row_base_style(
    selected: bool,
    code_block_role: Option<CodeBlockRole>,
    config: &VisualConfig,
) -> Style {
    code_block::calculate_row_base_style(selected, code_block_role, config)
}

pub(super) fn should_confine_code_block_background(
    code_block_role: Option<CodeBlockRole>,
    config: &VisualConfig,
) -> bool {
    code_block::should_confine_code_block_background(code_block_role, config)
}

pub(super) fn fill_code_block_inner_background(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: usize,
    style: Style,
) {
    code_block::fill_code_block_inner_background(buf, x, y, width, style)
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
    code_block::render_code_block_header(
        buf,
        x,
        y,
        remaining_width,
        language,
        border_chars,
        border_style,
        show_language_label,
    )
}

pub(super) fn render_callout_header(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    remaining_width: usize,
    label: Option<&str>,
    border_chars: (char, char, char, char, char, char),
    border_style: Style,
) {
    code_block::render_callout_header(
        buf,
        x,
        y,
        remaining_width,
        label,
        border_chars,
        border_style,
    )
}

pub(super) fn render_code_block_footer(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    remaining_width: usize,
    border_chars: (char, char, char, char, char, char),
    border_style: Style,
) -> bool {
    code_block::render_code_block_footer(buf, x, y, remaining_width, border_chars, border_style)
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
    code_block::render_line_numbers(
        buf,
        x,
        y,
        available_width,
        line_number,
        total_lines,
        row_base_style,
    )
}

pub(super) fn render_language_label(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    available_width: usize,
    language: &str,
) -> (u16, usize) {
    code_block::render_language_label(buf, x, y, available_width, language)
}

pub(super) fn apply_parent_focus_connector(
    indent: &mut String,
    prefix: &mut String,
    connectors: &[ParentFocusConnector],
    depth: usize,
    config: &VisualConfig,
) {
    code_block::apply_parent_focus_connector(indent, prefix, connectors, depth, config)
}

pub(super) fn paint_parent_focus_connector(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    connectors: &[ParentFocusConnector],
    depth: usize,
    config: &VisualConfig,
    base_style: Style,
) {
    code_block::paint_parent_focus_connector(buf, x, y, connectors, depth, config, base_style)
}

pub(super) fn calculate_cursor_x_position(
    cursor_col: usize,
    row: &VisualRow,
    config: &VisualConfig,
) -> Option<usize> {
    code_block::calculate_cursor_x_position(cursor_col, row, config)
}

/// Glyph of the bar of a bar-style callout block.
const CALLOUT_BAR: char = '▎';

/// Bar segment of a bar-style callout row and its style: the bar glyph in the
/// callout colour plus the gap that separates bullet and text. It follows the
/// bullet column on every row. `None` for other rows and framed callouts.
pub(super) fn callout_bar_segment(
    row: &VisualRow,
    config: &VisualConfig,
    base_style: Style,
) -> Option<(String, Style)> {
    let QuoteRowKind::Callout(kind) = row.quote_kind else {
        return None;
    };
    if row.callout_frame_kind().is_some() {
        return None;
    }
    let gap = crate::core::config::callout_bar_gap(&config.standard_bullet);
    Some((
        format!("{CALLOUT_BAR}{gap}"),
        base_style.fg(config.callouts.get(kind).color),
    ))
}

/// Display width of the bar segment of `row`; `0` without a bar.
pub(super) fn callout_bar_width_of(row: &VisualRow, config: &VisualConfig) -> usize {
    callout_bar_segment(row, config, Style::default())
        .map_or(0, |(segment, _)| UnicodeWidthStr::width(segment.as_str()))
}

/// Write the bar segment of `row` at `x` (when it has one) and return the next
/// column and the segment's display width.
pub(super) fn write_callout_bar(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: usize,
    row: &VisualRow,
    config: &VisualConfig,
    base_style: Style,
) -> (u16, usize) {
    match callout_bar_segment(row, config, base_style) {
        Some((segment, style)) => {
            let segment_width = UnicodeWidthStr::width(segment.as_str());
            (
                write_segment(buf, x, y, width, &segment, style),
                segment_width,
            )
        }
        None => (x, 0),
    }
}

/// Write the text of a content row. Callout rows lay their inline spans over
/// the callout text style, so link, tag and emphasis styles stay visible.
#[allow(clippy::too_many_arguments)]
pub(super) fn write_row_text(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_width: usize,
    text: &str,
    spans: &[VisualSpan],
    row: &VisualRow,
    base_style: Style,
    config: &VisualConfig,
) {
    match row.quote_kind {
        QuoteRowKind::Callout(kind) => {
            let text_style = match config.callouts.get(kind).text_color {
                Some(color) => base_style.fg(color),
                None => base_style,
            };
            write_text_with_span_overrides(buf, x, y, max_width, text, spans, text_style);
        }
        _ => write_text_with_spans(buf, x, y, max_width, text, spans, base_style),
    }
}

pub(super) fn quote_base_style(row: &VisualRow, base_style: Style) -> Style {
    match row.quote_kind {
        QuoteRowKind::None | QuoteRowKind::Callout(_) => base_style,
        QuoteRowKind::Quote => base_style.add_modifier(Modifier::DIM),
        QuoteRowKind::Attribution => base_style.add_modifier(Modifier::ITALIC),
    }
}

pub(super) fn apply_quote_accent(indent: &mut String, prefix: &mut String, row: &VisualRow) {
    let _ = (indent, prefix, row);
}

pub(super) fn apply_quote_prefix_padding(prefix: &mut String, row: &VisualRow) -> usize {
    if row.quote_kind == QuoteRowKind::Attribution {
        prefix.push_str("     ");
        5
    } else {
        0
    }
}

pub(super) fn quote_row_text_and_spans(row: &VisualRow) -> (Cow<'static, str>, Vec<VisualSpan>) {
    match row.quote_kind {
        QuoteRowKind::None | QuoteRowKind::Callout(_) => (row.text.clone(), row.spans.clone()),
        QuoteRowKind::Quote => {
            if row.line_index == 0 && row.text.starts_with("> ") {
                let text = format!("│{}", &row.text[2..]);
                let spans = adjust_prefix_replacement_spans(&row.spans, 2, "│".len());
                (Cow::Owned(text), spans)
            } else {
                let text = format!("│{}", row.text);
                let spans = adjust_prefix_replacement_spans(&row.spans, 0, "│".len());
                (Cow::Owned(text), spans)
            }
        }
        QuoteRowKind::Attribution => {
            if row.line_index == 0 && row.text.starts_with("-- ") {
                let text = format!("— {}", &row.text[3..]);
                let spans = adjust_prefix_replacement_spans(&row.spans, 3, "— ".len());
                (Cow::Owned(text), spans)
            } else {
                (row.text.clone(), row.spans.clone())
            }
        }
    }
}

fn adjust_prefix_replacement_spans(
    spans: &[VisualSpan],
    removed_prefix_len: usize,
    inserted_prefix_len: usize,
) -> Vec<VisualSpan> {
    let mut adjusted = Vec::new();

    for span in spans {
        if span.end <= removed_prefix_len {
            continue;
        }

        let start = if span.start < removed_prefix_len {
            inserted_prefix_len
        } else {
            span.start - removed_prefix_len + inserted_prefix_len
        };
        let end = if span.end <= removed_prefix_len {
            inserted_prefix_len
        } else {
            span.end - removed_prefix_len + inserted_prefix_len
        };

        if start < end {
            adjusted.push(VisualSpan {
                start,
                end,
                style: span.style,
            });
        }
    }

    adjusted
}

pub(super) fn render_cursor_at(buf: &mut Buffer, x: u16, y: u16, config: &VisualConfig) {
    code_block::render_cursor_at(buf, x, y, config)
}

#[cfg(test)]
mod tests;
