use super::*;

#[test]
fn mermaid_after_expanded_block_reference_keeps_snippets_and_raw_edit_source() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut document = Document::new();
    let page = PageKey::from_name("Mermaid reference mapping");
    document.get_or_create_page("Mermaid reference mapping".to_string());
    let target = document.create_block_with_text("x");
    document.promote_block_id(&target);
    document.add_root_block_to_page(&page, target);
    let injected_fence = document
        .create_block_with_text("```mermaid\nflowchart LR\nI[Injected] --> J[Reference]\n```");
    document.promote_block_id(&injected_fence);
    document.add_root_block_to_page(&page, injected_fence);
    let source = format!(
        "before (({target})) (({injected_fence}))\n```mermaid\nflowchart LR\nA[\"Label (({target}))\"] --> B[End]\n```\nbetween\n```mermaid\nflowchart LR\nA[\"Label (({target}))\"] --> B[End]\n```\nafter"
    );
    let block = document.create_block_with_text(&source);
    document.add_root_block_to_page(&page, block);
    let links = crate::core::index::LinkIndex::new();
    let config = VisualConfig::test_default();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let (rows, _, had_error) = {
        let mut renderer = ViewportRenderer::new(
            &document,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            80,
            &config,
            &links,
        );
        renderer.build_page_visual_rows(Some(&page))
    };
    assert!(!had_error);
    let diagrams: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row)
                if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram =>
            {
                Some(row.text.as_ref())
            }
            _ => None,
        })
        .collect();
    assert!(diagrams.len() >= 4);
    assert!(
        diagrams
            .iter()
            .any(|line| line.contains(&target.to_string()))
    );
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("before"))));
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("between"))));
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("after"))));
    assert!(!rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("Empty Mermaid snippet"))));

    let edit = EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    };
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let (edit_rows, _, _) = {
        let mut renderer = ViewportRenderer::new(
            &document,
            &edit,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            80,
            &config,
            &links,
        );
        renderer.build_page_visual_rows(Some(&page))
    };
    let edit_text = edit_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == block => Some(row.text.as_ref()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(edit_text.contains(&format!("(({target}))")));
    assert!(edit_text.contains(&format!("A[\"Label (({target}))\"] --> B[End]")));
}

#[test]
fn mermaid_source_fence_survives_rust_fence_reference_expansion() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut document = Document::new();
    let page = PageKey::from_name("Mermaid expanded fence");
    document.get_or_create_page("Mermaid expanded fence".to_string());
    let target = document.create_block_with_text("```rust\nfn introduced() {}\n```");
    document.promote_block_id(&target);
    document.add_root_block_to_page(&page, target);
    let mut source = format!("line (({target}))\n").repeat(512);
    source.push_str(&format!(
        "(({target}))\n```mermaid\nflowchart LR\nA --> B\n```\nafter"
    ));
    let block = document.create_block_with_text(&source);
    document.add_root_block_to_page(&page, block);
    let mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = VisualConfig::test_default();
    let links = crate::core::index::LinkIndex::new();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let (rows, _, had_error) = {
        let mut renderer = ViewportRenderer::new(
            &document,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            80,
            &config,
            &links,
        );
        renderer.build_page_visual_rows(Some(&page))
    };
    assert!(!had_error);
    assert!(
        rows.iter()
            .any(|row| matches!(row, PageVisualRow::Content(row)
        if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram))
    );
    assert!(
        rows.iter()
            .any(|row| matches!(row, PageVisualRow::Content(row)
        if row.block_id == block && row.text.contains("after")))
    );
}

