// Focused Git command mode tests for PCK-16.

use super::super::*;
use crate::core::cursor::Cursor;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

fn modes(cursor: Cursor) -> [(&'static str, EditorMode); 3] {
    [
        (
            "Edit",
            EditorMode::Edit {
                cursor: cursor.clone(),
                char_selection: None,
            },
        ),
        (
            "Select",
            EditorMode::Select {
                selected_block: Some(cursor.block_id),
                multi_block_selection: None,
                table_row_selection: None,
            },
        ),
        (
            "Visual",
            EditorMode::Visual {
                anchor: cursor.clone(),
                head: cursor,
            },
        ),
    ]
}

#[test]
fn pck16_git_commands_succeed_without_transactions_in_all_editor_modes() {
    let commands = [
        ("GitCommit", Command::GitCommit),
        ("GitPullRebase", Command::GitPullRebase),
        ("GitFetch", Command::GitFetch),
    ];

    for (command_name, command) in commands {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let cursor = executor
            .editor_mode()
            .cursor()
            .cloned()
            .expect("new executor starts in Edit mode");

        for (mode_name, mode) in modes(cursor) {
            executor.set_editor_mode(mode);
            let document_before = format!("{:?}", executor.document);
            let undo_stack_len = executor.undo_stack_len();
            let redo_stack_len = executor.redo_stack_len();

            let result = executor.execute(command.clone());

            assert!(
                result.success,
                "{command_name} must succeed in {mode_name} mode"
            );
            assert!(
                result.invalidations.invalidations.is_empty()
                    && result.invalidations.affected_pages.is_empty(),
                "{command_name} must not invalidate document state in {mode_name} mode"
            );
            assert_eq!(
                format!("{:?}", executor.document),
                document_before,
                "{command_name} must not change the document in {mode_name} mode"
            );
            assert_eq!(
                executor.undo_stack_len(),
                undo_stack_len,
                "{command_name} must not record an undo transaction in {mode_name} mode"
            );
            assert_eq!(
                executor.redo_stack_len(),
                redo_stack_len,
                "{command_name} must not change redo history in {mode_name} mode"
            );
        }
    }
}
