use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::PageKey;
use sinota::core::index::LinkIndex;
use sinota::ui::quick_open::{QuickOpenResult, QuickOpenState, block_list_preview};
use std::cell::RefCell;
use std::rc::Rc;

/// AC-QCS1: Page Results Still Work
/// Given: QuickOpen with query "nav"
/// When: Pages "Navigation" and "Naval" exist
/// Then: Both pages shown in PAGES section
#[test]
fn ac_qcs1_page_results_still_work() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create pages
    let nav_key = PageKey::from_name("Navigation");
    let naval_key = PageKey::from_name("Naval");
    exec.document.get_or_create_page("Navigation".to_string());
    exec.document.get_or_create_page("Naval".to_string());

    // Add root blocks to pages
    let nav_block = exec.document.create_block();
    let naval_block = exec.document.create_block();
    exec.document.add_root_block_to_page(&nav_key, nav_block);
    exec.document
        .add_root_block_to_page(&naval_key, naval_block);

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "nav".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify both pages are in results
    assert!(state.results.len() >= 2, "Expected at least 2 page results");

    let page_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Page { .. }))
        .collect();

    assert_eq!(page_results.len(), 2, "Expected exactly 2 page results");

    // Verify page names
    let page_names: Vec<String> = page_results
        .iter()
        .map(|r| match r {
            QuickOpenResult::Page { display_name, .. } => display_name.clone(),
            _ => panic!("Expected Page result"),
        })
        .collect();

    assert!(page_names.contains(&"Navigation".to_string()));
    assert!(page_names.contains(&"Naval".to_string()));
}

/// AC-QCS2: Block Results Shown
/// Given: Block contains "browser-like navigation"
/// When: Query is "navigation"
/// Then: Block shown in BLOCKS section with context preview
#[test]
fn ac_qcs2_block_results_shown() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page with block containing "browser-like navigation"
    let page_key = PageKey::from_name("Test Page");
    exec.document.get_or_create_page("Test Page".to_string());
    let block = exec.document.create_block();
    exec.document.add_root_block_to_page(&page_key, block);
    exec.document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "This is a test of browser-like navigation with history");

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "navigation".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify block result exists
    let block_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
        .collect();

    assert!(
        !block_results.is_empty(),
        "Expected at least 1 block result"
    );

    // Verify text contains "navigation"
    let text = match block_results[0] {
        QuickOpenResult::Block { text, .. } => text,
        _ => panic!("Expected Block result"),
    };

    assert!(
        text.contains("navigation"),
        "Block text should contain 'navigation'"
    );
}

/// AC-QCS3: Hybrid Results Displayed
/// Given: Page "Navigation" exists, block contains "navigation history"
/// When: Query is "navigation"
/// Then: Both page and block shown, page in PAGES section, block in BLOCKS section
#[test]
fn ac_qcs3_hybrid_results_displayed() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page "Navigation"
    let nav_key = PageKey::from_name("Navigation");
    exec.document.get_or_create_page("Navigation".to_string());
    let nav_block = exec.document.create_block();
    exec.document.add_root_block_to_page(&nav_key, nav_block);

    // Create another page with block containing "navigation history"
    let other_key = PageKey::from_name("Other Page");
    exec.document.get_or_create_page("Other Page".to_string());
    let other_block = exec.document.create_block();
    exec.document
        .add_root_block_to_page(&other_key, other_block);
    exec.document
        .get_block_mut(&other_block)
        .unwrap()
        .insert_text(0, "This page has navigation history feature");

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "navigation".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify both page and block results exist
    let page_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Page { .. }))
        .collect();

    let block_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
        .collect();

    assert!(!page_results.is_empty(), "Expected at least 1 page result");
    assert!(
        !block_results.is_empty(),
        "Expected at least 1 block result"
    );
}

