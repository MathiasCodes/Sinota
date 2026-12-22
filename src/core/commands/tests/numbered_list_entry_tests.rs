//! Entering a numbered owner and task commands keep its numbering line last
//! (`spec/194-numbered-lists.md` §6).

use crate::core::commands::test_helpers::set_cursor;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::{effective_numbering_line, parse_task_metadata};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

const TITLE: &str = "TODO Einkauf #focus";
const OWNER: &str = "TODO Einkauf #focus\nlist:: numbered";
const TYPED: &str = "TODO Einkauf #focus!\nlist:: numbered";

/// Page `name` with the root blocks `roots`, shown in single page view with the
/// cursor at the start of the first one.
fn executor(name: &str, roots: &[&str]) -> (CommandExecutor, Vec<BlockId>) {
    let mut document = Document::new();
    document.get_or_create_page(name.to_string());
    let key = PageKey::from_name(name);
    let ids: Vec<BlockId> = roots
        .iter()
        .map(|text| {
            let id = document.create_block_with_text(text);
            document.add_root_block_to_page(&key, id);
            id
        })
        .collect();
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(ids[0], 0), index, 1000);
    executor.view_mode = ViewMode::single_page(key);
    (executor, ids)
}

fn child(executor: &mut CommandExecutor, parent: BlockId, text: &str) -> BlockId {
    let id = executor.document.create_block_with_text(text);
    executor.document.set_parent(&id, Some(parent));
    id
}

fn select(executor: &mut CommandExecutor, block: BlockId) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

fn text(executor: &CommandExecutor, block: BlockId) -> String {
    executor.document.get_block(&block).unwrap().text_content()
}

fn run(executor: &mut CommandExecutor, command: Command) {
    assert!(executor.execute(command.clone()).success, "{command:?}");
}

/// Types at the cursor and checks that the text joined the title of `owner`.
fn assert_typing_keeps_the_list(executor: &mut CommandExecutor, owner: BlockId) {
    let mode = executor.editor_mode();
    let cursor = mode.cursor().expect("Edit mode");
    assert_eq!((cursor.block_id, cursor.byte_offset), (owner, TITLE.len()));
    run(executor, Command::InsertText { text: "!".into() });
    assert_eq!(text(executor, owner), TYPED);
    assert!(effective_numbering_line(TYPED).is_some());
}

#[test]
fn enter_in_select_mode_places_the_cursor_before_the_line() {
    let (mut executor, ids) = executor("Liste", &[OWNER]);
    select(&mut executor, ids[0]);
    run(&mut executor, Command::EnterEditFromSelection);
    assert_typing_keeps_the_list(&mut executor, ids[0]);
}

#[test]
fn opening_a_tag_source_places_the_cursor_before_the_line() {
    for name in ["Liste", "2026_09_04"] {
        let (mut executor, ids) = executor(name, &[OWNER]);
        run(
            &mut executor,
            Command::OpenPageByName {
                query: "tag:focus".into(),
            },
        );
        run(&mut executor, Command::EnterEditFromSelection);
        assert_typing_keeps_the_list(&mut executor, ids[0]);
    }
}

#[test]
fn opening_a_task_from_the_cockpit_places_the_cursor_before_the_line() {
    for name in ["Liste", "2026_09_04"] {
        let (mut executor, ids) = executor(name, &[OWNER]);
        run(&mut executor, Command::OpenTasksOverview);
        select(&mut executor, ids[0]);
        run(&mut executor, Command::EnterEditFromSelection);
        assert_typing_keeps_the_list(&mut executor, ids[0]);
    }
}

#[test]
fn moving_left_from_the_first_child_places_the_cursor_before_the_line() {
    for command in [Command::MoveLeft, Command::MoveWordLeft] {
        let (mut executor, ids) = executor("Liste", &[OWNER]);
        let first = child(&mut executor, ids[0], "Milch");
        set_cursor(&mut executor, first, 0);
        run(&mut executor, command);
        assert_typing_keeps_the_list(&mut executor, ids[0]);
    }
}

#[test]
fn extending_a_selection_by_a_word_into_the_owner_stops_before_the_line() {
    let (mut executor, ids) = executor("Liste", &[OWNER]);
    let first = child(&mut executor, ids[0], "Milch");
    set_cursor(&mut executor, first, 0);
    run(&mut executor, Command::ExtendSelectionWordLeft);
    let mode = executor.editor_mode();
    let cursor = mode.cursor().expect("Edit mode");
    assert_eq!((cursor.block_id, cursor.byte_offset), (ids[0], TITLE.len()));
}

#[test]
fn document_end_from_another_block_places_the_cursor_before_the_line() {
    let (mut executor, ids) = executor("Liste", &["davor", OWNER]);
    set_cursor(&mut executor, ids[0], 0);
    run(&mut executor, Command::DocumentEnd);
    assert_typing_keeps_the_list(&mut executor, ids[1]);
}

#[test]
fn document_end_inside_the_owner_reaches_the_line() {
    let (mut executor, ids) = executor("Liste", &[OWNER]);
    set_cursor(&mut executor, ids[0], 0);
    run(&mut executor, Command::DocumentEnd);
    let mode = executor.editor_mode();
    assert_eq!(mode.cursor().unwrap().byte_offset, OWNER.len());
}

/// The cockpit with the numbered task selected.
fn cockpit(task: &str) -> (CommandExecutor, PageKey, BlockId) {
    let (mut executor, ids) = executor("Liste", &[task]);
    child(&mut executor, ids[0], "Milch");
    run(&mut executor, Command::OpenTasksOverview);
    select(&mut executor, ids[0]);
    (executor, PageKey::from_name("Liste"), ids[0])
}

