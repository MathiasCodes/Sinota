//! Block selection never grows onto a block which the current view does not
//! show (`spec/20-editor-interaction.md` §11.2).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, SinglePageCursorContext, StreamCursorContext, ViewMode};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

/// Root blocks with the given texts on the page `source`.
fn executor_with(texts: &[&str]) -> (CommandExecutor, Vec<BlockId>) {
    let mut document = Document::new();
    let source = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("target".to_string());
    document.get_or_create_page("2026_01_05".to_string());
    let blocks: Vec<BlockId> = texts
        .iter()
        .map(|text| {
            let block = document.create_block_with_text(text);
            document.add_root_block_to_page(&source, block);
            block
        })
        .collect();
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(blocks[0], 0), index, 1000);
    (executor, blocks)
}

fn select(executor: &mut CommandExecutor, block: BlockId) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

fn range(executor: &CommandExecutor) -> Vec<BlockId> {
    match executor.editor_mode() {
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } => multi_block_selection
            .map(|selection| selection.selected_block_ids)
            .unwrap_or_else(|| selected_block.into_iter().collect()),
        mode => panic!("select mode expected: {mode:?}"),
    }
}

fn assert_no_growth(executor: &mut CommandExecutor, block: BlockId) {
    for command in [
        Command::ExtendBlockSelectionUp,
        Command::ExtendBlockSelectionDown,
    ] {
        select(executor, block);
        assert!(executor.execute(command.clone()).success);
        assert_eq!(range(executor), vec![block], "{command:?}");
    }
}

fn assert_grows_down(executor: &mut CommandExecutor, block: BlockId, next: BlockId) {
    select(executor, block);
    assert!(executor.execute(Command::ExtendBlockSelectionDown).success);
    assert_eq!(range(executor), vec![block, next]);
}

#[test]
fn page_backlinks_select_only_listed_siblings() {
    let (mut executor, blocks) = executor_with(&[
        "hidden before",
        "[[target]] one",
        "hidden after",
        "[[target]] two",
        "[[target]] three",
    ]);
    executor.view_mode = ViewMode::single_page(PageKey::from_name("target"));
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);

    assert_no_growth(&mut executor, blocks[1]);
    assert_grows_down(&mut executor, blocks[3], blocks[4]);
}

#[test]
fn page_backlinks_select_among_the_children_of_a_listed_block() {
    let (mut executor, blocks) = executor_with(&["[[target]] parent"]);
    let first = executor.document.create_block_with_text("first");
    let second = executor.document.create_block_with_text("second");
    executor.document.set_parent(&first, Some(blocks[0]));
    executor.document.set_parent(&second, Some(blocks[0]));
    executor.view_mode = ViewMode::single_page(PageKey::from_name("target"));
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);

    assert_grows_down(&mut executor, first, second);
}

#[test]
fn journal_day_backlinks_select_only_listed_siblings() {
    let (mut executor, blocks) = executor_with(&[
        "hidden before",
        "[[2026_01_05]] one",
        "hidden after",
        "[[2026_01_05]] two",
        "[[2026_01_05]] three",
    ]);
    let date = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: DateRange::single(date),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: PageKey::from_name("2026_01_05"),
    });

    assert_no_growth(&mut executor, blocks[1]);
    assert_grows_down(&mut executor, blocks[3], blocks[4]);
}

#[test]
fn tag_view_selects_only_listed_siblings() {
    let (mut executor, blocks) = executor_with(&[
        "hidden before",
        "#t one",
        "hidden after",
        "#t two",
        "#t three",
    ]);
    executor.view_mode = ViewMode::tag_target("t".to_string());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    // A click on a listed block selects it.
    assert!(
        executor
            .execute(Command::ClickToPosition {
                block_id: blocks[1],
                char_offset: 0,
            })
            .success
    );
    assert!(executor.execute(Command::ExtendBlockSelectionDown).success);
    assert_eq!(range(&executor), vec![blocks[1]]);

    assert_no_growth(&mut executor, blocks[1]);
    assert_grows_down(&mut executor, blocks[3], blocks[4]);
}

#[test]
fn namespace_and_property_views_select_no_siblings() {
    for view in [
        ViewMode::namespace_target(PageKey::from_name("space")),
        ViewMode::property_key_target("status".to_string()),
        ViewMode::property_value_target("status".to_string(), "open".to_string()),
    ] {
        let (mut executor, blocks) = executor_with(&["one", "two", "three"]);
        executor.view_mode = view;

        assert_no_growth(&mut executor, blocks[1]);
    }
}

/// An excerpt can be opened on a listed block below a collapsed block, which
/// is outside the excerpt.
#[test]
fn excerpt_below_a_collapsed_block_keeps_its_root_selected() {
    let (mut executor, blocks) = executor_with(&["parent"]);
    let child = executor.document.create_block_with_text("[[target]] child");
    executor.document.set_parent(&child, Some(blocks[0]));
    executor
        .document
        .get_block_mut(&blocks[0])
        .unwrap()
        .collapsed = true;
    executor.view_mode = ViewMode::single_page(PageKey::from_name("target"));
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    select(&mut executor, child);
    assert!(executor.execute(Command::OpenBlockExcerpt).success);
    assert!(executor.execute(Command::DeleteSelectionSubtree).success);
    assert!(executor.document.get_block(&blocks[0]).is_some());
    assert!(executor.document.get_block(&child).is_some());
}

#[test]
fn tasks_overview_selects_only_task_siblings() {
    let (mut executor, blocks) = executor_with(&[
        "hidden before",
        "TODO one",
        "hidden after",
        "TODO two",
        "TODO three",
    ]);
    executor.view_mode = ViewMode::tasks_overview("Tasks".to_string());

    assert_no_growth(&mut executor, blocks[1]);
    assert_grows_down(&mut executor, blocks[3], blocks[4]);
}
