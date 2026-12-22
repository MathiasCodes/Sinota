use super::*;

#[test]
fn test_stream_viewport_widget_creation() {
    let block_id = crate::core::document::BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::test_default();

    let mut rows = Vec::new();
    rows.extend(StreamVisualRow::date_header(date, &config, 80));
    rows.push(StreamVisualRow::content(content_row(block_id, 0, "Hello")));

    let config = VisualConfig::test_default();
    let widget = StreamViewportWidget::new(rows, Some((1, 0)), true, &config, 0);
    assert_eq!(widget.rows.len(), 2);
    assert!(widget.rows[0].is_date_header());
    assert!(!widget.rows[1].is_date_header());
}

#[test]
fn test_stream_viewport_widget_scroll_to_cursor() {
    let block_id = crate::core::document::BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::test_default();

    let mut rows = Vec::new();
    rows.extend(StreamVisualRow::date_header(date, &config, 80));
    rows.extend(
        content_rows(block_id, 20)
            .into_iter()
            .map(StreamVisualRow::content),
    );

    let config = VisualConfig::default();
    // Cursor at row 15
    let mut widget = StreamViewportWidget::new(rows, Some((15, 0)), true, &config, 0);

    // Scroll with height 10
    widget.scroll_to_cursor(10);

    // Cursor should be visible
    assert!(widget.scroll_offset <= 15);
    assert!(widget.scroll_offset + 10 > 15);
}

#[test]
fn test_stream_viewport_widget_bottom_scrolloff_guard() {
    let block_id = crate::core::document::BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::default();

    let mut rows = Vec::new();
    rows.extend(StreamVisualRow::date_header(date, &config, 80));
    rows.extend(
        content_rows(block_id, 40)
            .into_iter()
            .map(StreamVisualRow::content),
    );

    let config = VisualConfig::default();
    let mut widget = StreamViewportWidget::new(rows.clone(), Some((15, 0)), true, &config, 0);
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 0);

    widget.cursor_pos = Some((16, 0));
    widget.scroll_offset = 0;
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 1);
}

#[test]
fn test_stream_viewport_widget_top_scrolloff_guard() {
    let block_id = crate::core::document::BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::default();

    let mut rows = Vec::new();
    rows.extend(StreamVisualRow::date_header(date, &config, 80));
    rows.extend(
        content_rows(block_id, 40)
            .into_iter()
            .map(StreamVisualRow::content),
    );

    let config = VisualConfig::default();
    let mut widget = StreamViewportWidget::new(rows, Some((25, 0)), true, &config, 0);
    widget.scroll_offset = 10;

    // Cursor exactly at top_guard distance -> no scroll
    widget.cursor_pos = Some((widget.scroll_offset + config.scrolloff_top, 0));
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 10);

    // Move one line higher -> scroll up by one
    widget.cursor_pos = Some((widget.scroll_offset + config.scrolloff_top - 1, 0));
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 9);
}

#[test]
fn test_stream_viewport_widget_allows_header_fully_visible_at_first_content_row() {
    let block_id = crate::core::document::BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::default();

    let mut rows = Vec::new();
    rows.extend(StreamVisualRow::date_header(date, &config, 80));
    let first_content_row = rows.len();
    rows.push(StreamVisualRow::content(content_row(block_id, 0, "Line 1")));

    let config = VisualConfig::default();
    let mut widget =
        StreamViewportWidget::new(rows, Some((first_content_row, 0)), true, &config, 6);

    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 0);
}

#[test]
fn test_stream_viewport_widget_separator_renders_full_width() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut header_config = crate::core::config::DateHeaderConfig::test_default();
    header_config.separator_above = true;
    header_config.separator_below = false;
    header_config.separator_char = '=';
    header_config.spacing.above = 0;
    header_config.spacing.below = 0;
    header_config.ascii_art_style = crate::core::config::AsciiArtStyle::None;

    let rows = StreamVisualRow::date_header(date, &header_config, 5);
    let config = VisualConfig {
        date_header: header_config,
        ..Default::default()
    };

    let widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    let area = Rect::new(0, 0, 20, 3);
    let mut buffer = Buffer::empty(area);
    Widget::render(widget, area, &mut buffer);

    let line = get_buffer_line(&buffer, 0);
    assert_eq!(line, "=".repeat(20));
}

#[test]
fn test_stream_viewport_widget_heading_separator_renders_full_width() {
    let block_id = BlockId::new();
    let config = VisualConfig::default();
    let rows = vec![StreamVisualRow::content(heading_separator_row(
        block_id,
        0,
        "=".repeat(20),
    ))];

    let widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    let area = Rect::new(0, 0, 20, 1);
    let mut buffer = Buffer::empty(area);
    Widget::render(widget, area, &mut buffer);

    let line = get_buffer_line(&buffer, 0);
    assert_eq!(line, "=".repeat(20));
}

