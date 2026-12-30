// Opening or entering a page, day or block is no edit: the page is only marked
// for saving when something had to be created or expanded
// (spec/50-command-model.md §4.1).

use super::super::*;
use crate::core::commands::types::EditorMode;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
use std::cell::RefCell;
use std::rc::Rc;

fn add_block(document: &mut Document, page: &str, text: &str) -> BlockId {
    let block = document.create_block_with_text(text);
    document.get_or_create_page(page.to_string());
    document.add_root_block_to_page(&PageKey::from_name(page), block);
    block
}

fn add_child(document: &mut Document, parent: BlockId, text: &str) -> BlockId {
    let block = document.create_block_with_text(text);
    assert!(document.set_parent(&block, Some(parent)));
    block
}

/// Executor with a clean document and the cursor in `block`.
fn clean_executor(mut document: Document, block: BlockId) -> CommandExecutor {
    document.clear_all_dirty_flags();
    CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    )
}

fn assert_leaves_clean(executor: &mut CommandExecutor, command: Command) {
    let label = format!("{command:?}");
    let result = executor.execute(command);
    assert!(result.success, "{label}");
    assert_eq!(result.shared_document_mutation, Some(false), "{label}");
    assert_eq!(executor.document.dirty_page_count(), 0, "{label}");
}

/// Exactly the page `page` is marked for saving.
fn assert_marks(executor: &mut CommandExecutor, command: Command, page: &str) {
    let label = format!("{command:?}");
    let result = executor.execute(command);
    assert!(result.success, "{label}");
    assert_eq!(result.shared_document_mutation, Some(true), "{label}");
    let dirty: Vec<&str> = executor
        .document
        .pages()
        .filter(|candidate| candidate.dirty)
        .map(|candidate| candidate.key.as_str())
        .collect();
    assert_eq!(dirty, [PageKey::from_name(page).as_str()], "{label}");
}

fn open_page(query: &str) -> Command {
    Command::OpenPageByName {
        query: query.to_string(),
    }
}

fn open_in_reference(query: &str) -> Command {
    Command::OpenPageByNameInReferencePane {
        query: query.to_string(),
        mount_alias: None,
    }
}

#[test]
fn opening_and_entering_existing_pages_and_blocks_keeps_them_clean() {
    let mut document = Document::new();
    let start = add_block(&mut document, "start", "start");
    let parent = add_block(&mut document, "other", "parent");
    let child = add_child(&mut document, parent, "child");
    let mut executor = clean_executor(document, start);

    assert_leaves_clean(&mut executor, open_in_reference("other"));
    assert_leaves_clean(&mut executor, open_page("other"));
    assert_leaves_clean(&mut executor, open_page("start"));
    assert_leaves_clean(
        &mut executor,
        Command::OpenPageAndJumpToBlock {
            page_key: PageKey::from_name("other"),
            block_id: child,
        },
    );
    assert!(executor.execute(Command::EnterSelectionMode).success);
    assert_leaves_clean(&mut executor, Command::EnterEditFromSelection);

    let generation = executor.document.workspace_generation();
    assert!(!executor.expand_collapsed_ancestors_for_block(child));
    assert_eq!(executor.document.workspace_generation(), generation);
}

#[test]
fn going_to_existing_page_properties_and_back_keeps_the_page_clean() {
    let mut document = Document::new();
    let content = add_block(&mut document, "page", "content");
    document
        .add_property_block(&PageKey::from_name("page"), "status:: open")
        .unwrap();
    let mut executor = clean_executor(document, content);

    assert_leaves_clean(&mut executor, Command::GoToPageProperty);
    assert_leaves_clean(&mut executor, Command::GoToPageProperty);
    // Without a remembered position the first content block is entered.
    assert_leaves_clean(&mut executor, Command::GoToPageProperty);
    executor.property_return_state = None;
    assert_leaves_clean(&mut executor, Command::GoToPageProperty);
}

#[test]
fn creating_property_line_or_return_block_marks_the_page() {
    let mut document = Document::new();
    let content = add_block(&mut document, "page", "content");
    let mut executor = clean_executor(document, content);
    assert_marks(&mut executor, Command::GoToPageProperty, "page");

    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let property = document
        .add_property_block(&PageKey::from_name("page"), "status:: open")
        .unwrap();
    let mut executor = clean_executor(document, property);
    assert_marks(&mut executor, Command::GoToPageProperty, "page");
}

