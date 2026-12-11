// Acceptance tests for clipboard operations
//
// These tests use a mock clipboard backend to ensure isolation and parallel execution.
// The mock backend is set up in setup_page_with_blocks() and cleared after each test.

use sinota::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};
use sinota::core::commands::types::CharSelection;
use sinota::core::commands::{Command, CommandExecutor, EditorMode};
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

/// Mock clipboard backend for isolated testing
#[derive(Default)]
struct MockClipboard {
    text: Option<String>,
    html: Option<String>,
}

impl ClipboardBackend for MockClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.text.clone().unwrap_or_default())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.text = Some(text.to_string());
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(self.html.clone())
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

fn setup_page_with_blocks(texts: &[&str]) -> (CommandExecutor, PageKey, Vec<BlockId>) {
    // Set up mock clipboard backend for isolated testing
    set_test_backend(Box::new(MockClipboard::default()));

    let mut document = Document::new();
    document.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let mut blocks = Vec::new();
    for text in texts {
        let block_id = document.create_block_with_text(text);
        document.add_root_block_to_page(&page_key, block_id);
        blocks.push(block_id);
    }
    let cursor = Cursor::new(blocks[0], 0);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    (executor, page_key, blocks)
}

fn teardown_clipboard() {
    clear_test_backend();
}

fn get_block_text(executor: &CommandExecutor, block_id: BlockId) -> String {
    executor
        .document
        .get_block(&block_id)
        .map(|b| b.text_content())
        .unwrap_or_default()
}

// ============================================================================
// AC-CP1: Copy/Paste Text in Edit Mode
// ============================================================================

#[test]
fn acceptance_cp1_copy_paste_simple_text() {
    let (mut executor, _page_key, blocks) =
        setup_page_with_blocks(&["Hello world", "Second block"]);
    let block_id = blocks[0];

    // Select "Hello" (0..5)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    // Copy
    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Move to end of block
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: None,
    });

    // Paste
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify text
    let text = get_block_text(&executor, block_id);
    assert_eq!(text, "Hello worldHello", "Text should be pasted at cursor");

    teardown_clipboard();
}

#[test]
fn acceptance_cp1_copy_paste_to_different_block() {
    let (mut executor, _page_key, blocks) =
        setup_page_with_blocks(&["First block", "Second block"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // Select "First" (0..5)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 5),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    // Copy
    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Move to second block
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 0),
        char_selection: None,
    });

    // Paste
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify text
    let text = get_block_text(&executor, block2);
    assert_eq!(text, "FirstSecond block", "Text should be pasted at cursor");

    teardown_clipboard();
}

#[test]
fn acceptance_cp1_cut_paste_removes_original() {
    let (mut executor, _page_key, blocks) =
        setup_page_with_blocks(&["Hello world", "Second block"]);
    let block_id = blocks[0];

    // Select "Hello " (0..6)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 6),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    // Cut
    let result = executor.execute(Command::CutSelection);
    assert!(result.success, "Cut should succeed");

    // Verify text was removed
    let text = get_block_text(&executor, block_id);
    assert_eq!(text, "world", "Cut text should be removed");

    // Move to end
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(cursor.block_id, 5),
            char_selection: None,
        });
    }

    // Paste
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify text
    let text = get_block_text(&executor, block_id);
    assert_eq!(text, "worldHello ", "Cut text should be pasted");

    teardown_clipboard();
}

#[test]
fn acceptance_cp1_paste_replaces_selection() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Hello world", "Replace me"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // Copy "Hello" from first block
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 5),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Select "Replace" in second block (0..7)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 7),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    // Paste (should replace selection)
    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify text
    let text = get_block_text(&executor, block2);
    assert_eq!(text, "Hello me", "Paste should replace selection");

    teardown_clipboard();
}

