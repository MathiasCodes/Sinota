use super::*;

#[test]
fn test_visual_row_creation() {
    let block_id = BlockId::new();
    let row = VisualRow {
        block_id,
        line_index: 0,
        text: "Hello".into(),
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
    };
    assert_eq!(row.text, "Hello");
    assert_eq!(row.line_index, 0);
    assert_eq!(row.depth, 0);
}

#[test]
fn test_viewport_renderer_collect_neighborhood() {
    // Create a document with a page and blocks
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create blocks
    let block1 = doc.create_block();
    let block2 = doc.create_block();
    let block3 = doc.create_block();

    // Add as root blocks
    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block2);
    doc.add_root_block_to_page(&page_key, block3);

    // Create cursor and viewport
    let cursor = Cursor::new(block2, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block2);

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
        80,
        &config,
        &link_index,
    );
    let neighborhood = renderer.collect_neighborhood(None);

    // All 3 blocks should be in neighborhood
    assert_eq!(neighborhood.len(), 3);
    assert!(neighborhood.contains(&block1));
    assert!(neighborhood.contains(&block2));
    assert!(neighborhood.contains(&block3));
}

#[test]
fn test_viewport_renderer_collect_neighborhood_keeps_full_large_page_available() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let mut block_ids = Vec::new();
    for index in 0..30 {
        let text = format!("Block {index}");
        let block_id = doc.create_block_with_text(&text);
        doc.add_root_block_to_page(&page_key, block_id);
        block_ids.push(block_id);
    }

    let focused_index = 15;
    let focused_block = block_ids[focused_index];
    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);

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
        80,
        &config,
        &link_index,
    );

    let neighborhood = renderer.collect_neighborhood(None);

    assert_eq!(neighborhood.len(), block_ids.len());
    assert_eq!(neighborhood.first().copied(), Some(block_ids[0]));
    assert_eq!(neighborhood.last().copied(), Some(block_ids[29]));
    assert!(neighborhood.contains(&focused_block));
}

#[test]
fn test_viewport_renderer_collect_neighborhood_falls_back_to_full_page_for_explicit_page_without_focus()
 {
    let mut doc = Document::new();
    let page_key = doc.get_or_create_page("Target".to_string()).key.clone();
    let other_page_key = doc.get_or_create_page("Other".to_string()).key.clone();

    let focus_block = doc.create_block_with_text("focus");
    doc.add_root_block_to_page(&other_page_key, focus_block);

    let mut expected = Vec::new();
    for index in 0..12 {
        let text = format!("Target {index}");
        let block_id = doc.create_block_with_text(&text);
        doc.add_root_block_to_page(&page_key, block_id);
        expected.push(block_id);
    }

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);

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
        80,
        &config,
        &link_index,
    );

    let neighborhood = renderer.collect_neighborhood(Some(&page_key));

    assert_eq!(neighborhood, expected);
}

#[test]
fn test_viewport_renderer_neighborhood_cache_isolated_by_explicit_page() {
    let mut doc = Document::new();
    let first_page = doc.get_or_create_page("First".to_string()).key.clone();
    let second_page = doc.get_or_create_page("Second".to_string()).key.clone();
    let retained_focus = doc.create_block_with_text("first page focus");
    let first_marker = doc.create_block_with_text("first page marker");
    let second_marker = doc.create_block_with_text("second page marker");
    doc.add_root_block_to_page(&first_page, retained_focus);
    doc.add_root_block_to_page(&first_page, first_marker);
    doc.add_root_block_to_page(&second_page, second_marker);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(retained_focus);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(retained_focus, 0),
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
        80,
        &config,
        &link_index,
    );

    assert_eq!(
        renderer.collect_neighborhood(Some(&first_page)),
        vec![retained_focus, first_marker]
    );
    assert_eq!(
        renderer.collect_neighborhood(Some(&second_page)),
        vec![second_marker]
    );
}

#[test]
fn test_viewport_renderer_build_visual_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block1 = doc.create_block();
    doc.add_root_block_to_page(&page_key, block1);

    // Add text to block
    if let Some(block) = doc.get_block_mut(&block1) {
        block.insert_text(0, "Hello world");
    }

    let cursor = Cursor::new(block1, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block1);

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
        80,
        &config,
        &link_index,
    );
    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    // Should have one visual row
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].block_id, block1);
    assert_eq!(rows[0].text, "Hello world");
    assert_eq!(rows[0].depth, 0);
}

