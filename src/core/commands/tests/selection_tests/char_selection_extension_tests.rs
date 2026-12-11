use super::*;

// ===== CHAR-02: Character Selection Extension Tests =====

#[test]
fn test_extend_selection_left_creates_selection() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create a block with text
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello");

    // Position cursor at offset 3 (after "Hel")
    set_cursor(&mut executor, block_id, 3);

    // Execute ExtendSelectionLeft
    let result = executor.execute(Command::ExtendSelectionLeft);
    assert!(result.success);

    // Verify selection was created with anchor at 3
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Not in Edit mode");
    };
    assert_eq!(cursor.byte_offset, 2); // Moved left by one grapheme
    assert!(char_selection.is_some());
    assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 3);
}

#[test]
fn test_extend_selection_left_extends_selection() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create a block with text
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello");

    // Position cursor at offset 3 with existing selection (anchor at 5)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 3),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute ExtendSelectionLeft
    let result = executor.execute(Command::ExtendSelectionLeft);
    assert!(result.success);

    // Verify cursor moved left, anchor unchanged
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Not in Edit mode");
    };
    assert_eq!(cursor.byte_offset, 2);
    assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 5);
}

#[test]
fn test_extend_selection_left_at_block_start() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create a block with text
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello");

    // Position cursor at offset 0 (block start)
    set_cursor(&mut executor, block_id, 0);

    // Execute ExtendSelectionLeft
    let result = executor.execute(Command::ExtendSelectionLeft);
    assert!(result.success);

    // Verify cursor didn't move (no-op at block start)
    let EditorMode::Edit { cursor, .. } = &executor.editor_mode else {
        panic!("Not in Edit mode");
    };
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn test_extend_selection_right_creates_selection() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create a block with text
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello");

    // Position cursor at offset 2
    set_cursor(&mut executor, block_id, 2);

    // Execute ExtendSelectionRight
    let result = executor.execute(Command::ExtendSelectionRight);
    assert!(result.success);

    // Verify selection was created with anchor at 2
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Not in Edit mode");
    };
    assert_eq!(cursor.byte_offset, 3); // Moved right by one grapheme
    assert!(char_selection.is_some());
    assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 2);
}

#[test]
fn test_extend_selection_right_at_block_end() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create a block with text
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello");

    // Position cursor at offset 5 (block end)
    set_cursor(&mut executor, block_id, 5);

    // Execute ExtendSelectionRight
    let result = executor.execute(Command::ExtendSelectionRight);
    assert!(result.success);

    // Verify cursor didn't move (no-op at block end)
    let EditorMode::Edit { cursor, .. } = &executor.editor_mode else {
        panic!("Not in Edit mode");
    };
    assert_eq!(cursor.byte_offset, 5);
}

#[test]
fn test_extend_selection_up_within_block() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    executor.set_wrap_width(10); // Force wrapping

    // Create a block with text that wraps
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "This is a long text that will wrap");

    // Position cursor on second visual line
    set_cursor(&mut executor, block_id, 15);

    // Execute ExtendSelectionUp
    let result = executor.execute(Command::ExtendSelectionUp);
    assert!(result.success);

    // Verify cursor moved up within the block
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Not in Edit mode");
    };
    assert!(cursor.byte_offset < 15); // Moved up
    assert!(char_selection.is_some());
    assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 15);
}

#[test]
fn test_extend_selection_down_within_block() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    executor.set_wrap_width(10); // Force wrapping

    // Create a block with text that wraps
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "This is a long text that will wrap");

    // Position cursor on first visual line
    set_cursor(&mut executor, block_id, 5);

    // Execute ExtendSelectionDown
    let result = executor.execute(Command::ExtendSelectionDown);
    assert!(result.success);

    // Verify cursor moved down within the block
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Not in Edit mode");
    };
    assert!(cursor.byte_offset > 5); // Moved down
    assert!(char_selection.is_some());
    assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 5);
}
