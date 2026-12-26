//! Test helper functions for command tests
//!
//! This module provides utility functions used across all command test modules
//! to simplify test setup and assertions.

use super::*;
use crate::core::cursor::Cursor;

/// Set cursor in Edit mode (test helper)
pub fn set_cursor(executor: &mut CommandExecutor, block_id: BlockId, byte_offset: usize) {
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset,
            preferred_visual_x: None,
        },
        char_selection: None,
    };
}

/// Give a page the file at `path` as its base, as loading it does.
pub fn mark_file_loaded(
    executor: &mut CommandExecutor,
    page_key: &crate::core::document::PageKey,
    path: &std::path::Path,
) {
    let signature = crate::core::persistence::file_signature_from_path(path);
    assert!(signature.is_some());
    executor
        .document
        .get_page_mut(page_key)
        .unwrap()
        .file_signature = signature;
}

/// Set selected block in Select mode (test helper)
pub fn set_selected_block(executor: &mut CommandExecutor, block_id: Option<BlockId>) {
    executor.editor_mode = EditorMode::Select {
        selected_block: block_id,
        multi_block_selection: None,
        table_row_selection: None,
    };
}

/// Get cursor (panics if not in Edit mode) (test helper)
pub fn get_cursor(executor: &CommandExecutor) -> &Cursor {
    executor.editor_mode.cursor().expect("Not in Edit mode")
}

/// Get cursor block_id (test helper)
pub fn cursor_block_id(executor: &CommandExecutor) -> BlockId {
    get_cursor(executor).block_id
}

/// Get cursor byte_offset (test helper)
pub fn cursor_byte_offset(executor: &CommandExecutor) -> usize {
    get_cursor(executor).byte_offset
}

/// Get cursor preferred_visual_x (test helper)
pub fn cursor_preferred_x(executor: &CommandExecutor) -> Option<usize> {
    get_cursor(executor).preferred_visual_x
}

/// Rebuild link index from current document state (test helper)
///
/// This helper synchronizes the LinkIndex with the current document state by
/// rebuilding all link indices from scratch. This is useful in tests after
/// manually modifying the document or inserting text with page links.
///
/// # Example
///
/// ```rust
/// use sinota::core::commands::test_helpers::rebuild_link_index;
/// use sinota::core::commands::{Command, CommandExecutor};
/// use sinota::core::index::LinkIndex;
/// use std::rc::Rc;
/// use std::cell::RefCell;
///
/// let link_index = Rc::new(RefCell::new(LinkIndex::new()));
/// let mut executor = CommandExecutor::new(link_index, 1000);
/// executor.execute(Command::InsertText { text: "[[PageLink]]".to_string() });
/// rebuild_link_index(&mut executor);
/// ```
pub fn rebuild_link_index(executor: &mut CommandExecutor) {
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
}
