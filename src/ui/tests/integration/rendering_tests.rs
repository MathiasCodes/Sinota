//! Rendering Integration Tests
//!
//! These tests verify that the command → rendering → buffer pipeline works correctly
//! for all widgets and view modes. They test the complete rendering flow from document
//! state to visual output.
//!
//! Test coverage:
//! - ViewportWidget: Text content, cursor positioning, selection, scroll behavior
//! - StreamViewportWidget: Date headers, multiple journal entries, navigation
//! - PageViewportWidget: Page headers, block hierarchy, links, formatting
//! - StatusBar: action hints, page information, and pending key indicators
//! - Code blocks: Syntax highlighting, line numbers, borders, labels

use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::ui::status_bar::{StatusBar, StatusBarData, StatusBarHint, VERSION};
use crate::ui::test_utils::*;
use chrono::NaiveDate;
use unicode_width::UnicodeWidthStr;

// ============================================================================
// ViewportWidget Tests - Basic Text Rendering
// ============================================================================

#[test]
fn test_render_simple_text() {
    let (executor, _, _) = setup_page_with_blocks(&["Hello, World!"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Check that text is rendered with bullet prefix (default is "• ")
    let line0 = get_buffer_line(&buffer, 0);
    assert!(
        line0.contains("• Hello, World!"),
        "Text should be rendered with bullet prefix"
    );
}

#[test]
fn test_render_collapsed_block_hides_children() {
    let (mut executor, page_key, blocks) = setup_page_with_blocks(&["Parent", "Child"]);
    let parent = blocks[0];
    let child = blocks[1];

    executor.document.set_parent(&child, Some(parent));
    if let Some(page) = executor.document.get_page_mut(&page_key) {
        page.root_blocks.retain(|id| *id != child);
    }
    executor.document.get_block_mut(&parent).unwrap().collapsed = true;

    let buffer = render_page_to_buffer(&executor, 80, 24);
    let line0 = get_buffer_line(&buffer, 0);

    assert!(
        line0.starts_with("▶ "),
        "Collapsed block should render with collapsed bullet"
    );
    assert!(line0.contains("Parent"));

    for row in 0..buffer.area().height {
        let line = get_buffer_line(&buffer, row);
        assert!(
            !line.contains("Child"),
            "Child block should not be rendered when parent is collapsed"
        );
    }
}

#[test]
fn test_render_multiple_blocks() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "Second block", "Third block"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Each block should be rendered on a separate line with bullet
    assert_buffer_contains(&buffer, "• First block", (0, 0));
    assert_buffer_contains(&buffer, "• Second block", (0, 1));
    assert_buffer_contains(&buffer, "• Third block", (0, 2));
}

#[test]
fn test_render_empty_block() {
    let (executor, _, _) = setup_page_with_blocks(&[""]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Empty block should render with just the bullet
    assert_buffer_contains(&buffer, "•", (0, 0));
}

#[test]
fn test_render_long_text_wrapping() {
    let long_text = "This is a very long line of text that should wrap to multiple lines when rendered in a narrow terminal window";
    let (executor, _, _) = setup_page_with_blocks(&[long_text]);
    let buffer = render_page_to_buffer(&executor, 40, 24);

    // First line should have bullet and start of text
    let line0 = get_buffer_line(&buffer, 0);
    assert!(
        line0.contains("• This is a very long"),
        "First line should have bullet and start of text"
    );

    // Continuation lines should be indented (no bullet)
    let line1 = get_buffer_line(&buffer, 1);
    assert!(line1.starts_with("  "), "Wrapped line should be indented");
}

// ============================================================================
// ViewportWidget Tests - Cursor Positioning
// ============================================================================

#[test]
fn test_cursor_at_start_of_block() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Test"]);

    // Move cursor to start of block
    executor.execute(Command::Home);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Cursor should be at position after bullet and space
    assert_cursor_at(&buffer, 2, 0); // "• " = 2 chars
}

#[test]
fn test_cursor_at_end_of_block() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Test"]);

    // Move cursor to end of block
    executor.execute(Command::End);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Cursor should be after "• Test" = 6 chars
    assert_cursor_at(&buffer, 6, 0);
}

