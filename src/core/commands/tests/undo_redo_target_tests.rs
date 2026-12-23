//! Undo and Redo change the blocks of the recorded step, wherever the cursor or
//! selection is when they run (`spec/50-command-model.md` §4.2,
//! `spec/30-text-buffer.md` §8 B5).

use super::merge_undo_tests::{BlockState, Fixture};
use crate::core::commands::types::MultiBlockSelection;
use crate::core::commands::{Command, EditorMode};
use crate::core::document::BlockId;
use crate::core::view_mode::ViewMode;

/// Where the user is when Undo or Redo runs.
#[derive(Debug, Clone, Copy)]
enum Elsewhere {
    Cursor,
    Selection,
    MultiSelection,
    NoSelection,
    Cockpit,
}

/// Go to the blocks `first` and `second`, which the step under test does not
/// change.
fn go(fixture: &mut Fixture, elsewhere: Elsewhere, first: BlockId, second: BlockId) {
    fixture.executor.view_mode = ViewMode::single_page(fixture.page.clone());
    match elsewhere {
        Elsewhere::Cursor => fixture.edit(first, 0),
        Elsewhere::Selection => select(fixture, Some(first), None),
        Elsewhere::MultiSelection => select(
            fixture,
            Some(second),
            Some(MultiBlockSelection {
                anchor_block_id: first,
                selected_block_ids: vec![first, second],
            }),
        ),
        Elsewhere::NoSelection => select(fixture, None, None),
        Elsewhere::Cockpit => fixture.run(Command::OpenTasksOverview),
    }
}

fn select(
    fixture: &mut Fixture,
    selected_block: Option<BlockId>,
    multi_block_selection: Option<MultiBlockSelection>,
) {
    fixture.executor.set_editor_mode(EditorMode::Select {
        selected_block,
        multi_block_selection,
        table_row_selection: None,
    });
}

/// Undo all steps and redo them, twice. `states` holds the page before the
/// first step and after each step; `disturb` runs before every Undo and Redo.
fn assert_round_trips(
    fixture: &mut Fixture,
    states: &[Vec<BlockState>],
    mut disturb: impl FnMut(&mut Fixture),
) {
    for round in 0..2 {
        for expected in states.iter().rev().skip(1) {
            disturb(fixture);
            fixture.run(Command::Undo);
            assert_eq!(&fixture.state(), expected, "Undo, round {round}");
        }
        for expected in states.iter().skip(1) {
            disturb(fixture);
            fixture.run(Command::Redo);
            assert_eq!(&fixture.state(), expected, "Redo, round {round}");
        }
    }
}

fn insert(text: &str) -> Command {
    Command::InsertText {
        text: text.to_string(),
    }
}

#[test]
fn undo_and_redo_of_text_ignore_where_the_user_is() {
    for elsewhere in [
        Elsewhere::Cursor,
        Elsewhere::Selection,
        Elsewhere::MultiSelection,
        Elsewhere::Cockpit,
    ] {
        for command in [
            insert("x"),
            Command::DeleteBackward,
            Command::DeleteForward,
            Command::DeleteWordBackward,
        ] {
            let mut fixture = Fixture::new("- TODO task\n- edited words\n- other\n- last\n");
            let edited = fixture.block("edited words");
            let other = fixture.block("other");
            let last = fixture.block("last");
            fixture.edit(edited, "edited ".len());

            let before = fixture.state();
            fixture.run(command);
            let after = fixture.state();
            assert_ne!(before, after);

            assert_round_trips(&mut fixture, &[before, after], |fixture| {
                go(fixture, elsewhere, other, last)
            });
        }
    }
}

#[test]
fn redo_after_typing_and_backspace_leaves_the_text_without_it() {
    for offset in [0, "second".len()] {
        let mut fixture = Fixture::new("- first\n- second\n");
        let second = fixture.block("second");
        fixture.edit(second, offset);

        let before = fixture.state();
        fixture.run(insert("a"));
        let typed = fixture.state();
        fixture.run(Command::DeleteBackward);
        let removed = fixture.state();
        assert_eq!(before, removed);

        assert_round_trips(&mut fixture, &[before, typed, removed], |_| {});
    }
}

#[test]
fn undo_and_redo_of_a_group_move_ignore_the_selection() {
    const TARGET: &str = "- a\n- b\n- c\n- d\n- parent\n    - e\n    - f\n    - g\n    - h\n";

    for elsewhere in [
        Elsewhere::Cursor,
        Elsewhere::Selection,
        Elsewhere::MultiSelection,
        Elsewhere::NoSelection,
    ] {
        for (group, others) in [(["b", "c"], ["f", "g"]), (["f", "g"], ["b", "c"])] {
            for command in [Command::MoveSelectionUp, Command::MoveSelectionDown] {
                let mut fixture = Fixture::new(TARGET);
                let [first, second] = group.map(|text| fixture.block(text));
                let [other_first, other_second] = others.map(|text| fixture.block(text));
                select(&mut fixture, Some(first), None);
                fixture.run(Command::ExtendBlockSelectionDown);
                assert!(matches!(
                    fixture.executor.editor_mode(),
                    EditorMode::Select {
                        multi_block_selection: Some(selection),
                        ..
                    } if selection.selected_block_ids == [first, second]
                ));

                let before = fixture.state();
                fixture.run(command);
                let moved = fixture.state();
                assert_ne!(before, moved);

                assert_round_trips(&mut fixture, &[before, moved], |fixture| {
                    go(fixture, elsewhere, other_first, other_second)
                });
            }
        }
    }
}

#[test]
fn typing_after_redo_does_not_join_the_step_of_another_block() {
    let mut fixture = Fixture::new("- first\n- second\n");
    let first = fixture.block("first");
    let second = fixture.block("second");
    fixture.edit(first, "first".len());

    let before = fixture.state();
    fixture.run(insert("x"));
    let typed_first = fixture.state();
    fixture.run(Command::Undo);
    fixture.edit(second, 0);
    fixture.run(Command::Redo);
    assert_eq!(fixture.state(), typed_first);
    fixture.edit(second, 0);
    fixture.run(insert("y"));
    let typed_second = fixture.state();

    assert_round_trips(&mut fixture, &[before, typed_first, typed_second], |_| {});
}

#[test]
fn typing_after_redo_without_its_block_is_a_step_of_its_own() {
    let mut fixture = Fixture::new("- only\n");

    for round in 0..2 {
        let only = fixture.block("only");
        let before = fixture.state();
        select(&mut fixture, Some(only), None);
        fixture.run(Command::DeleteSelectionSubtree);
        let replacement = fixture.block("");
        fixture.edit(replacement, 0);
        fixture.run(insert("x"));
        fixture.run(Command::Undo);
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), before, "round {round}");

        // Redo creates the replacement block with a new ID, so the block of
        // the `x` step no longer exists.
        fixture.run(Command::Redo);
        let replacement = fixture.block("");
        fixture.edit(replacement, 0);
        fixture.run(Command::Redo);
        let redone = fixture.state();
        fixture.run(insert("y"));
        assert_eq!(fixture.block("y"), replacement);

        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), redone, "round {round}");
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), redone, "round {round}");
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), before, "round {round}");
    }
}
