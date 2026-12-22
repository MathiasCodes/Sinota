use super::*;

#[test]
fn paste_from_clipboard_inserts_text() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");

    set_cursor(&mut executor, block_id, 5);

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("++".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello++ world"
    );
    assert_eq!(cursor_byte_offset(&executor), 7);

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_keeps_straight_quotes_with_smart_quotes() {
    for style in [
        crate::core::config::SmartQuotes::De,
        crate::core::config::SmartQuotes::En,
    ] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_smart_quotes(style);
        let block_id = cursor_block_id(&executor);
        executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str("a ");
        set_cursor(&mut executor, block_id, 2);

        let state = Rc::new(RefCell::new(ClipboardState {
            text: Some("He said \"hi\" and \"\" it's 'x' ''".to_string()),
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
            "a He said \"hi\" and \"\" it's 'x' ''"
        );

        clear_test_backend();
    }
}

#[test]
fn paste_from_clipboard_extracts_links_from_html() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("Note: ");

    set_cursor(&mut executor, block_id, 6);

    // Simulate tracker-style HTML clipboard with link
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Requirement 1234: Item".to_string()),
        html: Some(
            r#"<a href="http://tracker.example.com/workitem/1234">Requirement 1234</a>: Item"#
                .to_string(),
        ),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);

    // Should use HTML with converted link, not plain text
    let text = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(
        text.contains("[Requirement 1234](http://tracker.example.com/workitem/1234)"),
        "Expected Markdown link, got: {}",
        text
    );
    assert!(
        text.contains(": Item"),
        "Expected colon and text after link"
    );

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_falls_back_to_text_without_links() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("");

    set_cursor(&mut executor, block_id, 0);

    // HTML without links should fall back to plain text
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Plain text content".to_string()),
        html: Some("<div>Just a div</div>".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);

    // Should use plain text since HTML has no links
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "Plain text content"
    );

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_prefers_html_table_over_plain_text() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("");
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Name\tStatus\nAda\tDone".to_string()),
        html: Some(
            r#"<table><tr><td>Name</td><td>Status</td></tr><tr><td>Ada</td><td>Done</td></tr></table>"#
                .to_string(),
        ),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "| Name | Status |\n| ---- | ------ |\n| Ada  | Done   |"
    );

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_converts_tsv_when_html_table_is_unavailable() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("");
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Name\tStatus\nAda\tDone".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "| Name | Status |\n| ---- | ------ |\n| Ada  | Done   |"
    );

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_table_replacement_roundtrips_undo_redo() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("replace me");
    set_cursor(&mut executor, block_id, "replace me".len());

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 0 });
    }

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Name\tStatus\nAda\tDone".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "| Name | Status |\n| ---- | ------ |\n| Ada  | Done   |"
    );

    let result = executor.execute(Command::Undo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "replace me"
    );
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert_eq!(
            char_selection
                .as_ref()
                .map(|selection| selection.anchor_offset),
            Some(0)
        );
    }

    let result = executor.execute(Command::Redo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "| Name | Status |\n| ---- | ------ |\n| Ada  | Done   |"
    );
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_can_be_undone() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    // Set initial text
    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello");
    set_cursor(&mut executor, block_id, 5);

    // Set up clipboard with text to paste
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some(" world".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    // Paste text
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );
    assert_eq!(cursor_byte_offset(&executor), 11);

    // Undo paste - should restore original text and cursor position
    let result = executor.execute(Command::Undo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello"
    );
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Redo paste - should restore pasted text
    let result = executor.execute(Command::Redo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );
    assert_eq!(cursor_byte_offset(&executor), 11);

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_with_selection_can_be_undone() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    // Set initial text
    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");
    set_cursor(&mut executor, block_id, 11);

    // Create character selection (select "world")
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 6 });
    }

    // Set up clipboard with replacement text
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Rust".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    // Paste text (should replace selection)
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello Rust"
    );
    assert_eq!(cursor_byte_offset(&executor), 10);

    // Verify selection is cleared
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }

    // Undo paste - should restore original text, cursor, and selection
    let result = executor.execute(Command::Undo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );
    assert_eq!(cursor_byte_offset(&executor), 11);

    // Verify selection is restored
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert_eq!(char_selection.as_ref().map(|s| s.anchor_offset), Some(6));
    }

    // Redo paste - should restore pasted text and clear selection
    let result = executor.execute(Command::Redo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello Rust"
    );
    assert_eq!(cursor_byte_offset(&executor), 10);

    // Verify selection is cleared again
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_url_with_forward_selection_uses_selection_as_alias() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("open docs");
    set_cursor(&mut executor, block_id, 9);

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 5 });
    }

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("https://example.com/docs".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "open [docs](https://example.com/docs)"
    );
    assert_eq!(
        cursor_byte_offset(&executor),
        "open [docs](https://example.com/docs)".len()
    );
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_url_with_backward_selection_roundtrips_undo_redo() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");
    set_cursor(&mut executor, block_id, 6);

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 11 });
    }

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("https://example.com".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello [world](https://example.com)"
    );
    assert_eq!(
        cursor_byte_offset(&executor),
        "hello [world](https://example.com)".len()
    );

    let result = executor.execute(Command::Undo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello world"
    );
    assert_eq!(cursor_byte_offset(&executor), 6);
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert_eq!(char_selection.as_ref().map(|s| s.anchor_offset), Some(11));
    }

    let result = executor.execute(Command::Redo);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello [world](https://example.com)"
    );
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    }

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_non_url_with_selection_still_replaces_selection() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello world");
    set_cursor(&mut executor, block_id, 11);

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 6 });
    }

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("not-a-url".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello not-a-url"
    );

    clear_test_backend();
}

