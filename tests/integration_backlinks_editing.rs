// Integration tests for editing source blocks reached from backlinks (BL-8)
//
// Rendered backlink rows are read-only. These tests verify that Enter on a
// rendered backlink opens the source block and editing operations there save
// changes to the correct source page (not the backlink host page).
//
// Test coverage:
// - InsertText in backlink block saves source page
// - SplitBlock creates block in source page
// - MergeBlocks merges blocks in source page
// - IndentBlock / OutdentBlock in backlinks
// - Undo/Redo in backlinks section

use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

/// Helper: Create a document with two pages where page B links to page A
/// Returns (executor, page_a_key, page_b_key, page_a_block, page_b_block)
fn setup_two_pages_with_backlink() -> (CommandExecutor, PageKey, PageKey, BlockId, BlockId) {
    let mut document = Document::new();

    // Create Page A (target page)
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create Page B (source page with backlink to Page A)
    document.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let page_b_block = document.create_block_with_text("This links to [[Page A]]");
    document.add_root_block_to_page(&page_b_key, page_b_block);

    // Create executor with cursor on Page A
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index.clone(), 1000);
    rebuild_link_index(&mut executor);

    // Open Page A (which will show page_b_block as a backlink)
    executor
        .execute(Command::OpenPageByName {
            query: "Page A".to_string(),
        })
        .expect_success("Failed to open Page A");

    (executor, page_a_key, page_b_key, page_a_block, page_b_block)
}

fn open_selected_backlink_source(executor: &mut CommandExecutor) {
    executor
        .execute(Command::EnterEditFromSelection)
        .expect_success("Failed to open backlink source");
}

fn enter_edit_on_selected_source_block(executor: &mut CommandExecutor) {
    executor
        .execute(Command::EnterEditFromSelection)
        .expect_success("Failed to enter edit on source block");
}

fn move_cursor_to_start_plus_five(executor: &mut CommandExecutor) {
    executor
        .execute(Command::Home)
        .expect_success("Failed to move cursor to start");
    for _ in 0..5 {
        executor
            .execute(Command::MoveRight)
            .expect_success("Failed to move cursor");
    }
}

#[test]
fn test_insert_text_in_backlink_saves_source_page() {
    let (mut executor, page_a_key, page_b_key, _page_a_block, page_b_block) =
        setup_two_pages_with_backlink();

    // Navigate to backlink block (page_b_block displayed in Page A's backlinks section)
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to backlink");

    // Verify selection is on rendered backlink block, then open source in Edit.
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(
            selected_block, page_b_block,
            "Selection should be on backlink block"
        );
    }
    open_selected_backlink_source(&mut executor);
    enter_edit_on_selected_source_block(&mut executor);

    // Insert text into source block
    executor
        .execute(Command::End) // Move to end of line
        .expect_success("Failed to move to end");
    executor
        .execute(Command::InsertText {
            text: " EDITED".to_string(),
        })
        .expect_success("Failed to insert text");

    // Verify block text was updated
    let block = executor.document.get_block(&page_b_block).unwrap();
    assert_eq!(
        block.text_content(),
        "This links to [[Page A]] EDITED",
        "Block text should be updated"
    );

    // Verify find_page_of_block returns Page B (source page)
    let source_page = executor.document.find_page_of_block(&page_b_block).unwrap();
    assert_eq!(
        source_page.key, page_b_key,
        "Block should belong to Page B (source page)"
    );

    // Verify Page A was NOT modified (only Page B should be modified)
    let page_a = executor.document.get_page(&page_a_key).unwrap();
    assert_eq!(
        page_a.root_blocks.len(),
        1,
        "Page A should still have only 1 block"
    );
}

#[test]
fn test_split_block_in_backlink_creates_block_in_source_page() {
    let (mut executor, _page_a_key, page_b_key, _page_a_block, _page_b_block) =
        setup_two_pages_with_backlink();

    // Navigate to backlink block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to backlink");
    open_selected_backlink_source(&mut executor);
    enter_edit_on_selected_source_block(&mut executor);

    // Move cursor to middle of text
    move_cursor_to_start_plus_five(&mut executor); // Cursor at "This |links..."

    // Split block
    executor
        .execute(Command::SplitBlock)
        .expect_success("Failed to split block");

    // Verify Page B now has 2 root blocks
    let page_b = executor.document.get_page(&page_b_key).unwrap();
    assert_eq!(
        page_b.root_blocks.len(),
        2,
        "Page B should have 2 blocks after split"
    );

    // Verify first block text
    let first_block = executor.document.get_block(&page_b.root_blocks[0]).unwrap();
    assert_eq!(first_block.text_content(), "This ");

    // Verify second block text
    let second_block = executor.document.get_block(&page_b.root_blocks[1]).unwrap();
    assert_eq!(second_block.text_content(), "links to [[Page A]]");
}

