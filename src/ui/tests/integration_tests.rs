//! Integration tests for renderer
//!
//! Tests that verify the interaction between multiple components.

use crate::core::commands::EditorMode;
use crate::core::config::VisualConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::format::FormatCache;
use crate::render::viewport::Viewport;
use crate::render::wrap::WrapCache;
use crate::ui::renderer::*;

#[test]
fn find_cursor_position_respects_soft_wrap_boundaries() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block = doc.create_block();
    doc.add_root_block_to_page(&page_key, block);

    // Single long line that will wrap into three visual rows at width 10
    let long_text = "abcdefghijklmnopqrstuvwxyz1234"; // 30 chars
    doc.get_block_mut(&block).unwrap().insert_text(0, long_text);

    // Cursor placed at the start of the second wrapped row (byte offset 10)
    let cursor = Cursor::new(block, 10);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        10,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let cursor_pos = renderer
        .find_cursor_position(&rows)
        .expect("cursor position should be found");
    let row = &rows[cursor_pos.0];
    assert_eq!(row.line_index, 1, "Cursor should be on second wrapped row");
    assert_eq!(cursor_pos.1, 0, "Cursor column should be at row start");

    // With a small viewport height, scroll should bring the second wrapped row into view
    let mut widget = ViewportWidget::new(rows.clone(), Some(cursor_pos), true, &config, 0);
    widget.scroll_to_cursor(2);
    assert_eq!(widget.scroll_offset, 1);
}
