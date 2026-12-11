use super::super::*;
use crate::core::commands::Command;
use crate::core::commands::structure::first_markdown_table_segment;
use crate::core::commands::table_editor::TableAlignment;
use crate::core::commands::test_helpers::{set_cursor, set_selected_block};
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

fn first_table_range(text: &str) -> std::ops::Range<usize> {
    let segment = first_markdown_table_segment(text).expect("table segment");
    segment.start..segment.end
}

#[test]
fn open_table_editor_returns_table_data_for_selected_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .expect("selected block")
        .insert_text(
            0,
            "Intro\n| Name | Score |\n| :--- | ---: |\n| Ada | 10 |\n| Bob | 20 |\nOutro",
        );
    set_selected_block(&mut executor, Some(block_id));

    let result = executor.execute(Command::OpenTableEditor {
        available_width: 72,
    });

    assert!(result.success);
    let data = result.table_editor_data.expect("table editor data");
    assert_eq!(data.block_id, block_id);
    assert_eq!(data.table_segment_byte_range, 6..64);
    assert_eq!(
        data.original_block_text,
        "Intro\n| Name | Score |\n| :--- | ---: |\n| Ada | 10 |\n| Bob | 20 |\nOutro"
    );
    assert_eq!(data.headers, vec!["Name", "Score"]);
    assert_eq!(
        data.alignments,
        vec![TableAlignment::Left, TableAlignment::Right]
    );
    assert_eq!(
        data.rows,
        vec![
            vec!["Ada".to_string(), "10".to_string()],
            vec!["Bob".to_string(), "20".to_string()]
        ]
    );
    assert_eq!(data.available_width, 72);
}

#[test]
fn open_table_editor_noops_when_selected_block_has_no_table() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .expect("selected block")
        .insert_text(0, "Just plain text");
    set_selected_block(&mut executor, Some(block_id));

    let result = executor.execute(Command::OpenTableEditor {
        available_width: 50,
    });

    assert!(result.success);
    assert!(result.table_editor_data.is_none());
    assert!(result.invalidations.invalidations.is_empty());
}

#[test]
fn open_table_editor_rejects_edit_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .expect("cursor block")
        .insert_text(0, "| Name |\n| --- |\n| Ada |");
    set_cursor(&mut executor, block_id, 0);

    let result = executor.execute(Command::OpenTableEditor {
        available_width: 40,
    });

    assert!(!result.success);
    assert!(result.table_editor_data.is_none());
}

#[test]
fn open_table_editor_noops_for_empty_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    set_selected_block(&mut executor, Some(block_id));

    let result = executor.execute(Command::OpenTableEditor {
        available_width: 50,
    });

    assert!(result.success);
    assert!(result.table_editor_data.is_none());
}

#[test]
fn confirm_table_edit_replaces_only_target_segment() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    let original = "Intro\n| Name | Score |\n| :--- | ---: |\n| Ada | 10 |\n| Bob | 20 |\nOutro";
    executor
        .document
        .get_block_mut(&block_id)
        .expect("block")
        .insert_text(0, original);
    let byte_range = first_table_range(original);

    let result = executor.execute(Command::ConfirmTableEdit {
        block_id,
        byte_range,
        new_table_markdown: "| Name | Score |\n| :--- | ---: |\n| Ada | 11 |\n| Bob | 20 |"
            .to_string(),
    });

    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        "Intro\n| Name | Score |\n| :--- | ---: |\n| Ada | 11 |\n| Bob | 20 |\nOutro"
    );
    assert_eq!(
        result.invalidations.invalidations,
        vec![Invalidation::Block(block_id)]
    );
}

#[test]
fn confirm_table_edit_supports_empty_replacement() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    let original = "Before\n| A |\n| --- |\n| 1 |\nAfter";
    executor
        .document
        .get_block_mut(&block_id)
        .expect("block")
        .insert_text(0, original);
    let byte_range = first_table_range(original);

    let result = executor.execute(Command::ConfirmTableEdit {
        block_id,
        byte_range,
        new_table_markdown: String::new(),
    });

    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        "Before\n\nAfter"
    );
}

#[test]
fn confirm_table_edit_rejects_invalid_byte_ranges() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .expect("block")
        .insert_text(0, "| A |\n| --- |\n| 1 |");

    let result = executor.execute(Command::ConfirmTableEdit {
        block_id,
        byte_range: 30..31,
        new_table_markdown: "| A |\n| --- |\n| 2 |".to_string(),
    });

    assert!(!result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        "| A |\n| --- |\n| 1 |"
    );
}

#[test]
fn confirm_table_edit_undo_redo_roundtrip_restores_full_block_text() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    let original = "Intro\n| A | B |\n| --- | --- |\n| 1 | 2 |\nTail";
    executor
        .document
        .get_block_mut(&block_id)
        .expect("block")
        .insert_text(0, original);
    set_cursor(&mut executor, block_id, 12);
    let byte_range = first_table_range(original);

    let edit_result = executor.execute(Command::ConfirmTableEdit {
        block_id,
        byte_range,
        new_table_markdown: "| A | B |\n| --- | --- |\n| 9 | 8 |".to_string(),
    });

    assert!(edit_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        "Intro\n| A | B |\n| --- | --- |\n| 9 | 8 |\nTail"
    );

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        original
    );

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block")
            .text_content(),
        "Intro\n| A | B |\n| --- | --- |\n| 9 | 8 |\nTail"
    );
}
