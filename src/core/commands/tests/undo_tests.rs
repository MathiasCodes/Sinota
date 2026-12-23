// Undo/Redo command tests
//
// Tests for:
// - Undo, Redo
// - Transaction management
// - History tracking
// - apply_delta

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
#[allow(unused_imports)]
use crate::core::text::TextBuffer;
#[allow(unused_imports)]
use std::cell::RefCell;
use std::rc::Rc;

// ===== Transaction and Undo/Redo Tests =====

// Helper function for creating transactions in tests
fn create_test_transaction(command: Command, _document: Document, cursor: Cursor) -> Transaction {
    // Create a default EditorMode for tests (Edit mode with the given cursor)
    let mode = EditorMode::Edit {
        cursor: cursor.clone(),
        char_selection: None,
    };
    // Create a simple CursorOnly delta for test transactions
    // (most tests don't care about the actual delta content)
    let delta = TransactionDelta::CursorOnly;
    Transaction::new(
        command,
        delta,
        mode,
        crate::core::view_mode::StreamCursorContext::MainContent,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    )
}

#[test]
fn test_transaction_creation() {
    let document = Document::new();
    let cursor = Cursor::new(BlockId::new(), 0);
    let command = Command::MoveLeft;

    let transaction = create_test_transaction(command.clone(), document.clone(), cursor.clone());

    assert!(matches!(transaction.command, Command::MoveLeft));
    // Verify the mode contains the cursor
    if let EditorMode::Edit {
        cursor: tx_cursor,
        char_selection: None,
    } = &transaction.before_mode
    {
        assert_eq!(tx_cursor.block_id, cursor.block_id);
        assert_eq!(tx_cursor.byte_offset, cursor.byte_offset);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_transaction_coalescing_insert_text() {
    let document = Document::new();
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 0);

    let cmd1 = Command::InsertText {
        text: "a".to_string(),
    };
    let cmd2 = Command::InsertText {
        text: "b".to_string(),
    };

    let trans1 = create_test_transaction(cmd1, document.clone(), cursor.clone());
    let trans2 = create_test_transaction(cmd2, document.clone(), cursor.clone());

    // Should be coalescable (same block, both InsertText, within time window)
    assert!(trans1.can_coalesce_with(&trans2, 1000));
}

#[test]
fn test_transaction_no_coalescing_different_blocks() {
    let document = Document::new();
    let block_id1 = BlockId::new();
    let block_id2 = BlockId::new();
    let cursor1 = Cursor::new(block_id1, 0);
    let cursor2 = Cursor::new(block_id2, 0);

    let cmd1 = Command::InsertText {
        text: "a".to_string(),
    };
    let cmd2 = Command::InsertText {
        text: "b".to_string(),
    };

    let trans1 = create_test_transaction(cmd1, document.clone(), cursor1);
    let trans2 = create_test_transaction(cmd2, document, cursor2);

    // Should NOT be coalescable (different blocks)
    assert!(!trans1.can_coalesce_with(&trans2, 1000));
}

#[test]
fn test_transaction_no_coalescing_with_a_text_step_whose_block_is_gone() {
    let cursor = Cursor::new(BlockId::new(), 0);
    let insert = |text: &str| {
        create_test_transaction(
            Command::InsertText {
                text: text.to_string(),
            },
            Document::new(),
            cursor.clone(),
        )
    };

    // Redo of a text step without its block leaves a step which changes no
    // text.
    let gone = insert("x");
    let mut typed = insert("y");
    typed.delta = TransactionDelta::TextEdit {
        block_id: cursor.block_id,
        old_text: Default::default(),
        old_offset: 0,
    };

    assert!(!gone.can_coalesce_with(&typed, 1000));
}

#[test]
fn test_transaction_no_coalescing_structural_commands() {
    let document = Document::new();
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 0);

    let cmd1 = Command::SplitBlock;
    let cmd2 = Command::SplitBlock;

    let trans1 = create_test_transaction(cmd1, document.clone(), cursor.clone());
    let trans2 = create_test_transaction(cmd2, document, cursor);

    // Should NOT be coalescable (structural commands)
    assert!(!trans1.can_coalesce_with(&trans2, 1000));
}