/// Runs `command` on the task and checks the new text as well as exact Undo
/// and Redo.
fn check_task_edit(
    executor: &mut CommandExecutor,
    block: BlockId,
    command: Command,
    expected: impl Fn(&str),
) {
    let before = text(executor, block);
    run(executor, command);
    let after = text(executor, block);
    expected(&after);
    assert!(effective_numbering_line(&after).is_some(), "{after:?}");
    assert!(after.ends_with("\nlist:: numbered"), "{after:?}");
    run(executor, Command::Undo);
    assert_eq!(text(executor, block), before);
    run(executor, Command::Redo);
    assert_eq!(text(executor, block), after);
}

/// Opens the task from the cockpit and presses Enter at the end of its title:
/// the list stays numbered and gets a new first child.
fn assert_enter_at_the_title_keeps_the_list(executor: &mut CommandExecutor, block: BlockId) {
    run(executor, Command::OpenTasksOverview);
    select(executor, block);
    run(executor, Command::EnterEditFromSelection);
    let source = text(executor, block);
    let title_end = source.find('\n').unwrap();
    set_cursor(executor, block, title_end);
    run(executor, Command::SplitBlock);
    // The other property lines move into the new child, as on any Enter.
    assert_eq!(
        text(executor, block),
        format!("{}\nlist:: numbered", &source[..title_end])
    );
}

fn set_due(page: &PageKey, block: BlockId, original: &str) -> Command {
    Command::SetTaskDue {
        source_page: page.clone(),
        source_block: block,
        due_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 28),
        original_text: original.into(),
    }
}

fn set_priority(page: &PageKey, block: BlockId, original: &str) -> Command {
    Command::SetTaskPriority {
        source_page: page.clone(),
        source_block: block,
        priority: crate::core::format::TaskPriority::High,
        original_text: original.into(),
    }
}

#[test]
fn due_date_and_priority_are_inserted_before_the_line() {
    let (mut executor, page, block) = cockpit(OWNER);
    let command = set_due(&page, block, OWNER);
    check_task_edit(&mut executor, block, command, |after| {
        assert_eq!(
            after,
            "TODO Einkauf #focus\ndue:: 2026-10-28\nlist:: numbered"
        );
    });
    let original = text(&executor, block);
    let command = set_priority(&page, block, &original);
    check_task_edit(&mut executor, block, command, |after| {
        assert_eq!(
            after,
            "TODO Einkauf #focus\ndue:: 2026-10-28\npriority:: high\nlist:: numbered"
        );
        let metadata = parse_task_metadata(after).unwrap();
        assert!(metadata.due_date.is_some() && metadata.priority.is_some());
    });
    assert_enter_at_the_title_keeps_the_list(&mut executor, block);
}

#[test]
fn an_existing_property_line_behind_the_title_is_changed_in_place() {
    let original = "TODO x\ndue:: 2026-10-27\nlist:: numbered";
    let (mut executor, page, block) = cockpit(original);
    let command = set_due(&page, block, original);
    check_task_edit(&mut executor, block, command, |after| {
        assert_eq!(after, "TODO x\ndue:: 2026-10-28\nlist:: numbered");
    });
}

#[test]
fn starting_and_resuming_time_tracking_insert_before_the_line() {
    let (mut executor, _, block) = cockpit(OWNER);
    executor.now_fn = || "2026-10-26T09:00:00Z".parse().unwrap();
    check_task_edit(&mut executor, block, Command::StartTaskTracking, |after| {
        assert!(
            after.starts_with("DOING Einkauf #focus\ntime:: "),
            "{after:?}"
        );
        assert_eq!(after.lines().count(), 3);
    });

    select(&mut executor, block);
    executor.now_fn = || "2026-10-26T09:30:00Z".parse().unwrap();
    run(&mut executor, Command::PauseTaskTracking);
    select(&mut executor, block);
    executor.now_fn = || "2026-10-26T10:00:00Z".parse().unwrap();
    check_task_edit(&mut executor, block, Command::StartTaskTracking, |after| {
        assert_eq!(after.lines().count(), 4, "{after:?}");
        assert!(after.lines().nth(2).unwrap().starts_with("time:: "));
    });
    assert_enter_at_the_title_keeps_the_list(&mut executor, block);
}

#[test]
fn starting_time_tracking_while_editing_keeps_the_cursor_on_its_text() {
    let (mut executor, ids) = executor("Liste", &[OWNER]);
    executor.now_fn = || "2026-10-26T09:00:00Z".parse().unwrap();
    select(&mut executor, ids[0]);
    run(&mut executor, Command::EnterEditFromSelection);
    run(&mut executor, Command::StartTaskTracking);
    let mode = executor.editor_mode();
    assert_eq!(
        mode.cursor().unwrap().byte_offset,
        "DOING Einkauf #focus".len()
    );
    run(&mut executor, Command::InsertText { text: "!".into() });
    let source = text(&executor, ids[0]);
    assert!(source.starts_with("DOING Einkauf #focus!\ntime:: "));
    assert!(source.ends_with("\nlist:: numbered"), "{source:?}");
}

#[test]
fn an_unclosed_fence_still_takes_the_property_line_before_it() {
    let original = "TODO x\nlist:: numbered\n```\ncode";
    let (mut executor, page, block) = cockpit(original);
    run(&mut executor, set_due(&page, block, original));
    assert_eq!(
        text(&executor, block),
        "TODO x\nlist:: numbered\ndue:: 2026-10-28\n```\ncode"
    );
}
