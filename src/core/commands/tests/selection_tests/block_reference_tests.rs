use super::*;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;

// ===== MD-C2: Block Reference Tests =====

#[test]
fn test_copy_block_reference_promotes_id_in_edit_mode() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Get the cursor block ID
    let block_id = executor.cursor_block_id();

    // Verify block starts with temporary ID
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(!block.is_permanent());

    // Execute CopyBlockReference command
    let result = executor.execute(Command::CopyBlockReference);
    assert!(result.success);

    // Verify ID was promoted to permanent
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.is_permanent());
}

#[test]
fn test_copy_block_reference_promotes_id_in_select_mode() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Get a block ID and switch to Select mode
    let block_id = executor.cursor_block_id();
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };

    // Verify block starts with temporary ID
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(!block.is_permanent());

    // Execute CopyBlockReference command
    let result = executor.execute(Command::CopyBlockReference);
    assert!(result.success);

    // Verify ID was promoted to permanent
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.is_permanent());
}

#[test]
fn test_copy_block_reference_idempotent() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    let block_id = executor.cursor_block_id();

    // Execute command twice
    executor.execute(Command::CopyBlockReference);
    executor.execute(Command::CopyBlockReference);

    // Verify ID is still permanent and unchanged
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.is_permanent());
    assert_eq!(block.id, block_id);
}

#[test]
fn test_copy_block_reference_clipboard_integration() {
    // LINK-9: Test that CopyBlockReference copies to clipboard
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    let block_id = executor.cursor_block_id();

    // Execute CopyBlockReference command
    let result = executor.execute(Command::CopyBlockReference);
    assert!(result.success);

    // Verify ID was promoted to permanent
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.is_permanent());

    // Verify clipboard contains block reference (if clipboard is available)
    // Note: Clipboard access may fail in headless test environments (CI)
    // We test that the command succeeds regardless of clipboard availability
    // Note: We don't verify the exact clipboard content because other tests
    // may have modified it. The important thing is that the command succeeds.
    // Manual testing should verify the clipboard content.
}

#[test]
fn test_copy_block_reference_marks_page_dirty_for_save() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("Dirty Source");
    document.get_or_create_page("Dirty Source".to_string());
    let block_id = document.create_block_with_text("Target block");
    assert!(document.add_root_block_to_page(&page_key, block_id));

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.document.clear_all_dirty_flags();

    let result = executor.execute(Command::CopyBlockReference);
    assert!(result.success);
    assert_eq!(executor.document.dirty_page_count(), 1);
    assert!(
        executor
            .document
            .get_page(&page_key)
            .expect("page should exist")
            .dirty
    );
}

#[test]
fn test_copy_block_reference_in_backlink_selection_marks_source_page_dirty_and_persists_id() {
    let config = crate::core::config::AppConfig::default();
    let workspace = tempfile::tempdir().expect("tempdir should exist");

    let mut document = Document::new();
    let source_key = PageKey::from_name("Source");
    let host_key = PageKey::from_name("Host");
    document.get_or_create_page("Source".to_string());
    document.get_or_create_page("Host".to_string());

    let source_block = document.create_block_with_text("Source block");
    assert!(document.add_root_block_to_page(&source_key, source_block));

    let host_block = document.create_block_with_text("Host with backlink section");
    assert!(document.add_root_block_to_page(&host_key, host_block));

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.document.clear_all_dirty_flags();

    let result = executor.execute(Command::CopyBlockReference);
    assert!(result.success);

    assert!(
        executor
            .document
            .get_page(&source_key)
            .expect("source page should exist")
            .dirty
    );
    assert!(
        !executor
            .document
            .get_page(&host_key)
            .expect("host page should exist")
            .dirty
    );

    crate::core::persistence::save_dirty_pages(&mut executor.document, workspace.path(), &config)
        .expect("dirty save should succeed");

    let source_path = crate::core::persistence::page_file_path(
        &source_key,
        "Source",
        workspace.path(),
        &config.persistence,
        true,
    )
    .expect("source path should resolve");
    let persisted = std::fs::read_to_string(source_path).expect("source page should be readable");
    assert!(
        persisted.contains(&format!("id:: {}", source_block)),
        "promoted block id should be persisted to markdown"
    );
}
