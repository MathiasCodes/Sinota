//! Enter and merging keep a trailing numbering line
//! (`spec/194-numbered-lists.md` §6 and NL-9).

use crate::core::commands::test_helpers::set_cursor;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

/// Outline entry: nesting depth and block text.
type Entry = (usize, &'static str);

/// Block of the outline by position, with the cursor's byte offset.
type Position = (usize, usize);

const OWNER: &str = "Einkauf\nlist:: numbered";

fn executor(outline: &[Entry], cursor: Position) -> CommandExecutor {
    let mut document = Document::new();
    document.get_or_create_page("Shopping".to_string());
    let key = PageKey::from_name("Shopping");
    let mut path: Vec<BlockId> = Vec::new();
    let mut ids = Vec::new();
    for (depth, text) in outline {
        let id = document.create_block_with_text(text);
        path.truncate(*depth);
        match path.last() {
            Some(&parent) => {
                document.set_parent(&id, Some(parent));
            }
            None => {
                document.add_root_block_to_page(&key, id);
            }
        }
        path.push(id);
        ids.push(id);
    }
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let cursor = Cursor::new(ids[cursor.0], cursor.1);
    let mut executor = CommandExecutor::with_document_and_cursor(document, cursor, index, 1000);
    executor.view_mode = ViewMode::single_page(key);
    executor
}

fn blocks(executor: &CommandExecutor) -> Vec<(BlockId, usize, String)> {
    let page = executor
        .document
        .get_page(&PageKey::from_name("Shopping"))
        .unwrap();
    let mut pending: Vec<_> = page.root_blocks.iter().rev().map(|id| (*id, 0)).collect();
    let mut found = Vec::new();
    while let Some((id, depth)) = pending.pop() {
        let block = executor.document.get_block(&id).unwrap();
        found.push((id, depth, block.text_content()));
        pending.extend(block.children.iter().rev().map(|child| (*child, depth + 1)));
    }
    found
}

fn cursor(executor: &CommandExecutor) -> (BlockId, usize) {
    let mode = executor.editor_mode();
    let cursor = mode.cursor().expect("Edit mode");
    (cursor.block_id, cursor.byte_offset)
}

fn assert_state(executor: &CommandExecutor, outline: &[Entry], position: Position) {
    let found = blocks(executor);
    let texts: Vec<(usize, &str)> = found
        .iter()
        .map(|(_, depth, text)| (*depth, text.as_str()))
        .collect();
    assert_eq!(texts, outline);
    assert_eq!(cursor(executor), (found[position.0].0, position.1));
}

/// Runs `command`, checks the result, then that Undo and Redo restore both
/// states exactly.
fn check(
    mut executor: CommandExecutor,
    command: Command,
    expected: &[Entry],
    expected_cursor: Position,
) {
    let before = (blocks(&executor), cursor(&executor));
    assert!(executor.execute(command).success);
    assert_state(&executor, expected, expected_cursor);
    let after = (blocks(&executor), cursor(&executor));

    assert!(executor.execute(Command::Undo).success);
    assert_eq!((blocks(&executor), cursor(&executor)), before);
    assert!(executor.execute(Command::Redo).success);
    assert_eq!((blocks(&executor), cursor(&executor)), after);
}

/// `command` neither changes a block nor joins the line to the text.
fn check_unchanged(outline: &[Entry], position: Position, command: Command) {
    let mut executor = executor(outline, position);
    executor.execute(command);
    assert_state(&executor, outline, position);
    assert_eq!(executor.undo_stack_len(), 0);
}

fn split(outline: &[Entry], position: Position, expected: &[Entry], expected_cursor: Position) {
    check(
        executor(outline, position),
        Command::SplitBlock,
        expected,
        expected_cursor,
    );
}

#[test]
fn enter_at_the_end_of_the_title_creates_a_first_child() {
    split(
        &[(0, OWNER), (1, "Milch")],
        (0, 7),
        &[(0, OWNER), (1, ""), (1, "Milch")],
        (1, 0),
    );
}

#[test]
fn enter_at_the_end_of_the_title_without_children_creates_a_sibling() {
    split(&[(0, OWNER)], (0, 7), &[(0, OWNER), (0, "")], (1, 0));
}

#[test]
fn enter_in_the_middle_leaves_the_line_in_the_upper_block() {
    split(
        &[(0, OWNER), (1, "Milch")],
        (0, 3),
        &[(0, "Ein\nlist:: numbered"), (1, "Milch"), (0, "kauf")],
        (2, 0),
    );
    split(
        &[(0, "eins\nzwei\nlist:: numbered")],
        (0, 4),
        &[(0, "eins\nlist:: numbered"), (0, "\nzwei")],
        (1, 0),
    );
}

#[test]
fn enter_at_the_start_of_the_owner_creates_a_block_above() {
    split(
        &[(0, OWNER), (1, "Milch")],
        (0, 0),
        &[(0, ""), (0, OWNER), (1, "Milch")],
        (0, 0),
    );
}

#[test]
fn enter_inside_or_behind_the_line_splits_as_before() {
    split(
        &[(0, OWNER)],
        (0, 8),
        &[(0, "Einkauf\n"), (0, "list:: numbered")],
        (1, 0),
    );
    split(
        &[(0, OWNER)],
        (0, 12),
        &[(0, "Einkauf\nlist"), (0, ":: numbered")],
        (1, 0),
    );
    split(
        &[(0, OWNER)],
        (0, OWNER.len()),
        &[(0, OWNER), (0, "")],
        (1, 0),
    );
}

#[test]
fn enter_at_the_end_of_a_heading_title_indents_the_new_block() {
    let heading = "## Obst\nlist:: numbered";
    let mut executor = executor(&[(0, heading)], (0, 7));
    executor.auto_indent_after_heading_enter = true;
    check(
        executor,
        Command::SplitBlock,
        &[(0, heading), (1, "")],
        (1, 0),
    );
}

#[test]
fn enter_on_an_empty_title_outdents_the_block() {
    split(
        &[(0, "Liste"), (1, "\nlist:: numbered")],
        (1, 0),
        &[(0, "Liste"), (0, "\nlist:: numbered")],
        (1, 0),
    );
}

#[test]
fn enter_at_the_end_of_a_table_stays_before_the_line() {
    split(
        &[(0, "| a |\n|---|\n| b |\nlist:: numbered")],
        (0, 17),
        &[(0, "| a |\n|---|\n| b |\n\nlist:: numbered")],
        (0, 18),
    );
}

#[test]
fn enter_on_the_excerpt_root_keeps_the_line() {
    let excerpt = |offset| {
        let mut executor = executor(&[(0, OWNER), (1, "Milch")], (0, offset));
        executor.view_mode = ViewMode::BlockExcerpt {
            source_page: PageKey::from_name("Shopping"),
            root_block_id: cursor(&executor).0,
        };
        executor
    };
    check(
        excerpt(7),
        Command::SplitBlock,
        &[(0, OWNER), (1, ""), (1, "Milch")],
        (1, 0),
    );

    let mut middle = excerpt(3);
    assert!(middle.execute(Command::SplitBlock).success);
    assert_state(&middle, &[(0, OWNER), (1, "Milch")], (0, 3));
}

const NESTED: &[Entry] = &[(0, OWNER), (1, "Milch"), (2, "fettarm"), (1, "Brot")];

const SIBLINGS: &[Entry] = &[(0, "Öl\nlist:: numbered"), (0, "Äpfel Birnen"), (1, "süß")];

#[test]
fn delete_before_the_line_merges_the_first_child() {
    check(
        executor(NESTED, (0, 7)),
        Command::DeleteForward,
        &[
            (0, "EinkaufMilch\nlist:: numbered"),
            (1, "fettarm"),
            (1, "Brot"),
        ],
        (0, 7),
    );
}

#[test]
fn delete_before_the_line_merges_the_next_block() {
    check(
        executor(SIBLINGS, (0, 3)),
        Command::DeleteForward,
        &[(0, "ÖlÄpfel Birnen\nlist:: numbered"), (1, "süß")],
        (0, 3),
    );
}

#[test]
fn delete_before_the_line_without_a_following_block_does_nothing() {
    check_unchanged(&[(0, OWNER)], (0, 7), Command::DeleteForward);
    check_unchanged(&[(0, OWNER)], (0, 7), Command::DeleteWordForward);
}

#[test]
fn word_delete_before_the_line_merges_the_next_block() {
    check(
        executor(SIBLINGS, (0, 3)),
        Command::DeleteWordForward,
        &[(0, "ÖlBirnen\nlist:: numbered"), (1, "süß")],
        (0, 3),
    );
    // At the end of a block, Ctrl+Delete merges the next sibling and keeps
    // the children.
    check(
        executor(&[(0, OWNER), (1, "Milch"), (0, "und Brot")], (0, 7)),
        Command::DeleteWordForward,
        &[(0, "EinkaufBrot\nlist:: numbered"), (1, "Milch")],
        (0, 7),
    );
}

#[test]
fn backspace_merges_the_first_child_before_the_line() {
    check(
        executor(NESTED, (1, 0)),
        Command::DeleteBackward,
        &[
            (0, "EinkaufMilch\nlist:: numbered"),
            // Backspace appends the reparented children, as before.
            (1, "Brot"),
            (1, "fettarm"),
        ],
        (0, 7),
    );
}

#[test]
fn backspace_merges_the_next_block_before_the_line() {
    check(
        executor(SIBLINGS, (1, 0)),
        Command::DeleteBackward,
        &[(0, "ÖlÄpfel Birnen\nlist:: numbered"), (1, "süß")],
        (0, 3),
    );
}

#[test]
fn word_backspace_merges_before_the_line() {
    check(
        executor(
            &[
                (0, "Grüne Äpfel\nlist:: numbered"),
                (1, "eins"),
                (0, "Birnen"),
                (1, "zwei"),
            ],
            (2, 0),
        ),
        Command::DeleteWordBackward,
        &[
            (0, "Grüne Birnen\nlist:: numbered"),
            (1, "eins"),
            (1, "zwei"),
        ],
        (0, 7),
    );
}

#[test]
fn word_delete_in_the_title_stops_before_the_line() {
    check(
        executor(&[(0, OWNER)], (0, 3)),
        Command::DeleteWordForward,
        &[(0, "Ein\nlist:: numbered")],
        (0, 3),
    );
    check(
        executor(&[(0, "Einkauf \nlist:: numbered")], (0, 7)),
        Command::DeleteWordForward,
        &[(0, OWNER)],
        (0, 7),
    );
}

#[test]
fn undo_restores_a_root_block_merged_into_a_descendant() {
    for child in ["Obst\nlist:: numbered", "Obst"] {
        let merged: &'static str = match child {
            "Obst" => "ObstBirnen",
            _ => "ObstBirnen\nlist:: numbered",
        };
        check(
            executor(&[(0, "A"), (1, child), (0, "Birnen"), (0, "D")], (2, 0)),
            Command::DeleteBackward,
            &[(0, "A"), (1, merged), (0, "D")],
            (1, 4),
        );
    }
}

