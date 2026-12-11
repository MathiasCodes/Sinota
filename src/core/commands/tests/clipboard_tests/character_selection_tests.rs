use super::*;

#[test]
fn copy_selection_writes_clipboard_without_mutation() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset: 5,
            preferred_visual_x: None,
        },
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    };

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopySelection);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("hello"));
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );

    clear_test_backend();
}

#[test]
fn copy_selection_without_selection_preserves_existing_clipboard() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("preserve me".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopySelection);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("preserve me"));

    clear_test_backend();
}

#[test]
fn cut_selection_copies_then_deletes() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset: 5,
            preferred_visual_x: None,
        },
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    };

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CutSelection);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("hello"));
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        " world"
    );
    let EditorMode::Edit { char_selection, .. } = &executor.editor_mode else {
        panic!("Expected edit mode");
    };
    assert!(char_selection.is_none());

    let last_transaction = executor
        .undo_stack
        .last()
        .expect("cut should record transaction");
    assert!(matches!(last_transaction.command, Command::CutSelection));

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        " world"
    );

    clear_test_backend();
}

#[test]
fn cut_selection_no_mutation_on_clipboard_failure() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset: 5,
            preferred_visual_x: None,
        },
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    };

    let state = Rc::new(RefCell::new(ClipboardState {
        fail_set: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CutSelection);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );

    clear_test_backend();
}
