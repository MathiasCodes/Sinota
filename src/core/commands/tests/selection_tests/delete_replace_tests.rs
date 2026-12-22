use super::*;

// ===== CHAR-04: Delete & Replace Operations Tests =====

#[test]
fn test_delete_selection_deletes_forward_selection() {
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
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute DeleteSelection
    let result = executor.execute(Command::DeleteSelection);
    assert!(result.success);

    // Verify text was deleted (should be "Hello")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello");

    // Verify cursor moved to selection start
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 5);
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_delete_selection_deletes_backward_selection() {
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

    // Position cursor at offset 5 with selection (anchor at 11)
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: Some(CharSelection { anchor_offset: 11 }),
    };

    // Execute DeleteSelection
    let result = executor.execute(Command::DeleteSelection);
    assert!(result.success);

    // Verify text was deleted (should be "Hello")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello");

    // Verify cursor moved to selection start
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 5);
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_delete_selection_noop_without_selection() {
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
    set_cursor(&mut executor, block_id, 5);

    // Execute DeleteSelection
    let result = executor.execute(Command::DeleteSelection);
    assert!(result.success);

    // Verify text was NOT deleted
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello World");

    // Verify cursor stayed at same position
    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.byte_offset, 5);
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_replace_selection_replaces_forward_selection() {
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
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute ReplaceSelection
    let result = executor.execute(Command::ReplaceSelection {
        text: "X".to_string(),
    });
    assert!(result.success);

    // Verify text was replaced (should be "HelloX")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "HelloX");

    // Verify cursor moved to end of inserted text
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 6); // 5 + 1
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_replace_selection_replaces_backward_selection() {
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

    // Position cursor at offset 5 with selection (anchor at 11)
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: Some(CharSelection { anchor_offset: 11 }),
    };

    // Execute ReplaceSelection
    let result = executor.execute(Command::ReplaceSelection {
        text: "XYZ".to_string(),
    });
    assert!(result.success);

    // Verify text was replaced (should be "HelloXYZ")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "HelloXYZ");

    // Verify cursor moved to end of inserted text
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 8); // 5 + 3
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_insert_text_replaces_selection() {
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
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute InsertText (should replace selection)
    let result = executor.execute(Command::InsertText {
        text: "ABC".to_string(),
    });
    assert!(result.success);

    let last_transaction = executor
        .undo_stack
        .last()
        .expect("insert over selection should record transaction");
    assert!(matches!(
        last_transaction.command,
        Command::InsertText { .. }
    ));

    // Verify text was replaced (should be "HelloABC")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "HelloABC");

    // Verify cursor moved to end of inserted text
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 8); // 5 + 3
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }

    assert!(executor.execute(Command::Undo).success);
    let undone = executor.document.get_block(&block_id).unwrap();
    assert_eq!(undone.text.to_string(), "Hello World");

    assert!(executor.execute(Command::Redo).success);
    let redone = executor.document.get_block(&block_id).unwrap();
    assert_eq!(redone.text.to_string(), "HelloABC");
}

#[test]
fn test_insert_text_wraps_selection_for_auto_pair() {
    for (typed, expected_text) in [
        ("[", "Hello [World]"),
        ("*", "Hello *World*"),
        ("'", "Hello 'World'"),
    ] {
        let config = crate::core::config::AppConfig::default();
        let mut executor = CommandExecutor::new(
            Rc::new(RefCell::new(LinkIndex::new())),
            config.editor.coalesce_window_ms,
        );

        let block_id = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block_id)
            .unwrap()
            .insert_text(0, "Hello World");

        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 11),
            char_selection: Some(CharSelection { anchor_offset: 6 }),
        };

        let result = executor.execute(Command::InsertText {
            text: typed.to_string(),
        });
        assert!(result.success);

        let last_transaction = executor
            .undo_stack
            .last()
            .expect("insert wrap should record transaction");
        assert!(matches!(
            last_transaction.command,
            Command::InsertText { .. }
        ));

        let block = executor.document.get_block(&block_id).unwrap();
        assert_eq!(block.text.to_string(), expected_text);

        match &executor.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                assert_eq!(cursor.byte_offset, 12);
                let sel = char_selection.as_ref().expect("selection should remain");
                assert_eq!(sel.anchor_offset, 7);
            }
            _ => panic!("Expected Edit mode"),
        }

        assert!(executor.execute(Command::Undo).success);
        let undone = executor.document.get_block(&block_id).unwrap();
        assert_eq!(undone.text.to_string(), "Hello World");

        assert!(executor.execute(Command::Redo).success);
        let redone = executor.document.get_block(&block_id).unwrap();
        assert_eq!(redone.text.to_string(), expected_text);
    }
}

