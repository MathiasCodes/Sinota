//! Integration tests for property block editing (PP-25)
//!
//! These tests verify end-to-end editing scenarios for property blocks:
//! - Creating properties via GoToPageProperty
//! - Editing property text (InsertText, DeleteBackward, DeleteForward)
//! - Splitting and merging properties
//! - Cursor navigation between properties and content blocks
//!
//! Test coverage:
//! - GoToPageProperty creates property when none exist
//! - GoToPageProperty navigates to first property when properties exist
//! - InsertText in property block updates text correctly
//! - DeleteBackward/DeleteForward in property blocks
//! - SplitBlock creates new property line
//! - MergeBlocks merges two property lines
//! - Cursor navigation (Up/Down) between properties and content

use sinota::core::commands::{Command, CommandExecutor, CommandResult};
use sinota::core::cursor::Cursor;
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

// Helper trait to make test assertions more readable
trait CommandResultExt {
    fn expect_success(self, msg: &str) -> Self;
}

impl CommandResultExt for CommandResult {
    fn expect_success(self, msg: &str) -> Self {
        assert!(self.success, "{}", msg);
        self
    }
}

/// Helper: Create executor with a page containing property blocks and content blocks
fn executor_with_properties_and_content() -> CommandExecutor {
    let mut document = Document::new();
    document.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Add property blocks
    let tags_id = document
        .add_property_block(&page_key, "tags:: project, work")
        .unwrap();
    let _alias_id = document
        .add_property_block(&page_key, "alias:: Test Alias")
        .unwrap();

    // Add content blocks
    let content1_id = document.create_block_with_text("First content block");
    document.add_root_block_to_page(&page_key, content1_id);
    let content2_id = document.create_block_with_text("Second content block");
    document.add_root_block_to_page(&page_key, content2_id);

    // Set cursor to first property block
    let cursor = Cursor::new(tags_id, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000)
}

/// Helper: Create executor with a page containing only content blocks (no properties)
fn executor_without_properties() -> CommandExecutor {
    let mut document = Document::new();
    document.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Add content blocks only
    let content1_id = document.create_block_with_text("First content block");
    document.add_root_block_to_page(&page_key, content1_id);

    // Set cursor to first content block
    let cursor = Cursor::new(content1_id, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000)
}

// ===== GoToPageProperty Tests =====

#[test]
fn test_goto_page_property_creates_property_when_none_exist() {
    let mut executor = executor_without_properties();

    // Execute GoToPageProperty command
    let result = executor.execute(Command::GoToPageProperty);
    assert!(
        result.success,
        "GoToPageProperty should succeed when no properties exist"
    );

    // Verify cursor is on a property block
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert!(
        block.is_property_block(),
        "Cursor should be on a property block"
    );

    // Verify property block has empty key (user must type key)
    assert_eq!(block.text_content(), "", "New property should be empty");
}

#[test]
fn test_goto_page_property_navigates_to_first_property() {
    let mut executor = executor_with_properties_and_content();

    // Move cursor to content block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");

    // Verify cursor is on content block
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        let block = executor.document.get_block(&cursor.block_id).unwrap();
        assert!(
            !block.is_property_block(),
            "Cursor should be on content block"
        );
    }

    // Execute GoToPageProperty command
    let result = executor.execute(Command::GoToPageProperty);
    assert!(
        result.success,
        "GoToPageProperty should succeed when properties exist"
    );

    // Verify cursor is on first property block (tags)
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert!(
        block.is_property_block(),
        "Cursor should be on a property block"
    );
    assert_eq!(
        block.property_key(),
        Some("tags".to_string()),
        "Cursor should be on first property (tags)"
    );
}

// ===== InsertText Tests =====

#[test]
fn test_insert_text_in_property_block() {
    let mut executor = executor_with_properties_and_content();

    // Cursor is on first property block (tags:: project, work)
    // Move to end of line
    executor
        .execute(Command::End)
        .expect_success("Failed to move to end");

    // Insert text
    let result = executor.execute(Command::InsertText {
        text: ", urgent".to_string(),
    });
    assert!(result.success, "InsertText should succeed");

    // Verify text was inserted
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert_eq!(
        block.text_content(),
        "tags:: project, work, urgent",
        "Text should be inserted at cursor position"
    );
}

#[test]
fn test_insert_text_at_start_of_property_block() {
    let mut executor = executor_with_properties_and_content();

    // Cursor is at start of first property block (tags:: project, work)
    // Insert text at start
    let result = executor.execute(Command::InsertText {
        text: "X".to_string(),
    });
    assert!(result.success, "InsertText should succeed");

    // Verify text was inserted at start
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert_eq!(
        block.text_content(),
        "Xtags:: project, work",
        "Text should be inserted at start"
    );
}

// ===== DeleteBackward/DeleteForward Tests =====

