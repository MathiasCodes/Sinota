//! Regression guards for PX2 performance gate.
//! These tests run only with the `perf` feature enabled to keep zero-overhead
//! in normal builds while still asserting instrumentation signals.

#![cfg(feature = "perf")]

use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::BlockId;
use sinota::core::index::LinkIndex;
use sinota::core::perf::stats;
use sinota::render::wrap::{RenderMode, WrapCache, WrappedBlock};
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn navigation_does_not_trigger_rewrap() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index, 1000);
    exec.set_wrap_width(10);
    // Seed block with multiple visual lines.
    exec.execute(Command::InsertText {
        text: "abcdefghijabcdefghijabcdefghij".to_string(),
    });
    // Warm cache once.
    exec.execute(Command::MoveDown);
    stats().reset();

    exec.execute(Command::MoveDown);

    assert_eq!(
        stats().wrap_reflow_count(),
        0,
        "navigation should not rewrap"
    );
    assert!(
        stats().wrap_cache_hit_count() >= 1,
        "navigation should hit cache"
    );
}

#[test]
fn text_edit_triggers_single_block_rewrap() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut exec = CommandExecutor::new(link_index, 1000);
    exec.set_wrap_width(10);
    exec.execute(Command::InsertText {
        text: "abcdefghijabcdefghijabcdefghij".to_string(),
    });
    // Warm cache baseline.
    exec.execute(Command::MoveDown);
    stats().reset();

    exec.execute(Command::InsertText {
        text: "X".to_string(),
    });
    exec.execute(Command::MoveDown);

    assert_eq!(
        stats().wrap_reflow_count(),
        1,
        "edit should rewrap focused block once"
    );
    assert_eq!(
        stats().wrap_cache_miss_count(),
        1,
        "edit should invalidate and miss cache once"
    );
}

#[test]
fn wrap_cache_keys_respect_width_and_revision() {
    let mut cache = WrapCache::new();
    let block_id = BlockId::new();
    let wrapped = WrappedBlock::from_text(
        block_id,
        1,
        80,
        RenderMode::NonFocusedDisplay,
        "hello",
        None,
    )
    .expect("from_text should succeed");
    cache.insert(wrapped);

    stats().reset();
    let hit = cache.get(block_id, 80, 1, RenderMode::NonFocusedDisplay);
    assert!(hit.is_some());
    assert_eq!(stats().wrap_cache_hit_count(), 1);

    let miss_width = cache.get(block_id, 81, 1, RenderMode::NonFocusedDisplay);
    assert!(miss_width.is_none());
    assert_eq!(stats().wrap_cache_miss_count(), 1);
}
