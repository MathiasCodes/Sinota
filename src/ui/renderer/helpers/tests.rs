use super::*;
use crate::ui::renderer::types::VisualRowKind;
use unicode_width::UnicodeWidthStr;

#[test]
fn test_write_segment_sanitizes_tab_character() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    write_segment(&mut buf, 0, 0, 8, "A\tB", Style::default());

    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "A");
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), " ");
    assert_eq!(buf.cell((2, 0)).unwrap().symbol(), "B");
}

#[test]
fn test_write_text_with_spans_sanitizes_escape_character() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    write_text_with_spans(&mut buf, 0, 0, 8, "X\u{001b}Y", &[], Style::default());

    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "X");
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), " ");
    assert_eq!(buf.cell((2, 0)).unwrap().symbol(), "Y");
}

#[test]
fn test_terminal_safe_display_width_counts_control_as_single_cell() {
    assert_eq!(terminal_safe_display_width("AB"), 2);
    assert_eq!(terminal_safe_display_width("A\tB"), 3);
    assert_eq!(terminal_safe_display_width("X\u{001b}Y"), 3);
}

#[test]
fn test_write_segment_control_chars_respect_width_budget() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    write_segment(&mut buf, 0, 0, 2, "A\tB", Style::default());

    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "A");
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), " ");
    assert_eq!(buf.cell((2, 0)).unwrap().symbol(), " ");
}

#[test]
fn test_get_border_chars_single() {
    let chars = get_border_chars(BorderStyle::Single);
    assert_eq!(chars, ('┌', '┐', '└', '┘', '─', '│'));
}

#[test]
fn test_get_border_chars_double() {
    let chars = get_border_chars(BorderStyle::Double);
    assert_eq!(chars, ('╔', '╗', '╚', '╝', '═', '║'));
}

#[test]
fn test_get_border_chars_rounded() {
    let chars = get_border_chars(BorderStyle::Rounded);
    assert_eq!(chars, ('╭', '╮', '╰', '╯', '─', '│'));
}

#[test]
fn test_get_border_chars_none() {
    let chars = get_border_chars(BorderStyle::None);
    assert_eq!(chars, (' ', ' ', ' ', ' ', ' ', ' '));
}

#[test]
fn test_get_border_style_default() {
    let config = VisualConfig::default();
    let style = get_border_style(&config);
    // Default border color should be DarkGray (since config.code_block.border_color is None by default)
    assert_eq!(style.fg, Some(Color::DarkGray));
}

#[test]
fn test_get_border_style_custom_color() {
    let mut config = VisualConfig::default();
    config.code_block.border_color = Some(Color::Red);
    let style = get_border_style(&config);
    assert_eq!(style.fg, Some(Color::Red));
}

#[test]
fn test_calculate_indent_and_bullet_first_line() {
    let config = VisualConfig::default();
    let (indent, bullet, total_width) =
        calculate_indent_and_bullet(1, 0, &config.standard_bullet, &config);
    assert_eq!(indent.as_str(), "  "); // 1 * 2 = 2 spaces (default indent_width is 2)
    assert_eq!(bullet, config.standard_bullet);
    assert_eq!(total_width, 4); // 2 + 2 (bullet width)
}

#[test]
fn test_calculate_indent_and_bullet_continuation_line() {
    let config = VisualConfig::default();
    let (indent, bullet, total_width) =
        calculate_indent_and_bullet(1, 1, &config.standard_bullet, &config);
    assert_eq!(indent.as_str(), "  "); // 1 * 2 = 2 spaces (default indent_width is 2)
    assert_eq!(bullet, "  ");
    assert_eq!(total_width, 4); // 2 + 2
}

#[test]
fn test_calculate_indent_and_bullet_zero_depth() {
    let config = VisualConfig::default();
    let (indent, bullet, total_width) =
        calculate_indent_and_bullet(0, 0, &config.standard_bullet, &config);
    assert_eq!(indent, "");
    assert_eq!(bullet, config.standard_bullet);
    assert_eq!(total_width, 2); // 0 + 2 (bullet display width)
}

#[test]
fn test_calculate_row_base_style_selected() {
    let config = VisualConfig::default();
    let style = calculate_row_base_style(true, None, &config);
    assert_eq!(style.bg, Some(config.selection_bg));
}

#[test]
fn test_calculate_row_base_style_code_block_with_bg() {
    let mut config = VisualConfig::default();
    config.code_block.background_color = Some(Color::DarkGray);
    let style = calculate_row_base_style(false, Some(CodeBlockRole::Content), &config);
    assert_eq!(style.bg, Some(Color::DarkGray));
}

