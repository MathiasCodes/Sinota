use super::wordwise_tests::{RecordingClipboard, parent_and_child, run, state};
use super::*;
use crate::core::clipboard::{clear_test_backend, set_test_backend};
use crate::core::commands::Invalidation;
use crate::core::document::Block;

// ===== No selection outlives a cursor move or an edit at the cursor =====

const NAVIGATION: [Command; 4] = [
    Command::MoveWordLeft,
    Command::MoveWordRight,
    Command::DocumentHome,
    Command::DocumentEnd,
];

const EDITING: [Command; 3] = [
    Command::SplitBlock,
    Command::DeleteWordBackward,
    Command::DeleteWordForward,
];

/// Two neighbouring blocks, the block the cursor is in, and a selection in it.
#[derive(Debug, Clone, Copy)]
struct Case {
    first: &'static str,
    second: &'static str,
    block: usize,
    anchor: usize,
    cursor: usize,
}

const fn case(
    (first, second): (&'static str, &'static str),
    block: usize,
    anchor: usize,
    cursor: usize,
) -> Case {
    Case {
        first,
        second,
        block,
        anchor,
        cursor,
    }
}

const LONG: &str = "one two three four";
const LONG_SHORT: (&str, &str) = (LONG, "ab");
const SHORT_LONG: (&str, &str) = ("ab", LONG);

const CASES: [Case; 10] = [
    // Inside a block, selected in both directions.
    case(LONG_SHORT, 0, 13, 4),
    case(SHORT_LONG, 1, 4, 13),
    // From a long into a short block.
    case(SHORT_LONG, 1, 12, 0),
    case(LONG_SHORT, 0, 12, 18),
    // At the block boundary and at the document boundary.
    case(LONG_SHORT, 0, 7, 0),
    case(SHORT_LONG, 1, 7, 18),
    case(LONG_SHORT, 0, 4, 18),
    case(SHORT_LONG, 1, 13, 0),
    // In the middle, from the short neighbour's side.
    case(LONG_SHORT, 0, 18, 8),
    case(SHORT_LONG, 1, 18, 8),
];

fn follow_ups() -> [Command; 5] {
    [
        Command::DeleteForward,
        Command::DeleteBackward,
        Command::CutSelection,
        Command::CopySelection,
        Command::InsertText { text: "x".into() },
    ]
}

/// Two sibling blocks; returns their IDs in page order.
fn siblings(first: &str, second: &str) -> (CommandExecutor, [BlockId; 2]) {
    let (mut executor, first_id, second_id) = parent_and_child(first, second);
    let page_key = executor
        .document
        .find_page_of_block(&first_id)
        .unwrap()
        .key
        .clone();
    executor.document.set_parent(&second_id, None);
    executor
        .document
        .add_root_block_to_page(&page_key, second_id);
    set_cursor(&mut executor, first_id, 0);
    (executor, [first_id, second_id])
}

/// Creates the selection through the Shift+arrow commands.
fn select(executor: &mut CommandExecutor, block_id: BlockId, anchor: usize, cursor: usize) {
    set_cursor(executor, block_id, anchor);
    let step = if cursor < anchor {
        Command::ExtendSelectionLeft
    } else {
        Command::ExtendSelectionRight
    };
    while cursor_byte_offset(executor) != cursor {
        run(executor, step.clone());
    }
    assert_eq!(state(executor), (block_id, cursor, Some(anchor)));
}

/// The case before the tested command, with or without its selection.
fn set_up(case: Case, with_selection: bool) -> (CommandExecutor, [BlockId; 2]) {
    let (mut executor, ids) = siblings(case.first, case.second);
    if with_selection {
        select(&mut executor, ids[case.block], case.anchor, case.cursor);
    } else {
        set_cursor(&mut executor, ids[case.block], case.cursor);
    }
    (executor, ids)
}

/// Block texts in page order, the cursor's position in them and the anchor.
fn snapshot(executor: &CommandExecutor) -> (Vec<(usize, String)>, usize, usize, Option<usize>) {
    fn walk(
        executor: &CommandExecutor,
        ids: &[BlockId],
        depth: usize,
        out: &mut Vec<(BlockId, usize, String)>,
    ) {
        for id in ids {
            let block = executor.document.get_block(id).unwrap();
            out.push((*id, depth, block.text_content()));
            walk(executor, &block.children, depth + 1, out);
        }
    }

    let (block_id, offset, anchor) = state(executor);
    let page = executor.document.find_page_of_block(&block_id).unwrap();
    let mut blocks = Vec::new();
    walk(executor, &page.root_blocks, 0, &mut blocks);
    let index = blocks.iter().position(|b| b.0 == block_id).unwrap();
    let texts = blocks.into_iter().map(|b| (b.1, b.2)).collect();
    (texts, index, offset, anchor)
}