#[test]
fn test_non_focused_hides_markers_in_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_focused = doc.create_block();
    let block_other = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_focused);
    doc.add_root_block_to_page(&page_key, block_other);

    // Set text: focused shows raw, other should hide markers
    doc.get_block_mut(&block_focused)
        .unwrap()
        .insert_text(0, "**bold**");
    doc.get_block_mut(&block_other)
        .unwrap()
        .insert_text(0, "**other**");

    let cursor = Cursor::new(block_focused, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_focused);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    // One row per block (no wrapping)
    let focused_row = rows.iter().find(|r| r.block_id == block_focused).unwrap();
    let other_row = rows.iter().find(|r| r.block_id == block_other).unwrap();

    assert_eq!(focused_row.text, "**bold**"); // markers visible
    assert_eq!(other_row.text, "other"); // markers hidden
}

#[test]
fn test_page_link_markers_follow_config_in_non_focused_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused = doc.create_block_with_text("Focused");
    let linked = doc.create_block_with_text("See [[Roadmap]]");
    doc.add_root_block_to_page(&page_key, focused);
    doc.add_root_block_to_page(&page_key, linked);

    let cursor = Cursor::new(focused, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut viewport = Viewport::default();
    viewport.set_focus(focused);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();
    let link_index = crate::core::index::LinkIndex::new();

    let hidden_config = VisualConfig::default();
    let mut hidden_renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &hidden_config,
        &link_index,
    );
    let (hidden_rows, _) = hidden_renderer.build_visual_rows(None);
    let hidden_row = hidden_rows
        .iter()
        .find(|row| row.block_id == linked)
        .unwrap();
    assert_eq!(hidden_row.text, "See Roadmap");

    let mut visible_config = VisualConfig::default();
    visible_config.links.markers.page_link = true;
    let mut visible_format_cache = FormatCache::new();
    let mut visible_highlight_cache = SyntaxHighlightCache::new();
    let mut visible_wrap_cache = WrapCache::new();
    let mut visible_viewport = Viewport::default();
    visible_viewport.set_focus(focused);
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
    assert_eq!(visible_row.text, "See [[Roadmap]]");
}

#[test]
fn test_markdown_page_alias_ignores_page_link_marker_config() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused = doc.create_block_with_text("Focused");
    let aliased = doc.create_block_with_text("See [Alias]([[Roadmap]])");
    doc.add_root_block_to_page(&page_key, focused);
    doc.add_root_block_to_page(&page_key, aliased);

    let cursor = Cursor::new(focused, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::default();
    config.links.markers.page_link = true;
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

#[test]
fn test_non_focused_hides_heading_prefix() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_focused = doc.create_block();
    let block_other = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_focused);
    doc.add_root_block_to_page(&page_key, block_other);

    doc.get_block_mut(&block_focused)
        .unwrap()
        .insert_text(0, "# Heading");
    doc.get_block_mut(&block_other)
        .unwrap()
        .insert_text(0, "# Another");

    let cursor = Cursor::new(block_focused, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_focused);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let focused_row = rows
        .iter()
        .find(|r| r.block_id == block_focused && r.kind == VisualRowKind::Content)
        .unwrap();
    let other_row = rows
        .iter()
        .find(|r| r.block_id == block_other && r.kind == VisualRowKind::Content)
        .unwrap();

    assert_eq!(focused_row.text, "# Heading"); // prefix visible in focused
    assert_eq!(other_row.text, "Another"); // prefix hidden in non-focused
}

#[test]
fn test_heading_spacing_added_in_viewport() {
    // QI-4: First heading should have no spacing above (suppressed)
    // This test now verifies that a SECOND heading has spacing
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let first_block = doc.create_block();
    let heading_block = doc.create_block();
    let body_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, first_block);
    doc.add_root_block_to_page(&page_key, heading_block);
    doc.add_root_block_to_page(&page_key, body_block);

    doc.get_block_mut(&first_block)
        .unwrap()
        .insert_text(0, "First");
    doc.get_block_mut(&heading_block)
        .unwrap()
        .insert_text(0, "# Heading");
    doc.get_block_mut(&body_block)
        .unwrap()
        .insert_text(0, "Body");

    let cursor = Cursor::new(heading_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(heading_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    // Should have: first_block + spacing_above + separator_above + heading + separator_below + body
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].text, "First");
    // Row 1 should be spacing
    assert_eq!(rows[1].kind, VisualRowKind::Spacing);
    assert!(rows[1].text.is_empty());
    // Row 2 should be separator_above
    assert_eq!(rows[2].kind, VisualRowKind::HeadingSeparator);
    // Row 3 should be heading
    assert_eq!(rows[3].kind, VisualRowKind::Content);
    assert_eq!(rows[3].text, "# Heading");
    // Row 4 should be separator_below
    assert_eq!(rows[4].kind, VisualRowKind::HeadingSeparator);
    // Row 5 should be body
    assert_eq!(rows[5].text, "Body");
}

