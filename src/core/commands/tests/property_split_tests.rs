// Tests for PP-22: SplitBlock → new property line
//
// Tests verify that SplitBlock command works correctly with property blocks:
// - Splits property block into two property lines
// - First line keeps the original property key
// - Second line gets empty key (user must type key)

use crate::core::commands::types::PropertyAutocompleteKind;
use crate::core::commands::{Command, CommandExecutor};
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

    // Add property blocks with complete line text
    let tags_id = document
        .add_property_block(&page_key, "tags:: project, work")
        .unwrap();

    // Set cursor to first property block (tags) at start of value (after "tags:: ")
    // REFACTOR2-10: Cursor position is now in complete line text, so we need to skip "tags:: " (7 bytes)
    let cursor = crate::core::commands::Cursor::new(tags_id, 7);

    // Create LinkIndex
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000)
}

// ===== PP-22: SplitBlock Tests =====

#[test]
fn test_pp22_split_property_at_start() {
    let mut executor = executor_with_properties();
    let original_block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Split at start of value (cursor at position 6, after "tags:: ")
    // REFACTOR2-10: Cursor position adjusted for complete line text
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Find the page to check root blocks
    let page_key = PageKey::from_name("test-page");
    let page = executor.document.get_page(&page_key).unwrap();

    // Should have 2 property blocks now
    assert_eq!(page.root_blocks.len(), 2);

    // First block (original block with key and empty value)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let first_block = executor.document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(first_block.id, original_block_id);
    assert!(first_block.is_property_block());
    assert_eq!(first_block.property_key(), Some("tags".to_string()));
    assert_eq!(first_block.text_content(), "tags:: ");

    // Second block (new property block with empty key and original value)
    let second_block = executor.document.get_block(&page.root_blocks[1]).unwrap();
    assert!(second_block.is_property_block());
    assert_eq!(second_block.property_key(), Some("".to_string()));
    assert_eq!(second_block.text_content(), ":: project, work");

    // Cursor should be in new block at position 3 (after ":: ")
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, page.root_blocks[1]);
    assert_eq!(cursor.byte_offset, 3);
}

#[test]
fn test_pp22_split_property_at_end() {
    let mut executor = executor_with_properties();
    let original_block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to end of text
    let text_len = executor
        .document
        .get_block(&original_block_id)
        .unwrap()
        .text
        .len_bytes();
    executor.editor_mode.cursor_mut().unwrap().byte_offset = text_len;

    // Split at end
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Find the page to check root blocks
    let page_key = PageKey::from_name("test-page");
    let page = executor.document.get_page(&page_key).unwrap();

    // Should have 2 property blocks now
    assert_eq!(page.root_blocks.len(), 2);

    // First block (original block with original key and complete text)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let first_block = executor.document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(first_block.id, original_block_id);
    assert!(first_block.is_property_block());
    assert_eq!(first_block.property_key(), Some("tags".to_string()));
    assert_eq!(first_block.text_content(), "tags:: project, work");

    // Second block (new empty property block)
    let second_block_id = page.root_blocks[1];
    let second_block = executor.document.get_block(&second_block_id).unwrap();
    assert!(second_block.is_property_block());
    assert_eq!(second_block.property_key(), None);
    assert_eq!(second_block.text_content(), "");

    // Cursor should be in new block at position 0
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, second_block_id);
    assert_eq!(cursor.byte_offset, 0);

    let autocomplete = executor
        .property_autocomplete
        .as_ref()
        .expect("property autocomplete should open for the new empty property line");
    assert_eq!(autocomplete.block_id, second_block_id);
    assert_eq!(autocomplete.kind, PropertyAutocompleteKind::Key);
    assert_eq!(autocomplete.query, "");
}

#[test]
fn test_pp22_split_property_in_middle() {
    let mut executor = executor_with_properties();
    let original_block_id = executor.editor_mode.cursor().unwrap().block_id;

    // Move cursor to middle of value (after "tags:: project, ")
    // REFACTOR2-10: Position adjusted for complete line text (7 + 9 = 16)
    executor.editor_mode.cursor_mut().unwrap().byte_offset = 16; // After "tags:: project, "

    // Split in middle
    let result = executor.execute(Command::SplitBlock);

    assert!(result.success);

    // Find the page to check root blocks
    let page_key = PageKey::from_name("test-page");
    let page = executor.document.get_page(&page_key).unwrap();

    // Should have 2 property blocks now
    assert_eq!(page.root_blocks.len(), 2);

    // First block (original block with original key and left text)
    // REFACTOR2-10: Text now includes "tags:: " prefix
    let first_block = executor.document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(first_block.id, original_block_id);
    assert!(first_block.is_property_block());
    assert_eq!(first_block.property_key(), Some("tags".to_string()));
    assert_eq!(first_block.text_content(), "tags:: project, ");

    // Second block (new property block with empty key and right text)
    let second_block_id = page.root_blocks[1];
    let second_block = executor.document.get_block(&second_block_id).unwrap();
    assert!(second_block.is_property_block());
    assert_eq!(second_block.property_key(), Some("".to_string()));
    assert_eq!(second_block.text_content(), ":: work");

    // Cursor should be in new block at position 3 (after ":: ")
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, second_block_id);
    assert_eq!(cursor.byte_offset, 3);
}

#[test]
fn test_p41_enter_on_empty_property_exits_to_content_creates_block() {
    let mut document = crate::core::document::Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    let empty_id = document.add_property_block(&page_key, "").unwrap();
    let cursor = crate::core::commands::Cursor::new(empty_id, 0);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);

    let content_id = page.root_blocks[0];
    let content_block = executor.document.get_block(&content_id).unwrap();
    assert!(!content_block.is_property_block());

    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, content_id);
    assert_eq!(cursor.byte_offset, 0);

    assert!(executor.execute(Command::Undo).success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![empty_id]);
    let restored_empty = executor.document.get_block(&empty_id).unwrap();
    assert!(restored_empty.is_property_block());
    assert_eq!(restored_empty.text_content(), "");
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, empty_id);
    assert_eq!(cursor.byte_offset, 0);

    assert!(executor.execute(Command::Redo).success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    let content_id_after_redo = page.root_blocks[0];
    let content_block = executor.document.get_block(&content_id_after_redo).unwrap();
    assert!(!content_block.is_property_block());
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, content_id_after_redo);
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn test_p41_enter_on_empty_property_exits_to_existing_content() {
    let mut document = crate::core::document::Document::new();
    document.get_or_create_page("test-page".to_string());
    let page_key = PageKey::from_name("test-page");

    let empty_id = document.add_property_block(&page_key, "").unwrap();
    let content_id = document.create_block();
    document
        .get_block_mut(&content_id)
        .unwrap()
        .insert_text(0, "Content");
    document.add_root_block_to_page(&page_key, content_id);

    let cursor = crate::core::commands::Cursor::new(empty_id, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(page.root_blocks[0], content_id);

    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, content_id);
    assert_eq!(cursor.byte_offset, 0);

    assert!(executor.execute(Command::Undo).success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![empty_id, content_id]);
    assert!(
        executor
            .document
            .get_block(&empty_id)
            .unwrap()
            .is_property_block()
    );
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, empty_id);
    assert_eq!(cursor.byte_offset, 0);

    assert!(executor.execute(Command::Redo).success);
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { .. }
    ));
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![content_id]);
    let cursor = executor.editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, content_id);
    assert_eq!(cursor.byte_offset, 0);
}
