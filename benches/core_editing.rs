use sinota::core::index::LinkIndex;
// Core editing performance benchmarks
//
// Benchmarks for the core editing pipeline: text buffer, commands, transactions, undo/redo
//
// Run with: cargo bench --features perf

use criterion::{BatchSize, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::text::TextBuffer;
use std::cell::RefCell;
use std::rc::Rc;

/// Helper to set cursor offset in benchmarks
fn set_cursor_offset(executor: &mut CommandExecutor, offset: usize) {
    let mut mode = executor.editor_mode();
    if let Some(cursor) = mode.cursor_mut() {
        cursor.byte_offset = offset;
    }
    executor.set_editor_mode(mode);
}

/// Benchmark InsertText command on different block sizes
fn bench_insert_text(c: &mut Criterion) {
    let mut group = c.benchmark_group("InsertText");

    // Small block (100 chars)
    group.bench_function("small_block_100_chars", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);
                // Pre-fill with 100 chars
                executor.execute(Command::InsertText {
                    text: "a".repeat(100),
                });
                // Insert in middle
                set_cursor_offset(&mut executor, 50);
                executor
            },
            |mut executor| {
                executor.execute(Command::InsertText {
                    text: black_box("X".to_string()),
                });
            },
            BatchSize::SmallInput,
        );
    });

    // Medium block (5k chars)
    group.bench_function("medium_block_5k_chars", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);
                // Pre-fill with 5k chars
                executor.execute(Command::InsertText {
                    text: "a".repeat(5000),
                });
                // Insert in middle
                set_cursor_offset(&mut executor, 2500);
                executor
            },
            |mut executor| {
                executor.execute(Command::InsertText {
                    text: black_box("X".to_string()),
                });
            },
            BatchSize::SmallInput,
        );
    });

    // Large block (50k chars)
    group.bench_function("large_block_50k_chars", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);
                // Pre-fill with 50k chars
                executor.execute(Command::InsertText {
                    text: "a".repeat(50000),
                });
                // Insert in middle
                set_cursor_offset(&mut executor, 25000);
                executor
            },
            |mut executor| {
                executor.execute(Command::InsertText {
                    text: black_box("X".to_string()),
                });
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

/// Benchmark SplitBlock command on different block sizes
fn bench_split_block(c: &mut Criterion) {
    let mut group = c.benchmark_group("SplitBlock");

    // Medium block (5k chars)
    group.bench_function("medium_block_5k_chars", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Set up parent-child relationship
                let parent_id = executor.document.create_block();
                let child_id = executor.cursor_block_id();
                executor.document.set_parent(&child_id, Some(parent_id));

                // Pre-fill with 5k chars
                executor.execute(Command::InsertText {
                    text: "a".repeat(5000),
                });

                // Split in middle
                set_cursor_offset(&mut executor, 2500);
                executor
            },
            |mut executor| {
                executor.execute(Command::SplitBlock);
            },
            BatchSize::SmallInput,
        );
    });

    // Large block (50k chars)
    group.bench_function("large_block_50k_chars", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Set up parent-child relationship
                let parent_id = executor.document.create_block();
                let child_id = executor.cursor_block_id();
                executor.document.set_parent(&child_id, Some(parent_id));

                // Pre-fill with 50k chars
                executor.execute(Command::InsertText {
                    text: "a".repeat(50000),
                });

                // Split in middle
                set_cursor_offset(&mut executor, 25000);
                executor
            },
            |mut executor| {
                executor.execute(Command::SplitBlock);
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

/// Benchmark Undo for InsertText
fn bench_undo_insert_text(c: &mut Criterion) {
    c.bench_function("Undo_InsertText", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Insert some text
                executor.execute(Command::InsertText {
                    text: "hello world".to_string(),
                });
                executor
            },
            |mut executor| {
                // Undo
                executor.execute(Command::Undo);
            },
            BatchSize::SmallInput,
        );
    });
}

/// Benchmark Undo for SplitBlock
fn bench_undo_split_block(c: &mut Criterion) {
    c.bench_function("Undo_SplitBlock", |b| {
        b.iter_batched(
            || {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Set up parent-child relationship
                let parent_id = executor.document.create_block();
                let child_id = executor.cursor_block_id();
                executor.document.set_parent(&child_id, Some(parent_id));

                // Insert and split
                executor.execute(Command::InsertText {
                    text: "hello world".to_string(),
                });
                set_cursor_offset(&mut executor, 5);
                executor.execute(Command::SplitBlock);
                executor
            },
            |mut executor| {
                // Undo
                executor.execute(Command::Undo);
            },
            BatchSize::SmallInput,
        );
    });
}

/// Benchmark grapheme stepping on unicode-heavy text
fn bench_grapheme_stepping(c: &mut Criterion) {
    let mut group = c.benchmark_group("GraphemeStepping");

    // ASCII text
    group.bench_function("ascii_100_chars", |b| {
        let buffer = TextBuffer::from_str(&"a".repeat(100));
        b.iter(|| {
            let mut pos = 0;
            while let Some(next) = buffer.grapheme_step_right(pos) {
                pos = black_box(next);
            }
        });
    });

    // Emoji text (4 bytes per grapheme)
    group.bench_function("emoji_50_chars", |b| {
        let buffer = TextBuffer::from_str(&"😀".repeat(50));
        b.iter(|| {
            let mut pos = 0;
            while let Some(next) = buffer.grapheme_step_right(pos) {
                pos = black_box(next);
            }
        });
    });

    // CJK text (3 bytes per grapheme)
    group.bench_function("cjk_50_chars", |b| {
        let buffer = TextBuffer::from_str(&"世".repeat(50));
        b.iter(|| {
            let mut pos = 0;
            while let Some(next) = buffer.grapheme_step_right(pos) {
                pos = black_box(next);
            }
        });
    });

    // Mixed unicode (ASCII + emoji + CJK + combining)
    group.bench_function("mixed_unicode_100_chars", |b| {
        let text = "Hello 世界 😀 test e\u{0301} ".repeat(10);
        let buffer = TextBuffer::from_str(&text);
        b.iter(|| {
            let mut pos = 0;
            while let Some(next) = buffer.grapheme_step_right(pos) {
                pos = black_box(next);
            }
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_insert_text,
    bench_split_block,
    bench_undo_insert_text,
    bench_undo_split_block,
    bench_grapheme_stepping
);
criterion_main!(benches);