#[test]
fn acceptance_cp1_paste_url_uses_selection_as_markdown_alias() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Read docs", ""]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 9),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    });

    let clipboard = MockClipboard {
        text: Some("https://example.com/docs".to_string()),
        html: None,
    };
    set_test_backend(Box::new(clipboard));

    // Move same selection into second block content to test direct URL paste over selection
    executor
        .document
        .get_block_mut(&block2)
        .unwrap()
        .text
        .insert(0, "Read docs");
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 9),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    });

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    let text = get_block_text(&executor, block2);
    assert_eq!(
        text, "Read [docs](https://example.com/docs)",
        "URL paste should preserve selection as Markdown alias"
    );

    teardown_clipboard();
}

// ============================================================================
// AC-CP2: Copy/Paste Blocks in Select Mode
// ============================================================================

#[test]
fn acceptance_cp2_copy_paste_single_block() {
    let (mut executor, page_key, blocks) =
        setup_page_with_blocks(&["Block 1", "Block 2", "Block 3"]);
    let block2 = blocks[1];

    // Select block 2
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block2),
        multi_block_selection: None,
        table_row_selection: None,
    });

    // Copy
    let result = executor.execute(Command::CopyBlockSelection);
    assert!(result.success, "Copy should succeed");

    // Paste
    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify new block was created
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        4,
        "Should have 4 blocks after paste"
    );

    // Verify pasted block has same text
    let pasted_block = page.root_blocks[2];
    let text = get_block_text(&executor, pasted_block);
    assert_eq!(text, "Block 2", "Pasted block should have same text");

    teardown_clipboard();
}

#[test]
fn acceptance_cp2_copy_paste_multiple_blocks() {
    let (mut executor, page_key, blocks) =
        setup_page_with_blocks(&["Block 1", "Block 2", "Block 3", "Block 4"]);
    let block2 = blocks[1];
    let block3 = blocks[2];
    let block4 = blocks[3];

    // Select blocks 2-3
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block2),
        multi_block_selection: Some(sinota::core::commands::types::MultiBlockSelection {
            anchor_block_id: block2,
            selected_block_ids: vec![block2, block3],
        }),
        table_row_selection: None,
    });

    // Copy
    let result = executor.execute(Command::CopyBlockSelection);
    assert!(result.success, "Copy should succeed");

    // Note: We don't verify clipboard content directly in acceptance tests
    // The clipboard is mocked and we verify behavior through paste operations

    // Move selection to Block 4 (paste after Block 4)
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block4),
        multi_block_selection: None,
        table_row_selection: None,
    });

    // Paste
    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify new blocks were created
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        6,
        "Should have 6 blocks after paste"
    );

    // Verify pasted blocks have same text and are after Block 4
    let pasted1 = page.root_blocks[4];
    let pasted2 = page.root_blocks[5];
    assert_eq!(
        get_block_text(&executor, pasted1),
        "Block 2",
        "First pasted block should be Block 2"
    );
    assert_eq!(
        get_block_text(&executor, pasted2),
        "Block 3",
        "Second pasted block should be Block 3"
    );

    teardown_clipboard();
}

#[test]
fn acceptance_cp2_cut_paste_removes_original_blocks() {
    let (mut executor, page_key, blocks) =
        setup_page_with_blocks(&["Block 1", "Block 2", "Block 3"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // Select block 2
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block2),
        multi_block_selection: None,
        table_row_selection: None,
    });

    // Cut
    let result = executor.execute(Command::CutBlockSelection);
    assert!(result.success, "Cut should succeed");

    // Verify block was removed
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 2, "Should have 2 blocks after cut");
    assert_eq!(get_block_text(&executor, page.root_blocks[0]), "Block 1");
    assert_eq!(get_block_text(&executor, page.root_blocks[1]), "Block 3");

    // Note: We don't verify clipboard content directly in acceptance tests
    // The clipboard is mocked and we verify behavior through paste operations

    // Move selection to Block 1 (paste after Block 1)
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block1),
        multi_block_selection: None,
        table_row_selection: None,
    });

    // Paste
    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success, "Paste should succeed");

    // Verify block was restored at correct position
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks.len(),
        3,
        "Should have 3 blocks after paste"
    );

    // Verify order: Block 1, Block 2 (pasted), Block 3
    assert_eq!(get_block_text(&executor, page.root_blocks[0]), "Block 1");
    assert_eq!(
        get_block_text(&executor, page.root_blocks[1]),
        "Block 2",
        "Pasted block should be after Block 1"
    );
    assert_eq!(get_block_text(&executor, page.root_blocks[2]), "Block 3");

    teardown_clipboard();
}