#[test]
fn test_calculate_row_base_style_code_block_no_bg() {
    let config = VisualConfig::default();
    let style = calculate_row_base_style(false, Some(CodeBlockRole::Content), &config);
    assert_eq!(style.bg, Some(Color::Reset));
}

#[test]
fn test_calculate_row_base_style_normal() {
    let config = VisualConfig::default();
    let style = calculate_row_base_style(false, None, &config);
    assert_eq!(style, Style::default());
}

#[test]
fn test_calculate_row_base_style_uses_global_text_color() {
    let config = VisualConfig {
        text_color: Some(Color::LightGreen),
        ..VisualConfig::default()
    };

    let style = calculate_row_base_style(false, None, &config);
    assert_eq!(style.fg, Some(Color::LightGreen));
}

#[test]
fn test_span_style_to_style_uses_default_link_styles() {
    let config = VisualConfig::default();

    let tag = span_style_to_style(&SpanStyle::Tag, &config);
    assert_eq!(tag.fg, Some(Color::LightBlue));
    assert!(tag.add_modifier.contains(Modifier::BOLD));
    assert!(!tag.add_modifier.contains(Modifier::ITALIC));
    assert!(!tag.add_modifier.contains(Modifier::UNDERLINED));

    let page = span_style_to_style(&SpanStyle::PageLink, &config);
    assert_eq!(page.fg, Some(Color::Blue));
    assert!(!page.add_modifier.contains(Modifier::BOLD));
    assert!(!page.add_modifier.contains(Modifier::ITALIC));
    assert!(!page.add_modifier.contains(Modifier::UNDERLINED));

    let block_ref = span_style_to_style(&SpanStyle::BlockRef, &config);
    assert_eq!(block_ref.fg, Some(Color::Magenta));
    assert!(block_ref.add_modifier.contains(Modifier::ITALIC));
    assert!(!block_ref.add_modifier.contains(Modifier::BOLD));
    assert!(!block_ref.add_modifier.contains(Modifier::UNDERLINED));

    let http = span_style_to_style(&SpanStyle::ExternalLink, &config);
    assert_eq!(http.fg, Some(Color::Blue));
    assert!(http.add_modifier.contains(Modifier::UNDERLINED));
    assert!(!http.add_modifier.contains(Modifier::BOLD));
    assert!(!http.add_modifier.contains(Modifier::ITALIC));
}

#[test]
fn test_span_style_to_style_uses_custom_link_styles() {
    let mut config = VisualConfig::default();
    config.tags.color = Color::Rgb(15, 25, 35);
    config.tags.bold = false;
    config.tags.italic = true;
    config.tags.underlined = true;
    config.links.page.color = Color::Rgb(10, 20, 30);
    config.links.page.bold = true;
    config.links.block_ref.color = Color::Rgb(40, 50, 60);
    config.links.block_ref.italic = false;
    config.links.block_ref.underlined = true;
    config.links.external.color = Color::Rgb(70, 80, 90);
    config.links.external.bold = true;
    config.links.external.underlined = false;

    let tag = span_style_to_style(&SpanStyle::Tag, &config);
    assert_eq!(tag.fg, Some(Color::Rgb(15, 25, 35)));
    assert!(!tag.add_modifier.contains(Modifier::BOLD));
    assert!(tag.add_modifier.contains(Modifier::ITALIC));
    assert!(tag.add_modifier.contains(Modifier::UNDERLINED));

    let page = span_style_to_style(&SpanStyle::PageLink, &config);
    assert_eq!(page.fg, Some(Color::Rgb(10, 20, 30)));
    assert!(page.add_modifier.contains(Modifier::BOLD));

    let block_ref = span_style_to_style(&SpanStyle::BlockRef, &config);
    assert_eq!(block_ref.fg, Some(Color::Rgb(40, 50, 60)));
    assert!(!block_ref.add_modifier.contains(Modifier::ITALIC));
    assert!(block_ref.add_modifier.contains(Modifier::UNDERLINED));

    let http = span_style_to_style(&SpanStyle::ExternalLink, &config);
    assert_eq!(http.fg, Some(Color::Rgb(70, 80, 90)));
    assert!(http.add_modifier.contains(Modifier::BOLD));
    assert!(!http.add_modifier.contains(Modifier::UNDERLINED));
}

