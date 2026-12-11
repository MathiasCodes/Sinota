// Carry-over matrix tests for view-target navigation.
//
// Exercises spec/20-editor-interaction.md §2.3.1:
// - (a) forced Select for targets that don't support Edit
// - (b) forced Edit for explicit-write commands and newly created pages
// - (c) carry-over for everything else
//
// Plus the §2.3 precedence rule: stored ViewState restoration wins over the
// carry-over default when present.

use crate::core::commands::test_helpers::*;
use crate::core::commands::*;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{ViewState, ViewTarget};
use std::cell::RefCell;
use std::rc::Rc;

// ===== Helpers =====

fn make_executor_with_two_pages() -> (CommandExecutor, PageKey, PageKey) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(link_index, 1000);

    let page_a = PageKey::from_name("PageA");
    executor.document.get_or_create_page("PageA".to_string());
    let block_a = executor.document.create_block_with_text("hello A");
    executor.document.add_root_block_to_page(&page_a, block_a);

    let page_b = PageKey::from_name("PageB");
    executor.document.get_or_create_page("PageB".to_string());
    let block_b = executor.document.create_block_with_text("hello B");
    executor.document.add_root_block_to_page(&page_b, block_b);

    rebuild_link_index(&mut executor);

    // Start in SinglePage view of PageA, Edit mode at start of block_a.
    executor.view_mode = ViewMode::single_page(page_a.clone());
    set_cursor(&mut executor, block_a, 0);

    (executor, page_a, page_b)
}

// ===== (c) OpenPageByName carry-over for existing pages =====

#[test]
fn open_page_by_name_existing_page_from_select_lands_in_select() {
    let (mut executor, _, page_b) = make_executor_with_two_pages();
    let block_b = executor.document.get_page(&page_b).unwrap().root_blocks[0];

    // Switch to Select mode on PageA.
    executor.execute(Command::EnterSelectionMode);
    assert!(executor.editor_mode.is_select_mode());

    let result = executor.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    assert!(result.success);

    assert_eq!(executor.view_mode, ViewMode::single_page(page_b));
    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_b));
        }
        other => panic!("expected Select, got {other:?}"),
    }
}

#[test]
fn open_page_by_name_existing_page_from_edit_lands_in_edit() {
    let (mut executor, _, page_b) = make_executor_with_two_pages();
    let block_b = executor.document.get_page(&page_b).unwrap().root_blocks[0];

    // Source mode is Edit (set by the helper).
    assert!(executor.editor_mode.is_edit_mode());

    let result = executor.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    assert!(result.success);

    assert_eq!(executor.view_mode, ViewMode::single_page(page_b));
    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_b);
            assert_eq!(cursor.byte_offset, 0);
        }
        other => panic!("expected Edit, got {other:?}"),
    }
}

// ===== (b) OpenPageByName forced Edit for newly created pages =====

#[test]
fn open_page_by_name_new_page_forces_edit_even_from_select() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    executor.execute(Command::EnterSelectionMode);
    assert!(executor.editor_mode.is_select_mode());

    let result = executor.execute(Command::OpenPageByName {
        query: "FreshlyCreatedPage".to_string(),
    });
    assert!(result.success);

    let new_key = PageKey::from_name("FreshlyCreatedPage");
    assert_eq!(executor.view_mode, ViewMode::single_page(new_key.clone()));
    assert!(executor.document.get_page(&new_key).is_some());

    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            // First (and only) block of the new page.
            let first_block = executor.document.get_page(&new_key).unwrap().root_blocks[0];
            assert_eq!(cursor.block_id, first_block);
            assert_eq!(cursor.byte_offset, 0);
        }
        other => panic!("expected forced Edit on new page, got {other:?}"),
    }
}

// ===== (c) OpenPageAndJumpToBlock carry-over =====

