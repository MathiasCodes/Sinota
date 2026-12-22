//! Mouse Integration Tests
//!
//! These tests verify that mouse events correctly map to commands and that
//! coordinate mapping functions work correctly across all view modes.
//!
//! Test coverage:
//! - Click-to-position in Edit mode
//! - Click-to-position in Select mode
//! - Click-to-position in Journal Stream mode
//! - Screen → visual row mapping
//! - Visual row → document position mapping
//! - Edge cases (borders, decorations, wrapped lines)

use crate::core::commands::{Command, EditorMode};
use crate::core::config::VisualConfig;
use crate::core::document::BlockId;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext};
use crate::ui::renderer::{
    PageVisualRow, StreamVisualRow, page_visual_row_context, page_visual_row_to_document_position,
    screen_to_page_visual_row_index, screen_to_stream_visual_row_index, stream_visual_row_context,
    stream_visual_row_to_document_position,
};
use crate::ui::test_utils::{create_test_executor, setup_journal_stream, setup_page_with_blocks};
use ratatui::layout::Rect;

// ============================================================================
// Helper Functions
// ============================================================================

/// Create a viewport area for testing (simulates terminal viewport)
fn test_viewport_area() -> Rect {
    Rect {
        x: 0,
        y: 1, // Status bar at y=0, viewport starts at y=1
        width: 80,
        height: 23, // 24 total - 1 for status bar
    }
}

/// Create a test VisualRow
fn create_test_visual_row(block_id: BlockId) -> crate::ui::renderer::VisualRow {
    crate::ui::renderer::VisualRow {
        block_id,
        line_index: 0,
        text: std::borrow::Cow::Borrowed("test"),
        depth: 0,
        spans: vec![],
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: crate::ui::renderer::VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    }
}

/// Create a test StreamVisualRow::DateHeader
fn create_test_date_header(date: chrono::NaiveDate) -> StreamVisualRow {
    StreamVisualRow::DateHeader {
        date,
        row_type: crate::ui::renderer::DateHeaderRow::DateText,
        text: format!("── {} ──", date),
        alignment: crate::core::config::DateHeaderAlignment::Left,
        style: ratatui::style::Style::default(),
    }
}

#[test]
fn pck11a_single_page_mouse_row_maps_occurrence_context() {
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::core::index::LinkIndex;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use crate::ui::renderer::{SyntaxHighlightCache, ViewportRenderer};

    let mut document = Document::new();
    let page = PageKey::from_name("Self");
    document.get_or_create_page("Self".to_string());
    let block = document.create_block_with_text("See [[Self]]");
    document.add_root_block_to_page(&page, block);
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
    let mut renderer = ViewportRenderer::new(
        &document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &index,
    );
    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&page));
    assert!(!had_error);
    let occurrences: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| (row.block_id() == Some(block)).then_some(index))
        .collect();
    assert_eq!(occurrences.len(), 2);
    assert_eq!(
        page_visual_row_context(occurrences[0], &rows),
        Some(SinglePageCursorContext::MainContent)
    );
    assert_eq!(
        page_visual_row_context(occurrences[1], &rows),
        Some(SinglePageCursorContext::Backlinks)
    );
    let header = rows
        .iter()
        .position(|row| matches!(row, PageVisualRow::BacklinksHeader { .. }))
        .expect("rendered backlinks header");
    assert_eq!(page_visual_row_context(header, &rows), None);
}

// ============================================================================
// Click-to-Position Tests - Edit Mode
// ============================================================================

#[test]
fn test_click_to_position_edit_mode_same_block() {
    // Setup: Create document with one block
    let (mut executor, _page_key, block_ids) = setup_page_with_blocks(&["Hello world"]);

    // Execute: Click at offset 6 (after "Hello ")
    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[0],
        char_offset: 6,
    });

    // Assert: Cursor moved to clicked position
    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.block_id, block_ids[0]);
        assert_eq!(cursor.byte_offset, 6);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_click_to_position_edit_mode_different_block() {
    // Setup: Create document with two blocks
    let (mut executor, _page_key, block_ids) =
        setup_page_with_blocks(&["First block", "Second block"]);

    // Execute: Click on second block
    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[1],
        char_offset: 0,
    });

    // Assert: Cursor moved to second block
    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.block_id, block_ids[1]);
        assert_eq!(cursor.byte_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

// ============================================================================
// Click-to-Position Tests - Select Mode
// ============================================================================

#[test]
fn test_click_to_position_select_mode() {
    // Setup: Create document with two blocks, enter Select mode
    let (mut executor, _page_key, block_ids) =
        setup_page_with_blocks(&["First block", "Second block"]);
    executor.execute(Command::EnterSelectionMode);

    // Execute: Click on second block
    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[1],
        char_offset: 0,
    });

    // Assert: Second block is selected
    assert!(result.success);
    if let EditorMode::Select { selected_block, .. } = executor.editor_mode() {
        assert_eq!(selected_block, Some(block_ids[1]));
    } else {
        panic!("Expected Select mode");
    }
}

