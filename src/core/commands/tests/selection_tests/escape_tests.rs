use super::*;

// ===== CHAR-05: Escape Behavior with Character Selection Tests =====

#[test]
fn test_esc_with_selection_clears_selection_stays_in_edit() {
    // CHAR-05: Esc with active selection clears selection, remains in Edit mode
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

    // Position cursor at offset 11 with selection (anchor at 5)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute EnterSelectionMode (Esc key)
    let result = executor.execute(Command::EnterSelectionMode);
    assert!(result.success);
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| matches!(inv, Invalidation::Block(id) if *id == block_id))
    );
    assert!(
        !result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| matches!(inv, Invalidation::Viewport))
    );

    // Verify selection was cleared and mode is still Edit
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 11); // Cursor position unchanged
            assert!(char_selection.is_none()); // Selection cleared
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_esc_without_selection_switches_to_select_mode() {
    // CHAR-05: Esc without selection switches to Select mode (existing behavior)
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

    // Position cursor at offset 5 without selection
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: None,
    };

    // Execute EnterSelectionMode (Esc key)
    let result = executor.execute(Command::EnterSelectionMode);
    assert!(result.success);

    // Verify mode switched to Select with current block selected
    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_id));
        }
        _ => panic!("Expected Select mode"),
    }
}
