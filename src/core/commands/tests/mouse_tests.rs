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

// ===== ClickToPosition dirty-state tests =====

fn click_fixture() -> (CommandExecutor, BlockId, BlockId, BlockId, BlockId) {
    // Returns executor, root `a`, collapsed parent `p`, its child `c`, and a
    // block `other` on a second page (stands in for a backlink-row target).
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    let other_key = PageKey::from_name("other");
    document.get_or_create_page("test".to_string());
    document.get_or_create_page("other".to_string());
    let a = document.create_block();
    let p = document.create_block();
    let c = document.create_block();
    let other = document.create_block();
    document.add_root_block_to_page(&page_key, a);
    document.add_root_block_to_page(&page_key, p);
    assert!(document.set_parent(&c, Some(p)));
    document.add_root_block_to_page(&other_key, other);
    document.get_block_mut(&p).unwrap().collapsed = true;
    document.clear_all_dirty_flags();
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(a, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    (executor, a, p, c, other)
}

fn assert_click_leaves_clean(executor: &mut CommandExecutor, block_id: BlockId) {
    let generation = executor.document.workspace_generation();
    let undo = executor.undo_stack_len();
    let result = executor.execute(Command::ClickToPosition {
        block_id,
        char_offset: 0,
    });
    assert!(result.success);
    assert_eq!(executor.document.dirty_page_count(), 0);
    assert_eq!(executor.document.workspace_generation(), generation);
    assert_eq!(executor.undo_stack_len(), undo);
    assert_eq!(result.shared_document_mutation, Some(false));
}

#[test]
fn click_without_expansion_keeps_pages_clean_in_edit_and_select_mode() {
    let (mut executor, a, p, _c, other) = click_fixture();
    assert_click_leaves_clean(&mut executor, p);
    // Backlink-row style target on another page.
    assert_click_leaves_clean(&mut executor, other);
    assert_click_leaves_clean(&mut executor, a);

    executor.execute(Command::EnterSelectionMode);
    assert_click_leaves_clean(&mut executor, p);
    assert_click_leaves_clean(&mut executor, other);
    assert_click_leaves_clean(&mut executor, a);
}

#[test]
fn click_without_expansion_keeps_pages_clean_in_journal_stream() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let (mut executor, a, _p, _c, other) = click_fixture();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: DateRange::new(date, date),
    };
    assert_click_leaves_clean(&mut executor, other);
    executor.execute(Command::EnterSelectionMode);
    assert_click_leaves_clean(&mut executor, a);
}

#[test]
fn click_below_collapsed_ancestor_expands_and_dirties_in_edit_and_select_mode() {
    for select in [false, true] {
        let (mut executor, _a, p, c, _other) = click_fixture();
        if select {
            executor.execute(Command::EnterSelectionMode);
        }
        let result = executor.execute(Command::ClickToPosition {
            block_id: c,
            char_offset: 0,
        });
        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(true));
        assert!(!executor.document.get_block(&p).unwrap().collapsed);
        assert_eq!(executor.document.dirty_page_count(), 1);
    }
}

#[test]
fn test_click_to_position_clamps_to_a_character_boundary() {
    let mut document = Document::new();
    let block_id = document.create_block();
    document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "a漢b€");
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Inside `漢`, inside `€`, at a boundary, at the end and beyond it.
    for (requested, expected) in [(2, 1), (3, 1), (4, 4), (7, 5), (8, 8), (9, 8), (500, 8)] {
        let result = executor.execute(Command::ClickToPosition {
            block_id,
            char_offset: requested,
        });

        assert!(result.success);
        assert_eq!(
            cursor_byte_offset(&executor),
            expected,
            "offset {requested}"
        );
    }
}
