// Test for Select mode navigation with backlink blocks
//
// This test verifies that arrow keys in Select mode can navigate:
// 1. FROM page content TO backlink blocks (Issue 1)
// 2. FROM backlink blocks BACK TO page content (Issue 2)

use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::cursor::Cursor;
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn test_select_mode_navigate_to_backlinks() {
    // Create document
    let mut document = Document::new();

    // Create ProjectOverview page with 2 blocks
    document.get_or_create_page("ProjectOverview".to_string());
    let overview_key = PageKey::from_name("ProjectOverview");
    let block1 = document.create_block_with_text("First block");
    let block2 = document.create_block_with_text("Second block");
    document.add_root_block_to_page(&overview_key, block1);
    document.add_root_block_to_page(&overview_key, block2);

    // Create FeatureRequest page with backlink
    document.get_or_create_page("FeatureRequest".to_string());
    let feature_key = PageKey::from_name("FeatureRequest");
    let backlink_block = document.create_block_with_text("A child page for [[ProjectOverview]]");
    document.add_root_block_to_page(&feature_key, backlink_block);

    // Create executor
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = Cursor::new(block1, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index.clone(), 1000);
    rebuild_link_index(&mut executor);

    // Open ProjectOverview page
    let result = executor.execute(Command::OpenPageByName {
        query: "ProjectOverview".to_string(),
    });
    assert!(result.success, "Failed to open ProjectOverview");

    // Switch to Select mode
    let result = executor.execute(Command::EnterSelectionMode);
    assert!(result.success, "Failed to enter Select mode");

    // Verify we're in Select mode on block1
    {
        let selected = executor.editor_mode().selected_block().unwrap();
        assert_eq!(selected, block1, "Should be on block1");
    }

    // Navigate down to block2
    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success, "Failed to navigate to block2");

    {
        let selected = executor.editor_mode().selected_block().unwrap();
        assert_eq!(selected, block2, "Should be on block2");
    }

    // **Issue 1 Test**: Navigate down from block2 to backlink block
    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success, "Failed to navigate to backlink block");

    {
        let selected = executor.editor_mode().selected_block().unwrap();
        assert_eq!(
            selected, backlink_block,
            "Should have navigated from page content to backlink block"
        );
    }

    // Verify we're still on ProjectOverview page
    match &executor.view_mode {
        ViewMode::SinglePage(page_key) => {
            assert_eq!(
                page_key.as_str(),
                "projectoverview",
                "Should still be on ProjectOverview page"
            );
        }
        _ => panic!("Should be in SinglePage mode"),
    }

    println!("✅ Issue 1 fixed: Can navigate FROM page content TO backlink blocks");

    // **Issue 2 Test**: Navigate up from backlink block back to block2
    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success, "Failed to navigate back to block2");

    {
        let selected = executor.editor_mode().selected_block().unwrap();
        assert_eq!(
            selected, block2,
            "Should have navigated from backlink block back to page content (block2)"
        );
    }

    println!("✅ Issue 2 fixed: Can navigate FROM backlink blocks BACK TO page content");

    // Navigate up one more time to block1
    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success, "Failed to navigate to block1");

    {
        let selected = executor.editor_mode().selected_block().unwrap();
        assert_eq!(selected, block1, "Should be back on block1");
    }

    println!("✅ Select mode navigation with backlinks works correctly in both directions");
}