#[test]
fn test_undo_redo_stacks_empty_initially() {
    let executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    assert!(!executor.can_undo());
    assert!(!executor.can_redo());
    assert_eq!(executor.undo_stack_len(), 0);
    assert_eq!(executor.redo_stack_len(), 0);
}

#[test]
fn test_undo_with_empty_stack() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.execute(Command::Undo);

    // Should fail when undo stack is empty
    assert!(!result.success);
}

#[test]
fn test_redo_with_empty_stack() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.execute(Command::Redo);

    // Should fail when redo stack is empty
    assert!(!result.success);
}

#[test]
fn test_non_undoable_lifecycle_commands_are_not_recorded() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    assert_eq!(executor.undo_stack_len(), 0);

    let before_state = executor.document.clone();
    let before_mode = executor.editor_mode();
    executor.record_transaction(Command::ConfirmDeletePage, before_state, before_mode);
    assert_eq!(executor.undo_stack_len(), 0);

    let before_state = executor.document.clone();
    let before_mode = executor.editor_mode();
    executor.record_transaction(
        Command::ConfirmRenamePage {
            new_name: "Renamed".to_string(),
        },
        before_state,
        before_mode,
    );
    assert_eq!(executor.undo_stack_len(), 0);
}

#[test]
fn test_undo_restores_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let initial_cursor = match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => cursor.clone(),
        _ => panic!("Expected Edit mode"),
    };
    let initial_document = executor.document.clone();

    // Manually create and push a transaction
    // (In real usage, this would happen during command execution)
    let transaction = create_test_transaction(
        Command::MoveRight,
        initial_document.clone(),
        initial_cursor.clone(),
    );
    executor.undo_stack.push(transaction);

    // Modify state
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 10;
    }

    // Undo should restore state
    let result = executor.execute(Command::Undo);

    assert!(result.success);
    assert_eq!(
        match &executor.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => panic!("Expected Edit mode"),
        },
        &initial_cursor
    );
    assert!(executor.can_redo());
    assert!(!executor.can_undo());
}

#[test]
fn test_redo_restores_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up undo stack
    let initial_state = executor.document.clone();
    let initial_cursor = match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => cursor.clone(),
        _ => panic!("Expected Edit mode"),
    };
    let transaction =
        create_test_transaction(Command::MoveRight, initial_state, initial_cursor.clone());
    executor.undo_stack.push(transaction);

    // Modify state
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "enough text");
    set_cursor(&mut executor, block_id, 10);
    let modified_cursor = match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => cursor.clone(),
        _ => panic!("Expected Edit mode"),
    };

    // Undo
    executor.execute(Command::Undo);
    assert_eq!(
        match &executor.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => panic!("Expected Edit mode"),
        },
        &initial_cursor
    );

    // Redo should restore modified state
    let result = executor.execute(Command::Redo);

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), modified_cursor.byte_offset);
    assert!(executor.can_undo());
    assert!(!executor.can_redo());
}

#[test]
fn test_undo_redo_invalidations() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up a transaction
    let transaction = create_test_transaction(
        Command::MoveRight,
        executor.document.clone(),
        match &executor.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.clone(),
            _ => panic!("Expected Edit mode"),
        },
    );
    executor.undo_stack.push(transaction);

    // Undo should invalidate viewport
    let result = executor.execute(Command::Undo);
    assert!(result.success);
    assert!(!result.invalidations.invalidations.is_empty());

    // Redo should also invalidate viewport
    let result = executor.execute(Command::Redo);
    assert!(result.success);
    assert!(!result.invalidations.invalidations.is_empty());
}