#[test]
fn test_render_code_block_header_no_label() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
    let border_chars = get_border_chars(BorderStyle::Single);
    let border_style = Style::default().fg(Color::DarkGray);

    let result =
        render_code_block_header(&mut buf, 0, 0, 20, None, border_chars, border_style, false);

    assert!(result);
    // Verify border characters are present
    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "┌");
    assert_eq!(buf.cell((19, 0)).unwrap().symbol(), "┐");
}

#[test]
fn test_render_code_block_header_with_label() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
    let border_chars = get_border_chars(BorderStyle::Single);
    let border_style = Style::default().fg(Color::DarkGray);

    let result = render_code_block_header(
        &mut buf,
        0,
        0,
        30,
        Some("rust"),
        border_chars,
        border_style,
        true,
    );

    assert!(result);
    // Verify label is present in the border
    let content: String = (0..30)
        .map(|x| buf.cell((x, 0)).unwrap().symbol())
        .collect();
    assert!(content.contains("[rust]"));

    // Debug: Print the actual content
    eprintln!("Border content (30 chars): '{}'", content);
    eprintln!(
        "First char: '{}', Last char: '{}'",
        buf.cell((0, 0)).unwrap().symbol(),
        buf.cell((29, 0)).unwrap().symbol()
    );
}

#[test]
fn test_render_code_block_header_skips_label_when_width_too_narrow() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 16, 1));
    let border_chars = get_border_chars(BorderStyle::Single);
    let border_style = Style::default().fg(Color::DarkGray);

    let result = render_code_block_header(
        &mut buf,
        0,
        0,
        8,
        Some("rust"),
        border_chars,
        border_style,
        true,
    );

    assert!(result);
    let content: String = (0..8).map(|x| buf.cell((x, 0)).unwrap().symbol()).collect();
    assert!(!content.contains("[rust]"));
}

#[test]
fn test_render_code_block_footer() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
    let border_chars = get_border_chars(BorderStyle::Single);
    let border_style = Style::default().fg(Color::DarkGray);

    let result = render_code_block_footer(&mut buf, 0, 0, 20, border_chars, border_style);

    assert!(result);
    // Verify border characters are present
    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "└");
    assert_eq!(buf.cell((19, 0)).unwrap().symbol(), "┘");
}

#[test]
fn test_render_line_numbers_with_number() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
    let row_base_style = Style::default();

    let (new_x, new_width) = render_line_numbers(&mut buf, 0, 0, 80, Some(42), 100, row_base_style);

    // Verify line number is rendered
    let content: String = (0..10)
        .map(|x| buf.cell((x, 0)).unwrap().symbol())
        .collect();
    assert!(content.contains("42"));
    assert!(content.contains("│"));

    // Verify x position and width are updated
    assert!(new_x > 0);
    assert!(new_width < 80);
}

#[test]
fn test_render_line_numbers_wrapped_line() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
    let row_base_style = Style::default();

    let (new_x, new_width) = render_line_numbers(
        &mut buf,
        0,
        0,
        80,
        None, // No line number for wrapped continuation
        100,
        row_base_style,
    );

    // Verify separator is still present but no number
    let content: String = (0..10)
        .map(|x| buf.cell((x, 0)).unwrap().symbol())
        .collect();
    assert!(content.contains("│"));

    // Verify x position and width are updated
    assert!(new_x > 0);
    assert!(new_width < 80);
}

#[test]
fn test_render_language_label() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));

    let (new_x, new_width) = render_language_label(&mut buf, 0, 0, 80, "python");

    // Verify label is rendered
    let content: String = (0..15)
        .map(|x| buf.cell((x, 0)).unwrap().symbol())
        .collect();
    assert!(content.contains("[python]"));

    // Verify x position and width are updated
    assert!(new_x > 0);
    assert!(new_width < 80);
}

#[test]
fn test_calculate_cursor_x_position_content_row_first_line() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let row = VisualRow {
        block_id: BlockId::new(),
        line_index: 0,
        text: Cow::Borrowed("test"),
        depth: 1,
        spans: vec![],
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let cursor_x = calculate_cursor_x_position(5, &row, &config);
    // depth=1 -> indent_width=2, line_index=0 -> bullet_prefix=2, cursor_col=5
    // Expected: 2 + 2 + 5 = 9
    assert_eq!(cursor_x, Some(9));
}

