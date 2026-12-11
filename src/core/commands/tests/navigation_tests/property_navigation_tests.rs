use super::*;

// ===== Property Block Navigation Tests (REFACTOR-09) =====

#[test]
fn test_move_down_from_property_to_content() {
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
        .add_property_block(&page_key, "tags:: project");
    executor
        .document
        .add_property_block(&page_key, "author:: John Doe");

    // Add content blocks
    let content1 = executor.document.create_block();
    executor
        .document
        .get_block_mut(&content1)
        .unwrap()
        .insert_text(0, "First content");
    executor
        .document
        .add_root_block_to_page(&page_key, content1);

    // Get property blocks
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert_eq!(property_blocks.len(), 2);
    let first_property = property_blocks[0].0;
    let second_property = property_blocks[1].0;

    // Start at first property block
    set_cursor(&mut executor, first_property, 0);

    // Move down to second property block
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), second_property);

    // Move down to first content block
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), content1);
}

#[test]
fn test_move_up_from_content_to_property() {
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
        .add_property_block(&page_key, "tags:: project");

    // Add content blocks
    let content1 = executor.document.create_block();
    executor
        .document
        .get_block_mut(&content1)
        .unwrap()
        .insert_text(0, "First content");
    executor
        .document
        .add_root_block_to_page(&page_key, content1);

    // Get property blocks
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert_eq!(property_blocks.len(), 1);
    let first_property = property_blocks[0].0;

    // Start at content block
    set_cursor(&mut executor, content1, 0);

    // Move up to property block
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), first_property);
}

#[test]
fn test_navigation_between_multiple_properties() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("test-page");

    // Create the page first
    executor
        .document
        .get_or_create_page("test-page".to_string());

    // Add multiple property blocks with complete line text
    // REFACTOR2-10: Use complete property line text
    executor
        .document
        .add_property_block(&page_key, "tags:: project, work");
    executor
        .document
        .add_property_block(&page_key, "alias:: Test");
    executor
        .document
        .add_property_block(&page_key, "author:: John Doe");

    // Get property blocks
    let property_blocks = executor.document.get_property_blocks(&page_key);
    assert_eq!(property_blocks.len(), 3);
    let prop1 = property_blocks[0].0;
    let prop2 = property_blocks[1].0;
    let prop3 = property_blocks[2].0;

    // Start at first property
    set_cursor(&mut executor, prop1, 0);

    // Navigate down through all properties
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), prop2);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), prop3);

    // Navigate back up
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), prop2);

    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), prop1);
}

#[test]
fn test_next_block_skips_collapsed_children() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));

    let page_key = executor
        .document
        .find_page_of_block(&parent)
        .unwrap()
        .key
        .clone();
    let sibling = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, sibling);

    executor.document.get_block_mut(&parent).unwrap().collapsed = true;

    assert_eq!(executor.next_block_in_page(parent), Some(sibling));
}

#[test]
fn test_move_down_skips_children_of_collapsed_top_level_blocks() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();

    let root1 = cursor_block_id(&executor);
    let child1 = executor.document.create_block();
    executor.document.set_parent(&child1, Some(root1));

    let root2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, root2);
    let child2 = executor.document.create_block();
    executor.document.set_parent(&child2, Some(root2));

    executor.document.get_block_mut(&root1).unwrap().collapsed = true;
    executor.document.get_block_mut(&root2).unwrap().collapsed = true;

    set_cursor(&mut executor, root1, 0);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), root2);
}

#[test]
fn test_move_down_from_hidden_child_normalizes_then_moves_to_next_visible_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();

    let root1 = cursor_block_id(&executor);
    let hidden_child = executor.document.create_block();
    executor.document.set_parent(&hidden_child, Some(root1));

    let root2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, root2);
    let root2_child = executor.document.create_block();
    executor.document.set_parent(&root2_child, Some(root2));

    executor.document.get_block_mut(&root1).unwrap().collapsed = true;
    executor.document.get_block_mut(&root2).unwrap().collapsed = true;

    set_cursor(&mut executor, hidden_child, 0);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), root2);
}
