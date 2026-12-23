use super::wordwise_tests::{RecordingClipboard, parent_and_child, run, state};
use super::*;
use crate::core::clipboard::{clear_test_backend, set_test_backend};
use crate::core::commands::Invalidation;
use crate::core::document::Block;

// ===== No selection outlives a cursor move; Enter and word delete use it =====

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

type Snapshot = (Vec<(usize, String)>, usize, usize, Option<usize>);

/// Runs `commands` as one user action would and returns the state before,
/// after, after Undo of everything and after Redo of everything.
fn history(executor: &mut CommandExecutor, commands: &[Command]) -> [Snapshot; 4] {
    let before = snapshot(executor);
    for command in commands {
        run(executor, command.clone());
    }
    let after = snapshot(executor);
    for _ in commands {
        run(executor, Command::Undo);
    }
    let undone = snapshot(executor);
    for _ in commands {
        run(executor, Command::Redo);
    }
    [before, after, undone, snapshot(executor)]
}

#[test]
fn word_deletes_act_on_the_selection_like_backspace() {
    for command in [Command::DeleteWordBackward, Command::DeleteWordForward] {
        for case in CASES {
            let (mut word, _) = set_up(case, true);
            let (mut backspace, _) = set_up(case, true);
            let word = history(&mut word, std::slice::from_ref(&command));
            let backspace = history(&mut backspace, &[Command::DeleteBackward]);
            assert_eq!(word, backspace, "{command:?} {case:?}");
        }
    }
}

