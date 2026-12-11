use super::*;

// ===== SplitBlock Tests =====

#[test]
fn test_split_block_in_middle() {
    // Acceptance test A3: Split "hello world" at position 5
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    executor.document.set_parent(&child_id, Some(parent_id));

    // Insert text
    executor.execute(Command::InsertText {
        text: "hello world".to_string(),
    });

    // Move cursor to position 5 (after "hello")
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 5);

    // Split block
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Check that we have two blocks
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);

    // First block should have "hello"
    let first_block = executor.document.get_block(&child_id).unwrap();
    assert_eq!(first_block.text_content(), "hello");

    // Second block should have " world"
    let second_block_id = parent.children[1];
    let second_block = executor.document.get_block(&second_block_id).unwrap();
    assert_eq!(second_block.text_content(), " world");

    // Cursor should be at start of second block
    assert_eq!(cursor_block_id(&executor), second_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_inside_table_segment_inserts_line_break_in_same_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    let table_text = "| Name | Owner |\n| --- | --- |\n| Core | Team |\n";
    executor.execute(Command::InsertText {
        text: table_text.to_string(),
    });

    let insert_at = table_text.find("Core").expect("Core must exist") + 2;
    set_cursor(&mut executor, block_id, insert_at);
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        1,
        "table enter must not split block"
    );
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), insert_at + 1);

    let updated = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(updated.contains("Co\nre"));

    let last_transaction = executor.undo_stack.last().expect("transaction expected");
    assert!(matches!(last_transaction.command, Command::SplitBlock));

    assert!(executor.execute(Command::Undo).success);
    let undone = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert_eq!(undone, table_text);

    assert!(executor.execute(Command::Redo).success);
    let redone = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(redone.contains("Co\nre"));
}

#[test]
fn test_split_block_inside_later_table_segment_inserts_line_break_in_same_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    let table_text = concat!(
        "intro line\n",
        "| Name | Owner |\n",
        "| --- | --- |\n",
        "| Core | Team |\n",
        "between\n",
        "| Env | Value |\n",
        "| --- | --- |\n",
        "| prod | live |\n"
    );
    executor.execute(Command::InsertText {
        text: table_text.to_string(),
    });

    let insert_at = table_text.find("prod").expect("prod must exist") + 2;
    set_cursor(&mut executor, block_id, insert_at);
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        1,
        "table enter must not split when cursor is inside a later table segment"
    );
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), insert_at + 1);

    let updated = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(updated.contains("pr\nod"));

    assert!(executor.execute(Command::Undo).success);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    let undone = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert_eq!(undone, table_text);
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), insert_at);

    assert!(executor.execute(Command::Redo).success);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    let redone = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(redone.contains("pr\nod"));
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), insert_at + 1);
}

#[test]
fn test_split_block_with_malformed_table_still_splits() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    let malformed = "| Name | Owner |\n| --x | --- |\n| Core | Team |\n";
    executor.execute(Command::InsertText {
        text: malformed.to_string(),
    });

    let split_at = malformed.find("Core").expect("Core must exist");
    set_cursor(&mut executor, block_id, split_at);
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        2,
        "malformed table should split block"
    );
}

#[test]
fn test_split_block_at_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    executor.document.set_parent(&child_id, Some(parent_id));

    // Insert text
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });

    // Cursor is already at end (position 5)
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Split block
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Check that we have two blocks
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);

    // First block should have "hello"
    let first_block = executor.document.get_block(&child_id).unwrap();
    assert_eq!(first_block.text_content(), "hello");

    // Second block should be empty
    let second_block_id = parent.children[1];
    let second_block = executor.document.get_block(&second_block_id).unwrap();
    assert_eq!(second_block.text_content(), "");

    // Cursor should be at start of second block
    assert_eq!(cursor_block_id(&executor), second_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_at_end_with_children_inserts_first_child() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "parent".to_string(),
    });

    let child_id = executor.document.create_block();
    executor.document.set_parent(&child_id, Some(parent_id));

    set_cursor(&mut executor, parent_id, "parent".len());

    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
    let new_child_id = parent.children[0];
    assert_ne!(new_child_id, child_id);
    assert_eq!(parent.children[1], child_id);

    assert_eq!(cursor_block_id(&executor), new_child_id);
    assert_eq!(cursor_byte_offset(&executor), 0);

    let new_child = executor.document.get_block(&new_child_id).unwrap();
    assert_eq!(new_child.text_content(), "");
    assert_eq!(new_child.parent, Some(parent_id));
}