/// AC-QCS4: Context Preview Correct
/// Given: Block text is "This is a test of browser-like navigation with history"
/// When: Query is "navigation"
/// Then: The list preview is compact and still contains the match context
#[test]
fn ac_qcs4_context_preview_correct() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page with specific block text
    let page_key = PageKey::from_name("Test Page");
    exec.document.get_or_create_page("Test Page".to_string());
    let block = exec.document.create_block();
    exec.document.add_root_block_to_page(&page_key, block);
    exec.document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "This is a test of browser-like navigation with history");

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "navigation".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify preview
    let block_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
        .collect();

    assert!(
        !block_results.is_empty(),
        "Expected at least 1 block result"
    );

    let text = match block_results[0] {
        QuickOpenResult::Block { text, .. } => text,
        _ => panic!("Expected Block result"),
    };

    let preview = block_list_preview(text, "navigation");

    // Block preview should be single-line and still contain the match context
    assert!(
        !preview.contains('\n'),
        "Block preview should stay single-line"
    );
    assert!(
        preview.contains("navigation"),
        "Block preview should contain the navigation match"
    );
}

/// AC-QCS5: Navigate to Block
/// Given: Block match selected in QuickOpen
/// When: User presses Enter
/// Then: Page opens, cursor positioned at start of matched block
#[test]
fn ac_qcs5_navigate_to_block() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page with block containing "navigation"
    let page_key = PageKey::from_name("Test Page");
    exec.document.get_or_create_page("Test Page".to_string());
    let block = exec.document.create_block();
    exec.document.add_root_block_to_page(&page_key, block);
    exec.document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "This block has navigation feature");

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "navigation".chars() {
        state.insert_char(c, &exec.document);
    }

    // Get the block result
    let block_result = state
        .results
        .iter()
        .find(|r| matches!(r, QuickOpenResult::Block { .. }))
        .expect("Expected at least 1 block result");

    // Execute OpenPageAndJumpToBlock command
    let (result_page_key, result_block_id) = match block_result {
        QuickOpenResult::Block {
            page_key, block_id, ..
        } => (page_key.clone(), *block_id),
        _ => panic!("Expected Block result"),
    };

    let result = exec.execute(Command::OpenPageAndJumpToBlock {
        page_key: result_page_key.clone(),
        block_id: result_block_id,
    });

    assert!(result.success, "Command should succeed");

    // Verify cursor is at the block
    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(
        cursor.block_id, result_block_id,
        "Cursor should be at the matched block"
    );
    assert_eq!(cursor.byte_offset, 0, "Cursor should be at start of block");
}

/// AC-QCS18: Navigate to Block with Collapsed Ancestor
/// Given: Block match selected in QuickOpen where an ancestor is collapsed
/// When: User presses Enter
/// Then: Collapsed ancestors are expanded and cursor is positioned at matched block
#[test]
fn ac_qcs18_navigate_to_block_expands_collapsed_ancestors() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name("Collapsed Page");
    exec.document
        .get_or_create_page("Collapsed Page".to_string());

    let parent = exec.document.create_block();
    exec.document.add_root_block_to_page(&page_key, parent);
    exec.document
        .get_block_mut(&parent)
        .unwrap()
        .insert_text(0, "Parent");

    let child = exec.document.create_block();
    exec.document
        .get_block_mut(&child)
        .unwrap()
        .insert_text(0, "needle result");
    exec.document.set_parent(&child, Some(parent));

    exec.document.get_block_mut(&parent).unwrap().collapsed = true;

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "needle".chars() {
        state.insert_char(c, &exec.document);
    }

    let block_result = state
        .results
        .iter()
        .find(|r| matches!(r, QuickOpenResult::Block { block_id, .. } if *block_id == child))
        .expect("Expected child block result");

    let (result_page_key, result_block_id) = match block_result {
        QuickOpenResult::Block {
            page_key, block_id, ..
        } => (page_key.clone(), *block_id),
        _ => panic!("Expected Block result"),
    };

    let result = exec.execute(Command::OpenPageAndJumpToBlock {
        page_key: result_page_key,
        block_id: result_block_id,
    });

    assert!(result.success, "Command should succeed");
    assert!(
        !exec.document.get_block(&parent).unwrap().collapsed,
        "Parent should be expanded"
    );

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode after jump");
    assert_eq!(
        cursor.block_id, child,
        "Cursor should be at the matched child block"
    );
    assert_eq!(cursor.byte_offset, 0, "Cursor should be at start of block");
}