#[test]
fn a_merged_numbering_line_is_dropped_if_the_target_has_one() {
    let target = "A\nlist:: numbered";
    let merged = "B\nlist:: numbered";
    let result = &[(0, "AB\nlist:: numbered")];
    check(
        executor(&[(0, target), (0, merged)], (0, 1)),
        Command::DeleteForward,
        result,
        (0, 1),
    );
    check(
        executor(&[(0, target), (0, merged)], (1, 0)),
        Command::DeleteBackward,
        result,
        (0, 1),
    );
    check(
        executor(&[(0, target), (0, "B C\nlist:: numbered")], (0, 1)),
        Command::DeleteWordForward,
        &[(0, "AC\nlist:: numbered")],
        (0, 1),
    );
    check(
        executor(&[(0, "A Z\nlist:: numbered"), (0, merged)], (1, 0)),
        Command::DeleteWordBackward,
        &[(0, "A B\nlist:: numbered")],
        (0, 2),
    );
}

#[test]
fn a_merged_numbering_line_stays_if_the_target_has_none() {
    check(
        executor(&[(0, "A"), (0, "B\nlist:: numbered")], (1, 0)),
        Command::DeleteBackward,
        &[(0, "AB\nlist:: numbered")],
        (0, 1),
    );
}

#[test]
fn an_owner_with_an_empty_title_takes_merged_text_before_the_line() {
    let empty = "\nlist:: numbered";
    let merged = "Milch\nlist:: numbered";
    check(
        executor(&[(0, empty), (1, "Milch")], (0, 0)),
        Command::DeleteForward,
        &[(0, merged)],
        (0, 0),
    );
    check(
        executor(&[(0, empty), (1, "Milch")], (1, 0)),
        Command::DeleteBackward,
        &[(0, merged)],
        (0, 0),
    );
    check(
        executor(&[(0, empty), (0, "eins Milch")], (0, 0)),
        Command::DeleteWordForward,
        &[(0, merged)],
        (0, 0),
    );
}

