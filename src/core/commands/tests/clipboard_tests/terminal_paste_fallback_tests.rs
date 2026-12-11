use super::*;

fn terminal_paste_executor() -> (CommandExecutor, crate::core::document::BlockId) {
    let executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    (executor, block_id)
}

#[test]
fn terminal_paste_fallback_uses_non_empty_clipboard_text_before_payload() {
    let (mut executor, block_id) = terminal_paste_executor();
    executor.set_pending_terminal_paste_payload(Some("terminal payload".to_string()));
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("clipboard text".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "clipboard text"
    );
    clear_test_backend();
}

#[test]
fn terminal_paste_fallback_inserts_payload_after_clipboard_failure() {
    let (mut executor, block_id) = terminal_paste_executor();
    executor.set_pending_terminal_paste_payload(Some("terminal payload".to_string()));
    let state = Rc::new(RefCell::new(ClipboardState {
        fail_get: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "terminal payload"
    );
    assert_eq!(executor.undo_stack_len(), 1);
    assert!(executor.status_alert().is_none());
    clear_test_backend();
}

#[test]
fn terminal_paste_fallback_reports_clipboard_failure_without_usable_payload() {
    let (mut executor, block_id) = terminal_paste_executor();
    executor.set_pending_terminal_paste_payload(Some(String::new()));
    let state = Rc::new(RefCell::new(ClipboardState {
        fail_get: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        ""
    );
    assert_eq!(executor.undo_stack_len(), 0);
    assert!(matches!(
        executor.status_alert().map(|alert| &alert.level),
        Some(StatusAlertLevel::Error)
    ));
    clear_test_backend();
}

#[test]
fn terminal_paste_fallback_reports_select_mode_clipboard_failure_without_payload() {
    let (mut executor, selected_block) = terminal_paste_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let state = Rc::new(RefCell::new(ClipboardState {
        fail_get: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    assert_eq!(
        executor
            .document
            .get_block(&selected_block)
            .unwrap()
            .text_content(),
        ""
    );
    assert_eq!(executor.undo_stack_len(), 0);
    let alert = executor.status_alert().unwrap();
    assert_eq!(alert.level, StatusAlertLevel::Error);
    assert_eq!(alert.message, "Paste failed: read failed");
    clear_test_backend();
}

#[test]
fn terminal_paste_fallback_select_mode_detects_payload_blocks_after_empty_clipboard() {
    let (mut executor, selected_block) = terminal_paste_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_pending_terminal_paste_payload(Some("- pasted block".to_string()));
    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    let page = executor
        .document
        .get_page(&PageKey::from_name("default"))
        .unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(
        executor
            .document
            .get_block(&page.root_blocks[0])
            .unwrap()
            .text_content(),
        "pasted block"
    );
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn select_mode_block_paste_preserves_unknown_property_line_as_text() {
    let (mut executor, selected_block) = terminal_paste_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- Pasted block\n  owner:: Alice".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    let pasted = executor
        .document
        .blocks()
        .find(|block| block.text_content().starts_with("Pasted block"))
        .unwrap();
    assert_eq!(pasted.text_content(), "Pasted block\nowner:: Alice");
    clear_test_backend();
}
