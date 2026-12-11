// Mouse command tests

use crate::core::commands::test_helpers::*;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

// ===== ClickToPosition Tests =====

#[test]
fn test_click_to_position_edit_mode_same_block() {
    // MOUSE-4: Click in same block moves cursor
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Hello world");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Click at offset 6 (after "Hello ")
    let result = executor.execute(Command::ClickToPosition {
        block_id,
        char_offset: 6,
    });

    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), 6);
}

#[test]
fn test_click_to_position_edit_mode_different_block() {
    // MOUSE-4: Click in different block moves cursor and invalidates both blocks
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block1 = document.create_block();
    let block2 = document.create_block();
    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let b1 = document.get_block_mut(&block1).unwrap();
    b1.insert_text(0, "First block");
    let b2 = document.get_block_mut(&block2).unwrap();
    b2.insert_text(0, "Second block");

    let cursor = Cursor::new(block1, 5);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Click in block2 at offset 3
    let result = executor.execute(Command::ClickToPosition {
        block_id: block2,
        char_offset: 3,
    });

    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block2);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

#[test]
fn test_click_to_position_select_mode() {
    // MOUSE-4: Click in Select mode selects the clicked block
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block1 = document.create_block();
    let block2 = document.create_block();
    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let cursor = Cursor::new(block1, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Enter Select mode
    executor.execute(Command::EnterSelectionMode);

    // Click on block2
    let result = executor.execute(Command::ClickToPosition {
        block_id: block2,
        char_offset: 0,
    });

    assert!(result.success);
    match executor.editor_mode() {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(selected_block, Some(block2));
        }
        _ => panic!("Expected Select mode"),
    }
}

#[test]
fn test_click_to_position_invalid_block() {
    // MOUSE-4: Click on non-existent block fails
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Click on non-existent block
    let fake_block = BlockId::new();
    let result = executor.execute(Command::ClickToPosition {
        block_id: fake_block,
        char_offset: 0,
    });

    assert!(!result.success);
    // Cursor should not have moved
    assert_eq!(cursor_block_id(&executor), block_id);
}