#[test]
fn test_stream_viewport_widget_heading_separator_expands_to_viewport_width() {
    let block_id = BlockId::new();
    let config = VisualConfig::default();
    let rows = vec![StreamVisualRow::content(heading_separator_row(
        block_id,
        0,
        "=".repeat(18),
    ))];

    let widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    let area = Rect::new(0, 0, 20, 1);
    let mut buffer = Buffer::empty(area);
    Widget::render(widget, area, &mut buffer);

    let line = get_buffer_line(&buffer, 0);
    assert_eq!(line, "=".repeat(20));
}

#[test]
fn test_stream_viewport_widget_text_width_heading_separator_keeps_text_indent() {
    let block_id = BlockId::new();
    let config = VisualConfig::default();
    let rows = vec![StreamVisualRow::content(heading_separator_row(
        block_id,
        1,
        "=".repeat(6),
    ))];

    let widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    let area = Rect::new(0, 0, 20, 1);
    let mut buffer = Buffer::empty(area);
    Widget::render(widget, area, &mut buffer);

    let line = get_buffer_line(&buffer, 0);
    assert_eq!(line, format!("  {}", "=".repeat(6)));
}

#[test]
fn test_stream_viewport_image_placeholder_keeps_bullet_for_first_placeholder_row() {
    let block_id = BlockId::new();
    let config = VisualConfig::default();
    let expected_prefix = config.standard_bullet.trim_end();
    let rows = vec![StreamVisualRow::content(VisualRow {
        block_id,
        line_index: 0,
        text: "".into(),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::ImagePlaceholder,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    })];

    let widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    let area = Rect::new(0, 0, 20, 1);
    let mut buffer = Buffer::empty(area);
    Widget::render(widget, area, &mut buffer);

    let line = get_buffer_line(&buffer, 0);
    assert!(
        line.starts_with(expected_prefix),
        "first image placeholder row should render bullet prefix; line was '{line}'"
    );
}

#[test]
fn test_stream_viewport_keeps_code_frame_when_header_scrolled_out() {
    let block_id = BlockId::new();
    let mut config = VisualConfig::default();
    config.code_block.border_style = BorderStyle::Single;
    config.code_block.show_line_numbers = true;
    config.code_block.show_language_label = true;

    let rows = vec![
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 0,
            text: "".into(),
            depth: 0,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Header),
            code_block_language: Some("rust".to_string()),
            code_line_number: None,
            code_total_lines: Some(2),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 1,
            text: "fn main() {}".into(),
            depth: 0,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Content),
            code_block_language: Some("rust".to_string()),
            code_line_number: Some(1),
            code_total_lines: Some(2),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 2,
            text: "println!(\"hi\");".into(),
            depth: 0,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Content),
            code_block_language: Some("rust".to_string()),
            code_line_number: Some(2),
            code_total_lines: Some(2),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 3,
            text: "".into(),
            depth: 0,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Footer),
            code_block_language: Some("rust".to_string()),
            code_line_number: None,
            code_total_lines: Some(2),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];

    let area = Rect::new(0, 0, 48, 2);
    let mut buffer = Buffer::empty(area);
    let widget = StreamViewportWidget::new(rows, None, false, &config, 1);
    Widget::render(widget, area, &mut buffer);

    let first_visible = get_buffer_line(&buffer, 0);
    let border_count = first_visible.chars().filter(|&c| c == '│').count();
    assert!(
        border_count >= 3,
        "framed code row should keep left/right frame plus number separator when header is off-screen: {first_visible}"
    );
    assert!(
        first_visible.contains("1 │"),
        "line numbers should remain aligned when header is off-screen: {first_visible}"
    );
    assert!(
        !first_visible.contains("[rust]"),
        "language label must stay in header row and not move into content when header is clipped: {first_visible}"
    );
}

#[test]
fn test_stream_viewport_code_frame_reaches_right_edge_with_indentation() {
    let block_id = BlockId::new();
    let mut config = VisualConfig::default();
    config.code_block.border_style = BorderStyle::Single;
    config.code_block.show_line_numbers = true;
    config.code_block.show_language_label = true;
    config.indent_width = 2;

    let rows = vec![
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 0,
            text: "".into(),
            depth: 2,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Header),
            code_block_language: Some("rust".to_string()),
            code_line_number: None,
            code_total_lines: Some(1),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::content(VisualRow {
            block_id,
            line_index: 1,
            text: "fn main() {}".into(),
            depth: 2,
            spans: Vec::new(),
            code_block_role: Some(CodeBlockRole::Content),
            code_block_language: Some("rust".to_string()),
            code_line_number: Some(1),
            code_total_lines: Some(1),
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];

    let area = Rect::new(0, 0, 48, 1);
    let mut buffer = Buffer::empty(area);
    let widget = StreamViewportWidget::new(rows, None, false, &config, 1);
    Widget::render(widget, area, &mut buffer);

    let first_visible = get_buffer_line(&buffer, 0);
    assert!(
        first_visible.ends_with('│'),
        "right code-frame border should stay on the viewport right edge even when indented: {first_visible}"
    );
}
