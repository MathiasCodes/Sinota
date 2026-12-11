use sinota::core::index::LinkIndex;
// Undo/Redo performance benchmarks
//
// Benchmarks for the delta-based undo/redo system (OPT-6)
//
// Run with: cargo bench --features perf

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::commands::{Command, CommandExecutor};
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

/// Benchmark undo/redo with different transaction counts
fn bench_undo_redo_sequence(c: &mut Criterion) {
    let mut group = c.benchmark_group("UndoRedo/Sequence");

    for count in [10, 50, 100, 500] {
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            b.iter(|| {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Perform N insert operations
                for i in 0..count {
                    executor.execute(Command::InsertText {
                        text: format!("text{} ", i),
                    });
                }

                // Undo all operations
                for _ in 0..count {
                    executor.execute(Command::Undo);
                }

                // Redo all operations
                for _ in 0..count {
                    executor.execute(Command::Redo);
                }

                black_box(&executor);
            });
        });
    }

    group.finish();
}

/// Benchmark undo with large text blocks (tests delta efficiency)
fn bench_undo_large_blocks(c: &mut Criterion) {
    let mut group = c.benchmark_group("UndoRedo/LargeBlocks");

    for size in [1000, 5000, 10000, 50000] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter(|| {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Insert large text
                executor.execute(Command::InsertText {
                    text: "a".repeat(size),
                });

                // Insert in middle (creates delta)
                set_cursor_offset(&mut executor, size / 2);
                executor.execute(Command::InsertText {
                    text: "X".to_string(),
                });

                // Undo the small insert (delta-based undo should be fast)
                executor.execute(Command::Undo);

                black_box(&executor);
            });
        });
    }

    group.finish();
}

/// Benchmark undo/redo with structural changes (split, indent, outdent)
fn bench_undo_structural_changes(c: &mut Criterion) {
    let mut group = c.benchmark_group("UndoRedo/Structural");

    for count in [10, 50, 100] {
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            b.iter(|| {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Set up parent-child relationship
                let parent_id = executor.document.create_block();
                let child_id = executor.cursor_block_id();
                executor.document.set_parent(&child_id, Some(parent_id));

                // Perform N structural operations
                for i in 0..count {
                    executor.execute(Command::InsertText {
                        text: format!("Block {} content", i),
                    });
                    executor.execute(Command::SplitBlock);
                }

                // Undo all
                for _ in 0..(count * 2) {
                    executor.execute(Command::Undo);
                }

                // Redo all
                for _ in 0..(count * 2) {
                    executor.execute(Command::Redo);
                }

                black_box(&executor);
            });
        });
    }

    group.finish();
}

/// Benchmark memory usage of undo stack (delta-based vs full-clone)
/// This measures the time to create N transactions, which correlates with memory usage
fn bench_undo_stack_growth(c: &mut Criterion) {
    let mut group = c.benchmark_group("UndoRedo/StackGrowth");

    for count in [100, 500, 1000] {
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            b.iter(|| {
                let mut executor =
                    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 100);

                // Create N transactions with varying sizes
                for i in 0..count {
                    let size = (i % 10 + 1) * 100; // 100-1000 chars
                    executor.execute(Command::InsertText {
                        text: "a".repeat(size),
                    });
                }

                black_box(&executor);
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_undo_redo_sequence,
    bench_undo_large_blocks,
    bench_undo_structural_changes,
    bench_undo_stack_growth
);
criterion_main!(benches);
