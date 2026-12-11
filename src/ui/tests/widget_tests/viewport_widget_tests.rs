use super::*;

#[test]
fn test_viewport_widget_creation() {
    let rows = vec![];
    let config = VisualConfig::default();
    let widget = ViewportWidget::new(rows, None, true, &config, 0);
    assert_eq!(widget.scroll_offset, 0);
    assert!(widget.cursor_pos.is_none());
}

#[test]
fn test_viewport_widget_scroll_to_cursor() {
    let block_id = BlockId::new();
    let rows = content_rows(block_id, 20);

    let config = VisualConfig::default();
    // Cursor at row 15, available height 10
    let mut widget = ViewportWidget::new(rows, Some((15, 0)), true, &config, 0);
    widget.scroll_to_cursor(10);

    // Should scroll so cursor is visible
    assert!(widget.scroll_offset <= 15);
    assert!(widget.scroll_offset + 10 > 15);
}

#[test]
fn test_viewport_widget_bottom_scrolloff_guard() {
    let block_id = BlockId::new();
    let rows = content_rows(block_id, 40);

    let config = VisualConfig::default();
    let mut widget = ViewportWidget::new(rows.clone(), Some((15, 0)), true, &config, 0);
    widget.scroll_to_cursor(20);
    assert_eq!(
        widget.scroll_offset, 0,
        "No scroll until cursor enters bottom scrolloff band"
    );

    widget.cursor_pos = Some((16, 0));
    widget.scroll_offset = 0;
    widget.scroll_to_cursor(20);
    assert_eq!(
        widget.scroll_offset, 1,
        "Scroll starts when cursor moves into last 4 rows (height 20 => threshold 15)"
    );
}

#[test]
fn test_viewport_widget_top_scrolloff_guard() {
    let block_id = BlockId::new();
    let rows = content_rows(block_id, 40);

    let config = VisualConfig::default();
    // Simulate having scrolled down already
    let mut widget = ViewportWidget::new(rows.clone(), Some((20, 0)), true, &config, 0);
    widget.scroll_offset = 10;

    // Cursor 4 rows from top -> no scroll
    widget.cursor_pos = Some((widget.scroll_offset + config.scrolloff_top, 0));
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 10);

    // Cursor 3 rows from top -> scroll up to restore top guard
    widget.cursor_pos = Some((widget.scroll_offset + config.scrolloff_top - 1, 0));
    widget.scroll_to_cursor(20);
    assert_eq!(widget.scroll_offset, 9);
}