#[test]
fn test_cursor_position_accounts_for_heading_spacing() {
    // QI-4: First heading has no spacing above (suppressed)
    // Test with a second heading to verify spacing is accounted for
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let first_block = doc.create_block();
    let heading_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, first_block);
    doc.add_root_block_to_page(&page_key, heading_block);

    doc.get_block_mut(&first_block)
        .unwrap()
        .insert_text(0, "First");
    doc.get_block_mut(&heading_block)
        .unwrap()
        .insert_text(0, "# Heading");

    let cursor = Cursor::new(heading_block, 2); // inside heading text
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(heading_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let cursor_pos = renderer.find_cursor_position(&rows).unwrap();

    // Should have: first_block (row 0) + 1 spacing row (row 1) + separator_above (row 2) + heading (row 3) + separator_below (row 4)
    // Cursor should land on row index 3 (heading row)
    assert_eq!(cursor_pos.0, 3);
}

#[test]
fn test_heading_spacing_levels() {
    // QI-4: First heading has no spacing above (suppressed)
    // Test with a second heading to verify spacing levels
    let levels = ["# H1", "## H2", "### H3", "#### H4"];
    let expected_above = [1, 1, 0, 0]; // New default values from HeadingLevelsConfig

    for (idx, text) in levels.iter().enumerate() {
        let mut doc = Document::new();
        doc.get_or_create_page("Test".to_string());
        let page_key = PageKey::from_name("Test");

        // Add a first block so the heading is NOT the first block
        let first_block = doc.create_block();
        let heading_block = doc.create_block();
        doc.add_root_block_to_page(&page_key, first_block);
        doc.add_root_block_to_page(&page_key, heading_block);

        doc.get_block_mut(&first_block)
            .unwrap()
            .insert_text(0, "First");
        doc.get_block_mut(&heading_block)
            .unwrap()
            .insert_text(0, text);

        let cursor = Cursor::new(heading_block, 0);
        let mut wrap_cache = WrapCache::new();
        let mut viewport = Viewport::default();
        viewport.set_focus(heading_block);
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
            80,
            &config,
            &link_index,
        );

        let (rows, had_error) = renderer.build_visual_rows(None);
        assert!(!had_error);

        // Expected row counts with separators:
        // H1: first_block + spacing_above + separator_above + heading + separator_below = 5
        // H2: first_block + spacing_above + heading + separator_below = 4
        // H3: first_block + heading = 2 (no spacing, no separators)
        // H4: first_block + heading = 2 (no spacing, no separators)
        let expected_total_rows = [5, 4, 2, 2];
        assert_eq!(rows.len(), expected_total_rows[idx]);
        assert_eq!(rows[0].text, "First");

        // Verify spacing rows (if any)
        if expected_above[idx] > 0 {
            assert!(
                rows[1..=expected_above[idx]]
                    .iter()
                    .all(|r| r.kind == VisualRowKind::Spacing)
            );
        }
    }
}