#[test]
fn test_clear_history_for_page_removes_transactions() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two pages with blocks
    let page1_key = PageKey::from_name("Page 1");
    let page2_key = PageKey::from_name("Page 2");

    // Create page 1 with a block
    executor.document.get_or_create_page("Page 1".to_string());
    let block1 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page1_key, block1);

    // Create page 2 with a block
    executor.document.get_or_create_page("Page 2".to_string());
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page2_key, block2);

    // Create transactions for both pages
    let cursor1 = crate::core::cursor::Cursor::new(block1, 0);
    let cursor2 = crate::core::cursor::Cursor::new(block2, 0);

    let trans1 = create_test_transaction(
        Command::InsertText {
            text: "a".to_string(),
        },
        executor.document.clone(),
        cursor1,
    );
    let trans2 = create_test_transaction(
        Command::InsertText {
            text: "b".to_string(),
        },
        executor.document.clone(),
        cursor2.clone(),
    );
    let trans3 = create_test_transaction(
        Command::InsertText {
            text: "c".to_string(),
        },
        executor.document.clone(),
        cursor2,
    );

    // Add transactions to undo stack
    executor.undo_stack.push(trans1);
    executor.undo_stack.push(trans2);
    executor.undo_stack.push(trans3);

    assert_eq!(executor.undo_stack_len(), 3);

    // Clear history for page 2
    executor.clear_history_for_page(&page2_key);

    // Should have removed trans2 and trans3, leaving only trans1
    assert_eq!(executor.undo_stack_len(), 1);
}

#[test]
fn test_clear_history_for_page_preserves_other_pages() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two pages
    let page1_key = PageKey::from_name("Page 1");
    let page2_key = PageKey::from_name("Page 2");

    executor.document.get_or_create_page("Page 1".to_string());
    let block1 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page1_key, block1);

    executor.document.get_or_create_page("Page 2".to_string());
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page2_key, block2);

    // Create transactions for page 1
    let cursor1 = crate::core::cursor::Cursor::new(block1, 0);
    let trans1 = create_test_transaction(
        Command::InsertText {
            text: "a".to_string(),
        },
        executor.document.clone(),
        cursor1.clone(),
    );
    let trans2 = create_test_transaction(
        Command::InsertText {
            text: "b".to_string(),
        },
        executor.document.clone(),
        cursor1,
    );

    executor.undo_stack.push(trans1);
    executor.undo_stack.push(trans2);

    assert_eq!(executor.undo_stack_len(), 2);

    // Clear history for page 2 (which has no transactions)
    executor.clear_history_for_page(&page2_key);

    // Should still have both transactions for page 1
    assert_eq!(executor.undo_stack_len(), 2);
}

#[test]
fn test_clear_history_for_page_clears_redo_stack() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create a page with a block
    let page_key = PageKey::from_name("Test Page");
    executor
        .document
        .get_or_create_page("Test Page".to_string());
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);

    // Create transactions
    let cursor = crate::core::cursor::Cursor::new(block, 0);
    let trans1 = create_test_transaction(
        Command::InsertText {
            text: "a".to_string(),
        },
        executor.document.clone(),
        cursor.clone(),
    );
    let trans2 = create_test_transaction(
        Command::InsertText {
            text: "b".to_string(),
        },
        executor.document.clone(),
        cursor,
    );

    // Add to redo stack
    executor.redo_stack.push(trans1);
    executor.redo_stack.push(trans2);

    assert_eq!(executor.redo_stack_len(), 2);

    // Clear history for the page
    executor.clear_history_for_page(&page_key);

    // Redo stack should be empty
    assert_eq!(executor.redo_stack_len(), 0);
}

#[test]
fn test_clear_history_for_page_keeps_unrelated_orphaned_transactions() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page1_key = PageKey::from_name("Page 1");
    let page2_key = PageKey::from_name("Page 2");
    executor.document.get_or_create_page("Page 1".to_string());
    executor.document.get_or_create_page("Page 2".to_string());

    let block1 = executor.document.create_block();
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page1_key, block1);
    executor.document.add_root_block_to_page(&page2_key, block2);

    let trans_page1 = create_test_transaction(
        Command::InsertText {
            text: "x".to_string(),
        },
        executor.document.clone(),
        Cursor::new(block1, 0),
    );
    executor.undo_stack.push(trans_page1);
    assert_eq!(executor.undo_stack_len(), 1);

    // Simulate an orphaned/missing active block from another page.
    executor
        .document
        .remove_root_block_from_page(&page1_key, &block1);
    executor.document.remove_block(&block1);

    // Clearing history for page2 must not drop unrelated orphaned page1 history.
    executor.clear_history_for_page(&page2_key);
    assert_eq!(executor.undo_stack_len(), 1);
}