#[test]
fn test_insert_quote_wraps_selection_with_smart_quotes_and_keeps_selection() {
    use crate::core::config::SmartQuotes;

    for (style, expected_text, opener_len) in [
        (SmartQuotes::De, "Hello „World“", '„'.len_utf8()),
        (SmartQuotes::En, "Hello “World”", '“'.len_utf8()),
    ] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_smart_quotes(style);

        let block_id = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block_id)
            .unwrap()
            .insert_text(0, "Hello World");

        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 11),
            char_selection: Some(CharSelection { anchor_offset: 6 }),
        };

        let result = executor.execute(Command::InsertText {
            text: "\"".to_string(),
        });
        assert!(result.success);

        let block = executor.document.get_block(&block_id).unwrap();
        assert_eq!(block.text.to_string(), expected_text);

        match &executor.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                assert_eq!(cursor.byte_offset, 11 + opener_len);
                let sel = char_selection.as_ref().expect("selection should remain");
                assert_eq!(sel.anchor_offset, 6 + opener_len);
            }
            _ => panic!("Expected Edit mode"),
        }
    }
}

#[test]
fn test_insert_single_quote_wraps_selection_with_smart_quotes_and_keeps_selection() {
    use crate::core::config::SmartQuotes;

    for (style, expected_text, opener_len) in [
        (SmartQuotes::De, "Hello ‚World‘", '‚'.len_utf8()),
        (SmartQuotes::En, "Hello ‘World’", '‘'.len_utf8()),
    ] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_smart_quotes(style);

        let block_id = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block_id)
            .unwrap()
            .insert_text(0, "Hello World");

        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 11),
            char_selection: Some(CharSelection { anchor_offset: 6 }),
        };

        assert!(
            executor
                .execute(Command::InsertText {
                    text: "'".to_string(),
                })
                .success
        );

        let block = executor.document.get_block(&block_id).unwrap();
        assert_eq!(block.text.to_string(), expected_text);

        match &executor.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                assert_eq!(cursor.byte_offset, 11 + opener_len);
                let sel = char_selection.as_ref().expect("selection should remain");
                assert_eq!(sel.anchor_offset, 6 + opener_len);
            }
            _ => panic!("Expected Edit mode"),
        }
    }
}

#[test]
fn test_insert_quote_wraps_selection_with_straight_quotes_when_smart_quotes_off() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello World");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 6 }),
    };

    assert!(
        executor
            .execute(Command::InsertText {
                text: "\"".to_string(),
            })
            .success
    );

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello \"World\"");
}

#[test]
fn test_delete_backward_deletes_selection() {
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
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute DeleteBackward (should delete selection)
    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success);

    // Verify text was deleted (should be "Hello")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello");

    // Verify cursor moved to selection start
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 5);
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}

#[test]
fn test_delete_forward_deletes_selection() {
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
    // "Hello World" = "Hello" (5) + " World" (6) = 11 bytes
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    // Execute DeleteForward (should delete selection)
    let result = executor.execute(Command::DeleteForward);
    assert!(result.success);

    // Verify text was deleted (should be "Hello")
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "Hello");

    // Verify cursor moved to selection start
    match &executor.editor_mode {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.byte_offset, 5);
            assert!(char_selection.is_none());
        }
        _ => panic!("Expected Edit mode"),
    }
}
