use super::*;

// ===== DeleteBackward Merge Tests (C5) =====

#[test]
fn test_delete_backward_merge_basic() {
    // Acceptance test A4: Backspace merges blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Add text to both blocks
    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "hello");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "world");
    }

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    // Delete backward should merge
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);

    // Check that block2 is gone
    assert!(executor.document.get_block(&block2_id).is_none());

    // Check that block1 contains merged text
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "helloworld");

    // Check cursor is at merge boundary
    assert_eq!(cursor_block_id(&executor), block1_id);
    assert_eq!(cursor_byte_offset(&executor), 5); // After "hello"

    // Check that parent only has one child now
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0], block1_id);
}

#[test]
fn test_delete_backward_merge_empty_blocks() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two empty child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    // Delete backward should merge
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);

    // Check that block2 is gone
    assert!(executor.document.get_block(&block2_id).is_none());

    // Check that block1 is still empty
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "");

    // Check cursor is at start of block1
    assert_eq!(cursor_block_id(&executor), block1_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_backward_merge_into_parent_at_child_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = cursor_block_id(&executor);
    let child_id = executor.document.create_block();
    executor.document.set_parent(&child_id, Some(parent_id));

    {
        let parent = executor.document.get_block_mut(&parent_id).unwrap();
        parent.insert_text(0, "parent");
    }
    {
        let child = executor.document.get_block_mut(&child_id).unwrap();
        child.insert_text(0, "child");
    }

    set_cursor(&mut executor, child_id, 0);

    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);
    assert!(executor.document.get_block(&child_id).is_none());

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "parentchild");
    assert_eq!(cursor_block_id(&executor), parent_id);
    assert_eq!(cursor_byte_offset(&executor), 6);
}

#[test]
fn test_delete_backward_merge_with_children_reparents_to_previous() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();
    let grandchild_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));
    executor
        .document
        .set_parent(&grandchild_id, Some(block2_id));

    executor
        .document
        .get_block_mut(&block1_id)
        .unwrap()
        .insert_text(0, "a");
    executor
        .document
        .get_block_mut(&block2_id)
        .unwrap()
        .insert_text(0, "b");

    set_cursor(&mut executor, block2_id, 0);
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);
    assert!(executor.document.get_block(&block2_id).is_none());
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .text_content(),
        "ab"
    );
    assert_eq!(
        executor.document.get_block(&block1_id).unwrap().children,
        vec![grandchild_id]
    );
    assert_eq!(
        executor.document.get_block(&grandchild_id).unwrap().parent,
        Some(block1_id)
    );
}

#[test]
fn test_delete_backward_merge_into_last_descendant_for_root() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let root_id = cursor_block_id(&executor);
    let child_id = executor.document.create_block();
    executor.document.set_parent(&child_id, Some(root_id));

    let empty_root_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, empty_root_id);

    {
        let root = executor.document.get_block_mut(&root_id).unwrap();
        root.insert_text(0, "root");
    }
    {
        let child = executor.document.get_block_mut(&child_id).unwrap();
        child.insert_text(0, "child");
    }

    set_cursor(&mut executor, empty_root_id, 0);

    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);
    assert!(executor.document.get_block(&empty_root_id).is_none());

    let child = executor.document.get_block(&child_id).unwrap();
    assert_eq!(child.text_content(), "child");
    assert_eq!(cursor_block_id(&executor), child_id);
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_delete_backward_merge_with_unicode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Add unicode text to both blocks
    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "hello 👍");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "🌍 world");
    }

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    // Delete backward should merge
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);

    // Check merged text
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "hello 👍🌍 world");

    // Check cursor is at merge boundary (after "hello 👍")
    assert_eq!(cursor_block_id(&executor), block1_id);
    assert_eq!(cursor_byte_offset(&executor), 10); // "hello " (6) + "👍" (4)
}

#[test]
fn test_delete_backward_merge_undo() {
    // Acceptance test B4: Undo merge restores blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Add text to both blocks
    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "first");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "second");
    }

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    // Merge blocks
    executor.execute(Command::DeleteBackward);

    // Verify merge happened
    assert!(executor.document.get_block(&block2_id).is_none());
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "firstsecond");

    // Undo
    let result = executor.execute(Command::Undo);
    assert!(result.success);

    // Verify both blocks are restored
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "first");

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.text_content(), "second");

    // Verify cursor is restored to start of second block
    assert_eq!(cursor_block_id(&executor), block2_id);
    assert_eq!(cursor_byte_offset(&executor), 0);

    // Verify parent has both children again
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
}

#[test]
fn test_delete_backward_merge_undo_redo_roundtrip() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));
    executor
        .document
        .get_block_mut(&block1_id)
        .unwrap()
        .insert_text(0, "left");
    executor
        .document
        .get_block_mut(&block2_id)
        .unwrap()
        .insert_text(0, "right");

    set_cursor(&mut executor, block2_id, 0);
    let merge_result = executor.execute(Command::DeleteBackward);
    assert!(merge_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .text_content(),
        "leftright"
    );
    assert!(executor.document.get_block(&block2_id).is_none());

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .text_content(),
        "left"
    );
    assert_eq!(
        executor
            .document
            .get_block(&block2_id)
            .unwrap()
            .text_content(),
        "right"
    );

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .text_content(),
        "leftright"
    );
    assert!(executor.document.get_block(&block2_id).is_none());
}

#[test]
fn test_delete_backward_merge_invalidation() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    // Delete backward should merge
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);

    // Check invalidations include the merged block and viewport
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Block(block1_id))
    );
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Viewport)
    );
}

#[test]
fn test_delete_backward_merge_transaction_recorded() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Move cursor to start of second block
    set_cursor(&mut executor, block2_id, 0);

    let undo_count_before = executor.undo_stack_len();

    // Delete backward should merge
    executor.execute(Command::DeleteBackward);

    // Check that a transaction was recorded
    assert_eq!(executor.undo_stack_len(), undo_count_before + 1);
    assert!(executor.can_undo());
}