#[test]
fn test_split_heading_at_end_auto_indents_when_enabled() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let heading_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "# Heading".to_string(),
    });
    set_cursor(&mut executor, heading_id, "# Heading".len());
    executor.set_auto_indent_after_heading_enter(true);

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let heading = executor.document.get_block(&heading_id).unwrap();
    assert_eq!(heading.children.len(), 1);
    let new_block_id = heading.children[0];
    assert_eq!(cursor_block_id(&executor), new_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_heading_at_end_keeps_sibling_when_disabled() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let heading_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "# Heading".to_string(),
    });
    set_cursor(&mut executor, heading_id, "# Heading".len());
    executor.set_auto_indent_after_heading_enter(false);

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[0], heading_id);

    let new_block_id = page.root_blocks[1];
    assert_eq!(cursor_block_id(&executor), new_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
    assert!(
        executor
            .document
            .get_block(&heading_id)
            .unwrap()
            .children
            .is_empty()
    );
}

#[test]
fn test_split_block_at_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    executor.document.set_parent(&child_id, Some(parent_id));

    // Insert text
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });

    // Move cursor to start
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Split block
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Check that we have two blocks
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);

    // First block (new) should be empty
    let first_block_id = parent.children[0];
    let first_block = executor.document.get_block(&first_block_id).unwrap();
    assert_eq!(first_block.text_content(), "");

    // Second block (original) should have "hello"
    let second_block = executor.document.get_block(&child_id).unwrap();
    assert_eq!(second_block.text_content(), "hello");

    // Cursor should move to new block at position 0
    assert_eq!(cursor_block_id(&executor), first_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_empty() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship with parent as a root block
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.remove_root_block(&child_id);
    executor.document.set_parent(&child_id, Some(parent_id));

    // Don't insert any text - block is empty

    // Split block
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Child should outdent to root after parent
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert!(parent.children.is_empty());

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[0], parent_id);
    assert_eq!(page.root_blocks[1], child_id);

    // Child remains empty and cursor stays in original block at position 0
    let child_block = executor.document.get_block(&child_id).unwrap();
    assert_eq!(child_block.text_content(), "");
    assert_eq!(cursor_block_id(&executor), child_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_empty_root_inserts_new_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let child_id = cursor_block_id(&executor);
    let page_key = PageKey::from_name(Page::DEFAULT_NAME);

    // Split empty root block (no parent to outdent)
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[1], child_id);

    // Cursor should stay in original block at position 0
    assert_eq!(cursor_block_id(&executor), child_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_empty_outdents_line_stable_and_adopts_following_siblings() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let parent_id = executor.document.create_block();
    let empty_id = cursor_block_id(&executor);
    let following_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.remove_root_block(&empty_id);
    executor.document.set_parent(&empty_id, Some(parent_id));
    executor.document.set_parent(&following_id, Some(parent_id));

    set_cursor(&mut executor, empty_id, 0);
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert!(parent.children.is_empty());

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![parent_id, empty_id]);

    let outdented = executor.document.get_block(&empty_id).unwrap();
    assert!(outdented.parent.is_none());
    assert_eq!(outdented.children, vec![following_id]);
    assert_eq!(
        executor.document.get_block(&following_id).unwrap().parent,
        Some(empty_id)
    );
}

#[test]
fn test_split_block_empty_outdent_line_stable_undo_redo_roundtrip() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let parent_id = executor.document.create_block();
    let empty_id = cursor_block_id(&executor);
    let following_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.remove_root_block(&empty_id);
    executor.document.set_parent(&empty_id, Some(parent_id));
    executor.document.set_parent(&following_id, Some(parent_id));

    set_cursor(&mut executor, empty_id, 0);
    assert!(executor.execute(Command::SplitBlock).success);
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert!(parent.children.is_empty());
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![parent_id, empty_id]);
    let outdented = executor.document.get_block(&empty_id).unwrap();
    assert_eq!(outdented.children, vec![following_id]);
    assert_eq!(
        executor.document.get_block(&following_id).unwrap().parent,
        Some(empty_id)
    );
}

#[test]
fn test_split_block_records_transaction() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    executor.document.set_parent(&child_id, Some(parent_id));

    executor.execute(Command::InsertText {
        text: "test".to_string(),
    });
    let undo_count = executor.undo_stack_len();

    executor.execute(Command::SplitBlock);

    assert_eq!(executor.undo_stack_len(), undo_count + 1);
    assert!(executor.can_undo());
}