#[test]
fn pck11a_single_page_cursor_projects_self_backlink_occurrence() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::core::view_mode::SinglePageCursorContext;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut document = Document::new();
    let page = PageKey::from_name("Self");
    document.get_or_create_page("Self".to_string());
    let reference_target = document.create_block_with_text("```rust\nfn introduced() {}\n```");
    document.promote_block_id(&reference_target);
    document.add_root_block_to_page(&page, reference_target);
    let backlink_source = format!(
        "See [[Self]]\n(({reference_target}))\n```mermaid\nflowchart LR\nA[Main] --> B[Backlink]\n```"
    );
    let block = document.create_block_with_text(&backlink_source);
    document.add_root_block_to_page(&page, block);
    let mut index = crate::core::index::LinkIndex::new();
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
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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
    renderer.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    let (rows, cursor, had_error) = renderer.build_page_visual_rows(Some(&page));
    assert!(!had_error);
    let backlinks_start = rows
        .iter()
        .position(
            |row| matches!(row, PageVisualRow::BacklinksHeader { text, .. } if text == "Backlinks"),
        )
        .expect("self backlink section should be present");
    let main_occurrence = rows
        .iter()
        .enumerate()
        .find_map(|(index, row)| match row {
            PageVisualRow::Content(row) if index < backlinks_start && row.block_id == block => {
                Some((index, row.selected))
            }
            _ => None,
        })
        .expect("main-page occurrence should render");
    let backlink_occurrence = rows
        .iter()
        .enumerate()
        .find_map(|(index, row)| match row {
            PageVisualRow::Content(row) if index > backlinks_start && row.block_id == block => {
                Some((index, row.selected))
            }
            _ => None,
        })
        .expect("backlink occurrence should render");
    assert!(!main_occurrence.1);
    assert!(backlink_occurrence.1);
    assert_eq!(cursor, Some((backlink_occurrence.0, 0)));
    let diagrams: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            PageVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram => {
                Some((index, row.block_id, row.text.as_ref()))
            }
            _ => None,
        })
        .collect();
    assert!(!diagrams.is_empty());
    assert!(diagrams.iter().all(|(_, owner, _)| *owner == block));
    assert!(
        diagrams
            .iter()
            .any(|(index, _, _)| *index < backlinks_start)
    );
    assert!(
        diagrams
            .iter()
            .any(|(index, _, _)| *index > backlinks_start)
    );
    assert!(
        diagrams
            .iter()
            .any(|(_, _, line)| line.contains('─') || line.contains('→'))
    );
    assert!(!rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.text.contains("A[Main] --> B[Backlink]"))));
}

#[test]
fn test_build_page_visual_rows_with_header() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::Document;
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();
    let page = doc.get_or_create_page("My Project".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Hello");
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
    let config = VisualConfig::test_default();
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    // Should have page header + content
    // test_default: spacing.above=0, no separators, no ASCII art
    assert_eq!(rows.len(), 2); // 1 page header + 1 content

    // First row should be page header
    assert!(rows[0].is_page_header());
    assert_eq!(rows[0].page_name(), Some("My Project"));

    // Second row should be content
    match &rows[1] {
        PageVisualRow::Content(r) => {
            assert_eq!(r.text, "Hello");
            assert_eq!(r.block_id, block);
        }
        _ => panic!("Expected content row"),
    }

    // Cursor should be on content row (index 1)
    assert_eq!(cursor_pos, Some((1, 0)));
}

#[test]
fn test_build_page_visual_rows_property_separator() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use ratatui::style::{Color, Style};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_id = doc.add_property_block(&page_key, "tags:: project").unwrap();
    let content_id = doc.create_block_with_text("Content");
    doc.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(property_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(property_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    assert_eq!(rows.len(), 3);
    match &rows[0] {
        PageVisualRow::Content(row) => {
            assert_eq!(row.block_id, property_id);
        }
        _ => panic!("Expected property content row"),
    }
    match &rows[1] {
        PageVisualRow::PropertySeparator { text, style } => {
            assert_eq!(text, &"─".repeat(80));
            assert_eq!(*style, Style::default().fg(Color::DarkGray));
        }
        _ => panic!("Expected property separator row"),
    }
    match &rows[2] {
        PageVisualRow::Content(row) => {
            assert_eq!(row.block_id, content_id);
            assert_eq!(row.text, "Content");
        }
        _ => panic!("Expected content row"),
    }

    assert_eq!(cursor_pos, Some((0, 0)));
}

#[test]
fn test_build_page_visual_rows_no_separator_without_content() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_id = doc.add_property_block(&page_key, "tags:: project").unwrap();

    let cursor = Cursor::new(property_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(property_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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

    let (rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0], PageVisualRow::Content(_)));
    assert!(
        !rows
            .iter()
            .any(|row| matches!(row, PageVisualRow::PropertySeparator { .. }))
    );
}

