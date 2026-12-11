use super::*;

// ===== Shift+Home/End Tests =====

#[test]
fn test_extend_selection_home_creates_selection() {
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
        .insert_text(0, "Hello World");

    // Position cursor at offset 5 (after "Hello")
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: None,
    };

    // Execute ExtendSelectionHome
    let result = executor.execute(Command::ExtendSelectionHome);
    assert!(result.success);

    // Verify cursor moved to line start
    assert_eq!(cursor_byte_offset(&executor), 0);

    // Verify selection was created with anchor at 5
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 5);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_end_creates_selection() {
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
        .insert_text(0, "Hello World");

    // Position cursor at offset 5 (after "Hello")
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: None,
    };

    // Execute ExtendSelectionEnd
    let result = executor.execute(Command::ExtendSelectionEnd);
    assert!(result.success);

    // Verify cursor moved to line end
    assert_eq!(cursor_byte_offset(&executor), 11);

    // Verify selection was created with anchor at 5
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 5);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_home_at_line_start_is_noop() {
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

    // Position cursor at offset 0 (line start)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    };

    // Execute ExtendSelectionHome
    let result = executor.execute(Command::ExtendSelectionHome);
    assert!(result.success);

    // Verify cursor stayed at line start
    assert_eq!(cursor_byte_offset(&executor), 0);

    // Verify no selection was created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_end_at_line_end_is_noop() {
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

    // Position cursor at offset 5 (line end)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: None,
    };

    // Execute ExtendSelectionEnd
    let result = executor.execute(Command::ExtendSelectionEnd);
    assert!(result.success);

    // Verify cursor stayed at line end
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Verify no selection was created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}