#[test]
fn test_first_heading_has_no_spacing_above() {
    // QI-4: First heading on page should have spacing suppressed
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let heading_block = doc.create_block();
    let body_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, heading_block);
    doc.add_root_block_to_page(&page_key, body_block);

    doc.get_block_mut(&heading_block)
        .unwrap()
        .insert_text(0, "# First Heading");
    doc.get_block_mut(&body_block)
        .unwrap()
        .insert_text(0, "Body text");

    let cursor = Cursor::new(heading_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(heading_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    // First block should be the heading (no spacing above, no separator_above)
    // But separator_below is still present
    assert_eq!(rows.len(), 3); // heading + separator_below + body
    assert_eq!(rows[0].kind, VisualRowKind::Content);
    assert_eq!(rows[0].text, "# First Heading");
    assert_eq!(rows[1].kind, VisualRowKind::HeadingSeparator); // separator_below
    assert_eq!(rows[2].text, "Body text");
}

#[test]
fn test_first_heading_after_property_blocks_has_no_spacing_above() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_block = doc
        .add_property_block(&page_key, "tags:: project")
        .expect("property block should be created");
    let heading_block = doc.create_block();
    let body_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, property_block);
    doc.add_root_block_to_page(&page_key, heading_block);
    doc.add_root_block_to_page(&page_key, body_block);

    doc.get_block_mut(&heading_block)
        .unwrap()
        .insert_text(0, "# First Content Heading");
    doc.get_block_mut(&body_block)
        .unwrap()
        .insert_text(0, "Body text");

    let cursor = Cursor::new(heading_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(heading_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let separator_idx = rows
        .iter()
        .position(|row| matches!(row, PageVisualRow::PropertySeparator { .. }))
        .expect("property separator should exist");
    assert!(matches!(
        &rows[separator_idx + 1],
        PageVisualRow::Content(row)
            if row.kind == VisualRowKind::Content && row.text == "# First Content Heading"
    ));
    assert!(matches!(
        &rows[separator_idx + 2],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::HeadingSeparator
    ));
    assert!(matches!(
        &rows[separator_idx + 3],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::Content && row.text == "Body text"
    ));
}

#[test]
fn test_second_heading_after_property_blocks_keeps_normal_spacing() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_block = doc
        .add_property_block(&page_key, "tags:: project")
        .expect("property block should be created");
    let first_content = doc.create_block();
    let second_heading = doc.create_block();
    doc.add_root_block_to_page(&page_key, property_block);
    doc.add_root_block_to_page(&page_key, first_content);
    doc.add_root_block_to_page(&page_key, second_heading);

    doc.get_block_mut(&first_content)
        .unwrap()
        .insert_text(0, "Intro");
    doc.get_block_mut(&second_heading)
        .unwrap()
        .insert_text(0, "# Second Heading");

    let cursor = Cursor::new(first_content, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(first_content);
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
        80,
        &config,
        &link_index,
    );

    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let separator_idx = rows
        .iter()
        .position(|row| matches!(row, PageVisualRow::PropertySeparator { .. }))
        .expect("property separator should exist");
    assert!(matches!(
        &rows[separator_idx + 1],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::Content && row.text == "Intro"
    ));
    assert!(matches!(
        &rows[separator_idx + 2],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::Spacing
    ));
    assert!(matches!(
        &rows[separator_idx + 3],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::HeadingSeparator
    ));
    assert!(matches!(
        &rows[separator_idx + 4],
        PageVisualRow::Content(row)
            if row.kind == VisualRowKind::Content && row.text == "Second Heading"
    ));
    assert!(matches!(
        &rows[separator_idx + 5],
        PageVisualRow::Content(row) if row.kind == VisualRowKind::HeadingSeparator
    ));
}

#[test]
fn test_second_heading_has_normal_spacing() {
    // QI-4: Second heading should have normal spacing
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let first_block = doc.create_block();
    let heading_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, first_block);
    doc.add_root_block_to_page(&page_key, heading_block);

    doc.get_block_mut(&first_block)
        .unwrap()
        .insert_text(0, "First block");
    doc.get_block_mut(&heading_block)
        .unwrap()
        .insert_text(0, "# Second Block Heading");

    let cursor = Cursor::new(first_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(first_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    // Should have: first_block + spacing_above + separator_above + heading + separator_below
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].text, "First block");
    // Row 1 should be spacing
    assert_eq!(rows[1].kind, VisualRowKind::Spacing);
    assert!(rows[1].text.is_empty());
    // Row 2 should be separator_above
    assert_eq!(rows[2].kind, VisualRowKind::HeadingSeparator);
    // Row 3 should be heading
    assert_eq!(rows[3].kind, VisualRowKind::Content);
    // Heading is not focused, so # is hidden in display mode
    assert_eq!(rows[3].text, "Second Block Heading");
    // Row 4 should be separator_below
    assert_eq!(rows[4].kind, VisualRowKind::HeadingSeparator);
}

#[test]
fn test_non_heading_first_block_has_no_spacing() {
    // QI-4: Non-heading first block should not have spacing (no heading = no spacing)
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let first_block = doc.create_block();
    let second_block = doc.create_block();
    doc.add_root_block_to_page(&page_key, first_block);
    doc.add_root_block_to_page(&page_key, second_block);

    doc.get_block_mut(&first_block)
        .unwrap()
        .insert_text(0, "Regular text");
    doc.get_block_mut(&second_block)
        .unwrap()
        .insert_text(0, "More text");

    let cursor = Cursor::new(first_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(first_block);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    // Should have just 2 content rows (no spacing for non-headings)
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].kind, VisualRowKind::Content);
    assert_eq!(rows[0].text, "Regular text");
    assert_eq!(rows[1].text, "More text");
}

