use super::*;

// ===== Word-wise Selection Tests (Initiative 32 Extension) =====

#[test]
fn test_extend_selection_word_left_creates_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 7); // after "two "

    // Extend selection word left should create selection and move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should exist with anchor at 7
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 7);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_creates_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Extend selection word right should create selection and move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should exist with anchor at 0
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_left_extends_existing_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three four".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 14); // after "three "

    // Create initial selection
    executor.execute(Command::ExtendSelectionLeft);
    assert_eq!(cursor_byte_offset(&executor), 13); // before space

    // Extend word left should move to start of "three"
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 8); // start of "three"

    // Selection should still exist with anchor at 14
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 14);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_extends_existing_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three four".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Create initial selection
    executor.execute(Command::ExtendSelectionRight);
    assert_eq!(cursor_byte_offset(&executor), 1);

    // Extend word right should move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should still exist with anchor at 0
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_left_at_document_start_is_noop() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // At document start, word left should be no-op
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 0);

    // No selection should be created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_at_document_end_is_noop() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    let len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text
        .len_bytes();
    set_cursor(&mut executor, block_id, len);

    // At document end, word right should be no-op
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), len);

    // No selection should be created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}
