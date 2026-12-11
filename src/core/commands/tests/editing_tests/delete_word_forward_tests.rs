use super::*;

// ===== DeleteWordForward Tests (K6) =====

#[test]
fn test_delete_word_forward_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "alpha beta gamma".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    let result = executor.execute(Command::DeleteWordForward);
    assert!(result.success);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "beta gamma");
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_word_forward_on_whitespace_removes_following_word() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "alpha   beta".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 5; // space after alpha
    }

    executor.execute(Command::DeleteWordForward);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "alpha");
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_delete_word_forward_unicode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "👍 bravo".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    executor.execute(Command::DeleteWordForward);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "bravo");
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_word_forward_merge_with_next_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = executor.document.create_block();
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    let page_key = crate::core::document::PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, parent);
    executor.document.set_parent(&b1, Some(parent));
    executor.document.set_parent(&b2, Some(parent));

    {
        let block1 = executor.document.get_block_mut(&b1).unwrap();
        block1.insert_text(0, "hello");
    }
    {
        let block2 = executor.document.get_block_mut(&b2).unwrap();
        block2.insert_text(0, " world");
    }

    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.block_id = b1;
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 5; // end of first block
    }

    let result = executor.execute(Command::DeleteWordForward);
    assert!(result.success);

    assert!(executor.document.get_block(&b2).is_none());
    let block1 = executor.document.get_block(&b1).unwrap();
    assert_eq!(block1.text_content(), "hello");
    assert_eq!(cursor_block_id(&executor), b1);
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_delete_word_forward_merge_reparents_next_children() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = executor.document.create_block();
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    let c1 = executor.document.create_block();
    let page_key = crate::core::document::PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, parent);
    executor.document.set_parent(&b1, Some(parent));
    executor.document.set_parent(&b2, Some(parent));
    executor.document.set_parent(&c1, Some(b2));

    executor
        .document
        .get_block_mut(&b1)
        .unwrap()
        .insert_text(0, "a");
    executor
        .document
        .get_block_mut(&b2)
        .unwrap()
        .insert_text(0, " b");
    set_cursor(&mut executor, b1, 1);

    let result = executor.execute(Command::DeleteWordForward);
    assert!(result.success);

    assert!(executor.document.get_block(&b2).is_none());
    assert_eq!(executor.document.get_block(&b1).unwrap().children, vec![c1]);
    assert_eq!(executor.document.get_block(&c1).unwrap().parent, Some(b1));
}

#[test]
fn test_delete_word_forward_merge_undo_restores_reparented_children() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = executor.document.create_block();
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    let c1 = executor.document.create_block();
    let page_key = crate::core::document::PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, parent);
    executor.document.set_parent(&b1, Some(parent));
    executor.document.set_parent(&b2, Some(parent));
    executor.document.set_parent(&c1, Some(b2));

    executor
        .document
        .get_block_mut(&b1)
        .unwrap()
        .insert_text(0, "a");
    executor
        .document
        .get_block_mut(&b2)
        .unwrap()
        .insert_text(0, " b");
    set_cursor(&mut executor, b1, 1);

    let merge_result = executor.execute(Command::DeleteWordForward);
    assert!(merge_result.success);
    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    assert!(executor.document.get_block(&b2).is_some());
    assert_eq!(executor.document.get_block(&b1).unwrap().children.len(), 0);
    assert_eq!(executor.document.get_block(&b2).unwrap().children, vec![c1]);
    assert_eq!(executor.document.get_block(&c1).unwrap().parent, Some(b2));
}

#[test]
fn test_delete_word_forward_no_next_block_is_noop_success() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    let text_len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text
        .len_bytes();
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = text_len;
    }

    let result = executor.execute(Command::DeleteWordForward);
    assert!(result.success);
}