#[test]
fn test_non_focused_hides_link_markers() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_focused = doc.create_block();
    let block_other = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_focused);
    doc.add_root_block_to_page(&page_key, block_other);

    doc.get_block_mut(&block_focused)
        .unwrap()
        .insert_text(0, "See [[Focus]]");
    doc.get_block_mut(&block_other)
        .unwrap()
        .insert_text(0, "See [[Other]]");

    let cursor = Cursor::new(block_focused, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_focused);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let focused_row = rows.iter().find(|r| r.block_id == block_focused).unwrap();
    let other_row = rows.iter().find(|r| r.block_id == block_other).unwrap();

    assert_eq!(focused_row.text, "See [[Focus]]"); // raw markers visible
    assert_eq!(other_row.text, "See Other"); // markers hidden
}

#[test]
fn test_non_focused_hides_highlight_markers() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_focused = doc.create_block();
    let block_other = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_focused);
    doc.add_root_block_to_page(&page_key, block_other);

    doc.get_block_mut(&block_focused)
        .unwrap()
        .insert_text(0, "This is #focus#");
    doc.get_block_mut(&block_other)
        .unwrap()
        .insert_text(0, "This is #other#");

    let cursor = Cursor::new(block_focused, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_focused);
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
        80,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let focused_row = rows.iter().find(|r| r.block_id == block_focused).unwrap();
    let other_row = rows.iter().find(|r| r.block_id == block_other).unwrap();

    assert_eq!(focused_row.text, "This is #focus#");
    assert_eq!(other_row.text, "This is other");
}

#[test]
fn test_f14_wrap_differs_by_focus_mode() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_focused = doc.create_block();
    let block_other = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_focused);
    doc.add_root_block_to_page(&page_key, block_other);

    doc.get_block_mut(&block_focused)
        .unwrap()
        .insert_text(0, "**bold**"); // len 8, will wrap at width 6
    doc.get_block_mut(&block_other)
        .unwrap()
        .insert_text(0, "**wrap**"); // display text "wrap" len 4

    let cursor = Cursor::new(block_focused, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_focused);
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
        6,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let focused_rows: Vec<_> = rows
        .iter()
        .filter(|r| r.block_id == block_focused)
        .collect();
    let other_rows: Vec<_> = rows.iter().filter(|r| r.block_id == block_other).collect();

    assert!(focused_rows.len() >= 2); // wrapped due to markers visible (len 8 > width 6)
    assert_eq!(other_rows.len(), 1); // display text len 4 fits in width 6
}

#[test]
fn test_f15_focus_toggle_updates_marker_visibility() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_a = doc.create_block();
    let block_b = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_a);
    doc.add_root_block_to_page(&page_key, block_b);

    doc.get_block_mut(&block_a).unwrap().insert_text(0, "**A**");
    doc.get_block_mut(&block_b).unwrap().insert_text(0, "**B**");

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_a);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();

    // Initial render with A focused
    let cursor_a = Cursor::new(block_a, 0);
    let editor_mode = EditorMode::Edit {
        cursor: cursor_a,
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
        80,
        &config,
        &link_index,
    );
    let (rows_a, had_error_a) = renderer.build_visual_rows(None);
    assert!(!had_error_a);
    let row_a = rows_a.iter().find(|r| r.block_id == block_a).unwrap();
    let row_b = rows_a.iter().find(|r| r.block_id == block_b).unwrap();
    assert_eq!(row_a.text, "**A**"); // focused shows markers
    assert_eq!(row_b.text, "B"); // non-focused hides markers

    // Switch focus to B
    viewport.set_focus(block_b);
    let cursor_b = Cursor::new(block_b, 0);
    let editor_mode = EditorMode::Edit {
        cursor: cursor_b,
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
        80,
        &config,
        &link_index,
    );
    let (rows_b, had_error_b) = renderer.build_visual_rows(None);
    assert!(!had_error_b);
    let row_a2 = rows_b.iter().find(|r| r.block_id == block_a).unwrap();
    let row_b2 = rows_b.iter().find(|r| r.block_id == block_b).unwrap();
    assert_eq!(row_a2.text, "A"); // now non-focused, markers hidden
    assert_eq!(row_b2.text, "**B**"); // now focused, markers visible
}