#[test]
fn open_page_and_jump_to_block_from_select_lands_in_select() {
    let (mut executor, _, page_b) = make_executor_with_two_pages();
    let block_b = executor.document.get_page(&page_b).unwrap().root_blocks[0];

    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenPageAndJumpToBlock {
        page_key: page_b.clone(),
        block_id: block_b,
    });
    assert!(result.success);

    assert_eq!(executor.view_mode, ViewMode::single_page(page_b));
    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_b));
        }
        other => panic!("expected Select, got {other:?}"),
    }
}

#[test]
fn open_page_and_jump_to_block_from_edit_lands_in_edit() {
    let (mut executor, _, page_b) = make_executor_with_two_pages();
    let block_b = executor.document.get_page(&page_b).unwrap().root_blocks[0];

    let result = executor.execute(Command::OpenPageAndJumpToBlock {
        page_key: page_b.clone(),
        block_id: block_b,
    });
    assert!(result.success);

    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_b);
            assert_eq!(cursor.byte_offset, 0);
        }
        other => panic!("expected Edit, got {other:?}"),
    }
}

// ===== (c) OpenJournalDate / JumpToJournalDate carry-over =====

#[test]
fn open_journal_date_from_select_lands_in_select() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    executor.execute(Command::EnterSelectionMode);

    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    let result = executor.execute(Command::OpenJournalDate { date });
    assert!(result.success);

    let journal_page_name = crate::core::journal::format_journal_filename(date);
    let journal_key = PageKey::from_name(&journal_page_name);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(journal_key.clone())
    );

    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            let first_block = executor
                .document
                .get_page(&journal_key)
                .unwrap()
                .root_blocks[0];
            assert_eq!(*selected_block, Some(first_block));
        }
        other => panic!("expected Select on journal date open, got {other:?}"),
    }
}

#[test]
fn open_journal_date_from_edit_lands_in_edit() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    let result = executor.execute(Command::OpenJournalDate { date });
    assert!(result.success);

    let journal_page_name = crate::core::journal::format_journal_filename(date);
    let journal_key = PageKey::from_name(&journal_page_name);
    let first_block = executor
        .document
        .get_page(&journal_key)
        .unwrap()
        .root_blocks[0];

    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, first_block);
            assert_eq!(cursor.byte_offset, 0);
        }
        other => panic!("expected Edit on journal date open, got {other:?}"),
    }
}

#[test]
fn jump_to_journal_date_from_select_lands_in_select() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    executor.execute(Command::EnterSelectionMode);

    let date = chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
    let result = executor.execute(Command::JumpToJournalDate { date });
    assert!(result.success);

    match executor.view_mode {
        ViewMode::JournalStream { anchor_date, .. } => assert_eq!(anchor_date, date),
        other => panic!("expected JournalStream, got {other:?}"),
    }

    assert!(
        executor.editor_mode.is_select_mode(),
        "expected Select after JumpToJournalDate from Select"
    );
}

// ===== (c) OpenLinkAtIndex carry-over (Select-only by precondition) =====

#[test]
fn open_link_at_index_from_select_lands_in_select() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = crate::core::document::Document::new();

    let source_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block = document.create_block();
    document.add_root_block_to_page(&source_key, source_block);
    document
        .get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, "See [[Target Page]] for details");

    let cursor = Cursor::new(source_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::single_page(source_key);
    rebuild_link_index(&mut executor);

    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);

    let target_key = PageKey::from_name("Target Page");
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );
    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, None);
        }
        other => panic!("expected unselected Select on page-link open, got {other:?}"),
    }
}

// ===== (b) ToggleJournalStream forced Edit on enter (both source modes) =====

#[test]
fn toggle_journal_stream_enter_from_edit_forces_edit() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));
    assert!(
        executor.editor_mode.is_edit_mode(),
        "ToggleJournalStream entering JournalStream must force Edit per §2.3.1 (b)"
    );
}