/// Runs `follow_up` and returns everything it can affect.
fn outcome(executor: &mut CommandExecutor, follow_up: Command) -> impl PartialEq + std::fmt::Debug {
    let clipboard = Rc::new(RefCell::new("untouched".to_string()));
    set_test_backend(Box::new(RecordingClipboard(clipboard.clone())));
    let success = executor.execute(follow_up).success;
    clear_test_backend();
    let copied = clipboard.borrow().clone();
    (success, snapshot(executor), copied)
}

/// `command` and every follow-up act as they do without the selection.
fn assert_acts_as_without_selection(command: &Command, set_up: impl Fn(bool) -> CommandExecutor) {
    for follow_up in follow_ups() {
        let mut selected = set_up(true);
        let mut plain = set_up(false);
        let success = selected.execute(command.clone()).success;
        assert_eq!(success, plain.execute(command.clone()).success);
        assert_eq!(snapshot(&selected), snapshot(&plain), "{command:?}");
        assert_eq!(
            outcome(&mut selected, follow_up.clone()),
            outcome(&mut plain, follow_up.clone()),
            "{command:?} then {follow_up:?}"
        );
    }
}

/// True when `command` changes text or moves the cursor without a selection.
fn has_effect(command: &Command, case: Case) -> bool {
    let (mut executor, _) = set_up(case, false);
    let before = snapshot(&executor);
    executor.execute(command.clone());
    snapshot(&executor) != before
}

#[test]
fn navigation_keys_clear_the_selection_and_move_from_the_cursor() {
    for command in NAVIGATION {
        for case in CASES {
            assert_acts_as_without_selection(&command, |with| set_up(case, with).0);
            let (mut executor, _) = set_up(case, true);
            run(&mut executor, command.clone());
            assert_eq!(state(&executor).2, None, "{command:?} {case:?}");
        }
    }
}

#[test]
fn editing_keys_act_at_the_cursor_and_clear_the_selection() {
    for command in EDITING {
        for case in CASES {
            if has_effect(&command, case) {
                assert_acts_as_without_selection(&command, |with| set_up(case, with).0);
                let (mut executor, _) = set_up(case, true);
                run(&mut executor, command.clone());
                assert_eq!(state(&executor).2, None, "{command:?} {case:?}");
            }
        }
    }
}

/// Two property blocks with a selection from the start of the second one.
fn property_blocks(with_selection: bool) -> (CommandExecutor, BlockId) {
    let (mut executor, _) = siblings("", "");
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let ids = ["a:: 1", "b:: a much longer value"].map(|text| {
        let block = Block::new_property(text);
        let id = block.id;
        executor.document.insert_block_with_id(block);
        executor.document.add_root_block_to_page(&page_key, id);
        id
    });
    if with_selection {
        select(&mut executor, ids[1], 20, 4);
    } else {
        set_cursor(&mut executor, ids[1], 4);
    }
    (executor, ids[1])
}

#[test]
fn merge_with_previous_clears_the_selection() {
    let command = Command::MergeWithPrevious;
    assert_acts_as_without_selection(&command, |with| property_blocks(with).0);

    let (mut executor, block_id) = property_blocks(true);
    let result = executor.execute(command);
    assert!(result.success);
    assert_eq!(state(&executor).2, None);
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Block(block_id))
    );
}

/// Checks Enter against the run without the selection and returns the result.
fn assert_enter_clears_the_selection(
    set_up: impl Fn(bool) -> CommandExecutor,
) -> (Vec<(usize, String)>, usize, usize, Option<usize>) {
    assert_acts_as_without_selection(&Command::SplitBlock, &set_up);
    let mut executor = set_up(true);
    run(&mut executor, Command::SplitBlock);
    assert_eq!(state(&executor).2, None);
    snapshot(&executor)
}

