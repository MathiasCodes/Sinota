// Integration and acceptance tests
//
// Tests for:
// - Command execution pipeline
// - Cross-cutting functionality
// - Acceptance tests from specs
// - Application lifecycle tests

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::types::DEFAULT_WRAP_WIDTH;
#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
#[allow(unused_imports)]
use crate::core::text::TextBuffer;
#[allow(unused_imports)]
use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
#[allow(unused_imports)]
use std::cell::RefCell;
use std::rc::Rc;

// ===== Acceptance Tests for Application Lifecycle (spec/90-application-lifecycle.md) =====

/// S2 – Startup Opens Journal
///
/// Given: No persisted data
/// When: Application starts (simulated by new executor + OpenTodayJournal)
/// Then: Today's journal page is created and displayed, cursor is in first block
#[test]
fn test_s2_startup_opens_journal() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 20, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap(); // UTC

    // Simulate startup: execute OpenTodayJournal (as main.rs does)
    let result = executor.execute(Command::OpenTodayJournal);

    // Then: Today's journal page is created
    assert!(result.success);
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let page_name = crate::core::journal::format_journal_filename(date);
    let page = executor.document.get_page_by_name(&page_name);
    assert!(page.is_some(), "Today's journal page should be created");

    let page = page.unwrap();
    // Journal has one empty root block
    assert_eq!(
        page.root_blocks.len(),
        1,
        "Journal should have one root block"
    );

    // Cursor is in first block at start
    assert_eq!(cursor_block_id(&executor), page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

/// S4 – Keyboard Input Works
///
/// Given: Application is running
/// When: User types "Hello"
/// Then: Text appears in current block
#[test]
fn test_s4_keyboard_input_works() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Simulate typing "Hello" (as main.rs would via keymap -> InsertText commands)
    for c in "Hello".chars() {
        let result = executor.execute(Command::InsertText {
            text: c.to_string(),
        });
        assert!(result.success);
    }

    // Then: Text appears in current block
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "Hello");

    // Cursor advanced to end of text
    assert_eq!(cursor_byte_offset(&executor), 5);
}

/// S5 – Resize updates wrap width and preserves width-keyed cache entries
#[test]
fn test_s5_resize_updates_wrap_width_and_preserves_prior_width_entries() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Prime cache at initial width
    let wrapped_before = executor.wrap_block_for(block_id).unwrap();
    assert!(executor.wrap_cache_len() != 0);
    assert_eq!(wrapped_before.wrap_width, DEFAULT_WRAP_WIDTH);

    // Apply new width and resize invalidation
    executor.set_wrap_width(42);
    let result = executor.handle_resize();

    // Layout invalidation emitted
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| matches!(inv, Invalidation::Layout))
    );

    // Existing width-keyed entries remain available until eviction.
    assert!(executor.wrap_cache_len() != 0);
    let wrapped_after = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped_after.wrap_width, 42);
    assert!(executor.wrap_cache_len() >= 2);
}