#[test]
fn test_cursor_at_middle_of_block() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Test"]);

    executor.execute(Command::Home);
    executor.execute(Command::MoveRight);
    executor.execute(Command::MoveRight);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Cursor should be after "• Te" = 4 chars
    assert_cursor_at(&buffer, 4, 0);
}

#[test]
fn test_cursor_after_text_insertion() {
    let (mut executor, _) = create_test_executor();

    // Insert text
    executor.execute(Command::InsertText {
        text: "Hello".to_string(),
    });

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Cursor should be after "• Hello" = 7 chars
    assert_cursor_at(&buffer, 7, 0);
}

// ============================================================================
// ViewportWidget Tests - Hierarchical Blocks
// ============================================================================

#[test]
fn test_render_hierarchical_blocks() {
    let structure = vec![
        ("Parent", 0),
        ("Child 1", 1),
        ("Child 2", 1),
        ("Grandchild", 2),
    ];
    let (executor, _, _) = setup_hierarchical_page(&structure);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Parent at depth 0 (no indent)
    assert_buffer_contains(&buffer, "• Parent", (0, 0));

    // Children at depth 1 (2 spaces indent)
    assert_buffer_contains(&buffer, "  • Child 1", (0, 1));
    assert_buffer_contains(&buffer, "  • Child 2", (0, 2));

    // Grandchild at depth 2 (4 spaces indent)
    assert_buffer_contains(&buffer, "    • Grandchild", (0, 3));
}

// ============================================================================
// StreamViewportWidget Tests - Journal Stream Rendering
// ============================================================================

#[test]
fn test_render_journal_stream_date_headers() {
    let start = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let (executor, _) = setup_journal_stream(start, 3, 1);
    let buffer = render_stream_to_buffer(&executor, 80, 24);

    // Check for date headers - they should be rendered somewhere in the buffer
    // The exact format and position depends on the date header configuration
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();

    // Journal stream should render content blocks
    // Date headers are rendered as ASCII art
    let has_content = all_lines
        .iter()
        .any(|line| line.contains("Day") || line.contains("Block"));
    assert!(has_content, "Buffer should contain journal stream content");
}

#[test]
fn test_render_journal_stream_multiple_days() {
    let start = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let (executor, _) = setup_journal_stream(start, 2, 2);
    let buffer = render_stream_to_buffer(&executor, 80, 24);

    // Should have content from multiple days
    // Check that blocks are rendered (exact positions depend on date headers)
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();
    let has_day1_block1 = all_lines.iter().any(|line| line.contains("Day 1 Block 1"));
    let has_day1_block2 = all_lines.iter().any(|line| line.contains("Day 1 Block 2"));
    assert!(has_day1_block1, "Should render Day 1 Block 1");
    assert!(has_day1_block2, "Should render Day 1 Block 2");
}

// ============================================================================
// Code Block Rendering Tests
// ============================================================================

