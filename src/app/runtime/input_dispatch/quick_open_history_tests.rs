//! Back and Forward after opening a journal day from Quick Open
//! (`spec/67-navigation-history.md` AC-NH9).

use super::quick_open_date_tests::{DAY_KEY, Fixture, is_create};
use super::*;
use crate::core::document::{Block, BlockId, PageKey};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::ViewTarget;

const SCROLL: usize = 7;

/// A fixture on the second block of `Start`, scrolled, with an empty history.
fn fixture(pages: &[(&str, &str)]) -> (Fixture, Position) {
    let mut fixture = Fixture::new(pages);
    let block = Block::with_text("second block");
    let id = block.id;
    fixture.executor.document.insert_block(block);
    fixture
        .executor
        .document
        .add_root_block_to_page(&PageKey::from_name("Start"), id);
    fixture.executor.navigation_history.clear();
    let position = place(&mut fixture, id, 3, SCROLL);
    (fixture, position)
}

#[derive(Debug, PartialEq)]
struct Position {
    target: ViewTarget,
    block: BlockId,
    offset: usize,
    scroll: usize,
}

fn place(fixture: &mut Fixture, block: BlockId, offset: usize, scroll: usize) -> Position {
    fixture.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, offset),
        char_selection: None,
    });
    fixture.runtime.viewport.set_scroll_offset(scroll);
    position(fixture)
}

fn position(fixture: &Fixture) -> Position {
    let mode = fixture.executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    Position {
        target: fixture.executor.current_view_target(),
        block: cursor.block_id,
        offset: cursor.byte_offset,
        scroll: fixture.runtime.viewport.scroll_offset(),
    }
}

fn navigate(fixture: &mut Fixture, command: Command) {
    assert!(run_quick_open_command(command, &mut fixture.executor, &mut fixture.runtime).success);
}

/// One Back restores `before`, and Forward shows the opened day again.
fn assert_one_entry(fixture: &mut Fixture, before: &Position) {
    let opened = position(fixture);
    assert_eq!(opened.target, ViewTarget::JournalStream);

    navigate(fixture, Command::NavigateBack);
    assert_eq!(&position(fixture), before);
    assert!(!fixture.executor.navigation_history.can_go_back());

    navigate(fixture, Command::NavigateForward);
    let forward = position(fixture);
    assert_eq!(
        (forward.target, forward.block),
        (opened.target, opened.block)
    );
}

fn day_block(fixture: &Fixture, key: &str) -> BlockId {
    fixture
        .executor
        .document
        .get_page(&PageKey::from_name(key))
        .unwrap()
        .root_blocks[0]
}

#[test]
fn back_returns_after_enter_on_a_day() {
    let (mut fixture, before) = fixture(&[(DAY_KEY, "in day")]);
    fixture.query("2025-02-03");
    fixture.enter(false);
    assert_one_entry(&mut fixture, &before);
}

#[test]
fn back_returns_after_enter_on_the_create_row() {
    let (mut fixture, before) = fixture(&[]);
    fixture.query("2025-02-03");
    fixture.select(is_create);
    fixture.enter(false);
    assert_one_entry(&mut fixture, &before);
}

#[test]
fn back_returns_after_enter_on_a_block_of_a_day() {
    let (mut fixture, before) = fixture(&[(DAY_KEY, "needle")]);
    fixture.query("needle");
    fixture.select(|result| matches!(result, QuickOpenResult::Block { .. }));
    fixture.enter(false);
    assert_eq!(position(&fixture).block, day_block(&fixture, DAY_KEY));
    assert_one_entry(&mut fixture, &before);
}

#[test]
fn back_returns_from_day_to_day_within_the_stream() {
    for block_hit in [false, true] {
        let (mut fixture, _) = fixture(&[(DAY_KEY, "in day"), ("2025_02_04", "needle")]);
        fixture.query("2025-02-03");
        fixture.enter(false);
        fixture.executor.navigation_history.clear();
        let day = day_block(&fixture, DAY_KEY);
        let before = place(&mut fixture, day, 2, SCROLL + 4);

        fixture.picker.open(&fixture.executor.document);
        if block_hit {
            fixture.query("needle");
            fixture.select(|result| matches!(result, QuickOpenResult::Block { .. }));
        } else {
            fixture.query("2025-02-04");
        }
        fixture.enter(false);
        assert_eq!(position(&fixture).block, day_block(&fixture, "2025_02_04"));

        assert_one_entry(&mut fixture, &before);
        assert!(matches!(
            fixture.executor.view_mode,
            ViewMode::JournalStream { .. }
        ));
    }
}

#[test]
fn shift_enter_on_a_day_leaves_the_history_unchanged() {
    for create in [false, true] {
        let pages: &[(&str, &str)] = if create { &[] } else { &[(DAY_KEY, "in day")] };
        let (mut fixture, before) = fixture(pages);
        let history = fixture.executor.navigation_history.clone();
        fixture.query("2025-02-03");
        if create {
            fixture.select(is_create);
        }
        fixture.enter(true);
        assert_eq!(fixture.executor.navigation_history, history);
        assert_eq!(position(&fixture).block, before.block);
    }
}
