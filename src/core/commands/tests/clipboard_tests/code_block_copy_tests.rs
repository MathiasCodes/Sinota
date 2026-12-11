use super::*;
use crate::core::commands::StatusAlertLevel;

#[test]
fn copy_code_block_to_clipboard_copies_current_snippet_content() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "before\n```rust\nlet x = 1;\nprintln!(\"hi\");\n```\nafter";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(
        &mut executor,
        block_id,
        text.find("println").expect("snippet content should exist"),
    );

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert_eq!(
        state.borrow().text.as_deref(),
        Some("let x = 1;\nprintln!(\"hi\");")
    );
    assert!(executor.status_alert().is_none());

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_uses_cursor_to_choose_between_multiple_snippets() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "```rust\nlet x = 1;\n```\ntext\n```python\nprint('hi')\n```";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(
        &mut executor,
        block_id,
        text.find("print").expect("second snippet should exist"),
    );

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("print('hi')"));

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_at_eof_chooses_last_of_two_snippets() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);
    let text = "```rust\nfirst\n```\n```python\nsecond\n```";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, text.len());

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("second"));

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_accepts_cursor_on_fence_line() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "```bash\necho hi\n```";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("echo hi"));

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_uses_sole_snippet_when_cursor_is_outside() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "plain\n```rust\nlet x = 1;\n```\nend";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(
        &mut executor,
        block_id,
        text.find("plain").expect("plain text should exist"),
    );

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("let x = 1;"));
    assert!(executor.status_alert().is_none());

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_warns_when_snippet_is_empty() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "```rust\n```";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);
    assert!(state.borrow().text.is_none());

    let alert = executor.status_alert().expect("warning should be set");
    assert_eq!(alert.level, StatusAlertLevel::Warning);
    assert_eq!(alert.message, "Code occurrence is empty.");

    clear_test_backend();
}

#[test]
fn copy_code_block_to_clipboard_reports_clipboard_write_failure() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let text = "```rust\nlet x = ((block-ref));\n```";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(
        &mut executor,
        block_id,
        text.find("block-ref").expect("code content should exist"),
    );

    let state = Rc::new(RefCell::new(ClipboardState {
        fail_set: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::CopyCodeBlockToClipboard);
    assert!(result.success);

    let alert = executor.status_alert().expect("error alert should be set");
    assert_eq!(alert.level, StatusAlertLevel::Error);
    assert_eq!(alert.message, "Copy code block failed: write failed");

    clear_test_backend();
}

#[test]
fn copy_code_command_copies_inline_code_without_delimiters() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);
    let text = "Run `cargo 🦀 test` now";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, text.find("cargo").unwrap());
    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::CopyCodeBlockToClipboard).success);
    assert_eq!(state.borrow().text.as_deref(), Some("cargo 🦀 test"));
    clear_test_backend();
}

#[test]
fn copy_code_command_uses_sole_occurrence_when_cursor_is_outside_code() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);
    let text = "outside `one`";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, 0);
    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::CopyCodeBlockToClipboard).success);
    assert_eq!(state.borrow().text.as_deref(), Some("one"));
    clear_test_backend();
}
