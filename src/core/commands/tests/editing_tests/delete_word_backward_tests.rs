use super::*;

// ===== DeleteWordBackward Tests (K5) =====

#[test]
fn test_delete_word_backward_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "alpha beta gamma".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 10; // at space after beta
    }

    let result = executor.execute(Command::DeleteWordBackward);
    assert!(result.success);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "alpha  gamma");
    assert_eq!(cursor_byte_offset(&executor), 6); // after "alpha "
}

#[test]
fn test_delete_word_backward_on_whitespace_removes_prev_word() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "alpha   beta".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 7; // in whitespace run
    }

    executor.execute(Command::DeleteWordBackward);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "beta");
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_word_backward_unicode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "👍 bravo".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 10; // end
    }

    executor.execute(Command::DeleteWordBackward);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "👍 ");
    assert_eq!(cursor_byte_offset(&executor), 5); // emoji (4 bytes) + space
}

#[test]
fn test_delete_word_backward_merge_with_previous_block() {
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
        block2.insert_text(0, "world");
    }
    set_cursor(&mut executor, b2, 0);

    let result = executor.execute(Command::DeleteWordBackward);
    assert!(result.success);

    assert!(executor.document.get_block(&b2).is_none());
    let block1 = executor.document.get_block(&b1).unwrap();
    assert_eq!(block1.text_content(), "world");
    assert_eq!(cursor_block_id(&executor), b1);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_word_backward_merge_reparents_current_children() {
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
        .insert_text(0, "b");
    set_cursor(&mut executor, b2, 0);

    let result = executor.execute(Command::DeleteWordBackward);
    assert!(result.success);

    assert!(executor.document.get_block(&b2).is_none());
    assert_eq!(executor.document.get_block(&b1).unwrap().children, vec![c1]);
    assert_eq!(executor.document.get_block(&c1).unwrap().parent, Some(b1));
}

#[test]
fn test_delete_word_backward_merge_undo_restores_reparented_children() {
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
        .insert_text(0, "b");
    set_cursor(&mut executor, b2, 0);

    let merge_result = executor.execute(Command::DeleteWordBackward);
    assert!(merge_result.success);
    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    assert!(executor.document.get_block(&b2).is_some());
    assert_eq!(executor.document.get_block(&b1).unwrap().children.len(), 0);
    assert_eq!(executor.document.get_block(&b2).unwrap().children, vec![c1]);
    assert_eq!(executor.document.get_block(&c1).unwrap().parent, Some(b2));
}

#[test]
fn test_delete_word_backward_no_prev_block_fails() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 0;
    }
    let result = executor.execute(Command::DeleteWordBackward);
    assert!(!result.success);
}

// ===== Unicode word boundaries (§4.4.1, §3.1.1) =====

/// Insert `text`, place the cursor at `offset`, run DeleteWordBackward and
/// return the resulting block text and cursor offset.
fn delete_word_backward_in(text: &str, offset: usize) -> (String, usize) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: text.to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = offset;
    }

    let result = executor.execute(Command::DeleteWordBackward);
    assert!(result.success);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    (block.text_content(), cursor_byte_offset(&executor))
}

#[test]
fn test_delete_word_backward_stops_at_hyphen() {
    assert_eq!(
        delete_word_backward_in("foo-bar", 7),
        ("foo-".to_string(), 4)
    );
}

#[test]
fn test_delete_word_backward_deletes_hyphen_segment() {
    assert_eq!(delete_word_backward_in("foo-", 4), ("foo".to_string(), 3));
}

#[test]
fn test_delete_word_backward_keeps_underscore_word_together() {
    assert_eq!(
        delete_word_backward_in("x foo_bar", 9),
        ("x ".to_string(), 2)
    );
}

#[test]
fn test_delete_word_backward_keeps_dotted_word_together() {
    assert_eq!(
        delete_word_backward_in("x foo.bar", 9),
        ("x ".to_string(), 2)
    );
}

#[test]
fn test_delete_word_backward_keeps_decimal_number_together() {
    assert_eq!(delete_word_backward_in("x 3.14", 6), ("x ".to_string(), 2));
}

#[test]
fn test_delete_word_backward_after_whitespace_removes_run_and_word() {
    assert_eq!(
        delete_word_backward_in("foo bar ", 8),
        ("foo ".to_string(), 4)
    );
}

#[test]
fn test_delete_word_backward_only_whitespace_deletes_to_block_start() {
    assert_eq!(delete_word_backward_in("   foo", 3), ("foo".to_string(), 0));
}

#[test]
fn test_delete_word_backward_does_not_split_combining_mark() {
    // "e" + U+0301 COMBINING ACUTE ACCENT forms one grapheme
    let text = "ab-cafe\u{301}";
    assert_eq!(
        delete_word_backward_in(text, text.len()),
        ("ab-".to_string(), 3)
    );
}

#[test]
fn test_delete_word_backward_does_not_split_emoji_zwj_sequence() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let text = format!("a-{family}");
    assert_eq!(
        delete_word_backward_in(&text, text.len()),
        ("a-".to_string(), 2)
    );
}

#[test]
fn test_delete_word_backward_merge_uses_word_boundaries() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = executor.document.create_block();
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    let page_key = crate::core::document::PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, parent);
    executor.document.set_parent(&b1, Some(parent));
    executor.document.set_parent(&b2, Some(parent));

    executor
        .document
        .get_block_mut(&b1)
        .unwrap()
        .insert_text(0, "foo-bar");
    executor
        .document
        .get_block_mut(&b2)
        .unwrap()
        .insert_text(0, " baz");
    set_cursor(&mut executor, b2, 0);

    let result = executor.execute(Command::DeleteWordBackward);
    assert!(result.success);

    assert!(executor.document.get_block(&b2).is_none());
    let block1 = executor.document.get_block(&b1).unwrap();
    assert_eq!(block1.text_content(), "foo- baz");
    assert_eq!(cursor_block_id(&executor), b1);
    assert_eq!(cursor_byte_offset(&executor), 4);
}