#[test]
fn test_calculate_cursor_x_position_content_row_continuation_line() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let row = VisualRow {
        block_id: BlockId::new(),
        line_index: 1,
        text: Cow::Borrowed("test"),
        depth: 2,
        spans: vec![],
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let cursor_x = calculate_cursor_x_position(3, &row, &config);
    // depth=2 -> indent_width=4, line_index=1 -> prefix_width=2, cursor_col=3
    // Expected: 4 + 2 + 3 = 9
    assert_eq!(cursor_x, Some(9));
}

#[test]
fn test_calculate_cursor_x_position_spacing_row() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let row = VisualRow {
        block_id: BlockId::new(),
        line_index: 0,
        text: Cow::Borrowed(""),
        depth: 0,
        spans: vec![],
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Spacing,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let cursor_x = calculate_cursor_x_position(0, &row, &config);
    // Spacing rows should return None
    assert_eq!(cursor_x, None);
}

#[test]
fn test_calculate_cursor_x_position_zero_depth() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let row = VisualRow {
        block_id: BlockId::new(),
        line_index: 0,
        text: Cow::Borrowed("test"),
        depth: 0,
        spans: vec![],
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let cursor_x = calculate_cursor_x_position(10, &row, &config);
    // depth=0 -> indent_width=0, line_index=0 -> bullet_prefix=2, cursor_col=10
    // Expected: 0 + 2 + 10 = 12
    assert_eq!(cursor_x, Some(12));
}

#[test]
fn test_render_cursor_at() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 10));
    let config = VisualConfig {
        text_color: Some(Color::LightGreen),
        ..VisualConfig::default()
    };

    render_cursor_at(&mut buf, 5, 3, &config);

    // Verify cursor style is applied
    let cell = &buf[(5, 3)];
    assert_eq!(cell.bg, Color::LightGreen);
    assert_eq!(cell.fg, Color::Black);
}

#[test]
fn test_render_cursor_at_out_of_bounds() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 10));
    let config = VisualConfig::default();

    // Should not panic when rendering out of bounds
    render_cursor_at(&mut buf, 100, 100, &config);
}

#[test]
fn test_screen_to_visual_row_basic() {
    use ratatui::layout::Rect;

    // Viewport area: x=0, y=1 (status bar at y=0), width=80, height=20
    let viewport_area = Rect::new(0, 1, 80, 20);
    let scroll_offset = 0;
    let row_count = 50;

    // Click on first visible row (screen_row=1, viewport_area.y=1)
    let result = screen_to_visual_row(1, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(0));

    // Click on second visible row (screen_row=2)
    let result = screen_to_visual_row(2, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(1));

    // Click on last visible row (screen_row=20, viewport_area.y=1, height=20)
    let result = screen_to_visual_row(20, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(19));
}

#[test]
fn test_screen_to_visual_row_with_scroll() {
    use ratatui::layout::Rect;

    let viewport_area = Rect::new(0, 1, 80, 20);
    let scroll_offset = 10;
    let row_count = 50;

    // Click on first visible row (screen_row=1) with scroll_offset=10
    let result = screen_to_visual_row(1, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(10));

    // Click on second visible row (screen_row=2) with scroll_offset=10
    let result = screen_to_visual_row(2, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(11));

    // Click on last visible row (screen_row=20) with scroll_offset=10
    let result = screen_to_visual_row(20, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(29));
}

#[test]
fn test_screen_to_visual_row_out_of_bounds() {
    use ratatui::layout::Rect;

    let viewport_area = Rect::new(0, 1, 80, 20);
    let scroll_offset = 0;
    let row_count = 50;

    // Click above viewport (screen_row=0, viewport_area.y=1)
    let result = screen_to_visual_row(0, viewport_area, scroll_offset, row_count);
    assert_eq!(result, None);

    // Click below viewport (screen_row=21, viewport_area.y=1, height=20)
    let result = screen_to_visual_row(21, viewport_area, scroll_offset, row_count);
    assert_eq!(result, None);

    // Click far below viewport
    let result = screen_to_visual_row(100, viewport_area, scroll_offset, row_count);
    assert_eq!(result, None);
}

#[test]
fn test_screen_to_visual_row_exceeds_row_count() {
    use ratatui::layout::Rect;

    let viewport_area = Rect::new(0, 1, 80, 20);
    let scroll_offset = 45;
    let row_count = 50;

    // Click on first visible row (screen_row=1) with scroll_offset=45
    // visual_row_index = 0 + 45 = 45 (valid, < 50)
    let result = screen_to_visual_row(1, viewport_area, scroll_offset, row_count);
    assert_eq!(result, Some(45));

    // Click on 6th visible row (screen_row=6) with scroll_offset=45
    // visual_row_index = 5 + 45 = 50 (invalid, >= 50)
    let result = screen_to_visual_row(6, viewport_area, scroll_offset, row_count);
    assert_eq!(result, None);

    // Click on last visible row (screen_row=20) with scroll_offset=45
    // visual_row_index = 19 + 45 = 64 (invalid, >= 50)
    let result = screen_to_visual_row(20, viewport_area, scroll_offset, row_count);
    assert_eq!(result, None);
}