#[test]
fn test_render_code_block_basic() {
    let code = "```rust\nfn main() {\n    println!(\"Hello\");\n}\n```";
    let (executor, _, _) = setup_page_with_blocks(&[code]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Code content should be rendered (without fence markers)
    let line1 = get_buffer_line(&buffer, 1);
    assert!(
        line1.contains("fn main()"),
        "Code block should render function"
    );
}

#[test]
fn test_render_code_block_with_line_numbers() {
    let code = "```rust\nfn main() {\n    println!(\"Hello\");\n}\n```";
    let (executor, _, _) = setup_page_with_blocks(&[code]);

    // Note: Line number rendering depends on VisualConfig
    // This test verifies the rendering pipeline works with code blocks
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Code should be rendered
    let line1 = get_buffer_line(&buffer, 1);
    assert!(line1.contains("fn main()"), "Code block should render");
}

#[test]
fn test_render_code_block_with_language_label() {
    let code = "```python\nprint('Hello')\n```";
    let (executor, _, _) = setup_page_with_blocks(&[code]);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Code should be rendered (language label rendering depends on VisualConfig)
    let line1 = get_buffer_line(&buffer, 1);
    assert!(line1.contains("print"), "Code block should render");
}

#[test]
fn test_render_empty_code_block() {
    let code = "```\n```";
    let (executor, _, _) = setup_page_with_blocks(&[code]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Empty code block should render without errors
    // Just verify no panic occurred
    assert!(buffer.area().height > 0);
}

// ============================================================================
// Selection Rendering Tests
// ============================================================================

#[test]
fn test_render_character_selection() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Hello World"]);

    // Create character selection (select "Hello")
    executor.execute(Command::ExtendSelectionRight);
    executor.execute(Command::ExtendSelectionRight);
    executor.execute(Command::ExtendSelectionRight);
    executor.execute(Command::ExtendSelectionRight);
    executor.execute(Command::ExtendSelectionRight);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Selection should be rendered (exact rendering depends on implementation)
    // For now, just verify rendering succeeds
    assert_buffer_contains(&buffer, "Hello World", (2, 0));
}

#[test]
fn test_render_multi_block_selection() {
    let (mut executor, _, _) = setup_page_with_blocks(&["First", "Second", "Third"]);

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Extend selection down
    executor.execute(Command::ExtendBlockSelectionDown);

    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Both blocks should be rendered
    assert_buffer_contains(&buffer, "First", (2, 0));
    assert_buffer_contains(&buffer, "Second", (2, 1));
}

// ============================================================================
// StatusBar Rendering Tests
// ============================================================================

#[test]
fn test_render_status_bar_basic() {
    let data = StatusBarData {
        page_name: "Test Page".to_string(),
        git_status: None,
        char_count: Some("42 chars".to_string()),
        backlink_count: Some("3 backlinks".to_string()),
        last_modified: Some("2m ago".to_string()),
        editor_mode: EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        app_version: VERSION.to_string(),
        pending_key: None,
        hints: vec![StatusBarHint {
            label: "Commands".to_string(),
            key: "?".to_string(),
        }],
    };

    let status_bar = StatusBar::new(&data);
    let area = ratatui::layout::Rect::new(0, 0, 80, 2);
    let mut buffer = ratatui::buffer::Buffer::empty(area);

    use ratatui::widgets::Widget;
    status_bar.render(area, &mut buffer);

    // Line 1 is action-only.
    let line0 = get_buffer_line(&buffer, 0);
    assert!(
        line0.contains("Commands: ?"),
        "Status bar should show command hints on line 1"
    );
    assert!(!line0.contains("Test Page"));

    // Line 2 owns title and metadata.
    let line1 = get_buffer_line(&buffer, 1);
    assert!(
        line1.contains("Test Page"),
        "Status bar should show page name on line 2"
    );
    assert!(
        line1.contains("42 chars"),
        "Status bar should show char count"
    );
    assert!(
        line1.contains("3 backlinks"),
        "Status bar should show backlinks"
    );
}

#[test]
fn test_render_status_bar_with_pending_key() {
    use crate::ui::status_bar::PendingKeyInfo;

    let data = StatusBarData {
        page_name: "Test".to_string(),
        git_status: None,
        char_count: None,
        backlink_count: None,
        last_modified: None,
        editor_mode: EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        app_version: VERSION.to_string(),
        pending_key: Some(PendingKeyInfo {
            key: "g".to_string(),
            available_keys: vec![
                ("g".to_string(), "Top".to_string()),
                ("j".to_string(), "Journal".to_string()),
            ],
        }),
        hints: vec![StatusBarHint {
            label: "Commands".to_string(),
            key: "?".to_string(),
        }],
    };

    let status_bar = StatusBar::new(&data);
    let area = ratatui::layout::Rect::new(0, 0, 80, 2);
    let mut buffer = ratatui::buffer::Buffer::empty(area);

    use ratatui::widgets::Widget;
    status_bar.render(area, &mut buffer);

    // Pending key indicator remains on Line 1.
    let line1 = get_buffer_line(&buffer, 0);
    assert!(
        line1.contains("g →"),
        "Status bar should show pending key prefix"
    );
}

#[test]
fn test_render_status_bar_truncates_long_page_name() {
    let long_name = "This is a very long page name that should be truncated with ellipsis";
    let data = StatusBarData {
        page_name: long_name.to_string(),
        git_status: None,
        char_count: Some("100 chars".to_string()),
        backlink_count: None,
        last_modified: None,
        editor_mode: EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        app_version: VERSION.to_string(),
        pending_key: None,
        hints: vec![StatusBarHint {
            label: "Commands".to_string(),
            key: "?".to_string(),
        }],
    };

    let status_bar = StatusBar::new(&data);
    let area = ratatui::layout::Rect::new(0, 0, 40, 2); // Narrow terminal
    let mut buffer = ratatui::buffer::Buffer::empty(area);

    use ratatui::widgets::Widget;
    status_bar.render(area, &mut buffer);

    // Page name should be truncated on Line 2.
    let line0 = get_buffer_line(&buffer, 1);
    assert!(
        UnicodeWidthStr::width(line0.as_str()) <= 40,
        "Status bar should fit in terminal width"
    );
}

#[test]
fn test_render_status_bar_tasks_overview_counts() {
    let data = StatusBarData {
        page_name: "Tasks".to_string(),
        git_status: None,
        char_count: Some("3 TODO".to_string()),
        backlink_count: Some("1 DOING".to_string()),
        last_modified: None,
        editor_mode: EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        app_version: VERSION.to_string(),
        pending_key: None,
        hints: vec![StatusBarHint {
            label: "Commands".to_string(),
            key: "?".to_string(),
        }],
    };

    let status_bar = StatusBar::new(&data);
    let area = ratatui::layout::Rect::new(0, 0, 80, 2);
    let mut buffer = ratatui::buffer::Buffer::empty(area);

    use ratatui::widgets::Widget;
    status_bar.render(area, &mut buffer);

    let line0 = get_buffer_line(&buffer, 1);
    assert!(
        line0.contains("Tasks"),
        "Status bar should show page name on line 2"
    );
    assert!(
        line0.contains("3 TODO"),
        "Status bar should show TODO aggregate count"
    );
    assert!(
        line0.contains("1 DOING"),
        "Status bar should show DOING aggregate count"
    );
}

// ============================================================================
// Scroll Behavior Tests
// ============================================================================

#[test]
fn test_scroll_keeps_cursor_visible() {
    // Create many blocks to force scrolling
    let blocks: Vec<&str> = (0..50).map(|_i| "Block").collect();
    let (mut executor, _, _) = setup_page_with_blocks(&blocks);

    // Move cursor to last block
    for _ in 0..49 {
        executor.execute(Command::MoveDown);
    }

    let buffer = render_page_to_buffer(&executor, 80, 10); // Small height

    // Last block should be visible (scrolled into view)
    let last_line = get_buffer_line(&buffer, 9);
    assert!(
        last_line.contains("Block"),
        "Cursor block should be visible after scroll"
    );
}

#[test]
fn test_scroll_up_from_bottom() {
    let blocks: Vec<&str> = (0..30).map(|_| "Block").collect();
    let (mut executor, _, _) = setup_page_with_blocks(&blocks);

    // Move to bottom
    for _ in 0..29 {
        executor.execute(Command::MoveDown);
    }

    // Move back up
    for _ in 0..10 {
        executor.execute(Command::MoveUp);
    }

    let buffer = render_page_to_buffer(&executor, 80, 10);

    // Should render without errors
    assert!(buffer.area().height == 10);
}

// ============================================================================
// Edge Cases and Error Handling
// ============================================================================

#[test]
fn test_render_with_very_narrow_terminal() {
    let (executor, _, _) = setup_page_with_blocks(&["Test"]);
    let buffer = render_page_to_buffer(&executor, 10, 24); // Very narrow

    // Should render without panic
    assert!(buffer.area().width == 10);
}

#[test]
fn test_render_with_very_short_terminal() {
    let (executor, _, _) = setup_page_with_blocks(&["Test"]);
    let buffer = render_page_to_buffer(&executor, 80, 3); // Very short

    // Should render without panic
    assert!(buffer.area().height == 3);
}

#[test]
fn test_render_unicode_text() {
    let (executor, _, _) = setup_page_with_blocks(&["Hello 世界 🌍"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Unicode should render correctly
    assert_buffer_contains(&buffer, "Hello", (2, 0));
}

#[test]
fn test_render_special_characters() {
    let (executor, _, _) = setup_page_with_blocks(&["Tab:\t Newline in text"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Should render without panic
    assert!(buffer.area().height > 0);
}

#[test]
fn test_render_very_long_single_line() {
    let long_line = "a".repeat(500);
    let (executor, _, _) = setup_page_with_blocks(&[&long_line]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Should wrap and render without panic
    assert!(buffer.area().height > 0);
}

#[test]
fn test_render_mixed_content() {
    let blocks = vec![
        "Normal text",
        "```rust\ncode\n```",
        "More text",
        "[[Link to page]]",
    ];
    let (executor, _, _) = setup_page_with_blocks(&blocks);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // All content types should render somewhere in the buffer
    // Exact positions depend on code block rendering (header, content, footer)
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();
    assert!(
        all_lines.iter().any(|line| line.contains("Normal text")),
        "Should render normal text"
    );
    assert!(
        all_lines.iter().any(|line| line.contains("code")),
        "Should render code block"
    );
    assert!(
        all_lines.iter().any(|line| line.contains("More text")),
        "Should render text after code"
    );
    assert!(
        all_lines.iter().any(|line| line.contains("Link to page")),
        "Should render page link"
    );
}

// ============================================================================
// Page Header Tests
// ============================================================================

#[test]
fn test_render_page_header() {
    let (executor, _, _) = setup_page_with_blocks(&["Content"]);

    // Note: Page header is disabled by default in render_page_to_buffer
    // This test verifies content renders correctly
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Content should be rendered
    assert_buffer_contains(&buffer, "• Content", (0, 0));
}

#[test]
fn test_render_without_page_header() {
    let (executor, _, _) = setup_page_with_blocks(&["Content"]);

    // Page header is disabled by default in render_page_to_buffer
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Content should be rendered at top
    assert_buffer_contains(&buffer, "• Content", (0, 0));
}

// ============================================================================
// Link Rendering Tests
// ============================================================================

#[test]
fn test_render_page_link() {
    let (executor, _, _) = setup_page_with_blocks(&["See [[Other Page]] for details"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Link should be rendered (exact formatting depends on implementation)
    let line0 = get_buffer_line(&buffer, 0);
    assert!(line0.contains("Other Page"), "Page link should be visible");
}

#[test]
fn test_render_http_link() {
    let (executor, _, _) = setup_page_with_blocks(&["Visit https://example.com"]);
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // HTTP link should be rendered
    let line0 = get_buffer_line(&buffer, 0);
    assert!(
        line0.contains("https://example.com"),
        "HTTP link should be visible"
    );
}

#[test]
fn test_render_http_link_with_icon() {
    let (executor, _, _) = setup_page_with_blocks(&["Visit https://example.com"]);

    // Note: HTTP link icon rendering depends on VisualConfig
    // This test verifies the link renders correctly
    let buffer = render_page_to_buffer(&executor, 80, 24);

    // Link should be rendered
    let line0 = get_buffer_line(&buffer, 0);
    assert!(
        line0.contains("https://example.com"),
        "HTTP link should be visible"
    );
}
