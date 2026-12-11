/*
#[test]
fn test_property_rendering_edit_mode() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use ratatui::style::Style;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Add properties to the page
    let page = doc.get_page_mut(&page_key).unwrap();
    page.properties.tags = vec!["project".to_string(), "work".to_string()];
    page.properties.aliases = vec!["Test Page".to_string()];
    page.properties
        .other
        .insert("status".to_string(), "active".to_string());

    // Add a content block
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Content");
    doc.add_root_block_to_page(&page_key, block);

    // Create renderer in Edit mode
    let cursor = Cursor::new(block, 0);
    let editor_mode = EditorMode::Edit { cursor, char_selection: None };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block); // Set focus so renderer knows which page to render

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

    // Should have: 1 page header + 3 property rows + 1 spacing row + 1 content row = 6 rows
    assert_eq!(rows.len(), 6);

    // First row: Page Header
    match &rows[0] {
        PageVisualRow::PageHeader { .. } => {
            // Correct - page header
        }
        _ => panic!("Expected PageHeader row"),
    }

    // Second row: tags::
    match &rows[1] {
        PageVisualRow::Property { key, value, text, style } => {
            assert_eq!(key, "tags");
            assert_eq!(value, "project, work");
            assert_eq!(text, "tags:: project, work");
            // Edit mode: default style (no special formatting)
            assert_eq!(*style, Style::default());
        }
        _ => panic!("Expected Property row for tags"),
    }

    // Third row: alias::
    match &rows[2] {
        PageVisualRow::Property { key, value, text, style } => {
            assert_eq!(key, "alias");
            assert_eq!(value, "Test Page");
            assert_eq!(text, "alias:: Test Page");
            assert_eq!(*style, Style::default());
        }
        _ => panic!("Expected Property row for alias"),
    }

    // Fourth row: status:: (alphabetically after alias)
    match &rows[3] {
        PageVisualRow::Property { key, value, text, style } => {
            assert_eq!(key, "status");
            assert_eq!(value, "active");
            assert_eq!(text, "status:: active");
            assert_eq!(*style, Style::default());
        }
        _ => panic!("Expected Property row for status"),
    }

    // Fifth row: PropertySeparator (non-selectable separator line)
    match &rows[4] {
        PageVisualRow::PropertySeparator { .. } => {
            // Correct - separator row between properties and content
        }
        _ => panic!("Expected PropertySeparator row"),
    }

    // Sixth row: Content
    match &rows[5] {
        PageVisualRow::Content(r) => {
            assert_eq!(r.text, "Content");
            assert_eq!(r.block_id, block);
        }
        _ => panic!("Expected Content row"),
    }
}

#[test]
fn test_property_rendering_select_mode() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use ratatui::style::{Color, Style};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Add properties
    let page = doc.get_page_mut(&page_key).unwrap();
    page.properties.tags = vec!["project".to_string()];

    // Add content block
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Content");
    doc.add_root_block_to_page(&page_key, block);

    // Create renderer in Select mode
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
    };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block); // Set focus so renderer knows which page to render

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

    // Should have: 1 page header + 1 property row + 1 spacing row + 1 content row = 4 rows
    assert_eq!(rows.len(), 4);

    // First row: Page Header
    match &rows[0] {
        PageVisualRow::PageHeader { .. } => {
            // Correct - page header
        }
        _ => panic!("Expected PageHeader row"),
    }

    // Second row: tags:: with gray style
    match &rows[1] {
        PageVisualRow::Property { key, text, style, .. } => {
            assert_eq!(key, "tags");
            assert_eq!(text, "tags:: project");
            // Select mode: gray/dimmed style
            assert_eq!(*style, Style::default().fg(Color::DarkGray));
        }
        _ => panic!("Expected Property row"),
    }

    // Third row: PropertySeparator
    match &rows[2] {
        PageVisualRow::PropertySeparator { .. } => {
            // Correct - separator row
        }
        _ => panic!("Expected PropertySeparator row"),
    }

    // Fourth row: Content
    match &rows[3] {
        PageVisualRow::Content(r) => {
            assert_eq!(r.text, "Content");
        }
        _ => panic!("Expected Content row"),
    }
}

#[test]
fn test_property_rendering_journal_page() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();
    // Create a journal page (YYYY_MM_DD format - note: underscore, not hyphen!)
    doc.get_or_create_page("2025_01_27".to_string());
    let page_key = PageKey::from_name("2025_01_27");

    // Add properties to journal page
    let page = doc.get_page_mut(&page_key).unwrap();
    page.properties.tags = vec!["daily".to_string()];

    // Add content block
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Journal entry");
    doc.add_root_block_to_page(&page_key, block);

    // Create renderer
    let cursor = Cursor::new(block, 0);
    let editor_mode = EditorMode::Edit { cursor, char_selection: None };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block); // Set focus so renderer knows which page to render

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

    // Journal pages should NOT render properties
    // Should have only 1 content row
    assert_eq!(rows.len(), 1);

    // First row should be content (no properties, no spacing)
    match &rows[0] {
        PageVisualRow::Content(r) => {
            assert_eq!(r.text, "Journal entry");
            assert_eq!(r.block_id, block);
        }
        _ => panic!("Expected Content row"),
    }
}

#[test]
fn test_property_spacing_not_selectable() {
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

    // Add properties
    let page = doc.get_page_mut(&page_key).unwrap();
    page.properties.tags = vec!["test".to_string()];

    // Add content block
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Content");
    doc.add_root_block_to_page(&page_key, block);

    // Create renderer
    let cursor = Cursor::new(block, 0);
    let editor_mode = EditorMode::Edit { cursor, char_selection: None };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block); // Set focus so renderer knows which page to render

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

    // Should have: 1 page header + 1 property + 1 spacing + 1 content = 4 rows
    assert_eq!(rows.len(), 4);

    // PropertySeparator row should have no block_id (not selectable)
    assert_eq!(rows[2].block_id(), None);
    assert_eq!(rows[2].text(), ""); // Empty text

    // Content row should have block_id (selectable)
    assert_eq!(rows[3].block_id(), Some(block));
}

#[test]
fn test_property_order() {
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

    // Add properties in non-alphabetical order
    let page = doc.get_page_mut(&page_key).unwrap();
    page.properties.tags = vec!["tag1".to_string()];
    page.properties.aliases = vec!["alias1".to_string()];
    page.properties
        .other
        .insert("zebra".to_string(), "last".to_string());
    page.properties
        .other
        .insert("alpha".to_string(), "first".to_string());

    // Add content block
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(0, "Content");
    doc.add_root_block_to_page(&page_key, block);

    // Create renderer
    let cursor = Cursor::new(block, 0);
    let editor_mode = EditorMode::Edit { cursor, char_selection: None };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block); // Set focus so renderer knows which page to render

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

    // Should have: 1 page header + tags, alias, alpha, zebra, spacing = 7 rows
    assert_eq!(rows.len(), 7);

    // First row: Page Header
    match &rows[0] {
        PageVisualRow::PageHeader { .. } => {
            // Correct - page header
        }
        _ => panic!("Expected PageHeader row"),
    }

    // Verify order: tags, alias, then alphabetically
    match &rows[1] {
        PageVisualRow::Property { key, .. } => assert_eq!(key, "tags"),
        _ => panic!("Expected tags first"),
    }
    match &rows[2] {
        PageVisualRow::Property { key, .. } => assert_eq!(key, "alias"),
        _ => panic!("Expected alias second"),
    }
    match &rows[3] {
        PageVisualRow::Property { key, .. } => assert_eq!(key, "alpha"),
        _ => panic!("Expected alpha third (alphabetically)"),
    }
    match &rows[4] {
        PageVisualRow::Property { key, .. } => assert_eq!(key, "zebra"),
        _ => panic!("Expected zebra fourth (alphabetically)"),
    }
    match &rows[5] {
        PageVisualRow::PropertySeparator { .. } => {
            // Correct - separator row
        }
        _ => panic!("Expected PropertySeparator row"),
    }
}
*/
