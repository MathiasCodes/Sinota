use super::*;
use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};

// ===== Word-wise Selection Tests (Initiative 32 Extension) =====

#[test]
fn test_extend_selection_word_left_creates_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 7); // after "two "

    // Extend selection word left should create selection and move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should exist with anchor at 7
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 7);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_creates_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Extend selection word right should create selection and move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should exist with anchor at 0
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_left_extends_existing_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three four".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 14); // after "three "

    // Create initial selection
    executor.execute(Command::ExtendSelectionLeft);
    assert_eq!(cursor_byte_offset(&executor), 13); // before space

    // Extend word left should move to start of "three"
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 8); // start of "three"

    // Selection should still exist with anchor at 14
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 14);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_extends_existing_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "one two three four".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // Create initial selection
    executor.execute(Command::ExtendSelectionRight);
    assert_eq!(cursor_byte_offset(&executor), 1);

    // Extend word right should move to start of "two"
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // start of "two"

    // Selection should still exist with anchor at 0
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_some());
        assert_eq!(char_selection.as_ref().unwrap().anchor_offset, 0);
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_left_at_document_start_is_noop() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    // At document start, word left should be no-op
    let result = executor.execute(Command::ExtendSelectionWordLeft);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 0);

    // No selection should be created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}

#[test]
fn test_extend_selection_word_right_at_document_end_is_noop() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    let len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text
        .len_bytes();
    set_cursor(&mut executor, block_id, len);

    // At document end, word right should be no-op
    let result = executor.execute(Command::ExtendSelectionWordRight);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), len);

    // No selection should be created
    if let EditorMode::Edit { char_selection, .. } = &executor.editor_mode {
        assert!(char_selection.is_none());
    } else {
        panic!("Expected Edit mode");
    }
}

// ===== Word-wise selection stops at the block boundary =====

#[derive(Default)]
pub(super) struct RecordingClipboard(pub(super) Rc<RefCell<String>>);

impl ClipboardBackend for RecordingClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.0.borrow().clone())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        *self.0.borrow_mut() = text.to_string();
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

/// A root block with one child, so each is the other's neighbour.
pub(super) fn parent_and_child(parent: &str, child: &str) -> (CommandExecutor, BlockId, BlockId) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent_id = cursor_block_id(&executor);
    executor.document.get_block_mut(&parent_id).unwrap().text = TextBuffer::from_str(parent);
    let child_id = executor.document.create_block_with_text(child);
    executor.document.set_parent(&child_id, Some(parent_id));
    (executor, parent_id, child_id)
}

pub(super) fn run(executor: &mut CommandExecutor, command: Command) {
    assert!(executor.execute(command.clone()).success, "{command:?}");
}

fn block_text(executor: &CommandExecutor, block_id: BlockId) -> String {
    executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
}

/// Cursor block, cursor offset and selection anchor.
pub(super) fn state(executor: &CommandExecutor) -> (BlockId, usize, Option<usize>) {
    let EditorMode::Edit {
        cursor,
        char_selection,
    } = &executor.editor_mode
    else {
        panic!("Expected Edit mode");
    };
    (
        cursor.block_id,
        cursor.byte_offset,
        char_selection.as_ref().map(|s| s.anchor_offset),
    )
}

/// Runs Backspace, copy, cut and typing on the selection that `select` creates
/// in `target`, and checks that only the selected text of `target` is used.
fn assert_selection_stays_in_block(
    parent: &str,
    child: &str,
    select: impl Fn(&mut CommandExecutor, BlockId, BlockId) -> BlockId,
    selected: &str,
    remaining: &str,
) {
    let typed = Command::InsertText { text: "x".into() };
    for command in [
        Command::DeleteBackward,
        Command::CopySelection,
        Command::CutSelection,
        typed,
    ] {
        let (mut executor, parent_id, child_id) = parent_and_child(parent, child);
        let target = select(&mut executor, parent_id, child_id);
        let (other, other_text) = if target == parent_id {
            (child_id, child)
        } else {
            (parent_id, parent)
        };
        let original = block_text(&executor, target);
        let clipboard = Rc::new(RefCell::new(String::new()));
        set_test_backend(Box::new(RecordingClipboard(clipboard.clone())));

        run(&mut executor, command.clone());

        clear_test_backend();
        let expected = match &command {
            Command::CopySelection => original,
            Command::InsertText { text } => original.replace(selected, text),
            _ => remaining.to_string(),
        };
        assert_eq!(block_text(&executor, target), expected, "{command:?}");
        assert_eq!(block_text(&executor, other), other_text, "{command:?}");
        if matches!(command, Command::CopySelection | Command::CutSelection) {
            assert_eq!(*clipboard.borrow(), selected, "{command:?}");
        }
    }
}