#[test]
fn test_build_page_visual_rows_with_explicit_page_key_and_no_focus_renders_property_only_page() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_id = doc.add_property_block(&page_key, "tags:: project").unwrap();
    let empty_content_id = doc.create_block();
    doc.add_root_block_to_page(&page_key, empty_content_id);

    let cursor = Cursor::new(property_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    assert_eq!(rows.len(), 3);
    assert!(matches!(
        &rows[0],
        PageVisualRow::Content(row) if row.block_id == property_id && row.text == "tags:: project"
    ));
    assert!(matches!(rows[1], PageVisualRow::PropertySeparator { .. }));
    assert!(matches!(
        &rows[2],
        PageVisualRow::Content(row) if row.block_id == empty_content_id && row.text.is_empty()
    ));
    assert_eq!(cursor_pos, Some((0, 0)));
}

#[test]
fn test_build_page_visual_rows_ignores_trailing_empty_property_before_content() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use ratatui::style::{Color, Style};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let property_id = doc.add_property_block(&page_key, "tags:: project").unwrap();
    let _empty_property_id = doc.add_property_block(&page_key, "").unwrap();

    let content_id = doc.create_block();
    doc.get_block_mut(&content_id)
        .unwrap()
        .insert_text(0, "Content");
    doc.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(property_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(property_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    assert_eq!(rows.len(), 3);
    match &rows[0] {
        PageVisualRow::Content(row) => assert_eq!(row.block_id, property_id),
        _ => panic!("Expected non-empty property content row"),
    }
    match &rows[1] {
        PageVisualRow::PropertySeparator { text, style } => {
            assert_eq!(text, &"─".repeat(80));
            assert_eq!(*style, Style::default().fg(Color::DarkGray));
        }
        _ => panic!("Expected property separator row"),
    }
    match &rows[2] {
        PageVisualRow::Content(row) => {
            assert_eq!(row.block_id, content_id);
            assert_eq!(row.text, "Content");
        }
        _ => panic!("Expected content row"),
    }

    assert_eq!(cursor_pos, Some((0, 0)));
}

#[test]
fn test_build_page_visual_rows_keeps_active_trailing_empty_property_before_content() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use ratatui::style::{Color, Style};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let empty_property_id = doc.add_property_block(&page_key, "").unwrap();
    let content_id = doc.create_block_with_text("Content");
    doc.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(empty_property_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(empty_property_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    assert_eq!(rows.len(), 3);
    match &rows[0] {
        PageVisualRow::Content(row) => {
            assert_eq!(row.block_id, empty_property_id);
            assert_eq!(row.text, "");
        }
        _ => panic!("Expected active empty property content row"),
    }
    match &rows[1] {
        PageVisualRow::PropertySeparator { text, style } => {
            assert_eq!(text, &"─".repeat(80));
            assert_eq!(*style, Style::default().fg(Color::DarkGray));
        }
        _ => panic!("Expected property separator row"),
    }
    match &rows[2] {
        PageVisualRow::Content(row) => {
            assert_eq!(row.block_id, content_id);
            assert_eq!(row.text, "Content");
        }
        _ => panic!("Expected content row"),
    }

    assert_eq!(cursor_pos, Some((0, 0)));
}

#[test]
fn test_build_page_visual_rows_journal_page_uses_display_name_header() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::Document;
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal_display_name = crate::core::journal::format_journal_display_name(date, "%Y-%m-%d");
    let page = doc.get_or_create_page_with_key(
        crate::core::document::PageKey::from_name(&journal_name),
        journal_display_name.clone(),
    );
    let page_key = page.key.clone();
    let property_block = doc.add_property_block(&page_key, "mood:: focused").unwrap();
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Today");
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
    let config = VisualConfig::test_default();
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

    let (rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    // Isolated SinglePage journal pages render the normal page header with the display name.
    assert_eq!(rows.len(), 2); // Page header + content
    assert!(rows[0].is_page_header());
    assert_eq!(rows[0].page_name(), Some(journal_display_name.as_str()));
    assert!(!rows.iter().any(|row| matches!(
        row,
        PageVisualRow::Content(content) if content.block_id == property_block
    )));

    // Second row should be content
    match &rows[1] {
        PageVisualRow::Content(r) => {
            assert_eq!(r.text, "Today");
            assert_eq!(r.block_id, block);
        }
        _ => panic!("Expected content row"),
    }

    // Cursor should be on content row (index 1)
    assert_eq!(cursor_pos, Some((1, 0)));
}

#[test]
fn test_non_selected_rounded_table_renders_complete_frame_in_page_rows() {
    use crate::core::commands::EditorMode;
    use crate::core::config::{BorderStyle, VisualConfig};
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use unicode_width::UnicodeWidthStr;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let table_block = doc.create_block_with_text("| 😀 | A |\n|---|---|\n| 😀 | C |\n");
    let selected_block = doc.create_block_with_text("selected elsewhere");
    doc.add_root_block_to_page(&page_key, table_block);
    doc.add_root_block_to_page(&page_key, selected_block);

    let editor_mode = EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(selected_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    config.table.border_style = BorderStyle::Rounded;
    config.table.outer_border = true;
    config.table.inner_horizontal = true;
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

    let (rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let table_texts: Vec<String> = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == table_block => {
                Some(row.text.to_string())
            }
            _ => None,
        })
        .collect();

    let top = table_texts
        .iter()
        .find(|text| text.starts_with('╭') && text.ends_with('╮'))
        .expect("non-selected table should include rounded top frame row");
    let delimiter = table_texts
        .iter()
        .find(|text| text.starts_with('├') && text.ends_with('┤'))
        .expect("non-selected table delimiter should join frame sides");
    let body = table_texts
        .iter()
        .find(|text| text.starts_with('│') && text.contains('😀'))
        .expect("non-selected table should include wide Unicode body row");
    let bottom = table_texts
        .iter()
        .find(|text| text.starts_with('╰') && text.ends_with('╯'))
        .expect("non-selected table should include rounded bottom frame row");

    assert_eq!(
        UnicodeWidthStr::width(top.as_str()),
        UnicodeWidthStr::width(body.as_str())
    );
    assert_eq!(
        UnicodeWidthStr::width(delimiter.as_str()),
        UnicodeWidthStr::width(body.as_str())
    );
    assert_eq!(
        UnicodeWidthStr::width(bottom.as_str()),
        UnicodeWidthStr::width(body.as_str())
    );
}

/// Renders the Single Page view of `Target` where a block on `Source` with
/// `source_text` (and an optional child) links to it, and returns the trimmed
/// texts of that block's backlink-section rows following the code-block footer.
fn backlink_rows_after_code_footer(source_text: &str, child_text: Option<&str>) -> Vec<String> {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut document = Document::new();
    let target = PageKey::from_name("Target");
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Target".to_string());
    document.get_or_create_page("Source".to_string());
    let target_block = document.create_block_with_text("target content");
    document.add_root_block_to_page(&target, target_block);
    let backlink_block = document.create_block_with_text(source_text);
    document.add_root_block_to_page(&source, backlink_block);
    let mut owners = vec![backlink_block];
    if let Some(child_text) = child_text {
        let child = document.create_block_with_text(child_text);
        document.set_parent(&child, Some(backlink_block));
        owners.push(child);
    }
    let mut index = crate::core::index::LinkIndex::new();
    index.rebuild_from_document(&document);
    let editor_mode = EditorMode::Select {
        selected_block: Some(target_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(target_block);
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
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
    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&target));
    assert!(!had_error);

    let backlink_rows: Vec<&VisualRow> = rows
        .iter()
        .skip_while(
            |row| !matches!(row, PageVisualRow::BacklinksHeader { text, .. } if text == "Backlinks"),
        )
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if owners.contains(&row.block_id) => Some(row),
            _ => None,
        })
        .collect();
    let footer_idx = backlink_rows
        .iter()
        .position(|row| {
            matches!(
                row.code_block_role,
                Some(crate::ui::renderer::CodeBlockRole::Footer)
            )
        })
        .expect("backlink code block footer should exist");
    backlink_rows[footer_idx + 1..]
        .iter()
        .map(|row| row.text.trim().to_string())
        .collect()
}

