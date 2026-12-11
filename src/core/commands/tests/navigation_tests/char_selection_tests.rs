use super::*;

// ===== Character Selection Clearing Tests (Initiative 32) =====

#[test]
fn test_move_left_clears_selection_and_moves_to_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello world".to_string(),
    });

    // Create selection from offset 0 to 5 (select "hello")
    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        cursor.byte_offset = 5;
        *char_selection = Some(CharSelection { anchor_offset: 0 });
    }

    // Move left should clear selection and then move normally from the current cursor position
    let result = executor.execute(Command::MoveLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4);

    // Selection should be cleared
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}

#[test]
fn test_move_right_clears_selection_and_moves_to_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello world".to_string(),
    });

    // Create selection from offset 0 to 5 (select "hello")
    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        cursor.byte_offset = 0;
        *char_selection = Some(CharSelection { anchor_offset: 5 });
    }

    // Move right should clear selection and then move normally from the current cursor position
    let result = executor.execute(Command::MoveRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 1);

    // Selection should be cleared
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}

#[test]
fn test_move_up_clears_selection_and_moves_to_previous_visual_line() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "line one\nline two\nline three".to_string(),
    });
    let block_id = cursor_block_id(&executor);

    // Move to second line
    set_cursor(&mut executor, block_id, 9); // start of "line two"

    // Create selection
    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        *char_selection = Some(CharSelection { anchor_offset: 9 });
        cursor.byte_offset = 17; // end of "line two"
    }

    // Move up should clear selection and move to the previous visual line.
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 8);
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}

#[test]
fn test_move_down_clears_selection_and_moves_to_next_visual_line() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "line one\nline two\nline three".to_string(),
    });
    let block_id = cursor_block_id(&executor);

    // Move to first line
    set_cursor(&mut executor, block_id, 0);

    // Create selection
    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        *char_selection = Some(CharSelection { anchor_offset: 0 });
        cursor.byte_offset = 8; // end of "line one"
    }

    // Move down should clear selection and move to the next visual line.
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 17);

    // Selection should be cleared
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}

#[test]
fn test_move_left_without_selection_moves_normally() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 5);

    // Move left without selection should move normally
    let result = executor.execute(Command::MoveLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4);
}

#[test]
fn test_move_right_without_selection_moves_normally() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Move right without selection should move normally
    let result = executor.execute(Command::MoveRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 1);
}

#[test]
fn test_home_clears_selection_and_moves_to_visual_line_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_wrap_width(4);
    executor.execute(Command::InsertText {
        text: "abcd efgh".to_string(),
    });

    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        cursor.byte_offset = 6;
        *char_selection = Some(CharSelection { anchor_offset: 5 });
    }

    let result = executor.execute(Command::Home);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 5);

    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}

#[test]
fn test_end_clears_selection_and_moves_to_visual_line_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_wrap_width(4);
    executor.execute(Command::InsertText {
        text: "abcd efgh".to_string(),
    });

    if let EditorMode::Edit {
        cursor,
        char_selection,
    } = &mut executor.editor_mode
    {
        cursor.byte_offset = 5;
        *char_selection = Some(CharSelection { anchor_offset: 6 });
    }

    let result = executor.execute(Command::End);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 9);

    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }
}