#[test]
fn test_merge_blocks_in_backlink_merges_in_source_page() {
    let (mut executor, _page_a_key, page_b_key, _page_a_block, _page_b_block) =
        setup_two_pages_with_backlink();

    // Navigate to backlink block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to backlink");
    open_selected_backlink_source(&mut executor);
    enter_edit_on_selected_source_block(&mut executor);

    // Split block first to create two blocks
    move_cursor_to_start_plus_five(&mut executor);
    executor
        .execute(Command::SplitBlock)
        .expect_success("Failed to split block");

    // Verify we have 2 blocks
    let page_b = executor.document.get_page(&page_b_key).unwrap();
    assert_eq!(page_b.root_blocks.len(), 2);

    // Get the block IDs
    let first_block_id = page_b.root_blocks[0];
    let second_block_id = page_b.root_blocks[1];

    // Cursor should be at start of second block
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        assert_eq!(cursor.block_id, second_block_id);
        assert_eq!(
            cursor.byte_offset, 0,
            "Cursor should be at start of second block"
        );
    }

    // Merge blocks (DeleteBackward at start of second block)
    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success, "DeleteBackward should succeed");

    // Verify Page B now has 1 block after merge
    let page_b = executor.document.get_page(&page_b_key).unwrap();
    assert_eq!(
        page_b.root_blocks.len(),
        1,
        "Page B should have 1 block after merge"
    );

    // Verify the second block was deleted from the document
    assert!(
        executor.document.get_block(&second_block_id).is_none(),
        "Second block should be deleted from document"
    );

    // Verify merged text in first block
    let merged_block = executor.document.get_block(&first_block_id).unwrap();
    assert_eq!(
        merged_block.text_content(),
        "This links to [[Page A]]",
        "Blocks should be merged"
    );
}

#[test]
fn test_indent_block_in_backlink_modifies_source_page() {
    let (mut executor, _page_a_key, page_b_key, _page_a_block, _page_b_block) =
        setup_two_pages_with_backlink();

    // Add a second block to Page B to enable indentation
    let second_block = executor
        .document
        .create_block_with_text("Second block on Page B links to [[Page A]]");
    executor
        .document
        .add_root_block_to_page(&page_b_key, second_block);
    rebuild_link_index(&mut executor);

    // Navigate to backlink section (first backlink block)
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to first backlink");

    // Navigate to second backlink block
    executor
        .execute(Command::SelectNextBlock)
        .expect_success("Failed to navigate to second backlink");

    // Verify selection is on second block, then open its source page.
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(selected_block, second_block);
    }
    open_selected_backlink_source(&mut executor);

    // Indent the second block
    executor
        .execute(Command::Indent)
        .expect_success("Failed to indent block");

    // Verify second block is now a child of first block in Page B
    let page_b = executor.document.get_page(&page_b_key).unwrap();
    assert_eq!(
        page_b.root_blocks.len(),
        1,
        "Page B should have 1 root block after indent"
    );

    let first_block = executor.document.get_block(&page_b.root_blocks[0]).unwrap();
    assert_eq!(
        first_block.children.len(),
        1,
        "First block should have 1 child"
    );
    assert_eq!(first_block.children[0], second_block);

    let second_block_data = executor.document.get_block(&second_block).unwrap();
    assert_eq!(
        second_block_data.parent,
        Some(page_b.root_blocks[0]),
        "Second block should have first block as parent"
    );
}

#[test]
fn test_outdent_block_in_backlink_modifies_source_page() {
    let (mut executor, _page_a_key, page_b_key, _page_a_block, page_b_block) =
        setup_two_pages_with_backlink();

    // Create a child block under page_b_block
    let child_block = executor.document.create_block_with_text("Child block");
    executor
        .document
        .set_parent(&child_block, Some(page_b_block));
    rebuild_link_index(&mut executor);

    // Navigate to backlink section
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to backlink");

    // Navigate to child block
    executor
        .execute(Command::SelectNextBlock)
        .expect_success("Failed to navigate to child block");

    // Verify selection is on child block, then open its source page.
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(selected_block, child_block);
    }
    open_selected_backlink_source(&mut executor);

    // Outdent the child block
    executor
        .execute(Command::Outdent)
        .expect_success("Failed to outdent block");

    // Verify child block is now a root block in Page B
    let page_b = executor.document.get_page(&page_b_key).unwrap();
    assert_eq!(
        page_b.root_blocks.len(),
        2,
        "Page B should have 2 root blocks after outdent"
    );
    assert!(page_b.root_blocks.contains(&child_block));

    let child_block_data = executor.document.get_block(&child_block).unwrap();
    assert_eq!(
        child_block_data.parent, None,
        "Child block should have no parent after outdent"
    );
}

#[test]
fn test_undo_redo_in_backlink_section() {
    let (mut executor, _page_a_key, _page_b_key, _page_a_block, page_b_block) =
        setup_two_pages_with_backlink();

    // Navigate to backlink block
    executor
        .execute(Command::MoveDown)
        .expect_success("Failed to navigate to backlink");
    open_selected_backlink_source(&mut executor);
    enter_edit_on_selected_source_block(&mut executor);

    // Insert text
    executor
        .execute(Command::End)
        .expect_success("Failed to move to end");
    executor
        .execute(Command::InsertText {
            text: " EDITED".to_string(),
        })
        .expect_success("Failed to insert text");

    // Verify text was inserted
    let block = executor.document.get_block(&page_b_block).unwrap();
    assert_eq!(block.text_content(), "This links to [[Page A]] EDITED");

    // Undo
    executor
        .execute(Command::Undo)
        .expect_success("Failed to undo");

    // Verify text was reverted
    let block = executor.document.get_block(&page_b_block).unwrap();
    assert_eq!(
        block.text_content(),
        "This links to [[Page A]]",
        "Text should be reverted after undo"
    );

    // Redo
    executor
        .execute(Command::Redo)
        .expect_success("Failed to redo");

    // Verify text was re-applied
    let block = executor.document.get_block(&page_b_block).unwrap();
    assert_eq!(
        block.text_content(),
        "This links to [[Page A]] EDITED",
        "Text should be re-applied after redo"
    );
}

// Helper trait to make test assertions more readable
trait CommandResultExt {
    fn expect_success(self, msg: &str) -> Self;
}

impl CommandResultExt for sinota::core::commands::CommandResult {
    fn expect_success(self, msg: &str) -> Self {
        assert!(self.success, "{}", msg);
        self
    }
}
