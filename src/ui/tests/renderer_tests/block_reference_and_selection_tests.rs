use super::*;

// ============================================================================
// Block Reference Text Resolution Tests (F10a, F10b, F10c)
// ============================================================================

#[test]
fn test_f10a_block_reference_shows_text_non_focused() {
    // F10a: Block reference shows referenced text when not focused
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create Block B with text
    let block_b_id = doc.create_block_with_text("This is the referenced content");
    doc.promote_block_id(&block_b_id);
    doc.add_root_block_to_page(&page_key, block_b_id);

    // Create Block A with reference to Block B
    let block_a_text = format!("See (({block_b_id})) for details");
    let block_a_id = doc.create_block_with_text(&block_a_text);
    doc.add_root_block_to_page(&page_key, block_a_id);

    // Create renderer with Block A NOT focused (cursor on Block B)
    let cursor = Cursor::new(block_b_id, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_b_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    // Find Block A's row
    let block_a_row = rows
        .iter()
        .find(|r| r.block_id == block_a_id)
        .expect("Block A row not found");

    // Block A should show resolved text (not the ID)
    assert!(
        block_a_row.text.contains("This is the referenced content"),
        "Expected resolved text, got: {}",
        block_a_row.text
    );
    assert!(
        !block_a_row.text.contains(&block_b_id.to_string()),
        "Block ID should not be visible in non-focused block"
    );
    assert!(
        !block_a_row.text.contains("(("),
        "Parentheses should be hidden in non-focused block"
    );
}

#[test]
fn test_f10b_block_reference_shows_id_focused() {
    // F10b: Block reference shows ID when focused
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create Block B with text
    let block_b_id = doc.create_block_with_text("This is the referenced content");
    doc.promote_block_id(&block_b_id);
    doc.add_root_block_to_page(&page_key, block_b_id);

    // Create Block A with reference to Block B
    let block_a_text = format!("See (({block_b_id})) for details");
    let block_a_id = doc.create_block_with_text(&block_a_text);
    doc.add_root_block_to_page(&page_key, block_a_id);

    // Create renderer with Block A FOCUSED
    let cursor = Cursor::new(block_a_id, 5);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_a_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    // Find Block A's row
    let block_a_row = rows
        .iter()
        .find(|r| r.block_id == block_a_id)
        .expect("Block A row not found");

    // Block A should show the ID (not resolved text) when focused
    assert!(
        block_a_row.text.contains(&block_b_id.to_string()),
        "Expected block ID in focused block, got: {}",
        block_a_row.text
    );
    assert!(
        !block_a_row.text.contains("This is the referenced content"),
        "Resolved text should not be visible in focused block"
    );
    assert!(
        block_a_row.text.contains("(("),
        "Parentheses should be visible in focused block (edit mode)"
    );
}

#[test]
fn test_f10c_block_reference_not_found() {
    // F10c: Block reference shows "[Block not found]" for invalid ID
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create Block A with reference to non-existent block
    let fake_id = BlockId::new();
    let block_a_text = format!("See (({fake_id})) for details");
    let block_a_id = doc.create_block_with_text(&block_a_text);
    doc.add_root_block_to_page(&page_key, block_a_id);

    // Create another block to focus (so Block A is not focused)
    let block_b_id = doc.create_block_with_text("Other block");
    doc.add_root_block_to_page(&page_key, block_b_id);

    // Create renderer with Block A NOT focused
    let cursor = Cursor::new(block_b_id, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_b_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    // Find Block A's row
    let block_a_row = rows
        .iter()
        .find(|r| r.block_id == block_a_id)
        .expect("Block A row not found");

    // Block A should show "[Block not found]"
    assert!(
        block_a_row.text.contains("[Block not found]"),
        "Expected '[Block not found]', got: {}",
        block_a_row.text
    );
    assert!(
        !block_a_row.text.contains(&fake_id.to_string()),
        "Invalid block ID should not be visible"
    );
    assert!(
        !block_a_row.text.contains("(("),
        "Parentheses should be hidden in non-focused block"
    );
}

#[test]
fn test_block_reference_markers_follow_config_in_non_focused_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let target_id = doc.create_block_with_text("Referenced block");
    doc.add_root_block_to_page(&page_key, target_id);

    let focused = doc.create_block_with_text("Focused");
    doc.add_root_block_to_page(&page_key, focused);

    let link_text = format!("See (({target_id}))");
    let linked = doc.create_block_with_text(&link_text);
    doc.add_root_block_to_page(&page_key, linked);

    let cursor = Cursor::new(focused, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let link_index = crate::core::index::LinkIndex::new();

    let hidden_config = VisualConfig::default();
    let mut hidden_viewport = Viewport::default();
    hidden_viewport.set_focus(focused);
    let mut hidden_format_cache = FormatCache::new();
    let mut hidden_highlight_cache = SyntaxHighlightCache::new();
    let mut hidden_wrap_cache = WrapCache::new();
    let mut hidden_renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut hidden_wrap_cache,
        &mut hidden_format_cache,
        &mut hidden_highlight_cache,
        &mut hidden_viewport,
        80,
        &hidden_config,
        &link_index,
    );
    let (hidden_rows, _) = hidden_renderer.build_visual_rows(None);
    let hidden_row = hidden_rows
        .iter()
        .find(|row| row.block_id == linked)
        .unwrap();
    assert_eq!(hidden_row.text, "See Referenced block");

    let mut visible_config = VisualConfig::default();
    visible_config.links.markers.block_ref = true;
    let mut visible_viewport = Viewport::default();
    visible_viewport.set_focus(focused);
    let mut visible_format_cache = FormatCache::new();
    let mut visible_highlight_cache = SyntaxHighlightCache::new();
    let mut visible_wrap_cache = WrapCache::new();
    let mut visible_renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut visible_wrap_cache,
        &mut visible_format_cache,
        &mut visible_highlight_cache,
        &mut visible_viewport,
        80,
        &visible_config,
        &link_index,
    );
    let (visible_rows, _) = visible_renderer.build_visual_rows(None);
    let visible_row = visible_rows
        .iter()
        .find(|row| row.block_id == linked)
        .unwrap();
    assert_eq!(visible_row.text, "See ((Referenced block))");
}