#[test]
fn test_split_block_undo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up parent-child relationship
    let parent_id = executor.document.create_block();
    let child_id = cursor_block_id(&executor);
    executor.document.set_parent(&child_id, Some(parent_id));

    // Insert and split
    executor.execute(Command::InsertText {
        text: "hello world".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 5);
    executor.execute(Command::SplitBlock);

    // Verify split happened
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);

    // Undo split
    executor.execute(Command::Undo);

    // Should be back to one block with original text
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);

    let block = executor.document.get_block(&child_id).unwrap();
    assert_eq!(block.text_content(), "hello world");
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_split_block_at_start_undo_restores_exact_structure() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let original_block_id = cursor_block_id(&executor);
    let sibling_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, sibling_id);

    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    set_cursor(&mut executor, original_block_id, 0);

    assert!(executor.execute(Command::SplitBlock).success);

    let page_after_split = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_split.root_blocks.len(), 3);
    assert_eq!(page_after_split.root_blocks[2], sibling_id);

    assert!(executor.execute(Command::Undo).success);

    let page_after_undo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page_after_undo.root_blocks,
        vec![original_block_id, sibling_id],
        "Undo must remove the created block even when it was inserted before the original block"
    );

    let original_block = executor.document.get_block(&original_block_id).unwrap();
    assert_eq!(original_block.text_content(), "hello");
    assert_eq!(cursor_block_id(&executor), original_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_at_end_with_children_undo_restores_exact_structure() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "parent".to_string(),
    });

    let existing_child_id = executor.document.create_block();
    executor
        .document
        .set_parent(&existing_child_id, Some(parent_id));

    set_cursor(&mut executor, parent_id, "parent".len());
    assert!(executor.execute(Command::SplitBlock).success);

    let parent_after_split = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent_after_split.children.len(), 2);
    let created_child_id = parent_after_split.children[0];
    assert_ne!(created_child_id, existing_child_id);

    assert!(executor.execute(Command::Undo).success);

    let parent_after_undo = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent_after_undo.children, vec![existing_child_id]);
    assert!(
        executor.document.get_block(&created_child_id).is_none(),
        "Undo must remove the created first-child split block"
    );
    assert_eq!(cursor_block_id(&executor), parent_id);
    assert_eq!(cursor_byte_offset(&executor), "parent".len());
}

#[test]
fn test_split_block_redo_after_undo_restores_ordinary_split_structure() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let original_id = cursor_block_id(&executor);
    executor.document.set_parent(&original_id, Some(parent_id));

    executor.execute(Command::InsertText {
        text: "hello world".to_string(),
    });
    set_cursor(&mut executor, original_id, 5);

    assert!(executor.execute(Command::SplitBlock).success);
    let created_id = executor.document.get_block(&parent_id).unwrap().children[1];

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children, vec![original_id, created_id]);
    assert_eq!(
        executor
            .document
            .get_block(&original_id)
            .unwrap()
            .text_content(),
        "hello"
    );
    assert_eq!(
        executor
            .document
            .get_block(&created_id)
            .unwrap()
            .text_content(),
        " world"
    );
    assert_eq!(cursor_block_id(&executor), created_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_block_redo_after_undo_restores_end_with_children_first_child_placement() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let original_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "parent".to_string(),
    });

    let existing_child_id = executor.document.create_block();
    executor
        .document
        .set_parent(&existing_child_id, Some(original_id));

    set_cursor(&mut executor, original_id, "parent".len());
    assert!(executor.execute(Command::SplitBlock).success);

    let created_id = executor.document.get_block(&original_id).unwrap().children[0];
    assert_ne!(created_id, existing_child_id);

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);

    let original = executor.document.get_block(&original_id).unwrap();
    assert_eq!(original.children, vec![created_id, existing_child_id]);
    assert_eq!(
        executor.document.get_block(&created_id).unwrap().parent,
        Some(original_id)
    );
    assert_eq!(cursor_block_id(&executor), created_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_split_root_block_succeeds() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // The initial block created by OpenTodayJournal is a root block
    // (no parent, but registered in the page's root_blocks)
    let original_block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "test".to_string(),
    });

    // Split should succeed for root blocks
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Cursor should be in the new block
    assert_ne!(cursor_block_id(&executor), original_block_id);

    // The page should now have two root blocks
    let page = executor
        .document
        .find_page_of_block(&original_block_id)
        .unwrap();
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[0], original_block_id);
    assert_eq!(page.root_blocks[1], cursor_block_id(&executor));
}
