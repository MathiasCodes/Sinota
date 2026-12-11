use super::*;

// ===== Word-wise Navigation Tests (K4) =====

#[test]
fn test_move_word_left_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 7; // after "two "
    }

    let result = executor.execute(Command::MoveWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"
}

#[test]
fn test_move_word_left_at_block_start_moves_to_prev_block_end() {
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

    let result = executor.execute(Command::MoveWordLeft);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), b1);
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_move_word_right_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    let result = executor.execute(Command::MoveWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"
}

#[test]
fn test_move_word_right_cross_block() {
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
        block1.insert_text(0, "one");
    }
    {
        let block2 = executor.document.get_block_mut(&b2).unwrap();
        block2.insert_text(0, "two");
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.block_id = b1;
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 3; // end of first block
    }

    let result = executor.execute(Command::MoveWordRight);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), b2);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_move_word_right_no_next_block_stays() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 3; // end
    }

    let result = executor.execute(Command::MoveWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

// ===== Home/End per visual line Tests (K7) =====

#[test]
fn test_home_moves_to_visual_line_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_wrap_width(4);
    executor.execute(Command::InsertText {
        text: "abcd efgh".to_string(),
    });
    // Word-aware wrap rows: "abcd", "efgh" (space at byte 4 is skipped)
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 6; // in second visual line ("fg")
    }

    let result = executor.execute(Command::Home);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 5); // start of second visual line ('e')
    assert_eq!(cursor_preferred_x(&executor), Some(0));
}

#[test]
fn test_end_moves_to_visual_line_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_wrap_width(4);
    executor.execute(Command::InsertText {
        text: "abcd efgh".to_string(),
    });
    // Word-aware wrap rows: "abcd", "efgh" (space at byte 4 is skipped)
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 5; // start of second visual line ('e')
    }

    let result = executor.execute(Command::End);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 9); // end of second visual line ("efgh")
}