#[test]
fn test_clear_history_for_page_removes_target_delta_when_blocks_missing() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page1_key = PageKey::from_name("Page 1");
    let page2_key = PageKey::from_name("Page 2");
    executor.document.get_or_create_page("Page 1".to_string());
    executor.document.get_or_create_page("Page 2".to_string());

    let page1_block = executor.document.create_block();
    let page2_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page1_key, page1_block);
    executor
        .document
        .add_root_block_to_page(&page2_key, page2_block);

    let keep_transaction = create_test_transaction(
        Command::InsertText {
            text: "keep".to_string(),
        },
        executor.document.clone(),
        Cursor::new(page1_block, 0),
    );

    let deleted_entry = DeletedBlockEntry {
        block: executor.document.get_block(&page2_block).unwrap().clone(),
        parent: None,
        index_in_parent: None,
        page_key: Some(page2_key.clone()),
        index_in_roots: Some(0),
    };
    let target_transaction = Transaction::new(
        Command::DeleteSelectionSubtree,
        TransactionDelta::DeleteBlocks {
            blocks: vec![deleted_entry],
        },
        EditorMode::Select {
            selected_block: Some(page2_block),
            multi_block_selection: None,
            table_row_selection: None,
        },
        crate::core::view_mode::StreamCursorContext::MainContent,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );

    executor.undo_stack.push(keep_transaction);
    executor.undo_stack.push(target_transaction);
    assert_eq!(executor.undo_stack_len(), 2);

    // Simulate that the page2 block no longer exists in current document.
    executor
        .document
        .remove_root_block_from_page(&page2_key, &page2_block);
    executor.document.remove_block(&page2_block);

    executor.clear_history_for_page(&page2_key);

    // Only the page2 transaction is pruned.
    assert_eq!(executor.undo_stack_len(), 1);
    assert_eq!(
        match &executor.undo_stack[0].before_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            _ => panic!("Expected edit mode transaction to remain"),
        },
        page1_block
    );
}

#[test]
fn test_undo_redo_restores_journal_stream_backlinks_context_for_same_block() {
    let mut document = Document::new();
    let host_page = PageKey::from_name("2026_02_15");
    let source_page = PageKey::from_name("2026_02_16");
    document.get_or_create_page("2026_02_15".to_string());
    document.get_or_create_page("2026_02_16".to_string());

    let host_block = document.create_block_with_text("host day");
    document.add_root_block_to_page(&host_page, host_block);
    let shared_block = document.create_block_with_text("link to [[2026_02_15]]");
    document.add_root_block_to_page(&source_page, shared_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(shared_block, 0),
        link_index,
        1000,
    );
    executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 2, 16).unwrap(),
        loaded_range: crate::core::view_mode::DateRange::new(
            chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2026, 2, 16).unwrap(),
        ),
    };
    executor.set_stream_cursor_context(crate::core::view_mode::StreamCursorContext::Backlinks {
        host_page_key: host_page.clone(),
    });

    assert!(
        executor
            .execute(Command::InsertText {
                text: " EDITED".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.stream_cursor_context(),
        &crate::core::view_mode::StreamCursorContext::Backlinks {
            host_page_key: host_page.clone(),
        }
    );

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.stream_cursor_context(),
        &crate::core::view_mode::StreamCursorContext::Backlinks {
            host_page_key: host_page.clone(),
        }
    );
    assert_eq!(cursor_block_id(&executor), shared_block);
}