/// AC-QCS6: Empty Query Shows No Results (v1.1 behavior)
/// Given: QuickOpen open with empty query
/// When: User has not typed anything
/// Then: No results shown (changed from v1.0)
#[test]
fn ac_qcs6_empty_query_shows_pages_only() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create pages and blocks with content
    let page1_key = PageKey::from_name("Page One");
    let page2_key = PageKey::from_name("Page Two");
    exec.document.get_or_create_page("Page One".to_string());
    exec.document.get_or_create_page("Page Two".to_string());

    let block1 = exec.document.create_block();
    let block2 = exec.document.create_block();
    exec.document.add_root_block_to_page(&page1_key, block1);
    exec.document.add_root_block_to_page(&page2_key, block2);
    exec.document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "This block has some content");
    exec.document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Another block with text");

    // Open QuickOpen with empty query
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);

    // Verify no results shown (v1.1 behavior)
    assert_eq!(
        state.results.len(),
        0,
        "Expected no results with empty query (v1.1 behavior)"
    );
}

/// AC-QCS7: Scrolling Works for Many Results
/// Given: 20 block matches exist
/// When: User presses ↓ repeatedly
/// Then: Results scroll, selection moves through all results
#[test]
fn ac_qcs7_scrolling_works_for_many_results() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 20 blocks with "test" in them
    for i in 0..20 {
        let page_key = PageKey::from_name(&format!("Page {}", i));
        exec.document.get_or_create_page(format!("Page {}", i));
        let block = exec.document.create_block();
        exec.document.add_root_block_to_page(&page_key, block);
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("This is test block number {}", i));
    }

    // Open QuickOpen and search
    let mut state = QuickOpenState::new(100); // High limit to get all results
    state.open(&exec.document);
    for c in "test".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify we have many block results
    let block_results: Vec<_> = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
        .collect();

    assert_eq!(block_results.len(), 20, "Expected 20 block results");

    // Verify selection can move through all results
    assert_eq!(state.selected, 0, "Selection should start at 0");

    // Move down 10 times
    for _ in 0..10 {
        state.move_selection(1);
    }
    assert_eq!(state.selected, 10, "Selection should be at index 10");

    // Move down 10 more times: the synthetic create row adds one extra selectable entry
    for _ in 0..10 {
        state.move_selection(1);
    }
    assert_eq!(state.selected, 20, "Selection should reach the create row");

    state.move_selection(1);
    assert_eq!(
        state.selected, 20,
        "Selection should clamp at the last result"
    );
}

/// AC-QCS8: Dialog Size Adapts to Content
/// Given: Query returns 2 pages and 3 blocks
/// When: Dialog is displayed
/// Then: Results are limited by max_results, plus the optional create-new row
#[test]
fn ac_qcs8_dialog_size_adapts_to_content() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 2 pages with "nav" prefix
    exec.document.get_or_create_page("Navigation".to_string());
    exec.document.get_or_create_page("Naval".to_string());

    let nav_key = PageKey::from_name("Navigation");
    let naval_key = PageKey::from_name("Naval");
    let nav_block = exec.document.create_block();
    let naval_block = exec.document.create_block();
    exec.document.add_root_block_to_page(&nav_key, nav_block);
    exec.document
        .add_root_block_to_page(&naval_key, naval_block);

    // Create 3 blocks with "navigation" in content
    for i in 0..3 {
        let page_key = PageKey::from_name(&format!("Page {}", i));
        exec.document.get_or_create_page(format!("Page {}", i));
        let block = exec.document.create_block();
        exec.document.add_root_block_to_page(&page_key, block);
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("This has navigation feature {}", i));
    }

    // Open QuickOpen with small max_results
    let mut state = QuickOpenState::new(10);
    state.open(&exec.document);
    for c in "nav".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify results are present but limited
    assert!(
        state.results.len() >= 5,
        "Expected at least 5 results (2 pages + 3 blocks)"
    );
    assert!(
        state.results.len() <= 10,
        "Results should be limited by max_results"
    );
}

/// AC-QCS9: Dialog Size Respects Maximum
/// Given: Query returns many results
/// When: Dialog is displayed
/// Then: Results are limited by max_results setting
#[test]
fn ac_qcs9_dialog_size_respects_maximum() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create many blocks with "test" (but pages with different names to avoid page matches)
    for i in 0..50 {
        let page_key = PageKey::from_name(&format!("Page {}", i));
        exec.document.get_or_create_page(format!("Page {}", i));
        let block = exec.document.create_block();
        exec.document.add_root_block_to_page(&page_key, block);
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("This is test content number {}", i));
    }

    // Open QuickOpen with max_results limit
    let max_results = 20;
    let mut state = QuickOpenState::new(max_results);
    state.open(&exec.document);
    for c in "test".chars() {
        state.insert_char(c, &exec.document);
    }

    // Verify results are limited. The create-new row may appear in addition to the capped matches.
    assert!(
        state.results.len() <= max_results + 1,
        "Results should be limited to max_results plus optional create row ({}), but got {}",
        max_results,
        state.results.len()
    );
}