#[test]
fn single_page_backlink_code_block_is_followed_directly_by_child_text() {
    let following = backlink_rows_after_code_footer(
        "See [[Target]]\n```bash\ngit log\n```",
        Some("Text after"),
    );
    assert_eq!(
        following,
        vec!["Text after"],
        "no blank row may follow the code block footer in the backlinks section"
    );
}

#[test]
fn single_page_backlink_code_block_is_followed_directly_by_inline_text() {
    let following =
        backlink_rows_after_code_footer("See [[Target]]\n```bash\ngit log\n```\nText after", None);
    assert_eq!(following, vec!["Text after"]);
}

#[test]
fn single_page_backlink_keeps_explicit_blank_line_after_code_block() {
    let following = backlink_rows_after_code_footer(
        "See [[Target]]\n```bash\ngit log\n```\n\nText after",
        None,
    );
    assert_eq!(following, vec!["", "Text after"]);
}

#[test]
fn single_page_code_footer_preserves_following_empty_block_for_closed_and_unclosed_fences() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    for fence in ["```\ncode\n```", "```\ncode"] {
        let mut document = Document::new();
        let page = PageKey::from_name("Code footer empty child");
        document.get_or_create_page("Code footer empty child".to_string());
        let code = document.create_block_with_text(fence);
        document.add_root_block_to_page(&page, code);
        let empty = document.create_block_with_text("");
        document.set_parent(&empty, Some(code));
        let mode = EditorMode::Select {
            selected_block: Some(empty),
            multi_block_selection: None,
            table_row_selection: None,
        };
        let config = VisualConfig::test_default();
        let links = crate::core::index::LinkIndex::new();
        let mut wrap = WrapCache::new();
        let mut format = FormatCache::new();
        let mut highlight = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let (rows, cursor, had_error) = {
            let mut renderer = ViewportRenderer::new(
                &document,
                &mode,
                &mut wrap,
                &mut format,
                &mut highlight,
                &mut viewport,
                80,
                &config,
                &links,
            );
            renderer.build_page_visual_rows(Some(&page))
        };
        assert!(!had_error);
        let footer = rows
            .iter()
            .position(|row| {
                matches!(row,
                    PageVisualRow::Content(row) if row.block_id == code
                        && row.code_block_role == Some(crate::ui::renderer::CodeBlockRole::Footer)
                )
            })
            .expect("code footer should exist");
        let after_footer: Vec<_> = rows
            .iter()
            .skip(footer + 1)
            .filter_map(|row| match row {
                PageVisualRow::Content(row) => Some(row),
                _ => None,
            })
            .collect();
        assert_eq!(after_footer.len(), 1, "exactly one row follows the footer");
        assert_eq!(
            after_footer[0].block_id, empty,
            "empty row remains source-owned"
        );
        assert!(after_footer[0].text.is_empty());
        assert_eq!(
            cursor.map(|(row, _)| rows.get(row).and_then(|row| match row {
                PageVisualRow::Content(content) => Some(content.block_id),
                _ => None,
            })),
            Some(Some(empty)),
            "cursor remains anchored to the empty block"
        );
    }
}