#[test]
fn creating_a_page_or_first_block_marks_that_page() {
    for command in [open_page("new"), open_in_reference("new")] {
        let mut document = Document::new();
        let start = add_block(&mut document, "start", "start");
        let mut executor = clean_executor(document, start);
        assert_marks(&mut executor, command, "new");
    }
    // Only the reference pane adds a block to an existing page without one.
    let mut document = Document::new();
    let start = add_block(&mut document, "start", "start");
    document.get_or_create_page("empty".to_string());
    let mut executor = clean_executor(document, start);
    assert_marks(&mut executor, open_in_reference("empty"), "empty");
}

#[test]
fn expanding_a_collapsed_ancestor_marks_the_page() {
    let mut document = Document::new();
    let start = add_block(&mut document, "start", "start");
    let parent = add_block(&mut document, "other", "parent");
    let child = add_child(&mut document, parent, "child");
    document.get_block_mut(&parent).unwrap().collapsed = true;
    let mut executor = clean_executor(document, start);

    assert_marks(
        &mut executor,
        Command::OpenPageAndJumpToBlock {
            page_key: PageKey::from_name("other"),
            block_id: child,
        },
        "other",
    );
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
}

#[test]
fn entering_a_task_source_marks_its_page_only_when_it_is_expanded() {
    for collapsed in [false, true] {
        let mut document = Document::new();
        let start = add_block(&mut document, "start", "start");
        let parent = add_block(&mut document, "other", "parent");
        add_child(&mut document, parent, "TODO child");
        document.get_block_mut(&parent).unwrap().collapsed = collapsed;
        let mut executor = clean_executor(document, start);
        assert!(executor.execute(Command::OpenTasksOverview).success);

        if collapsed {
            assert_marks(&mut executor, Command::EnterEditFromSelection, "other");
        } else {
            assert_leaves_clean(&mut executor, Command::EnterEditFromSelection);
        }
        assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    }
}

#[test]
fn opening_existing_journal_days_keeps_them_clean() {
    let mut document = Document::new();
    let start = add_block(&mut document, "start", "start");
    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    add_block(&mut document, "2025_02_03", "day");
    let mut executor = clean_executor(document, start);
    let today = executor.today_date();
    let today_name = crate::core::journal::format_journal_filename(today);
    add_block(&mut executor.document, &today_name, "today");
    executor.document.clear_all_dirty_flags();

    assert_leaves_clean(&mut executor, Command::OpenJournalAtDate { date });
    assert_leaves_clean(&mut executor, Command::JumpToJournalDate { date });
    assert_leaves_clean(&mut executor, Command::JumpToTodayAndEdit);
}

/// Entering a day leaves a selected backlink row, so that the selection of the
/// day is the one displayed.
#[test]
fn entering_a_day_from_a_selected_backlink_row_returns_to_main_content() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    for today_and_edit in [false, true] {
        let mut document = Document::new();
        let start = add_block(&mut document, "start", "start");
        add_block(&mut document, "2025_02_03", "day");
        let mut executor = clean_executor(document, start);
        let today = executor.today_date();
        let today_name = crate::core::journal::format_journal_filename(today);
        add_block(&mut executor.document, &today_name, "today");
        executor.document.clear_all_dirty_flags();
        executor.view_mode = ViewMode::JournalStream {
            anchor_date: today,
            loaded_range: DateRange::single(today),
        };
        executor.stream_cursor_context = StreamCursorContext::Backlinks {
            host_page_key: PageKey::from_name(&today_name),
        };

        let command = if today_and_edit {
            Command::JumpToTodayAndEdit
        } else {
            Command::OpenJournalAtDate { date }
        };
        assert_leaves_clean(&mut executor, command);
        assert_eq!(
            executor.stream_cursor_context,
            StreamCursorContext::MainContent,
            "today_and_edit: {today_and_edit}"
        );
    }
}

#[test]
fn creating_a_journal_day_or_its_first_block_marks_it() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    for command in [
        Command::OpenJournalAtDate { date },
        Command::JumpToJournalDate { date },
    ] {
        for day_exists in [false, true] {
            let mut document = Document::new();
            let start = add_block(&mut document, "start", "start");
            if day_exists {
                document.get_or_create_page("2025_02_03".to_string());
            }
            let mut executor = clean_executor(document, start);
            assert_marks(&mut executor, command.clone(), "2025_02_03");
        }
    }

    for day_exists in [false, true] {
        let mut document = Document::new();
        let start = add_block(&mut document, "start", "start");
        let mut executor = clean_executor(document, start);
        let today = executor.today_date();
        let today_name = crate::core::journal::format_journal_filename(today);
        if day_exists {
            executor.document.get_or_create_page(today_name.to_string());
            executor.document.clear_all_dirty_flags();
        }
        executor.view_mode = ViewMode::JournalStream {
            anchor_date: today,
            loaded_range: DateRange::single(today),
        };
        assert_marks(&mut executor, Command::JumpToTodayAndEdit, &today_name);
    }
}