#[test]
fn test_viewport_renderer_cursor_position() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block1 = doc.create_block();
    doc.add_root_block_to_page(&page_key, block1);

    if let Some(block) = doc.get_block_mut(&block1) {
        block.insert_text(0, "Hello world");
    }

    // Cursor at position 5 (after "Hello")
    let cursor = Cursor::new(block1, 5);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block1);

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
        80,
        &config,
        &link_index,
    );
    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let cursor_pos = renderer.find_cursor_position(&rows);

    // Cursor should be at row 0, column 5
    assert_eq!(cursor_pos, Some((0, 5)));
}

// ---------------------------------------------------------------------------
// BEV-5 / T7: Depth normalisation — excerpt root renders at visual depth 0
// ---------------------------------------------------------------------------

#[test]
fn block_excerpt_depth_normalisation_root_at_depth_zero() {
    // Build a page where the excerpt root (parent_block) is nested under
    // page_root, so its natural depth is 1.  Its child has natural depth 2.
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let page_root = doc.create_block_with_text("page root");
    doc.add_root_block_to_page(&page_key, page_root);

    let parent_block = doc.create_block_with_text("excerpt root");
    doc.set_parent(&parent_block, Some(page_root));

    let child = doc.create_block_with_text("child");
    doc.set_parent(&child, Some(parent_block));

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(parent_block);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = crate::ui::renderer::SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(parent_block),
        multi_block_selection: None,
        table_row_selection: None,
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
        80,
        &config,
        &link_index,
    );

    let (rows, _cursor_pos, had_error) =
        renderer.build_block_excerpt_visual_rows(&page_key, parent_block, "Test — Excerpt");
    assert!(!had_error);

    // Filter to content rows only (skip page header rows).
    let content_rows: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            if let PageVisualRow::Content(vr) = r {
                Some(vr)
            } else {
                None
            }
        })
        .collect();

    assert_eq!(
        content_rows
            .iter()
            .map(|row| row.block_id)
            .collect::<Vec<_>>(),
        vec![parent_block, child],
        "Block Excerpt cache priming must retain only the source-page subtree"
    );

    // Must have at least 2 content rows (excerpt root + child).
    assert!(
        content_rows.len() >= 2,
        "expected at least 2 content rows, got {}",
        content_rows.len()
    );

    // Find the row for the excerpt root — its depth must be 0 (normalised).
    let root_row = content_rows
        .iter()
        .find(|r| r.block_id == parent_block)
        .expect("excerpt root must appear in content rows");
    assert_eq!(
        root_row.depth, 0,
        "excerpt root should render at visual depth 0 (was depth 1 on source page)"
    );

    // The child should render at depth 1 (one level below the normalised root).
    let child_row = content_rows
        .iter()
        .find(|r| r.block_id == child)
        .expect("child must appear in content rows");
    assert_eq!(
        child_row.depth, 1,
        "child should render at visual depth 1 in excerpt"
    );
}

#[test]
fn block_excerpt_nested_child_keeps_bullet_with_parent_focus_connector() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let outer = doc.create_block_with_text("outer");
    doc.add_root_block_to_page(&page_key, outer);

    let excerpt_root = doc.create_block_with_text("excerpt root");
    doc.set_parent(&excerpt_root, Some(outer));

    let child = doc.create_block_with_text("child");
    doc.set_parent(&child, Some(excerpt_root));

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(child);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = crate::ui::renderer::SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(child, 0),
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
        80,
        &config,
        &link_index,
    );

    let (rows, cursor_pos, had_error) =
        renderer.build_block_excerpt_visual_rows(&page_key, excerpt_root, "Test — Excerpt");
    assert!(!had_error);
    assert!(
        cursor_pos.is_some(),
        "focused child should have a cursor row"
    );

    let widget = PageViewportWidget::new(rows, cursor_pos, true, &config, 0);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 8));
    widget.render(Rect::new(0, 0, 40, 8), &mut buffer);

    let rendered_lines: Vec<String> = (0..8)
        .map(|y| {
            (0..40)
                .map(|x| buffer[(x, y)].symbol().chars().next().unwrap_or(' '))
                .collect::<String>()
        })
        .collect();

    let child_line = rendered_lines
        .iter()
        .find(|line| line.contains("child"))
        .expect("child row should be rendered");
    assert!(
        child_line.contains(config.standard_bullet.as_str().trim()),
        "nested excerpt child row should keep its bullet, got {child_line:?}"
    );
}