#[test]
fn word_left_at_block_start_creates_no_selection_and_delete_stays_in_block() {
    let (mut executor, parent, child) = parent_and_child("ab", "one two");
    set_cursor(&mut executor, child, 0);

    run(&mut executor, Command::ExtendSelectionWordLeft);
    assert_eq!(state(&executor), (child, 0, None));

    run(&mut executor, Command::DeleteForward);
    assert_eq!(block_text(&executor, parent), "ab");
    assert_eq!(block_text(&executor, child), "ne two");
}

#[test]
fn word_right_at_block_end_creates_no_selection_and_typing_stays_in_block() {
    let (mut executor, parent, child) = parent_and_child("one two", "ab");
    set_cursor(&mut executor, parent, 7);

    run(&mut executor, Command::ExtendSelectionWordRight);
    assert_eq!(state(&executor), (parent, 7, None));

    run(&mut executor, Command::InsertText { text: "x".into() });
    assert_eq!(block_text(&executor, parent), "one twox");
    assert_eq!(block_text(&executor, child), "ab");
}

#[test]
fn word_left_past_block_start_keeps_the_selection_in_the_long_child() {
    for (parent, child, anchor, selected, remaining) in [
        ("ab", "one two three", 7, "one two", " three"),
        ("€", "über Öl fort", 9, "über Öl", " fort"),
    ] {
        assert_selection_stays_in_block(
            parent,
            child,
            |executor, _, child_id| {
                set_cursor(executor, child_id, anchor);
                run(executor, Command::ExtendSelectionWordLeft);
                run(executor, Command::ExtendSelectionWordLeft);
                assert_eq!(state(executor), (child_id, 0, Some(anchor)));
                run(executor, Command::ExtendSelectionWordLeft);
                assert_eq!(state(executor), (child_id, 0, Some(anchor)));
                child_id
            },
            selected,
            remaining,
        );
    }
}

#[test]
fn word_right_past_block_end_keeps_the_selection_in_the_long_block() {
    for (parent, child, anchor, selected, remaining) in [
        ("one two three", "ab", 4, "two three", "one "),
        ("grün Öl fort", "€", 6, "Öl fort", "grün "),
    ] {
        assert_selection_stays_in_block(
            parent,
            child,
            |executor, parent_id, _| {
                let end = parent.len();
                set_cursor(executor, parent_id, anchor);
                run(executor, Command::ExtendSelectionWordRight);
                run(executor, Command::ExtendSelectionWordRight);
                assert_eq!(state(executor), (parent_id, end, Some(anchor)));
                run(executor, Command::ExtendSelectionWordRight);
                assert_eq!(state(executor), (parent_id, end, Some(anchor)));
                parent_id
            },
            selected,
            remaining,
        );
    }
}

#[test]
fn word_left_over_leading_whitespace_extends_to_the_block_start() {
    // In the child a previous block exists; in the parent there is none.
    for in_child in [true, false] {
        let (mut executor, parent, child) = parent_and_child("  word", "\u{3000}wort");
        let (block, offset) = if in_child { (child, 3) } else { (parent, 2) };
        set_cursor(&mut executor, block, offset);

        run(&mut executor, Command::ExtendSelectionWordLeft);

        assert_eq!(state(&executor), (block, 0, Some(offset)));
    }
}