#[test]
fn paste_from_clipboard_read_error_sets_status_alert() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    let block_id = cursor_block_id(&executor);

    let block = executor.document.get_block_mut(&block_id).unwrap();
    block.text = TextBuffer::from_str("hello");
    set_cursor(&mut executor, block_id, 5);

    let state = Rc::new(RefCell::new(ClipboardState {
        fail_get: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello"
    );

    let alert = executor.status_alert().expect("status alert should be set");
    assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
    assert!(alert.message.starts_with("Paste failed:"));

    clear_test_backend();
}

/// Paste `clipboard` over the selected `world` of `hello world` and return
/// the resulting block text.
fn paste_over_selected_world(
    clipboard: &str,
    schemes: crate::core::config::LinkSchemeTable,
) -> String {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_link_schemes(schemes);
    let block_id = cursor_block_id(&executor);
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str("hello world");
    set_cursor(&mut executor, block_id, 11);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 6 });
    }

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some(clipboard.to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));
    let result = executor.execute(Command::PasteFromClipboard);
    clear_test_backend();

    assert!(result.success);
    executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
}

fn schemes_with_onenote() -> crate::core::config::LinkSchemeTable {
    crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table
}

const ONENOTE_LINK: &str = "onenote:https://d.docs.live.net/x/Notes.one#Meeting&section-id={A}&end";

#[test]
fn paste_bare_email_over_selection_creates_mailto_markdown_link() {
    assert_eq!(
        paste_over_selected_world(" max@example.com\n", Default::default()),
        "hello [world](mailto:max@example.com)"
    );
}

#[test]
fn paste_tel_link_over_selection_creates_markdown_link() {
    assert_eq!(
        paste_over_selected_world("tel:+49301234567", Default::default()),
        "hello [world](tel:+49301234567)"
    );
}

#[test]
fn paste_configured_onenote_link_over_selection_creates_markdown_link() {
    assert_eq!(
        paste_over_selected_world(ONENOTE_LINK, schemes_with_onenote()),
        format!("hello [world]({ONENOTE_LINK})")
    );
}

#[test]
fn paste_unconfigured_onenote_link_over_selection_replaces_selection() {
    assert_eq!(
        paste_over_selected_world(ONENOTE_LINK, Default::default()),
        format!("hello {ONENOTE_LINK}")
    );
}

#[test]
fn paste_text_with_two_links_over_selection_replaces_selection() {
    let clipboard = "https://example.com max@example.com";
    assert_eq!(
        paste_over_selected_world(clipboard, Default::default()),
        format!("hello {clipboard}")
    );
}