#[test]
fn test_screen_to_visual_row_edge_cases() {
    use ratatui::layout::Rect;

    // Empty viewport (height=0)
    let viewport_area = Rect::new(0, 1, 80, 0);
    let result = screen_to_visual_row(1, viewport_area, 0, 50);
    assert_eq!(result, None);

    // Empty document (row_count=0)
    let viewport_area = Rect::new(0, 1, 80, 20);
    let result = screen_to_visual_row(1, viewport_area, 0, 0);
    assert_eq!(result, None);

    // Viewport at bottom of screen (y=30)
    let viewport_area = Rect::new(0, 30, 80, 20);
    let result = screen_to_visual_row(30, viewport_area, 0, 50);
    assert_eq!(result, Some(0));

    let result = screen_to_visual_row(35, viewport_area, 0, 50);
    assert_eq!(result, Some(5));
}

#[test]
fn test_visual_column_to_char_offset_basic() {
    let config = VisualConfig::default();

    // Basic case: no indent, first line, no code block
    let offset =
        visual_column_to_char_offset(10, 0, 0, &config.standard_bullet, None, None, None, &config);
    // 10 - 0 (indent) - 2 (bullet) = 8
    assert_eq!(offset, 8);

    // With indent (depth=1, indent_width=2)
    let offset =
        visual_column_to_char_offset(10, 1, 0, &config.standard_bullet, None, None, None, &config);
    // 10 - 2 (indent) - 2 (bullet) = 6
    assert_eq!(offset, 6);

    // Continuation line (line_index=1)
    let offset =
        visual_column_to_char_offset(10, 0, 1, &config.standard_bullet, None, None, None, &config);
    // 10 - 0 (indent) - 2 (continuation spaces) = 8
    assert_eq!(offset, 8);
}

#[test]
fn test_visual_column_to_char_offset_code_block() {
    let mut config = VisualConfig::default();
    config.code_block.show_line_numbers = true;
    config.code_block.border_style = BorderStyle::Single;

    // First, let's verify the actual line number width
    // For total_lines=10, num_width=2, format: " 1 │ "
    let num_width = 10usize.to_string().len().max(1);
    let number_str = format!("{:>width$} │ ", 1, width = num_width);
    let actual_width = UnicodeWidthStr::width(number_str.as_str());
    // Expected: " 1 │ " = 2 (number) + 1 (space) + 1 (│) + 1 (space) = 5
    assert_eq!(actual_width, 5, "Line number string: '{}'", number_str);

    // Code block content with line numbers (total_lines=10, so width=2)
    let offset = visual_column_to_char_offset(
        20,
        0,
        0,
        &config.standard_bullet,
        Some(CodeBlockRole::Content),
        Some(1),
        Some(10),
        &config,
    );
    // 20 - 0 (indent) - 2 (bullet) - 5 (line number: " 1 │ ") - 2 (border: "│ ") = 11
    assert_eq!(offset, 11);

    // Code block content with line numbers (total_lines=100, so width=3)
    let offset = visual_column_to_char_offset(
        20,
        0,
        0,
        &config.standard_bullet,
        Some(CodeBlockRole::Content),
        Some(1),
        Some(100),
        &config,
    );
    // 20 - 0 (indent) - 2 (bullet) - 6 (line number: "  1 │ ") - 2 (border: "│ ") = 10
    assert_eq!(offset, 10);
}

#[test]
fn test_visual_column_to_char_offset_click_on_indent() {
    let config = VisualConfig::default();

    // Click on indent (col=0)
    let offset =
        visual_column_to_char_offset(0, 1, 0, &config.standard_bullet, None, None, None, &config);
    assert_eq!(offset, 0);

    // Click on bullet (col=2, after indent)
    let offset =
        visual_column_to_char_offset(2, 1, 0, &config.standard_bullet, None, None, None, &config);
    assert_eq!(offset, 0);
}

