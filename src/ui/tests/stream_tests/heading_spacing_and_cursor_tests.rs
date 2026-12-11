use super::*;

#[test]
fn test_first_heading_after_date_header_has_no_spacing() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");

    // Create a heading block
    let heading_block = doc.create_block_with_text("# First Heading");
    doc.add_root_block_to_page(&page_key, heading_block);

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

    let stream_blocks = vec![
        StreamBlock::DateHeader(NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()),
        StreamBlock::ContentBlock {
            block_id: heading_block,
            page_key: page_key.clone(),
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
    ];

    let (rows, _, _) = renderer.build_stream_visual_rows(&stream_blocks);

    // Find the first content row after the date header
    let mut found_date_header = false;
    let mut spacing_count = 0;
    for row in &rows {
        if row.is_date_header() {
            found_date_header = true;
        } else if found_date_header && let StreamVisualRow::Content(visual_row) = row {
            if matches!(visual_row.kind, VisualRowKind::Spacing) {
                spacing_count += 1;
            } else {
                break;
            }
        }
    }

    // First heading after date header should have NO spacing above
    assert_eq!(
        spacing_count, 0,
        "First heading after date header should have no spacing above"
    );
}

#[test]
fn test_second_heading_after_date_header_has_normal_spacing() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");

    // Create two heading blocks
    let block1 = doc.create_block_with_text("# First Heading");
    let block2 = doc.create_block_with_text("# Second Heading");
    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block2);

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

    let stream_blocks = vec![
        StreamBlock::DateHeader(NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()),
        StreamBlock::ContentBlock {
            block_id: block1,
            page_key: page_key.clone(),
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
        StreamBlock::ContentBlock {
            block_id: block2,
            page_key: page_key.clone(),
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
    ];

    let (rows, _, _) = renderer.build_stream_visual_rows(&stream_blocks);

    // Find the second heading block and count spacing before it
    let mut found_first_heading_content = false;
    let mut spacing_count = 0;
    for row in &rows {
        if let StreamVisualRow::Content(visual_row) = row {
            if visual_row.block_id == block1 && matches!(visual_row.kind, VisualRowKind::Content) {
                found_first_heading_content = true;
            } else if found_first_heading_content && visual_row.block_id == block2 {
                if matches!(visual_row.kind, VisualRowKind::Spacing) {
                    spacing_count += 1;
                } else {
                    // Found the actual content of block2, stop counting
                    break;
                }
            }
        }
    }

    // Second heading should have normal spacing (1 line for H1 in default config)
    assert_eq!(
        spacing_count, 1,
        "Second heading should have normal spacing above"
    );
}

#[test]
fn test_non_heading_first_block_after_date_header_has_no_spacing() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");

    // Create a non-heading block
    let block = doc.create_block_with_text("Regular text");
    doc.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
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
        80,
        &config,
        &link_index,
    );

    let stream_blocks = vec![
        StreamBlock::DateHeader(NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key: page_key.clone(),
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
    ];

    let (rows, _, _) = renderer.build_stream_visual_rows(&stream_blocks);

    // Find the first content row after the date header
    let mut found_date_header = false;
    let mut spacing_count = 0;
    for row in &rows {
        if row.is_date_header() {
            found_date_header = true;
        } else if found_date_header && let StreamVisualRow::Content(visual_row) = row {
            if matches!(visual_row.kind, VisualRowKind::Spacing) {
                spacing_count += 1;
            } else {
                break;
            }
        }
    }

    // Non-heading first block should have no spacing above
    assert_eq!(
        spacing_count, 0,
        "Non-heading first block should have no spacing above"
    );
}

#[test]
fn test_stream_horizontal_rule_renders_as_separator_in_display_mode() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");

    let rule_block = doc.create_block_with_text("---");
    let focus_block = doc.create_block_with_text("Focused");
    doc.add_root_block_to_page(&page_key, rule_block);
    doc.add_root_block_to_page(&page_key, focus_block);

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
        30,
        &config,
        &link_index,
    );

    let stream_blocks = vec![
        StreamBlock::DateHeader(NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()),
        StreamBlock::ContentBlock {
            block_id: rule_block,
            page_key: page_key.clone(),
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
        StreamBlock::ContentBlock {
            block_id: focus_block,
            page_key,
            date: NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        },
    ];

    let (rows, _, _) = renderer.build_stream_visual_rows(&stream_blocks);
    let rule_row = rows
        .iter()
        .find_map(|row| match row {
            StreamVisualRow::Content(content) if content.block_id == rule_block => Some(content),
            _ => None,
        })
        .expect("horizontal rule row expected");

    assert_eq!(rule_row.kind, VisualRowKind::HeadingSeparator);
    assert_eq!(rule_row.text, "─".repeat(30));
}

#[test]
fn test_stream_cursor_position_prefers_backlink_instance_with_backlink_context() {
    use chrono::NaiveDate;

    let mut doc = Document::new();
    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    doc.get_or_create_page(newer_name);
    doc.get_or_create_page(older_name);

    let newer_block = doc.create_block_with_text("newer");
    doc.add_root_block_to_page(&newer_key, newer_block);

    let older_block = doc.create_block_with_text(&format!("See [[{}]]", newer_key.as_str()));
    doc.add_root_block_to_page(&older_key, older_block);

    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(older_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(older_block, 0),
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_stream_cursor_context(&StreamCursorContext::Backlinks {
        host_page_key: newer_key.clone(),
    });

    let stream_blocks = vec![
        StreamBlock::DateHeader(newer_date),
        StreamBlock::ContentBlock {
            block_id: newer_block,
            page_key: newer_key.clone(),
            date: newer_date,
        },
        StreamBlock::DateHeader(older_date),
        StreamBlock::ContentBlock {
            block_id: older_block,
            page_key: older_key,
            date: older_date,
        },
    ];

    let (rows, cursor_pos, _) = renderer.build_stream_visual_rows(&stream_blocks);
    let (row_idx, _) = cursor_pos.expect("cursor should be visible on backlinks instance");
    let context =
        crate::ui::renderer::stream_visual_row_context(row_idx, &rows).expect("context expected");
    assert_eq!(
        context,
        StreamCursorContext::Backlinks {
            host_page_key: newer_key
        }
    );
}