/// AC-QCS19: Inline Tag + Page Tag koexistieren in derselben Query
/// Given: Ein Block enthält `#meeting` und eine normale Seite enthält `tags:: Meeting`
/// When: Query ist "meeting"
/// Then: Quick Open enthält sowohl ein `Tag`-Result als auch ein `PageTagValue`-Result
#[test]
fn ac_qcs19_inline_and_page_tags_coexist() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index.clone(), 1000);

    let page_key = PageKey::from_name("Alpha");
    exec.document.get_or_create_page("Alpha".to_string());
    exec.document
        .add_property_block(&page_key, "tags:: Meeting");
    let block = exec.document.create_block();
    exec.document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Discuss #meeting");
    exec.document.add_root_block_to_page(&page_key, block);

    link_index
        .borrow_mut()
        .rebuild_from_document(&exec.document);

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    {
        let index_ref = link_index.borrow();
        state.set_input_with_index("meeting".to_string(), &exec.document, Some(&index_ref));
    }

    let tag_pos = state
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::Tag { .. }))
        .expect("expected inline tag result");
    let page_tag_pos = state
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::PageTagValue { .. }))
        .expect("expected page-tag value result");

    assert!(
        tag_pos < page_tag_pos,
        "inline TAG result should appear before PAGE TAG result"
    );
}

/// AC-QCS20: Empty Query zeigt keine Page-Tag-Werte
#[test]
fn ac_qcs20_empty_query_does_not_show_page_tags() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index.clone(), 1000);

    let page_key = PageKey::from_name("Alpha");
    exec.document.get_or_create_page("Alpha".to_string());
    exec.document
        .add_property_block(&page_key, "tags:: Meeting");
    link_index
        .borrow_mut()
        .rebuild_from_document(&exec.document);

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);

    assert!(
        !state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::PageTagValue { .. })),
        "empty query must not show page tag values"
    );
}

/// AC-QCS21: Create-Row koexistiert mit Page-Tag-Result
#[test]
fn ac_qcs21_create_row_coexists_with_page_tag_results() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index.clone(), 1000);

    let page_key = PageKey::from_name("Alpha");
    exec.document.get_or_create_page("Alpha".to_string());
    exec.document
        .add_property_block(&page_key, "tags:: Meeting");
    link_index
        .borrow_mut()
        .rebuild_from_document(&exec.document);

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    {
        let index_ref = link_index.borrow();
        state.set_input_with_index("meet".to_string(), &exec.document, Some(&index_ref));
    }

    assert!(
        state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::PageTagValue { .. })),
        "expected page-tag value result"
    );
    assert!(
        state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::CreateNewPage { .. })),
        "expected create-new row to coexist with page-tag results"
    );
}

/// AC-QCS22: Öffnen des Page-Tag-Resultats führt zum Property-Value-Browse-Target
#[test]
fn ac_qcs22_page_tag_opens_property_value_target() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index.clone(), 1000);

    let page_key = PageKey::from_name("Alpha");
    exec.document.get_or_create_page("Alpha".to_string());
    exec.document
        .add_property_block(&page_key, "tags:: Meeting");
    link_index
        .borrow_mut()
        .rebuild_from_document(&exec.document);

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    {
        let index_ref = link_index.borrow();
        state.set_input_with_index("meeting".to_string(), &exec.document, Some(&index_ref));
    }

    let canonical_value = state
        .results
        .iter()
        .find_map(|result| match result {
            QuickOpenResult::PageTagValue {
                canonical_value, ..
            } => Some(canonical_value.clone()),
            _ => None,
        })
        .expect("expected page-tag value result");

    let result = exec.execute(Command::OpenPageByName {
        query: format!("property:tags/{canonical_value}"),
    });
    assert!(result.success);
    assert!(matches!(
        exec.current_view_target(),
        sinota::core::view_state::ViewTarget::PropertyValueTarget {
            property_key,
            property_value
        } if property_key == "tags" && property_value == "meeting"
    ));
}
