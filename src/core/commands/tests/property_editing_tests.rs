// Property block editing tests (PP-21)
//
// Tests for editing property blocks with InsertText, DeleteBackward, DeleteForward

use super::super::*;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

// Helper to create a test executor with a page containing property blocks
// REFACTOR2-10: Updated to use complete property line text
fn executor_with_properties() -> CommandExecutor {
    let mut document = crate::core::document::Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    // Add property blocks using add_property_block with complete line text
    let tags_id = document
        .add_property_block(&page_key, "tags:: project, work")
        .unwrap();
    let _alias_id = document
        .add_property_block(&page_key, "alias:: Test Page")
        .unwrap();
    let _status_id = document
        .add_property_block(&page_key, "status:: active")
        .unwrap();

    // Add a content block
    let content_id = document.create_block();
    document
        .get_block_mut(&content_id)
        .unwrap()
        .insert_text(0, "First content block");
    document.add_root_block_to_page(&page_key, content_id);

    // Set cursor to first property block (tags) at start of value (after "tags:: ")
    // REFACTOR2-10: Cursor position is now in complete line text, so we need to skip "tags:: " (7 bytes)
    let cursor = Cursor::new(tags_id, 7);

    // Create LinkIndex
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000)
}

// ===== PP-21: InsertText Tests =====

#[test]
fn test_pp21_insert_text_in_property_block() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Insert text at start of property value (cursor is at offset 6, after "tags:: ")
    // REFACTOR2-10: Text now includes complete line with key
    let result = executor.execute(Command::InsertText {
        text: "urgent, ".to_string(),
    });

    assert!(result.success);

    // Check block text (complete property line)
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "tags:: urgent, project, work");
    assert!(block.is_property_block());
    assert_eq!(block.property_key(), Some("tags".to_string()));

    // Check cursor advanced (7 + 8 = 15)
    assert_eq!(executor.editor_mode.cursor().unwrap().byte_offset, 15);
}

#[test]
fn test_pp21_insert_text_at_end_of_property() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to end of property value
    let text_len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_len_bytes();
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, text_len),
        char_selection: None,
    };

    // Insert text at end
    let result = executor.execute(Command::InsertText {
        text: ", urgent".to_string(),
    });

    assert!(result.success);

    // Check block text (complete property line)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "tags:: project, work, urgent");
}

// ===== PP-21: DeleteBackward Tests =====

#[test]
fn test_pp21_delete_backward_in_property_block() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to position 15 (after "tags:: project,")
    // REFACTOR2-10: Position adjusted for complete line text (7 + 8 = 15)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 15),
        char_selection: None,
    };

    // Delete backward (should delete comma)
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);

    // Check block text (complete property line)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "tags:: project work");
    assert!(block.is_property_block());

    // Check cursor moved back
    assert_eq!(executor.editor_mode.cursor().unwrap().byte_offset, 14);
}

#[test]
fn test_pp21_delete_backward_at_property_start() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Cursor is at start of value (byte_offset = 7, after "tags:: ")
    // REFACTOR2-10: Cursor position adjusted for complete line text
    // DeleteBackward at start of property value should delete the space after "::"
    let result = executor.execute(Command::DeleteBackward);

    // Should succeed - deletes the space after "::"
    assert!(result.success);

    // Check that space was deleted (complete line text)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "tags::project, work");
    assert!(block.is_property_block());
}

// ===== PP-21: DeleteForward Tests =====

#[test]
fn test_pp21_delete_forward_in_property_block() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to position 14 (before ", work")
    // REFACTOR2-10: Position adjusted for complete line text (7 + 7 = 14, after "tags:: project")
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 14),
        char_selection: None,
    };

    // Delete forward (should delete comma)
    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);

    // Check block text (complete property line)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "tags:: project work");
    assert!(block.is_property_block());

    // Check cursor stayed at same position
    assert_eq!(executor.editor_mode.cursor().unwrap().byte_offset, 14);
}

#[test]
fn test_pp21_delete_forward_at_property_end() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to end of property value
    let text_len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_len_bytes();
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, text_len),
        char_selection: None,
    };

    // DeleteForward should attempt merge with next block
    let result = executor.execute(Command::DeleteForward);

    // Should succeed (merge behavior)
    assert!(result.success);

    // This test verifies the command doesn't crash on property blocks
}

#[test]
fn test_p41_delete_forward_does_not_merge_property_into_content() {
    let mut executor = executor_with_properties();
    let page_key = PageKey::from_name("test-page");
    let page = executor.document.get_page(&page_key).unwrap();

    let last_property_id = page
        .root_blocks
        .iter()
        .rev()
        .find(|id| {
            executor
                .document
                .get_block(id)
                .map(|block| block.is_property_block())
                .unwrap_or(false)
        })
        .copied()
        .expect("expected property block");

    let text_len = executor
        .document
        .get_block(&last_property_id)
        .unwrap()
        .text_len_bytes();

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(last_property_id, text_len),
        char_selection: None,
    };

    let result = executor.execute(Command::DeleteForward);
    assert!(!result.success);
}

#[test]
fn test_p41_delete_backward_does_not_merge_content_into_property() {
    let mut executor = executor_with_properties();
    let page_key = PageKey::from_name("test-page");
    let page = executor.document.get_page(&page_key).unwrap();

    let first_content_id = page
        .root_blocks
        .iter()
        .find(|id| {
            executor
                .document
                .get_block(id)
                .map(|block| !block.is_property_block())
                .unwrap_or(false)
        })
        .copied()
        .expect("expected content block");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(first_content_id, 0),
        char_selection: None,
    };

    let result = executor.execute(Command::DeleteBackward);
    assert!(!result.success);
}

// ===== PP-21: Property Block Type Preservation Tests =====

#[test]
fn test_pp21_property_type_preserved_after_edit() {
    let mut executor = executor_with_properties();
    let block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Perform multiple edits
    executor.execute(Command::InsertText {
        text: "new, ".to_string(),
    });
    executor.execute(Command::DeleteBackward);
    executor.execute(Command::DeleteBackward);

    // Check block is still a property block
    // REFACTOR2-10: property_key() now returns Option<String>
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.is_property_block());
    assert_eq!(block.property_key(), Some("tags".to_string()));
}

#[test]
fn test_pp21_edit_different_property_types() {
    let mut executor = executor_with_properties();

    // Get all property block IDs
    let page_key = PageKey::from_name("test-page");
    let property_block_ids: Vec<_> = {
        let page = executor.document.get_page(&page_key).unwrap();
        page.root_blocks
            .iter()
            .filter_map(|&id| {
                executor.document.get_block(&id).and_then(|b| {
                    if b.is_property_block() {
                        Some(id)
                    } else {
                        None
                    }
                })
            })
            .collect()
    };

    assert_eq!(property_block_ids.len(), 3);

    // Verify we can edit each property type
    for block_id in property_block_ids {
        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 0),
            char_selection: None,
        };

        let result = executor.execute(Command::InsertText {
            text: "test".to_string(),
        });

        assert!(result.success);

        // Verify block is still a property block
        let updated_block = executor.document.get_block(&block_id).unwrap();
        assert!(updated_block.is_property_block());
    }
}
