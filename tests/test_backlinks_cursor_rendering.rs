// Test for selection/focus rendering on backlink blocks
//
// Rendered backlink rows are read-only; navigation into them switches to
// Select mode rather than placing an edit cursor on the rendered row.

use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::config::VisualConfig;
use sinota::core::cursor::Cursor;
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use sinota::ui::renderer::ViewportRenderer;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn test_rendered_backlink_navigation_uses_selection_without_cursor() {
    // Create document
    let mut document = Document::new();

    // Create ProjectOverview page
    document.get_or_create_page("ProjectOverview".to_string());
    let overview_key = PageKey::from_name("ProjectOverview");
    let overview_block = document.create_block_with_text("This is the main page");
    document.add_root_block_to_page(&overview_key, overview_block);

    // Create FeatureRequest page with backlink
    document.get_or_create_page("FeatureRequest".to_string());
    let feature_key = PageKey::from_name("FeatureRequest");
    let feature_block = document.create_block_with_text("A child page for [[ProjectOverview]]");
    document.add_root_block_to_page(&feature_key, feature_block);

    // Create executor with cursor on overview_block
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = Cursor::new(overview_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index.clone(), 1000);
    rebuild_link_index(&mut executor);

    // Open ProjectOverview page
    let result = executor.execute(Command::OpenPageByName {
        query: "ProjectOverview".to_string(),
    });
    assert!(result.success, "Failed to open ProjectOverview");

    // Navigate down to backlink block
    let result = executor.execute(Command::MoveDown);
    assert!(result.success, "Failed to move down");

    // Verify selection is on backlink block
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(
            selected_block, feature_block,
            "Selection should be on backlink block"
        );
    }

    // Now build visual rows and check that renderer can locate the selected
    // backlink row even though editor mode is Select, not Edit.
    use sinota::core::format::FormatCache;
    use sinota::render::viewport::Viewport;
    use sinota::render::wrap::WrapCache;
    use sinota::ui::renderer::SyntaxHighlightCache;

    let config = VisualConfig::default();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();

    // Set viewport focus to current selected block
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        viewport.set_focus(selected_block);
    }

    let editor_mode = executor.editor_mode();
    let link_index_ref = link_index.borrow();

    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80, // wrap_width
        &config,
        &link_index_ref,
    );

    // Build page visual rows with page_key from view_mode
    let page_key = match &executor.view_mode {
        ViewMode::SinglePage(key) => Some(key.clone()),
        _ => None,
    };

    let (rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(page_key.as_ref());

    // Verify a focus position is calculated for the rendered backlink selection.
    assert!(
        cursor_pos.is_some(),
        "Rendered backlink selection should produce a focus position"
    );

    let (focus_row, _focus_col) = cursor_pos.unwrap();
    assert!(
        focus_row < rows.len(),
        "Focus row {} should be within rows (len={})",
        focus_row,
        rows.len()
    );
}