#[test]
fn test_markdown_block_reference_alias_ignores_marker_config() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let target_id = doc.create_block_with_text("Referenced block");
    doc.add_root_block_to_page(&page_key, target_id);

    let focused = doc.create_block_with_text("Focused");
    doc.add_root_block_to_page(&page_key, focused);

    let alias_text = format!("See [Alias]((({target_id})))");
    let aliased = doc.create_block_with_text(&alias_text);
    doc.add_root_block_to_page(&page_key, aliased);

    let cursor = Cursor::new(focused, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::default();
    config.links.markers.block_ref = true;
    let mut viewport = Viewport::default();
    viewport.set_focus(focused);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);
    let row = rows
        .iter()
        .find(|visual_row| visual_row.block_id == aliased)
        .unwrap();
    assert_eq!(row.text, "See Alias");
}

// Character Selection Rendering Tests (Initiative 32, SEL-11)

use crate::core::commands::types::CharSelection;
use crate::core::commands::types::MultiBlockSelection;

#[test]
fn test_character_selection_rendering_single_line() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block = doc.create_block_with_text("Hello World");
    doc.add_root_block_to_page(&page_key, block);

    // Select "World" (bytes 6-11)
    let cursor = Cursor::new(block, 11); // cursor at end of "World"
    let char_selection = Some(CharSelection { anchor_offset: 6 }); // anchor at start of "World"
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection,
    };

    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    // Find the block's row
    let row = rows
        .iter()
        .find(|r| r.block_id == block)
        .expect("Block row not found");

    // Check that there's a selection span
    let selection_spans: Vec<_> = row
        .spans
        .iter()
        .filter(|s| s.style.bg == Some(SELECTION_BG))
        .collect();

    assert_eq!(
        selection_spans.len(),
        1,
        "Expected exactly one selection span"
    );

    // The selection span should cover "World" (5 characters)
    let sel_span = selection_spans[0];
    assert_eq!(sel_span.start, 6, "Selection should start at byte 6");
    assert_eq!(sel_span.end, 11, "Selection should end at byte 11");
}