// ============================================================================
// Click-to-Position Tests - Journal Stream Mode
// ============================================================================

#[test]
fn test_click_to_position_journal_stream_mode() {
    // Setup: Create journal stream with multiple days
    let start_date = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let (mut executor, days) = setup_journal_stream(start_date, 2, 1);

    // Execute: Click on second day's block
    let second_day_block_id = days[1].2[0]; // (date, page_key, block_ids)
    let result = executor.execute(Command::ClickToPosition {
        block_id: second_day_block_id,
        char_offset: 0,
    });

    // Assert: Cursor moved to second day's block
    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.block_id, second_day_block_id);
        assert_eq!(cursor.byte_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

// ============================================================================
// Screen → Visual Row Mapping Tests
// ============================================================================

#[test]
fn test_screen_to_page_visual_row_within_viewport() {
    // Setup: Create viewport area and visual rows
    let viewport_area = test_viewport_area();
    let page_rows = vec![
        PageVisualRow::Content(create_test_visual_row(BlockId::new())),
        PageVisualRow::Content(create_test_visual_row(BlockId::new())),
    ];

    // Execute: Map screen row 2 (viewport row 1, scroll offset 0)
    let result = screen_to_page_visual_row_index(2, viewport_area, 0, &page_rows);

    // Assert: Returns correct index
    assert_eq!(result, Some(1));
}

#[test]
fn test_screen_to_page_visual_row_outside_viewport() {
    // Setup: Create viewport area and visual rows
    let viewport_area = test_viewport_area();
    let page_rows = vec![PageVisualRow::Content(create_test_visual_row(
        BlockId::new(),
    ))];

    // Execute: Map screen row 0 (above viewport)
    let result = screen_to_page_visual_row_index(0, viewport_area, 0, &page_rows);

    // Assert: Returns None
    assert_eq!(result, None);
}

#[test]
fn test_screen_to_page_visual_row_with_scroll_offset() {
    // Setup: Create viewport area and visual rows
    let viewport_area = test_viewport_area();
    let page_rows = vec![
        PageVisualRow::Content(create_test_visual_row(BlockId::new())),
        PageVisualRow::Content(create_test_visual_row(BlockId::new())),
        PageVisualRow::Content(create_test_visual_row(BlockId::new())),
    ];

    // Execute: Map screen row 1 (viewport row 0, scroll offset 2)
    let result = screen_to_page_visual_row_index(1, viewport_area, 2, &page_rows);

    // Assert: Returns index 2 (viewport row 0 + scroll offset 2)
    assert_eq!(result, Some(2));
}

#[test]
fn test_screen_to_stream_visual_row_within_viewport() {
    // Setup: Create viewport area and visual rows
    let viewport_area = test_viewport_area();
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let stream_rows = vec![
        create_test_date_header(date),
        StreamVisualRow::Content(create_test_visual_row(BlockId::new())),
    ];

    // Execute: Map screen row 2 (viewport row 1, scroll offset 0)
    let result = screen_to_stream_visual_row_index(2, viewport_area, 0, &stream_rows);

    // Assert: Returns correct index
    assert_eq!(result, Some(1));
}

// ============================================================================
// Visual Row → Document Position Mapping Tests
// ============================================================================

#[test]
fn test_page_visual_row_to_document_position() {
    // Setup: Create a content row
    let block_id = BlockId::new();
    let row = PageVisualRow::Content(create_test_visual_row(block_id));
    let config = VisualConfig::default();

    // Execute: Map visual column 5 (after bullet "• " at columns 0-1, text starts at 2)
    let result = page_visual_row_to_document_position(&row, 5, &config);

    // Assert: Returns correct position (block_id, line_index=0, char_offset=3)
    // Column 5 - 2 (bullet width) = 3 characters into text
    assert!(result.is_some());
    let (result_block_id, line_index, char_offset) = result.unwrap();
    assert_eq!(result_block_id, block_id);
    assert_eq!(line_index, 0);
    assert_eq!(char_offset, 3);
}

#[test]
fn mermaid_diagram_mouse_rows_select_source_block_without_glyph_offsets() {
    let block_id = BlockId::new();
    let mut first = create_test_visual_row(block_id);
    first.kind = crate::ui::renderer::VisualRowKind::MermaidDiagram;
    first.line_index = 12;
    first.text = std::borrow::Cow::Borrowed("界 first");
    let mut later = first.clone();
    later.line_index = 13;
    later.text = std::borrow::Cow::Borrowed("later glyph row");
    let rows = [PageVisualRow::Content(first), PageVisualRow::Content(later)];
    let area = test_viewport_area();
    assert_eq!(screen_to_page_visual_row_index(1, area, 0, &rows), Some(0));
    assert_eq!(screen_to_page_visual_row_index(2, area, 0, &rows), Some(1));
    for row in &rows {
        assert_eq!(
            page_visual_row_to_document_position(row, 40, &VisualConfig::default()),
            Some((block_id, 0, 0))
        );
    }
}

#[test]
fn test_stream_visual_row_to_document_position() {
    // Setup: Create a content row
    let block_id = BlockId::new();
    let row = StreamVisualRow::Content(create_test_visual_row(block_id));
    let config = VisualConfig::default();

    // Execute: Map visual column 5
    let result = stream_visual_row_to_document_position(&row, 5, &config);

    // Assert: Returns correct position
    assert!(result.is_some());
    let (result_block_id, line_index, char_offset) = result.unwrap();
    assert_eq!(result_block_id, block_id);
    assert_eq!(line_index, 0);
    assert_eq!(char_offset, 3);
}

#[test]
fn test_stream_visual_row_date_header_returns_none() {
    // Setup: Create a date header row
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let row = create_test_date_header(date);
    let config = VisualConfig::default();

    // Execute: Try to map date header
    let result = stream_visual_row_to_document_position(&row, 5, &config);

    // Assert: Returns None (date headers are not clickable)
    assert_eq!(result, None);
}

#[test]
fn test_stream_visual_row_context_main_content() {
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let row = create_test_visual_row(BlockId::new());
    let stream_rows = vec![create_test_date_header(date), StreamVisualRow::Content(row)];

    let context = stream_visual_row_context(1, &stream_rows);
    assert_eq!(context, Some(StreamCursorContext::MainContent));
}

#[test]
fn test_stream_visual_row_context_backlinks_content() {
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let block_id = BlockId::new();
    let stream_rows = vec![
        create_test_date_header(date),
        StreamVisualRow::BacklinksSpacing,
        StreamVisualRow::BacklinksHeader {
            text: "Backlinks".to_string(),
            style: ratatui::style::Style::default(),
            is_section_header: true,
        },
        StreamVisualRow::BacklinksHeader {
            text: "Source".to_string(),
            style: ratatui::style::Style::default(),
            is_section_header: false,
        },
        StreamVisualRow::Content(create_test_visual_row(block_id)),
    ];

    let context = stream_visual_row_context(4, &stream_rows);
    let expected = StreamCursorContext::Backlinks {
        host_page_key: crate::core::document::PageKey::from_name("2024_01_01"),
    };
    assert_eq!(context, Some(expected));
}

// ============================================================================
// Edge Case Tests
// ============================================================================

#[test]
fn test_click_on_indented_block() {
    // Setup: Create document with indented block
    let (mut executor, _page_key, block_ids) = setup_page_with_blocks(&["Parent", "Child"]);

    // Indent the second block
    executor.execute(Command::MoveDown);
    executor.execute(Command::Indent);

    // Execute: Click on indented block
    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[1],
        char_offset: 0,
    });

    // Assert: Cursor moved to indented block
    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.block_id, block_ids[1]);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_click_on_empty_block() {
    // Setup: Create document with empty block
    let (mut executor, _page_key, block_ids) = setup_page_with_blocks(&["First", ""]);

    // Execute: Click on empty block
    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[1],
        char_offset: 0,
    });

    // Assert: Cursor moved to empty block
    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.block_id, block_ids[1]);
        assert_eq!(cursor.byte_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_click_on_invalid_block_fails() {
    // Setup: Create document
    let (mut executor, _) = create_test_executor();
    let invalid_block_id = BlockId::new(); // Non-existent block

    // Execute: Click on invalid block
    let result = executor.execute(Command::ClickToPosition {
        block_id: invalid_block_id,
        char_offset: 0,
    });

    // Assert: Command fails
    assert!(!result.success);
}

#[test]
fn test_screen_to_visual_row_out_of_bounds() {
    // Setup: Create viewport area with limited rows
    let viewport_area = test_viewport_area();
    let page_rows = vec![PageVisualRow::Content(create_test_visual_row(
        BlockId::new(),
    ))];

    // Execute: Map screen row beyond available rows
    let result = screen_to_page_visual_row_index(1, viewport_area, 5, &page_rows);

    // Assert: Returns None (index 5 is out of bounds)
    assert_eq!(result, None);
}