/// The block a selection is made in, with its surroundings.
#[derive(Debug, Clone, Copy)]
enum Scene {
    /// The first of two sibling blocks.
    First(&'static str),
    /// A block with one child.
    Parent(&'static str),
    /// The child of a root block.
    Child(&'static str),
    /// A property block behind two content blocks.
    Property(&'static str),
    /// The root of a block excerpt.
    ExcerptRoot(&'static str),
}

/// Selects `start..end` in the scene's block, in the given direction.
fn scene(scene: Scene, start: usize, end: usize, forward: bool) -> CommandExecutor {
    let (mut executor, block_id) = match scene {
        Scene::First(text) => {
            let (executor, ids) = siblings(text, "z");
            (executor, ids[0])
        }
        Scene::Parent(text) => {
            let (executor, parent_id, _) = parent_and_child(text, "kid");
            (executor, parent_id)
        }
        Scene::Child(text) => {
            let (executor, _, child_id) = parent_and_child("root", text);
            (executor, child_id)
        }
        Scene::Property(text) => {
            let (mut executor, ids) = siblings("one", "two");
            let page_key = executor
                .document
                .find_page_of_block(&ids[0])
                .unwrap()
                .key
                .clone();
            let block = Block::new_property(text);
            let id = block.id;
            executor.document.insert_block_with_id(block);
            executor.document.add_root_block_to_page(&page_key, id);
            (executor, id)
        }
        Scene::ExcerptRoot(text) => {
            let (mut executor, parent_id, _) = parent_and_child(text, "kid");
            set_selected_block(&mut executor, Some(parent_id));
            run(&mut executor, Command::OpenBlockExcerpt);
            (executor, parent_id)
        }
    };
    if forward {
        select(&mut executor, block_id, start, end);
    } else {
        select(&mut executor, block_id, end, start);
    }
    executor
}

const TABLE: &str = "| a | b |\n|---|---|\n| c | d |";
const NUMBERED: &str = "abc\nlist:: numbered";

#[test]
fn enter_replaces_the_selection_like_delete_followed_by_enter() {
    use Scene::*;
    const PLAIN: &str = "héllo wörld";
    for (shape, start, end) in [
        (First(PLAIN), 3, 8),
        (First(PLAIN), 0, 7),
        (First(PLAIN), 7, 13),
        (Parent(PLAIN), 3, 8),
        (Parent(PLAIN), 0, 7),
        (Parent(PLAIN), 7, 13),
        (Child(PLAIN), 3, 8),
        (First("# Title"), 4, 7),
        (Property("key:: value"), 7, 9),
        (Property("key:: value"), 8, 11),
        (First(TABLE), 2, 3),
        (First(NUMBERED), 1, 2),
        (First(NUMBERED), 1, 3),
        (First(NUMBERED), 1, 6),
        (ExcerptRoot("abc"), 1, 3),
    ] {
        for forward in [true, false] {
            let context = format!("{shape:?} {start}..{end} forward: {forward}");
            let mut enter = scene(shape, start, end, forward);
            let mut two_steps = scene(shape, start, end, forward);
            let [before, after, undone, redone] = history(&mut enter, &[Command::SplitBlock]);
            run(&mut two_steps, Command::DeleteForward);
            run(&mut two_steps, Command::SplitBlock);

            assert_eq!(after, snapshot(&two_steps), "{context}");
            assert_eq!(undone, before, "{context}");
            assert_eq!(redone, after, "{context}");
            // A second Undo must work as well as the first.
            run(&mut enter, Command::Undo);
            assert_eq!(snapshot(&enter), before, "{context}");
        }
    }
}

#[test]
fn enter_splits_a_block_that_the_selection_empties() {
    use Scene::*;
    let blocks = |list: &[(usize, &str)]| -> Vec<(usize, String)> {
        list.iter().map(|(d, t)| (*d, t.to_string())).collect()
    };
    for (shape, start, end, expected, cursor_block) in [
        (First("abc"), 0, 3, blocks(&[(0, ""), (0, ""), (0, "z")]), 1),
        (
            Parent("abc"),
            0,
            3,
            blocks(&[(0, ""), (0, ""), (1, "kid")]),
            1,
        ),
        // A nested block is split, not outdented.
        (
            Child("abc"),
            0,
            3,
            blocks(&[(0, "root"), (1, ""), (1, "")]),
            2,
        ),
        (
            First(NUMBERED),
            0,
            3,
            blocks(&[(0, ""), (0, "\nlist:: numbered"), (0, "z")]),
            1,
        ),
        // An emptied property block does not leave the property area.
        (
            Property("key:: value"),
            0,
            11,
            blocks(&[(0, "one"), (0, "two"), (0, ""), (0, "")]),
            3,
        ),
    ] {
        for forward in [true, false] {
            let context = format!("{shape:?} forward: {forward}");
            let mut executor = scene(shape, start, end, forward);
            let [before, after, undone, redone] = history(&mut executor, &[Command::SplitBlock]);

            assert_eq!(
                after,
                (expected.clone(), cursor_block, 0, None),
                "{context}"
            );
            assert_eq!(undone, before, "{context}");
            assert_eq!(redone, after, "{context}");
            run(&mut executor, Command::Undo);
            assert_eq!(snapshot(&executor), before, "{context}");
        }
    }
}

#[test]
fn enter_that_does_nothing_on_an_excerpt_root_keeps_the_selection() {
    for (start, end) in [(0, 1), (1, 2), (0, 3)] {
        // Deleting up to the end allows a new child; only the whole text,
        // which leaves the cursor at position 0, does not.
        for forward in [true, false] {
            let mut executor = scene(Scene::ExcerptRoot("abc"), start, end, forward);
            let before = snapshot(&executor);
            let undo_steps = executor.undo_stack.len();
            run(&mut executor, Command::SplitBlock);
            assert_eq!(snapshot(&executor), before, "{start}..{end}");
            assert_eq!(executor.undo_stack.len(), undo_steps);
        }
    }
}

#[test]
fn an_empty_selection_leaves_the_keys_as_they_are() {
    for command in EDITING {
        for (block, offset) in [(0, 4), (0, LONG.len()), (1, 0)] {
            assert_acts_as_without_selection(&command, |with| {
                let (mut executor, ids) = siblings(LONG, "ab");
                set_cursor(&mut executor, ids[block], offset);
                if with {
                    let (there, back) = if offset == 0 {
                        (Command::ExtendSelectionRight, Command::ExtendSelectionLeft)
                    } else {
                        (Command::ExtendSelectionLeft, Command::ExtendSelectionRight)
                    };
                    run(&mut executor, there);
                    run(&mut executor, back);
                    assert_eq!(state(&executor).2, Some(offset));
                }
                executor
            });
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
fn enter_in_a_table_replaces_the_selection_with_a_line_break() {
    let mut executor = scene(Scene::First(TABLE), 2, 3, false);
    run(&mut executor, Command::SplitBlock);

    // A line break in the same block, not a split.
    let broken = "| \n | b |\n|---|---|\n| c | d |".to_string();
    assert_eq!(
        snapshot(&executor),
        (vec![(0, broken), (0, "z".to_string())], 0, 3, None)
    );
}

#[test]
fn enter_in_a_table_can_be_undone_again_after_redo() {
    let (mut executor, ids) = siblings(TABLE, "z");
    set_cursor(&mut executor, ids[0], 2);
    let [before, after, undone, redone] = history(&mut executor, &[Command::SplitBlock]);
    assert_eq!(undone, before);
    assert_eq!(redone, after);

    run(&mut executor, Command::Undo);
    assert_eq!(snapshot(&executor), before);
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
fn enter_before_a_numbering_line_of_a_blank_block_clears_the_selection() {
    let (blocks, ..) = assert_enter_clears_the_selection(|with| {
        let (mut executor, _, child_id) = parent_and_child("root", "   \nlist:: numbered");
        if with {
            select(&mut executor, child_id, 3, 1);
        } else {
            set_cursor(&mut executor, child_id, 1);
        }
        executor
    });

    // Outdented, as without a selection.
    assert_eq!(blocks[1], (0, "   \nlist:: numbered".to_string()));
}

#[test]
fn a_stale_anchor_is_dropped_before_the_keys_read_it() {
    // Beyond the end of the block and inside the two-byte "é".
    for anchor in [99, 2] {
        for command in EDITING.into_iter().chain([
            Command::DeleteBackward,
            Command::DeleteForward,
            Command::InsertText { text: "x".into() },
        ]) {
            for cursor in [0, 4, 5] {
                let run_with = |stale: bool| {
                    let (mut executor, ids) = siblings("aé b", "z");
                    set_cursor(&mut executor, ids[0], cursor);
                    if stale {
                        executor.editor_mode = EditorMode::Edit {
                            cursor: get_cursor(&executor).clone(),
                            char_selection: Some(CharSelection {
                                anchor_offset: anchor,
                            }),
                        };
                    }
                    let success = executor.execute(command.clone()).success;
                    (success, snapshot(&executor))
                };
                assert_eq!(
                    run_with(true),
                    run_with(false),
                    "{command:?} anchor {anchor} cursor {cursor}"
                );
            }
        }
    }
}

#[test]
fn enter_that_cannot_insert_the_new_block_changes_nothing() {
    // A block that belongs to no page: the new block has nowhere to go.
    for (start, end) in [(0, 2), (1, 2), (1, 3)] {
        let (mut executor, _) = siblings("one", "two");
        let orphan = executor.document.create_block_with_text("abc");
        select(&mut executor, orphan, start, end);
        let undo_steps = executor.undo_stack.len();

        assert!(!executor.execute(Command::SplitBlock).success);

        let block = executor.document.get_block(&orphan).unwrap();
        assert_eq!(block.text_content(), "abc", "{start}..{end}");
        assert_eq!(state(&executor), (orphan, end, Some(start)));
        assert_eq!(executor.undo_stack.len(), undo_steps);
    }
}

#[test]
fn commands_without_effect_keep_the_selection() {
    let (mut executor, _) = set_up(case(LONG_SHORT, 0, 7, 0), true);
    let before = snapshot(&executor);
    executor.execute(Command::MergeWithPrevious);
    assert_eq!(snapshot(&executor), before);
}

#[test]
fn the_block_that_held_the_selection_is_invalidated() {
    for command in NAVIGATION.into_iter().chain(EDITING) {
        for case in CASES {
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
            check(&command, set_up(case, true).0);
        }
    }
    check(&Command::MergeWithPrevious, property_blocks(true).0);
}