#[test]
fn word_backspace_on_a_first_child_does_nothing() {
    check_unchanged(
        &[(0, OWNER), (1, "Milch")],
        (1, 0),
        Command::DeleteWordBackward,
    );
}

#[test]
fn several_merges_undo_and_redo_in_order() {
    let mut executor = executor(&[(0, OWNER), (0, "Milch"), (0, "Brot")], (2, 0));
    let ids: Vec<BlockId> = blocks(&executor).iter().map(|block| block.0).collect();
    let start = blocks(&executor);
    assert!(executor.execute(Command::DeleteBackward).success);
    let first = blocks(&executor);
    set_cursor(&mut executor, ids[1], 0);
    assert!(executor.execute(Command::DeleteBackward).success);
    let second = blocks(&executor);
    assert_state(
        &executor,
        &[(0, "EinkaufMilchBrot\nlist:: numbered")],
        (0, 7),
    );

    for expected in [&first, &start] {
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(&blocks(&executor), expected);
    }
    for expected in [&first, &second] {
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(&blocks(&executor), expected);
    }
}

#[test]
fn word_merges_of_due_lines_behave_as_before() {
    let due = "Einkauf\ndue:: 2026-01-01";
    check(
        executor(&[(0, due), (0, "und Brot")], (0, due.len())),
        Command::DeleteWordForward,
        &[(0, "Einkauf\ndue:: 2026-01-01Brot")],
        (0, due.len()),
    );
    check(
        executor(&[(0, due), (0, "Brot")], (1, 0)),
        Command::DeleteWordBackward,
        &[(0, "Einkauf\ndue:: 2026-01-Brot")],
        (0, due.len() - 2),
    );
}

#[test]
fn due_lines_behave_as_before() {
    let due = "Einkauf\ndue:: 2026-01-01";
    split(
        &[(0, due)],
        (0, 7),
        &[(0, "Einkauf"), (0, "\ndue:: 2026-01-01")],
        (1, 0),
    );
    check(
        executor(&[(0, due)], (0, 7)),
        Command::DeleteForward,
        &[(0, "Einkaufdue:: 2026-01-01")],
        (0, 7),
    );
    check(
        executor(&[(0, due), (0, "Brot")], (1, 0)),
        Command::DeleteBackward,
        &[(0, "Einkauf\ndue:: 2026-01-01Brot")],
        (0, due.len()),
    );
}