// ============================================================================
// AC-CP3: Edge Cases and Error Handling
// ============================================================================

#[test]
fn acceptance_cp3_paste_without_copy_does_nothing() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Block 1"]);
    let block_id = blocks[0];

    // Try to paste without copying first
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    });

    let _result = executor.execute(Command::PasteFromClipboard);
    // Paste might fail or succeed with empty clipboard - both are acceptable
    // Just verify it doesn't crash

    let text = get_block_text(&executor, block_id);
    assert_eq!(text, "Block 1", "Text should be unchanged");

    teardown_clipboard();
}

#[test]
fn acceptance_cp3_paste_empty_selection() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Hello world"]);
    let block_id = blocks[0];

    // Select empty range (cursor at same position)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    });

    // Copy empty selection
    let result = executor.execute(Command::CopySelection);
    assert!(
        result.success,
        "Copy should succeed even with empty selection"
    );

    // Move cursor
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    });

    // Paste
    let _result = executor.execute(Command::PasteFromClipboard);
    // Should succeed but paste nothing

    let text = get_block_text(&executor, block_id);
    assert_eq!(text, "Hello world", "Text should be unchanged");

    teardown_clipboard();
}

#[test]
fn acceptance_cp3_paste_at_block_boundaries() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Hello", "World"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // Copy from first block
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 5),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Paste at start of second block
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 0),
        char_selection: None,
    });

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste at start should succeed");

    let text = get_block_text(&executor, block2);
    assert_eq!(text, "HelloWorld", "Text should be pasted at start");

    teardown_clipboard();
}

#[test]
fn acceptance_cp3_multiple_paste_operations() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Copy me", "Target"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // Copy "Copy"
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 4),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Paste twice at different positions
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 0),
        char_selection: None,
    });

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "First paste should succeed");

    let text = get_block_text(&executor, block2);
    assert_eq!(text, "CopyTarget", "First paste should work");

    // Paste again at end
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 10),
        char_selection: None,
    });

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Second paste should succeed");

    let text = get_block_text(&executor, block2);
    assert_eq!(text, "CopyTargetCopy", "Second paste should work");

    teardown_clipboard();
}

#[test]
fn acceptance_cp3_paste_unicode_text() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Hello 世界 🌍", "Target"]);
    let block1 = blocks[0];
    let block2 = blocks[1];

    // "Hello " = 6 bytes, "世界" = 6 bytes, " " = 1 byte, "🌍" = 4 bytes
    // Total: 17 bytes
    // Copy "世界 🌍" (bytes 6..17)
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block1, 17),
        char_selection: Some(CharSelection { anchor_offset: 6 }),
    });

    let result = executor.execute(Command::CopySelection);
    assert!(result.success, "Copy should succeed");

    // Paste
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block2, 0),
        char_selection: None,
    });

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success, "Paste should succeed");

    let text = get_block_text(&executor, block2);
    assert_eq!(
        text, "世界 🌍Target",
        "Unicode text should be pasted correctly"
    );

    teardown_clipboard();
}

#[test]
fn acceptance_cp3_keyboard_paste_without_terminal_event_uses_clipboard_content() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Target"]);
    let clipboard = MockClipboard {
        text: Some("clipboard".to_string()),
        html: None,
    };
    set_test_backend(Box::new(clipboard));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(blocks[0], 0),
        char_selection: None,
    });

    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(get_block_text(&executor, blocks[0]), "clipboardTarget");
    assert_eq!(executor.undo_stack_len(), 1);
    teardown_clipboard();
}