#[test]
fn toggle_journal_stream_enter_from_select_forces_edit() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    executor.execute(Command::EnterSelectionMode);
    assert!(executor.editor_mode.is_select_mode());

    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));
    assert!(
        executor.editor_mode.is_edit_mode(),
        "ToggleJournalStream entering JournalStream must force Edit even from Select"
    );
}

// ===== (c) ToggleJournalStream exit carry-over =====

#[test]
fn toggle_journal_stream_exit_from_edit_carries_to_edit() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    // Enter JournalStream (forced Edit).
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert!(executor.editor_mode.is_edit_mode());

    // Exit back to SinglePage anchor.
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));
    assert!(
        executor.editor_mode.is_edit_mode(),
        "Exit from JournalStream Edit should carry over to Edit"
    );
}

#[test]
fn toggle_journal_stream_exit_from_select_carries_to_select() {
    let (mut executor, _, _) = make_executor_with_two_pages();

    // Enter JournalStream (forced Edit), then switch to Select inside the stream.
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert!(executor.execute(Command::EnterSelectionMode).success);
    assert!(executor.editor_mode.is_select_mode());

    // Exit back to SinglePage anchor.
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));
    assert!(
        executor.editor_mode.is_select_mode(),
        "Exit from JournalStream Select should carry over to Select"
    );
}

// ===== Stored ViewState wins over carry-over =====
//
// In production, ViewState is auto-stored by main.rs before command
// execution (NAV-3). In test context we populate view_state_store
// manually to set up the precondition the spec rule applies to:
// "stored ViewState wins over the carry-over default."

#[test]
fn stored_edit_state_wins_over_select_source() {
    let (mut executor, page_a, _page_b) = make_executor_with_two_pages();
    let block_a = executor.document.get_page(&page_a).unwrap().root_blocks[0];

    // Pre-store an Edit-mode ViewState for PageA with cursor at offset 3.
    let stored = ViewState::new(
        EditorMode::Edit {
            cursor: Cursor::new(block_a, 3),
            char_selection: None,
        },
        0,
        None,
    );
    executor
        .view_state_store
        .insert(ViewTarget::SinglePage(page_a.clone()), stored);

    // Move to PageB and switch to Select.
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "PageB".to_string()
            })
            .success
    );
    executor.execute(Command::EnterSelectionMode);
    assert!(executor.editor_mode.is_select_mode());

    // Open PageA from Select. Stored Edit state must win over carry-over Select.
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "PageA".to_string()
            })
            .success
    );

    assert_eq!(executor.view_mode, ViewMode::single_page(page_a));
    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_a);
            assert_eq!(cursor.byte_offset, 3, "stored byte_offset must be restored");
        }
        other => panic!("expected stored Edit to win, got {other:?}"),
    }
}

#[test]
fn stored_select_state_wins_over_edit_source() {
    let (mut executor, page_a, _page_b) = make_executor_with_two_pages();
    let block_a = executor.document.get_page(&page_a).unwrap().root_blocks[0];

    // Pre-store a Select-mode ViewState for PageA with block_a selected.
    let stored = ViewState::new(
        EditorMode::Select {
            selected_block: Some(block_a),
            multi_block_selection: None,
            table_row_selection: None,
        },
        0,
        None,
    );
    executor
        .view_state_store
        .insert(ViewTarget::SinglePage(page_a.clone()), stored);

    // Move to PageB. Source is Edit (default from helper), so PageB
    // destination is Edit (carry-over). Stay in Edit.
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "PageB".to_string()
            })
            .success
    );
    assert!(executor.editor_mode.is_edit_mode());

    // Open PageA from Edit. Stored Select state must win over carry-over Edit.
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "PageA".to_string()
            })
            .success
    );

    assert_eq!(executor.view_mode, ViewMode::single_page(page_a));
    match &executor.editor_mode {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_a));
        }
        other => panic!("expected stored Select to win, got {other:?}"),
    }
}
