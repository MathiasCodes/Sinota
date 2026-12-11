// PP-23: MergeBlocks → merge property lines
//
// Tests for merging two property blocks using MergeWithPrevious command.

use super::super::*;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

// Helper function to create executor with two property blocks
// REFACTOR2-10: Updated to use complete property line text
fn executor_with_two_properties() -> CommandExecutor {
    let mut document = Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    // Add two property blocks with complete line text
    let _tags_id = document
        .add_property_block(&page_key, "tags:: project, work")
        .unwrap();
    let _status_id = document
        .add_property_block(&page_key, "status:: active")
        .unwrap();

    // Cursor in second property block (status) at start of value (after "status:: ")
    let page = document.get_page(&page_key).unwrap();
    let status_id = page.root_blocks[1];
    let cursor = Cursor::new(status_id, 9); // After "status:: " (9 bytes)
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000)
}

// ===== PP-23: Property Block Merge Tests =====

#[test]
fn test_pp23_merge_two_property_blocks() {
    let mut executor = executor_with_two_properties();
    let page_key = PageKey::from_name("test-page");

    // Get initial block IDs
    let page = executor.document.get_page(&page_key).unwrap();
    let first_block_id = page.root_blocks[0];
    let second_block_id = page.root_blocks[1];

    // Cursor is in second block (status) at position 0
    assert_eq!(
        executor.editor_mode.cursor().unwrap().block_id,
        second_block_id
    );

    // Execute merge
    let result = executor.execute(Command::MergeWithPrevious);
    assert!(result.success);

    // Check that second block was merged into first
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(page.root_blocks[0], first_block_id);

    // Check merged text (should be "tags:: project, work, active")
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let merged_block = executor.document.get_block(&first_block_id).unwrap();
    assert_eq!(merged_block.text_content(), "tags:: project, work, active");

    // Check cursor position (should be after ", " separator)
    // REFACTOR2-10: Position adjusted for complete line text (7 + 15 = 22)
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, first_block_id);
    assert_eq!(cursor.byte_offset, 22); // After "tags:: project, work, "
}

#[test]
fn test_pp23_merge_empty_property_with_non_empty() {
    let mut document = Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    // Add two property blocks: first empty, second non-empty
    // REFACTOR2-10: Use complete property line text
    let _empty_id = document.add_property_block(&page_key, "tags:: ").unwrap();
    let _status_id = document
        .add_property_block(&page_key, "status:: active")
        .unwrap();

    // Cursor in second property block at start of value (after "status:: ")
    let page = document.get_page(&page_key).unwrap();
    let first_block_id = page.root_blocks[0];
    let second_block_id = page.root_blocks[1];
    let cursor = Cursor::new(second_block_id, 9); // After "status:: " (9 bytes)
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    // Execute merge
    let result = executor.execute(Command::MergeWithPrevious);
    assert!(result.success);

    // Check merged text (should be "tags:: active" without separator)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let merged_block = executor.document.get_block(&first_block_id).unwrap();
    assert_eq!(merged_block.text_content(), "tags:: active");

    // Check cursor position (should be at start of value since first block value was empty)
    // REFACTOR2-10: Position is after "tags:: " (7 bytes)
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, first_block_id);
    assert_eq!(cursor.byte_offset, 7);
}

#[test]
fn test_pp23_merge_non_empty_with_empty() {
    let mut document = Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    // Add two property blocks: first non-empty, second empty
    // REFACTOR2-10: Use complete property line text
    let _tags_id = document
        .add_property_block(&page_key, "tags:: project")
        .unwrap();
    let _status_id = document.add_property_block(&page_key, "status:: ").unwrap();

    // Cursor in second property block at start of value (after "status:: ")
    let page = document.get_page(&page_key).unwrap();
    let first_block_id = page.root_blocks[0];
    let second_block_id = page.root_blocks[1];
    let cursor = Cursor::new(second_block_id, 9); // After "status:: " (9 bytes)
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    // Execute merge
    let result = executor.execute(Command::MergeWithPrevious);
    assert!(result.success);

    // Check merged text (should be "tags:: project, " with separator but no second value)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let merged_block = executor.document.get_block(&first_block_id).unwrap();
    assert_eq!(merged_block.text_content(), "tags:: project, ");

    // Check cursor position (should be after ", ")
    // REFACTOR2-10: Position adjusted for complete line text (7 + 9 = 16)
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, first_block_id);
    assert_eq!(cursor.byte_offset, 16); // After "tags:: project, "
}

#[test]
fn test_pp23_merge_with_previous_undo_redo_roundtrip() {
    let mut executor = executor_with_two_properties();
    let page_key = PageKey::from_name("test-page");

    let page = executor.document.get_page(&page_key).unwrap();
    let first_block_id = page.root_blocks[0];
    let second_block_id = page.root_blocks[1];

    // Merge property blocks
    let merge_result = executor.execute(Command::MergeWithPrevious);
    assert!(merge_result.success);

    // Undo should restore both blocks and original content.
    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let page_after_undo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page_after_undo.root_blocks,
        vec![first_block_id, second_block_id]
    );
    assert_eq!(
        executor
            .document
            .get_block(&first_block_id)
            .unwrap()
            .text_content(),
        "tags:: project, work"
    );
    assert_eq!(
        executor
            .document
            .get_block(&second_block_id)
            .unwrap()
            .text_content(),
        "status:: active"
    );
    let undo_cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(undo_cursor.block_id, second_block_id);
    assert_eq!(undo_cursor.byte_offset, 9);

    // Redo should re-apply the merge deterministically.
    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);

    let page_after_redo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_redo.root_blocks, vec![first_block_id]);
    assert!(executor.document.get_block(&second_block_id).is_none());
    assert_eq!(
        executor
            .document
            .get_block(&first_block_id)
            .unwrap()
            .text_content(),
        "tags:: project, work, active"
    );
    let redo_cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(redo_cursor.block_id, first_block_id);
    assert_eq!(redo_cursor.byte_offset, 22);
}