#[test]
fn pck11a_single_page_undo_redo_preserves_occurrence_context() {
    use crate::core::view_mode::{SinglePageCursorContext, ViewMode};

    let mut document = Document::new();
    let page = PageKey::from_name("Self");
    document.get_or_create_page("Self".to_string());
    let block = document.create_block_with_text("See [[Self]]");
    document.add_root_block_to_page(&page, block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, "See [[Self]]".len()),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);

    assert!(
        executor
            .execute(Command::InsertText { text: "!".into() })
            .success
    );
    executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);
    assert!(
        executor
            .execute(Command::InsertText { text: "?".into() })
            .success
    );
    assert_eq!(executor.undo_stack_len(), 1);
    assert_eq!(
        executor
            .undo_stack
            .last()
            .expect("coalesced transaction")
            .before_single_page_cursor_context,
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "See [[Self]]"
    );
    assert_eq!(cursor_block_id(&executor), block);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "See [[Self]]!?"
    );
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
}

#[test]
fn test_undo_redo_preserves_visible_target_disambiguation_backlinks_vs_main_content() {
    let mut document = Document::new();
    let host_page = PageKey::from_name("2026_03_10");
    let source_page = PageKey::from_name("2026_03_11");
    document.get_or_create_page("2026_03_10".to_string());
    document.get_or_create_page("2026_03_11".to_string());
    let host_block = document.create_block_with_text("host");
    document.add_root_block_to_page(&host_page, host_block);
    let duplicated_visible_block = document.create_block_with_text("refs [[2026_03_10]]");
    document.add_root_block_to_page(&source_page, duplicated_visible_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(duplicated_visible_block, 0),
        link_index,
        1000,
    );
    executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 3, 11).unwrap(),
        loaded_range: crate::core::view_mode::DateRange::new(
            chrono::NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2026, 3, 11).unwrap(),
        ),
    };
    executor.set_stream_cursor_context(crate::core::view_mode::StreamCursorContext::Backlinks {
        host_page_key: host_page.clone(),
    });

    assert!(
        executor
            .execute(Command::InsertText {
                text: " x".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(cursor_block_id(&executor), duplicated_visible_block);
    assert_eq!(
        executor
            .document
            .find_page_of_block(&cursor_block_id(&executor))
            .expect("cursor block should resolve to source page")
            .key,
        source_page
    );
    assert_eq!(
        executor.stream_cursor_context(),
        &crate::core::view_mode::StreamCursorContext::Backlinks {
            host_page_key: host_page.clone(),
        }
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(cursor_block_id(&executor), duplicated_visible_block);
    assert_eq!(
        executor
            .document
            .find_page_of_block(&cursor_block_id(&executor))
            .expect("cursor block should resolve to source page")
            .key,
        source_page
    );
    assert_eq!(
        executor.stream_cursor_context(),
        &crate::core::view_mode::StreamCursorContext::Backlinks {
            host_page_key: host_page,
        }
    );
}

#[test]
fn test_redo_is_pruned_after_lifecycle_history_clear_for_touched_page() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("Lifecycle Page");
    executor
        .document
        .get_or_create_page("Lifecycle Page".to_string());
    let block = executor.document.create_block_with_text("before");
    executor.document.add_root_block_to_page(&page_key, block);
    set_cursor(&mut executor, block, 0);

    assert!(
        executor
            .execute(Command::InsertText {
                text: " edit".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.redo_stack_len(), 1);

    // Lifecycle transitions (delete/reload/rename) clear history for touched pages.
    executor.clear_history_for_page(&page_key);

    assert_eq!(executor.redo_stack_len(), 0);
    assert!(!executor.execute(Command::Redo).success);
}

#[test]
fn test_redo_is_pruned_after_rename_lifecycle_history_clear() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let old_page_key = PageKey::from_name("Rename Source");
    executor
        .document
        .get_or_create_page("Rename Source".to_string());
    let block = executor.document.create_block_with_text("before");
    executor
        .document
        .add_root_block_to_page(&old_page_key, block);
    set_cursor(&mut executor, block, 0);

    assert!(
        executor
            .execute(Command::InsertText {
                text: " edit".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.redo_stack_len(), 1);

    let renamed_page_key = executor
        .document
        .rename_page(&old_page_key, "Rename Target".to_string())
        .expect("rename should succeed");

    // Rename lifecycle handling clears history for the touched page key.
    executor.clear_history_for_page(&renamed_page_key);

    assert_eq!(executor.redo_stack_len(), 0);
    assert!(!executor.execute(Command::Redo).success);
}

#[test]
fn test_redo_is_pruned_after_delete_lifecycle_history_clear() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = PageKey::from_name("Delete Target");
    executor
        .document
        .get_or_create_page("Delete Target".to_string());
    let block = executor.document.create_block_with_text("before");
    executor.document.add_root_block_to_page(&page_key, block);
    set_cursor(&mut executor, block, 0);

    assert!(
        executor
            .execute(Command::InsertText {
                text: " edit".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.redo_stack_len(), 1);

    executor
        .document
        .remove_root_block_from_page(&page_key, &block);
    executor.document.remove_block(&block);
    executor.document.remove_page(&page_key);

    // Delete lifecycle handling clears history for the deleted page key.
    executor.clear_history_for_page(&page_key);

    assert_eq!(executor.redo_stack_len(), 0);
    assert!(!executor.execute(Command::Redo).success);
}

// ===== Typographic quotes: undo and redo (spec 190C) =====

mod smart_quote_undo {
    use super::*;
    use crate::core::commands::types::CharSelection;
    use crate::core::config::SmartQuotes;

    /// Executor with the block text from `marked` (`|` marks the cursor).
    /// `selection_anchor` is a byte offset into the text without the marker.
    fn executor_with(
        style: SmartQuotes,
        marked: &str,
        selection_anchor: Option<usize>,
    ) -> (CommandExecutor, BlockId) {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_smart_quotes(style);
        let block_id = cursor_block_id(&executor);
        let offset = marked.find('|').expect("cursor marker");
        let text = marked.replacen('|', "", 1);
        executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(&text);
        set_cursor(&mut executor, block_id, offset);
        if let (Some(anchor_offset), EditorMode::Edit { char_selection, .. }) =
            (selection_anchor, &mut executor.editor_mode)
        {
            *char_selection = Some(CharSelection { anchor_offset });
        }
        (executor, block_id)
    }

    /// Block text with `|` at the cursor, plus the selection anchor offset.
    fn state(executor: &CommandExecutor, block_id: BlockId) -> (String, Option<usize>) {
        let text = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content()
            .to_string();
        let cursor = cursor_byte_offset(executor);
        let anchor = match executor.editor_mode() {
            EditorMode::Edit { char_selection, .. } => char_selection.map(|s| s.anchor_offset),
            _ => None,
        };
        (format!("{}|{}", &text[..cursor], &text[cursor..]), anchor)
    }

    fn text_state(executor: &CommandExecutor, block_id: BlockId) -> String {
        state(executor, block_id).0
    }

    fn type_text(executor: &mut CommandExecutor, text: &str) {
        assert!(
            executor
                .execute(Command::InsertText {
                    text: text.to_string()
                })
                .success
        );
    }

    fn undo(executor: &mut CommandExecutor) {
        assert!(executor.execute(Command::Undo).success);
    }

    fn redo(executor: &mut CommandExecutor) {
        assert!(executor.execute(Command::Redo).success);
    }

    #[test]
    fn pair_at_opening_position_undoes_to_straight_pair_then_nothing() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "Er sagte |", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "Er sagte „|“");
        assert_eq!(executor.undo_stack_len(), 2);

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte \"|\"");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte |");
        assert!(!executor.can_undo());

        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte \"|\"");
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte „|“");
        assert!(!executor.can_redo());
    }

    #[test]
    fn en_pair_undoes_to_straight_pair() {
        let (mut executor, block_id) = executor_with(SmartQuotes::En, "(|)", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "(“|”)");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "(\"|\")");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "(|)");
    }

    #[test]
    fn closer_alone_undoes_to_straight_quote_then_nothing() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "Er sagte „Hallo|", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "Er sagte „Hallo“|");

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte „Hallo\"|");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte „Hallo|");

        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte „Hallo\"|");
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte „Hallo“|");
    }

    #[test]
    fn closer_alone_keeps_following_text_and_cursor_position() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "ä|ö", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "ä“|ö");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "ä\"|ö");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "ä|ö");
    }

    #[test]
    fn wrapped_selection_undoes_to_straight_wrap_keeping_selection() {
        // "b" selected, cursor at the end of the selection.
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "a b| c", Some(2));
        type_text(&mut executor, "\"");
        assert_eq!(
            state(&executor, block_id),
            ("a „b|“ c".to_string(), Some(2 + "„".len()))
        );

        undo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a \"b|\" c".to_string(), Some(3))
        );
        undo(&mut executor);
        assert_eq!(state(&executor, block_id), ("a b| c".to_string(), Some(2)));

        redo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a \"b|\" c".to_string(), Some(3))
        );
        redo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a „b|“ c".to_string(), Some(2 + "„".len()))
        );
    }

    #[test]
    fn wrapped_backward_selection_keeps_its_direction() {
        // Cursor at the start of the selection, anchor at its end.
        let (mut executor, block_id) = executor_with(SmartQuotes::En, "a |bc d", Some(4));
        type_text(&mut executor, "\"");
        assert_eq!(
            state(&executor, block_id),
            ("a “|bc” d".to_string(), Some(4 + "“".len()))
        );
        undo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a \"|bc\" d".to_string(), Some(5))
        );
        undo(&mut executor);
        assert_eq!(state(&executor, block_id), ("a |bc d".to_string(), Some(4)));
    }

    #[test]
    fn typing_after_quote_undoes_step_by_step() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "|", None);
        type_text(&mut executor, "\"");
        for ch in "Hallo".chars() {
            type_text(&mut executor, &ch.to_string());
        }
        assert_eq!(text_state(&executor, block_id), "„Hallo|“");
        assert_eq!(executor.undo_stack_len(), 3);

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "„|“");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "\"|\"");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "|");

        redo(&mut executor);
        redo(&mut executor);
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "„Hallo|“");
    }

    #[test]
    fn text_before_and_after_quote_stays_separate_within_coalesce_window() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "|", None);
        type_text(&mut executor, "H");
        type_text(&mut executor, "i");
        type_text(&mut executor, " ");
        type_text(&mut executor, "\"");
        type_text(&mut executor, "x");
        type_text(&mut executor, "y");
        assert_eq!(text_state(&executor, block_id), "Hi „xy|“");
        assert_eq!(executor.undo_stack_len(), 4);

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Hi „|“");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Hi \"|\"");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Hi |");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "|");

        for _ in 0..4 {
            redo(&mut executor);
        }
        assert_eq!(text_state(&executor, block_id), "Hi „xy|“");
    }

    #[test]
    fn typing_after_redone_replacement_does_not_merge_into_it() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "a |", None);
        type_text(&mut executor, "\"");
        undo(&mut executor);
        undo(&mut executor);
        redo(&mut executor);
        redo(&mut executor);
        type_text(&mut executor, "x");
        assert_eq!(text_state(&executor, block_id), "a „x|“");

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "a „|“");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "a \"|\"");
    }

    #[test]
    fn single_pair_undoes_to_straight_pair_then_nothing() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "Er sagte |", None);
        type_text(&mut executor, "'");
        assert_eq!(text_state(&executor, block_id), "Er sagte ‚|‘");
        assert_eq!(executor.undo_stack_len(), 2);

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte '|'");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte |");
        assert!(!executor.can_undo());

        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte '|'");
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "Er sagte ‚|‘");
        assert!(!executor.can_redo());
    }

    #[test]
    fn apostrophe_undoes_to_straight_quote_then_nothing() {
        for (style, marked, typed) in [
            (SmartQuotes::De, "Wie geht|", "Wie geht’|"),
            (SmartQuotes::En, "Wie geht|", "Wie geht’|"),
        ] {
            let (mut executor, block_id) = executor_with(style, marked, None);
            type_text(&mut executor, "'");
            assert_eq!(text_state(&executor, block_id), typed);
            undo(&mut executor);
            assert_eq!(text_state(&executor, block_id), "Wie geht'|");
            undo(&mut executor);
            assert_eq!(text_state(&executor, block_id), "Wie geht|");
            redo(&mut executor);
            assert_eq!(text_state(&executor, block_id), "Wie geht'|");
            redo(&mut executor);
            assert_eq!(text_state(&executor, block_id), typed);
        }
    }

    #[test]
    fn lone_single_closer_undoes_to_straight_quote_then_nothing() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "‚Hallo|", None);
        type_text(&mut executor, "'");
        assert_eq!(text_state(&executor, block_id), "‚Hallo‘|");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "‚Hallo'|");
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "‚Hallo|");
        redo(&mut executor);
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "‚Hallo‘|");
    }

    #[test]
    fn wrapped_single_selection_undoes_to_straight_wrap_keeping_selection() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "a b| c", Some(2));
        type_text(&mut executor, "'");
        assert_eq!(
            state(&executor, block_id),
            ("a ‚b|‘ c".to_string(), Some(2 + "‚".len()))
        );
        undo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a 'b|' c".to_string(), Some(3))
        );
        undo(&mut executor);
        assert_eq!(state(&executor, block_id), ("a b| c".to_string(), Some(2)));
        redo(&mut executor);
        redo(&mut executor);
        assert_eq!(
            state(&executor, block_id),
            ("a ‚b|‘ c".to_string(), Some(2 + "‚".len()))
        );
    }

    #[test]
    fn single_quote_does_not_coalesce_with_neighbouring_text() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "|", None);
        type_text(&mut executor, "a");
        type_text(&mut executor, "'");
        type_text(&mut executor, "b");
        assert_eq!(text_state(&executor, block_id), "a’b|");
        assert_eq!(executor.undo_stack_len(), 4);
    }

    #[test]
    fn skipping_over_closer_undoes_as_one_step() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "„a|“ b", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "„a“| b");
        assert_eq!(executor.undo_stack_len(), 1);

        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "„a|“ b");
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "„a“| b");
    }

    #[test]
    fn skipping_over_straight_quote_undoes_as_one_step() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "\"a|\"", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "\"a\"|");
        assert_eq!(executor.undo_stack_len(), 1);
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "\"a|\"");
    }

    #[test]
    fn off_undoes_exactly_as_before() {
        let (mut executor, block_id) = executor_with(SmartQuotes::Off, "a |", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "a \"|\"");
        assert_eq!(executor.undo_stack_len(), 1);
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "a |");

        // Typing coalesces with neighbouring inserts as for any other text.
        let (mut executor, block_id) = executor_with(SmartQuotes::Off, "|", None);
        type_text(&mut executor, "a");
        type_text(&mut executor, "\"");
        type_text(&mut executor, "b");
        assert_eq!(executor.undo_stack_len(), 1);
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "|");
    }

    #[test]
    fn excluded_context_undoes_exactly_as_before() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "`a|b`", None);
        type_text(&mut executor, "\"");
        assert_eq!(text_state(&executor, block_id), "`a\"|\"b`");
        assert_eq!(executor.undo_stack_len(), 1);
        undo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "`a|b`");
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "`a\"|\"b`");

        // A selection wrapped in an excluded context stays one step.
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "`x y|`", Some(3));
        type_text(&mut executor, "\"");
        assert_eq!(executor.undo_stack_len(), 1);
        undo(&mut executor);
        assert_eq!(state(&executor, block_id), ("`x y|`".to_string(), Some(3)));
    }

    #[test]
    fn other_blocks_are_not_affected() {
        let (mut executor, block_id) = executor_with(SmartQuotes::De, "a |", None);
        let other = executor.document.create_block_with_text("other „text“");
        type_text(&mut executor, "\"");
        undo(&mut executor);
        undo(&mut executor);
        redo(&mut executor);
        redo(&mut executor);
        assert_eq!(text_state(&executor, block_id), "a „|“");
        assert_eq!(
            executor.document.get_block(&other).unwrap().text_content(),
            "other „text“"
        );
    }
}