#[test]
fn test_delete_backward_in_property_block() {
    let mut executor = executor_with_properties_and_content();

    // Move cursor to position 5 (after "tags:")
    for _ in 0..5 {
        executor
            .execute(Command::MoveRight)
            .expect_success("Failed to move right");
    }

    // Delete backward (should delete ":")
    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success, "DeleteBackward should succeed");

    // Verify character was deleted
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert_eq!(
        block.text_content(),
        "tags: project, work",
        "Character should be deleted"
    );
}

#[test]
fn test_delete_forward_in_property_block() {
    let mut executor = executor_with_properties_and_content();

    // Cursor is at start of first property block
    // Delete forward (should delete "t")
    let result = executor.execute(Command::DeleteForward);
    assert!(result.success, "DeleteForward should succeed");

    // Verify character was deleted
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert_eq!(
        block.text_content(),
        "ags:: project, work",
        "Character should be deleted"
    );
}

// ===== SplitBlock Tests =====

#[test]
fn test_split_property_block_creates_new_property() {
    let mut executor = executor_with_properties_and_content();

    // Move cursor to middle of property value (after "project,")
    for _ in 0..14 {
        executor
            .execute(Command::MoveRight)
            .expect_success("Failed to move right");
    }

    // Split block
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success, "SplitBlock should succeed");

    // Verify two property blocks exist
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let new_block = executor.document.get_block(&cursor.block_id).unwrap();
    assert!(
        new_block.is_property_block(),
        "New block should be a property block"
    );

    // Verify new block has the split text (new property with empty key)
    assert_eq!(
        new_block.text_content(),
        ":: , work",
        "New property should contain split text with empty key"
    );
}

// ===== MergeBlocks Tests =====

#[test]
fn test_merge_two_property_blocks() {
    let mut executor = executor_with_properties_and_content();

    // Move cursor to second property block (alias)
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");

    // Verify cursor is on alias property
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        let block = executor.document.get_block(&cursor.block_id).unwrap();
        assert_eq!(
            block.property_key(),
            Some("alias".to_string()),
            "Cursor should be on alias property"
        );
    }

    // Merge with previous (tags)
    let result = executor.execute(Command::MergeWithPrevious);
    assert!(result.success, "MergeWithPrevious should succeed");

    // Verify blocks were merged (merge logic adds comma separator for properties)
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let merged_block = executor.document.get_block(&cursor.block_id).unwrap();
    assert_eq!(
        merged_block.text_content(),
        "tags:: project, work, Test Alias",
        "Property blocks should be merged with comma separator"
    );
}

// ===== Cursor Navigation Tests =====

#[test]
fn test_navigate_down_from_property_to_content() {
    let mut executor = executor_with_properties_and_content();

    // Cursor is on first property (tags)
    // Move down to second property (alias)
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");

    // Verify on alias property
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        let block = executor.document.get_block(&cursor.block_id).unwrap();
        assert_eq!(
            block.property_key(),
            Some("alias".to_string()),
            "Should be on alias property"
        );
    }

    // Move down to first content block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");

    // Verify on content block
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert!(!block.is_property_block(), "Should be on content block");
    assert_eq!(
        block.text_content(),
        "First content block",
        "Should be on first content block"
    );
}

#[test]
fn test_navigate_up_from_content_to_property() {
    let mut executor = executor_with_properties_and_content();

    // Move to first content block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to move down");

    // Verify on content block
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        let block = executor.document.get_block(&cursor.block_id).unwrap();
        assert!(!block.is_property_block(), "Should be on content block");
    }

    // Move up to last property (alias)
    executor
        .execute(Command::MoveUp)
        .expect_success("Failed to move up");

    // Verify on alias property
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    let block = executor.document.get_block(&cursor.block_id).unwrap();
    assert!(block.is_property_block(), "Should be on property block");
    assert_eq!(
        block.property_key(),
        Some("alias".to_string()),
        "Should be on alias property"
    );
}

#[test]
fn test_enter_on_empty_property_exits_to_content() {
    let mut document = Document::new();
    document.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let _tags_id = document
        .add_property_block(&page_key, "tags:: project")
        .unwrap();
    let empty_id = document.add_property_block(&page_key, "").unwrap();

    let content_id = document.create_block_with_text("Content block");
    document.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(empty_id, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    let result = executor.execute(Command::SplitBlock);
    assert!(
        result.success,
        "SplitBlock should succeed on empty property line"
    );

    let page = executor.document.get_page(&page_key).unwrap();
    assert!(
        !page.root_blocks.contains(&empty_id),
        "Empty property block should be removed"
    );

    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert_eq!(cursor.block_id, content_id);
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn test_delete_backward_does_not_merge_property_into_content() {
    let mut document = Document::new();
    document.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let _tags_id = document
        .add_property_block(&page_key, "tags:: project")
        .unwrap();
    let content_id = document.create_block_with_text("Content block");
    document.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(content_id, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);

    let result = executor.execute(Command::DeleteBackward);
    assert!(
        !result.success,
        "DeleteBackward should not merge content into properties"
    );

    let page = executor.document.get_page(&page_key).unwrap();
    assert!(page.root_blocks.contains(&content_id));
}