#[test]
fn test_visual_row_to_document_position_basic() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let block_id = BlockId::new();

    let rows = vec![VisualRow {
        block_id,
        line_index: 0,
        text: Cow::Borrowed("Hello world"),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    }];

    // Click at column 10 (after "• " = 2 chars)
    // 10 - 2 = 8, which is within "Hello world" (11 chars)
    let result = visual_row_to_document_position(0, 10, &rows, &config);
    assert_eq!(result, Some((block_id, 0, 8))); // line_index=0, char_offset=8

    // Click at column 0 (on bullet)
    let result = visual_row_to_document_position(0, 0, &rows, &config);
    assert_eq!(result, Some((block_id, 0, 0))); // line_index=0, char_offset=0

    // Click right of text (column 100)
    let result = visual_row_to_document_position(0, 100, &rows, &config);
    // Should clamp to text length (11)
    assert_eq!(result, Some((block_id, 0, 11))); // line_index=0, char_offset=11
}

#[test]
fn test_visual_row_to_document_position_spacing_row() {
    use crate::core::document::BlockId;
    use std::borrow::Cow;

    let config = VisualConfig::default();
    let block_id = BlockId::new();

    let rows = vec![VisualRow {
        block_id,
        line_index: 0,
        text: Cow::Borrowed(""),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Spacing,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    }];

    // Click on spacing row should return None
    let result = visual_row_to_document_position(0, 10, &rows, &config);
    assert_eq!(result, None);
}

#[test]
fn test_visual_row_to_document_position_out_of_bounds() {
    let config = VisualConfig::default();
    let rows: Vec<VisualRow> = Vec::new();

    // Empty rows array
    let result = visual_row_to_document_position(0, 10, &rows, &config);
    assert_eq!(result, None);

    // Index out of bounds
    let result = visual_row_to_document_position(100, 10, &rows, &config);
    assert_eq!(result, None);
}

const CLUSTER_EXAMPLES: [(&str, usize); 4] = [
    ("e\u{0301}", 1),
    ("\u{2764}\u{FE0F}", 2),
    ("\u{1F44D}\u{1F3FD}", 2),
    ("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", 2),
];

#[test]
fn test_clusters_paint_one_cell_and_agree_with_width() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    for (cluster, width) in CLUSTER_EXAMPLES {
        let text = format!("a{cluster}b");
        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
        let end = write_segment(&mut buf, 0, 0, 12, &text, Style::default());

        assert_eq!(end as usize, 2 + width, "segment advance for {cluster:?}");
        assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "a");
        assert_eq!(buf.cell((1, 0)).unwrap().symbol(), cluster);
        assert_eq!(buf.cell((1 + width as u16, 0)).unwrap().symbol(), "b");
        assert_eq!(terminal_safe_display_width(cluster), width);
        assert_eq!(terminal_safe_display_width(&text), end as usize);
        assert_eq!(UnicodeWidthStr::width(cluster), width);

        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
        write_text_with_spans(&mut buf, 0, 0, 12, &text, &[], Style::default());
        assert_eq!(buf.cell((1, 0)).unwrap().symbol(), cluster);
        assert_eq!(buf.cell((1 + width as u16, 0)).unwrap().symbol(), "b");
    }
}

#[test]
fn test_write_segment_stops_before_wide_cluster() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    let end = write_segment(&mut buf, 0, 0, 2, "a\u{2764}\u{FE0F}b", Style::default());

    assert_eq!(end, 1);
    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "a");
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), " ");

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    write_text_with_spans(
        &mut buf,
        0,
        0,
        2,
        "a\u{1F468}\u{200D}\u{1F469}b",
        &[],
        Style::default(),
    );
    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "a");
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), " ");
}

#[test]
fn test_write_text_with_spans_cluster_uses_first_byte_style() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    // "e" U+0301 occupies bytes 0..3; the span boundary lies inside it.
    let red = Style::default().fg(Color::Red);
    let spans = [VisualSpan {
        start: 1,
        end: 4,
        style: red,
    }];
    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    write_text_with_spans(&mut buf, 0, 0, 8, "e\u{0301}x", &spans, Style::default());

    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "e\u{0301}");
    assert_ne!(buf.cell((0, 0)).unwrap().fg, Color::Red);
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), "x");
    assert_eq!(buf.cell((1, 0)).unwrap().fg, Color::Red);
}

#[test]
fn test_zero_width_cluster_is_skipped() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
    let end = write_segment(&mut buf, 0, 0, 8, "a\u{200B}b", Style::default());
    assert_eq!(end, 2);
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), "b");
    assert_eq!(terminal_safe_display_width("a\u{200B}b"), 2);
}