#[test]
fn test_character_selection_rendering_backward() {
    use crate::core::commands::types::CharSelection;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block = doc.create_block_with_text("Hello World");
    doc.add_root_block_to_page(&page_key, block);

    // Select "Hello" backward (cursor at 0, anchor at 5)
    let cursor = Cursor::new(block, 0); // cursor at start
    let char_selection = Some(CharSelection { anchor_offset: 5 }); // anchor at end of "Hello"
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection,
    };

    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    let row = rows
        .iter()
        .find(|r| r.block_id == block)
        .expect("Block row not found");

    let selection_spans: Vec<_> = row
        .spans
        .iter()
        .filter(|s| s.style.bg == Some(SELECTION_BG))
        .collect();

    assert_eq!(
        selection_spans.len(),
        1,
        "Expected exactly one selection span"
    );

    let sel_span = selection_spans[0];
    assert_eq!(sel_span.start, 0, "Selection should start at byte 0");
    assert_eq!(sel_span.end, 5, "Selection should end at byte 5");
}

#[test]
fn test_character_selection_rendering_wrapped_lines() {
    use crate::core::commands::types::CharSelection;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create text that will wrap at narrow width
    let text = "This is a very long line that will definitely wrap when rendered at a narrow width";
    let block = doc.create_block_with_text(text);
    doc.add_root_block_to_page(&page_key, block);

    // Select middle portion that spans across wrap boundary
    let cursor = Cursor::new(block, 40);
    let char_selection = Some(CharSelection { anchor_offset: 20 });
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection,
    };

    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        30, // Narrow width to force wrapping
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    // Find all rows for this block
    let block_rows: Vec<_> = rows.iter().filter(|r| r.block_id == block).collect();

    // Should have multiple rows due to wrapping
    assert!(
        block_rows.len() > 1,
        "Expected multiple rows due to wrapping"
    );

    // At least one row should have a selection span
    let rows_with_selection = block_rows
        .iter()
        .filter(|r| r.spans.iter().any(|s| s.style.bg == Some(SELECTION_BG)))
        .count();

    assert!(
        rows_with_selection > 0,
        "Expected at least one row with selection highlighting"
    );
}

#[test]
fn test_no_selection_rendering_without_char_selection() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block = doc.create_block_with_text("Hello World");
    doc.add_root_block_to_page(&page_key, block);

    // No character selection
    let cursor = Cursor::new(block, 5);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };

    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    let row = rows
        .iter()
        .find(|r| r.block_id == block)
        .expect("Block row not found");

    // Should have no selection spans
    let selection_spans: Vec<_> = row
        .spans
        .iter()
        .filter(|s| s.style.bg == Some(SELECTION_BG))
        .collect();

    assert_eq!(
        selection_spans.len(),
        0,
        "Expected no selection spans without char_selection"
    );
}

// Multi-Block Selection Rendering Tests (Initiative 32, SEL-12)

#[test]
fn test_multi_block_selection_rendering_includes_children() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_a = doc.create_block_with_text("A");
    let block_b = doc.create_block_with_text("B");
    let block_c = doc.create_block_with_text("C");
    doc.add_root_block_to_page(&page_key, block_a);
    doc.add_root_block_to_page(&page_key, block_b);
    doc.add_root_block_to_page(&page_key, block_c);

    let child = doc.create_block_with_text("child");
    doc.set_parent(&child, Some(block_b));

    let editor_mode = EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b],
        }),
        table_row_selection: None,
    };

    let config = VisualConfig::default();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_a);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);

    let selected_blocks: std::collections::HashSet<_> = rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.block_id)
        .collect();

    assert!(selected_blocks.contains(&block_a));
    assert!(selected_blocks.contains(&block_b));
    assert!(selected_blocks.contains(&child));
    assert!(!selected_blocks.contains(&block_c));
}
