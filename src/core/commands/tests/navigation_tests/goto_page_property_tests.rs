use super::*;

// ===== GoToPageProperty Tests (PP-19) =====

#[test]
fn test_goto_page_property_with_existing_properties_edit_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    // Create the page first
    executor
        .document
        .get_or_create_page("test-page".to_string());

    // Add property blocks to the page with complete line text
    // REFACTOR2-10: Use complete property line text
    executor
        .document
        .add_property_block(&page_key, "tags:: project, work");
    executor
        .document
        .add_property_block(&page_key, "alias:: Test");

    // Create content blocks and add to page
    let block1 = executor.document.create_block();
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);
    executor.document.add_root_block_to_page(&page_key, block2);

    // Set cursor to second block
    set_cursor(&mut executor, block2, 5);

    // Execute GoToPageProperty
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);

    // Cursor should be at start of first property block (tags)
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert!(!property_blocks.is_empty());
    let first_property_id = property_blocks[0].0;
    assert_eq!(cursor_block_id(&executor), first_property_id);
    assert_eq!(cursor_byte_offset(&executor), 0);

    // Mode should still be Edit
    assert!(matches!(executor.editor_mode, EditorMode::Edit { .. }));
}

#[test]
fn test_goto_page_property_with_existing_properties_select_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    // Create the page first
    executor
        .document
        .get_or_create_page("test-page".to_string());

    // Add property blocks to the page with complete line text
    // REFACTOR2-10: Use complete property line text
    executor
        .document
        .add_property_block(&page_key, "tags:: project");

    // Create content blocks and add to page
    let block1 = executor.document.create_block();
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);
    executor.document.add_root_block_to_page(&page_key, block2);

    // Set selected block to second block
    set_selected_block(&mut executor, Some(block2));

    // Execute GoToPageProperty
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);

    // First property block should be selected
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert!(!property_blocks.is_empty());
    let first_property_id = property_blocks[0].0;
    if let EditorMode::Select { selected_block, .. } = &executor.editor_mode {
        assert_eq!(*selected_block, Some(first_property_id));
    } else {
        panic!("Expected Select mode");
    }
}

#[test]
fn test_goto_page_property_without_properties_creates_property() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    // Create the page first
    executor
        .document
        .get_or_create_page("test-page".to_string());

    // Create block and add to page
    let block1 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);

    // Verify page has no property blocks initially
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert!(property_blocks.is_empty());

    // Set cursor to first block
    set_cursor(&mut executor, block1, 0);

    // Execute GoToPageProperty - should create empty property and navigate to it (PP-19)
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);

    // Verify property block was created
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert_eq!(property_blocks.len(), 1);

    // Verify cursor moved to the new property block
    if let EditorMode::Edit { cursor, .. } = &executor.editor_mode {
        assert_eq!(cursor.block_id, property_blocks[0].0);
        assert_eq!(cursor.byte_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_goto_page_property_preserves_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    // Create the page first
    executor
        .document
        .get_or_create_page("test-page".to_string());

    // Add property blocks with complete line text
    // REFACTOR2-10: Use complete property line text
    executor
        .document
        .add_property_block(&page_key, "tags:: test");

    // Create content block and add to page
    let block1 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);

    // Test in Edit mode
    set_cursor(&mut executor, block1, 0);
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert!(matches!(executor.editor_mode, EditorMode::Edit { .. }));

    // Test in Select mode
    set_selected_block(&mut executor, Some(block1));
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert!(matches!(executor.editor_mode, EditorMode::Select { .. }));
}

#[test]
fn test_p41_goto_page_property_toggle_returns_to_content() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    executor
        .document
        .get_or_create_page("test-page".to_string());
    executor
        .document
        .add_property_block(&page_key, "tags:: project");

    let content_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, content_id);
    executor
        .document
        .get_block_mut(&content_id)
        .unwrap()
        .insert_text(0, "content");

    set_cursor(&mut executor, content_id, 3);
    let original_block = cursor_block_id(&executor);
    let original_offset = cursor_byte_offset(&executor);

    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert_ne!(cursor_block_id(&executor), original_block);

    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), original_block);
    assert_eq!(cursor_byte_offset(&executor), original_offset);
}

#[test]
fn test_p41_goto_page_property_falls_back_to_content_without_return_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    executor
        .document
        .get_or_create_page("test-page".to_string());
    let property_id = executor
        .document
        .add_property_block(&page_key, "tags:: project")
        .unwrap();

    let content_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, content_id);

    set_cursor(&mut executor, property_id, 0);
    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), content_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_p41_goto_page_property_is_noop_in_journal_stream() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");
    executor
        .document
        .get_or_create_page("test-page".to_string());

    let block_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    set_cursor(&mut executor, block_id, 0);

    let today = chrono::Local::now().date_naive();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: today,
        loaded_range: DateRange::single(today),
    };

    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_id);
}

#[test]
fn test_p41_property_return_state_cleared_on_page_switch() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.document.get_or_create_page("page-a".to_string());
    let page_a = PageKey::from_name("page-a");
    executor
        .document
        .add_property_block(&page_a, "tags:: alpha");
    let content_a = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_a, content_a);
    set_cursor(&mut executor, content_a, 0);

    let result = executor.execute(Command::GoToPageProperty);
    assert!(result.success);
    assert!(executor.property_return_state.is_some());

    let result = executor.execute(Command::OpenPageByName {
        query: "page-b".to_string(),
    });
    assert!(result.success);
    assert!(executor.property_return_state.is_none());
}
