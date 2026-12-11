//! Regression guards for PX3: Journal Stream performance.
//! These tests verify that stream operations are O(loaded_days), not O(all_pages).
//!
//! Run with: cargo test --features perf --test perf_journal_stream

#![cfg(feature = "perf")]

use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::cursor::Cursor;
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use sinota::core::perf::stats;
use sinota::core::view_mode::{DateRange, ViewMode};
use std::cell::RefCell;
use std::rc::Rc;

/// Create a document with N consecutive journal days, each with 1 block.
/// Returns (Document, first_block_id of specified cursor_date).
fn create_test_doc(
    day_count: usize,
    cursor_date: &str,
) -> (Document, sinota::core::document::BlockId) {
    let mut doc = Document::new();
    let base_date = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let mut target_block = None;

    for i in 0..day_count {
        let date = base_date + chrono::Duration::days(i as i64);
        let date_str = sinota::core::journal::format_journal_filename(date);

        // Create page
        doc.get_or_create_page(date_str.clone());
        let page_key = PageKey::from_name(&date_str);

        // Create block with content
        let block_id = doc.create_block();
        let text = format!("Content for {}", date_str);
        if let Some(block) = doc.get_block_mut(&block_id) {
            block.insert_text(0, &text);
        }
        doc.add_root_block_to_page(&page_key, block_id);

        if date_str == cursor_date {
            target_block = Some(block_id);
        }
    }

    let block_id = target_block.expect("cursor_date should be within range");
    (doc, block_id)
}

#[test]
fn cross_day_navigation_is_o1_per_step() {
    // Create 30 days, but only load 7 in the stream
    let (doc, first_block) = create_test_doc(30, "2025-01-07");

    let cursor = Cursor::new(first_block, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);
    exec.set_wrap_width(80);

    // Set up journal stream with only 7 days loaded
    let start = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2025, 1, 7).unwrap();
    exec.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Warm up (first navigation may populate caches)
    exec.execute(Command::MoveDown);
    stats().reset();

    // Navigate down multiple times
    for _ in 0..5 {
        exec.execute(Command::MoveDown);
    }

    // Should only consider blocks within loaded range, not all 30 days
    let blocks_considered = stats().nav_blocks_considered();

    // With 7 days × 1 block each, we should only look at a small number of blocks
    // per navigation step (typically 2-3 for prev/current/next block).
    // 5 navigations × ~3 blocks = ~15 blocks max
    assert!(
        blocks_considered <= 20,
        "Cross-day navigation should be O(1) per step, but considered {} blocks",
        blocks_considered
    );
}

#[test]
fn day_jump_does_not_scan_all_pages() {
    // Create 30 days, load 14 in the stream
    let (doc, first_block) = create_test_doc(30, "2025-01-07");

    let cursor = Cursor::new(first_block, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);

    let start = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2025, 1, 14).unwrap();
    exec.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2025, 1, 7).unwrap(),
        loaded_range: DateRange::new(start, end),
    };

    stats().reset();

    // Jump to next day
    exec.execute(Command::JumpToNextDay);
    exec.execute(Command::JumpToPreviousDay);

    // Day jumps should be direct lookups, not scans
    let blocks_considered = stats().nav_blocks_considered();

    // Day jump should only consider the target block (1-2 blocks per jump)
    assert!(
        blocks_considered <= 10,
        "Day jump should not scan all pages, but considered {} blocks",
        blocks_considered
    );
}

#[test]
fn wrap_cache_reused_across_days() {
    // Create 7 days, navigate across them
    let (doc, first_block) = create_test_doc(7, "2025-01-01");

    let cursor = Cursor::new(first_block, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);
    exec.set_wrap_width(80);

    let start = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2025, 1, 7).unwrap();
    exec.view_mode = ViewMode::JournalStream {
        anchor_date: start,
        loaded_range: DateRange::new(start, end),
    };

    // Navigate through all days to warm cache
    for _ in 0..6 {
        exec.execute(Command::MoveDown);
    }

    stats().reset();

    // Navigate back through the same days
    for _ in 0..6 {
        exec.execute(Command::MoveUp);
    }

    // Should get cache hits, minimal reflows
    let hits = stats().wrap_cache_hit_count();
    let reflows = stats().wrap_reflow_count();

    assert!(
        hits >= reflows,
        "Wrap cache should be reused across days: {} hits vs {} reflows",
        hits,
        reflows
    );
}
