//! History entries for opening a journal day in JournalStream
//! (`spec/67-navigation-history.md` §3.1).

use std::cell::RefCell;
use std::rc::Rc;

use chrono::NaiveDate;

use super::super::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_filename;
use crate::core::navigation_history::{HistoryEntry, NavigationHistory};
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
use crate::core::view_state::ViewTarget;

fn date(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 2, day).unwrap()
}

fn day_key(day: u32) -> PageKey {
    PageKey::from_name(&format_journal_filename(date(day)))
}

struct Days {
    executor: CommandExecutor,
    note: BlockId,
    older: BlockId,
    newer: BlockId,
}

/// A note and the days 10 to 12, shown as a stream of the days 10 and 11 which
/// was opened at day 10. The history is empty.
fn days() -> Days {
    let mut document = Document::new();
    document.get_or_create_page("note".to_string());
    let note = document.create_block_with_text("TODO note");
    document.add_root_block_to_page(&PageKey::from_name("note"), note);
    let mut blocks = Vec::new();
    for day in [10, 11, 12] {
        document.get_or_create_page(format_journal_filename(date(day)));
        let block = document.create_block_with_text(&format!("TODO day {day}"));
        document.add_root_block_to_page(&day_key(day), block);
        blocks.push(block);
    }
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(blocks[0], 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date(10),
        loaded_range: DateRange::new(date(10), date(11)),
    };
    Days {
        executor,
        note,
        older: blocks[0],
        newer: blocks[1],
    }
}

/// Move with the arrow key from day 10 to day 11; the anchor stays at day 10.
fn move_to_newer_day(days: &mut Days) {
    assert!(days.executor.execute(Command::MoveUp).success);
    assert_eq!(cursor_block(&days.executor), days.newer);
    assert!(matches!(
        days.executor.view_mode,
        ViewMode::JournalStream { anchor_date, .. } if anchor_date == date(10)
    ));
}

fn cursor_block(executor: &CommandExecutor) -> BlockId {
    executor.editor_mode().cursor().unwrap().block_id
}

fn back_entries(executor: &CommandExecutor) -> usize {
    let mut history: NavigationHistory = executor.navigation_history.clone();
    let mut count = 0;
    while history.can_go_back() {
        let current = HistoryEntry::new(
            executor.current_view_target(),
            executor.save_view_state_for_history(),
        );
        history.navigate_back(current);
        count += 1;
    }
    count
}

fn open_commands(day: u32) -> [Command; 2] {
    [
        Command::OpenJournalAtDate { date: date(day) },
        Command::JumpToJournalDate { date: date(day) },
    ]
}

#[test]
fn opening_another_day_adds_one_entry_and_back_returns_to_the_cursor_day() {
    for (arrow, day) in [(false, 11), (true, 10), (true, 12)] {
        for command in open_commands(day) {
            let mut days = days();
            if arrow {
                move_to_newer_day(&mut days);
            }
            let block = cursor_block(&days.executor);

            assert!(days.executor.execute(command).success);
            assert_eq!(back_entries(&days.executor), 1, "day {day}");
            let opened = cursor_block(&days.executor);

            assert!(days.executor.execute(Command::NavigateBack).success);
            assert_eq!(cursor_block(&days.executor), block);
            assert!(days.executor.execute(Command::NavigateForward).success);
            assert_eq!(cursor_block(&days.executor), opened);
        }
    }
}

#[test]
fn opening_the_cursor_day_adds_no_entry_and_keeps_the_forward_history() {
    for (arrow, day) in [(false, 10), (true, 11)] {
        for command in open_commands(day) {
            let mut days = days();
            if arrow {
                move_to_newer_day(&mut days);
            }
            assert!(
                days.executor
                    .execute(Command::OpenPageByName {
                        query: "note".into()
                    })
                    .success
            );
            assert!(days.executor.execute(Command::NavigateBack).success);

            assert!(days.executor.execute(command).success);

            assert_eq!(back_entries(&days.executor), 0, "day {day}");
            assert!(days.executor.navigation_history.can_go_forward());
        }
    }
}

#[test]
fn a_backlinks_section_counts_as_the_day_which_owns_it() {
    for (day, entries) in [(10, 0), (11, 1)] {
        for command in open_commands(day) {
            let mut days = days();
            days.executor.editor_mode = EditorMode::Select {
                selected_block: Some(days.note),
                multi_block_selection: None,
                table_row_selection: None,
            };
            days.executor.stream_cursor_context = StreamCursorContext::Backlinks {
                host_page_key: day_key(10),
            };

            assert!(days.executor.execute(command).success);

            assert_eq!(back_entries(&days.executor), entries, "day {day}");
        }
    }
}

#[test]
fn opening_a_journal_source_from_a_tag_view_adds_one_entry() {
    let mut days = days();
    days.executor.view_mode = ViewMode::tag_target("tag".to_string());

    let result = days
        .executor
        .open_selected_tag_source(day_key(10), days.older);

    assert!(result.success);
    assert_eq!(cursor_block(&days.executor), days.older);
    assert_eq!(back_entries(&days.executor), 1);
}

#[test]
fn opening_a_journal_query_result_follows_the_cursor_day() {
    for (day, entries) in [(10, 1), (11, 0)] {
        let mut days = days();
        move_to_newer_day(&mut days);
        let block = if day == 10 { days.older } else { days.newer };

        let result = days
            .executor
            .open_query_result_source(day_key(day), Some(block));

        assert!(result.success);
        assert_eq!(cursor_block(&days.executor), block);
        assert_eq!(back_entries(&days.executor), entries, "day {day}");
    }
}

#[test]
fn opening_a_task_source_from_the_tasks_overview_adds_one_entry() {
    let mut days = days();
    assert!(days.executor.execute(Command::OpenTasksOverview).success);
    // Each task in turn, so that both the journal and the page source run.
    let rows = days.executor.collect_tasks_overview_projection();
    let tasks: Vec<BlockId> = rows
        .iter()
        .filter_map(|row| row.source_block_id())
        .collect();
    assert!(tasks.contains(&days.note) && tasks.contains(&days.older));
    for task in tasks {
        days.executor.navigation_history.clear();
        days.executor.view_mode = ViewMode::tasks_overview("Tasks".to_string());
        days.executor.editor_mode = EditorMode::Select {
            selected_block: Some(task),
            multi_block_selection: None,
            table_row_selection: None,
        };

        assert!(
            days.executor
                .execute(Command::OpenTaskSourceFromSelection)
                .success
        );

        assert_eq!(cursor_block(&days.executor), task);
        assert_eq!(back_entries(&days.executor), 1);
        assert_ne!(
            days.executor.current_view_target(),
            ViewTarget::TasksOverview
        );
    }
}