#[test]
fn enter_in_a_table_clears_the_selection() {
    const TABLE: &str = "| a | b |\n|---|---|\n| c | d |";
    let (blocks, index, offset, _) = assert_enter_clears_the_selection(|with| {
        let (mut executor, ids) = siblings(TABLE, "ab");
        if with {
            select(&mut executor, ids[0], 7, 3);
        } else {
            set_cursor(&mut executor, ids[0], 3);
        }
        executor
    });

    // A line break in the same block, not a split.
    let broken = "| a\n | b |\n|---|---|\n| c | d |".to_string();
    assert_eq!(blocks, [(0, broken), (0, "ab".to_string())]);
    assert_eq!((index, offset), (0, 4));
}

#[test]
fn enter_on_an_empty_property_block_clears_the_selection() {
    let (blocks, index, offset, _) = assert_enter_clears_the_selection(|with| {
        let (mut executor, ids) = siblings("one", "two");
        let page_key = executor
            .document
            .find_page_of_block(&ids[0])
            .unwrap()
            .key
            .clone();
        let block = Block::new_property("   ");
        let id = block.id;
        executor.document.insert_block_with_id(block);
        executor.document.add_root_block_to_page(&page_key, id);
        if with {
            select(&mut executor, id, 3, 1);
        } else {
            set_cursor(&mut executor, id, 1);
        }
        executor
    });

    // The property block is gone and the cursor is in the first content block.
    assert_eq!(blocks, [(0, "one".to_string()), (0, "two".to_string())]);
    assert_eq!((index, offset), (0, 0));
}

#[test]
fn enter_on_an_empty_child_block_outdents_and_clears_the_selection() {
    let (blocks, index, offset, _) = assert_enter_clears_the_selection(|with| {
        let (mut executor, _, child_id) = parent_and_child("root", "   ");
        if with {
            select(&mut executor, child_id, 3, 1);
        } else {
            set_cursor(&mut executor, child_id, 1);
        }
        executor
    });

    // The child is now a sibling of its former parent, with its text intact.
    assert_eq!(blocks, [(0, "root".to_string()), (0, "   ".to_string())]);
    assert_eq!((index, offset), (1, 1));
}

#[test]
fn commands_without_effect_keep_the_selection() {
    for (command, case) in [
        (Command::DeleteWordBackward, case(LONG_SHORT, 0, 7, 0)),
        (Command::DeleteWordForward, case(SHORT_LONG, 1, 7, 18)),
        (Command::MergeWithPrevious, case(LONG_SHORT, 0, 7, 0)),
    ] {
        let (mut executor, _) = set_up(case, true);
        let before = snapshot(&executor);
        executor.execute(command.clone());
        assert_eq!(snapshot(&executor), before, "{command:?}");
    }

    // Enter in the middle of an excerpt root does nothing.
    let (mut executor, parent_id, _) = parent_and_child(LONG, "ab");
    set_selected_block(&mut executor, Some(parent_id));
    run(&mut executor, Command::OpenBlockExcerpt);
    select(&mut executor, parent_id, 13, 4);
    run(&mut executor, Command::SplitBlock);
    assert_eq!(state(&executor), (parent_id, 4, Some(13)));
}

#[test]
fn the_block_that_held_the_selection_is_invalidated() {
    for command in NAVIGATION.into_iter().chain(EDITING) {
        for case in CASES {
            if EDITING.contains(&command) && !has_effect(&command, case) {
                continue;
            }
            let (mut executor, ids) = set_up(case, true);
            let result = executor.execute(command.clone());
            assert!(
                result
                    .invalidations
                    .invalidations
                    .contains(&Invalidation::Block(ids[case.block])),
                "{command:?} {case:?}"
            );
        }
    }
}

#[test]
fn undo_and_redo_restore_text_and_keep_the_anchor_inside_the_block() {
    let check = |command: &Command, mut executor: CommandExecutor| {
        let before = snapshot(&executor);
        run(&mut executor, command.clone());
        let after = snapshot(&executor);
        for (history, texts) in [(Command::Undo, &before.0), (Command::Redo, &after.0)] {
            run(&mut executor, history);
            let (blocks, index, _, anchor) = snapshot(&executor);
            assert_eq!(&blocks, texts, "{command:?}");
            assert!(anchor.is_none_or(|a| a <= blocks[index].1.len()));
        }
    };
    for command in EDITING {
        for case in CASES {
            if has_effect(&command, case) {
                check(&command, set_up(case, true).0);
            }
        }
    }
    check(&Command::MergeWithPrevious, property_blocks(true).0);
}
