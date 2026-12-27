//! Merging beside a fence line (`spec/20-editor-interaction.md` §4.4.2).

use super::*;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::end_before_numbering_line;

/// Texts of the two blocks, the merged text and the cursor's byte offset.
type Case = (&'static str, &'static str, &'static str, usize);

/// Merges two sibling blocks, the second with a child, and checks Undo and Redo.
fn check(command: Command, cases: &[Case]) {
    let backward = matches!(
        command,
        Command::DeleteBackward | Command::DeleteWordBackward
    );
    for &(first, second, merged, cursor) in cases {
        let label = format!("{command:?} {first:?} + {second:?}");
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let page_key = PageKey::from_name("default");
        let parent = executor.document.create_block();
        executor.document.add_root_block_to_page(&page_key, parent);
        let first_id = executor.document.create_block_with_text(first);
        let second_id = executor.document.create_block_with_text(second);
        let child = executor.document.create_block_with_text("child");
        executor.document.set_parent(&first_id, Some(parent));
        executor.document.set_parent(&second_id, Some(parent));
        executor.document.set_parent(&child, Some(second_id));
        if backward {
            set_cursor(&mut executor, second_id, 0);
        } else {
            set_cursor(&mut executor, first_id, end_before_numbering_line(first));
        }
        let cursor_before = (cursor_block_id(&executor), cursor_byte_offset(&executor));

        assert!(executor.execute(command.clone()).success, "{label}");
        assert_merged(
            &executor,
            [first_id, second_id, child],
            merged,
            cursor,
            &label,
        );

        assert!(executor.execute(Command::Undo).success, "{label}");
        let text = |id| executor.document.get_block(&id).unwrap().text_content();
        assert_eq!(text(first_id), first, "{label}");
        assert_eq!(text(second_id), second, "{label}");
        let children = |id| executor.document.get_block(&id).unwrap().children.clone();
        assert_eq!(children(parent), vec![first_id, second_id], "{label}");
        assert_eq!(children(first_id), Vec::new(), "{label}");
        assert_eq!(children(second_id), vec![child], "{label}");
        assert_eq!(
            (cursor_block_id(&executor), cursor_byte_offset(&executor)),
            cursor_before,
            "{label}"
        );

        assert!(executor.execute(Command::Redo).success, "{label}");
        assert_merged(
            &executor,
            [first_id, second_id, child],
            merged,
            cursor,
            &label,
        );
    }
}

fn assert_merged(
    executor: &CommandExecutor,
    [first_id, second_id, child]: [BlockId; 3],
    merged: &str,
    cursor: usize,
    label: &str,
) {
    let block = executor.document.get_block(&first_id).unwrap();
    assert_eq!(block.text_content(), merged, "{label}");
    assert_eq!(block.children, vec![child], "{label}");
    assert!(executor.document.get_block(&second_id).is_none(), "{label}");
    assert_eq!(cursor_block_id(executor), first_id, "{label}");
    assert_eq!(cursor_byte_offset(executor), cursor, "{label}");
}

const CHARACTER_CASES: &[Case] = &[
    ("text", "```rust\ncode\n```", "text\n```rust\ncode\n```", 5),
    ("```\ncode\n```", "after", "```\ncode\n```\nafter", 13),
    ("  ```", "after", "  ```\nafter", 6),
    ("plain", "text", "plaintext", 5),
    ("", "```\na\n```", "```\na\n```", 0),
    ("```\na\n```", "", "```\na\n```", 9),
    ("```\na\n```\n", "after", "```\na\n```\nafter", 10),
    (
        "```\na\n```\nlist:: numbered",
        "after",
        "```\na\n```\nafter\nlist:: numbered",
        10,
    ),
    (
        "item\nlist:: numbered",
        "```\na\n```",
        "item\n```\na\n```\nlist:: numbered",
        5,
    ),
];

#[test]
fn backspace_keeps_fence_lines() {
    check(Command::DeleteBackward, CHARACTER_CASES);
}

#[test]
fn delete_keeps_fence_lines() {
    check(Command::DeleteForward, CHARACTER_CASES);
}

#[test]
fn word_backspace_keeps_fence_lines() {
    check(
        Command::DeleteWordBackward,
        &[
            (
                "say text",
                "```rust\ncode\n```",
                "say \n```rust\ncode\n```",
                4,
            ),
            (
                "```\na\n```\nx y",
                "```\nb\n```",
                "```\na\n```\nx \n```\nb\n```",
                12,
            ),
            ("```\na\n```\nword", "after", "```\na\n```\nafter", 10),
            ("word", "```\na\n```", "```\na\n```", 0),
            (
                "say text\nlist:: numbered",
                "```\na\n```",
                "say \n```\na\n```\nlist:: numbered",
                4,
            ),
        ],
    );
}

#[test]
fn word_delete_keeps_fence_lines() {
    check(
        Command::DeleteWordForward,
        &[
            ("```\na\n```", "word rest", "```\na\n```\nrest", 10),
            ("text", "word\n```\na\n```", "text\n```\na\n```", 5),
            ("```\na\n```", "after", "```\na\n```", 9),
            (
                "```\na\n```\nlist:: numbered",
                "word rest",
                "```\na\n```\nrest\nlist:: numbered",
                10,
            ),
        ],
    );
}
