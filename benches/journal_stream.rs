use sinota::core::index::LinkIndex;
// PX3 performance benches: Journal Stream operations.
// Run with: cargo bench --features perf --bench journal_stream
//
// Benchmarks:
// - Initial load: ToggleJournalStream with varying day counts
// - Incremental load: ExtendStreamUpward/Downward
// - Navigation: JumpToNextDay/JumpToPreviousDay, MoveDown across days

use criterion::{BatchSize, BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::view_mode::{DateRange, ViewMode};
use std::cell::RefCell;
use std::rc::Rc;

/// Helper to create a journal page with N blocks of ~100 chars each.
/// Returns the PageKey and the first BlockId.
fn create_journal_page(
    doc: &mut Document,
    date_str: &str,
    block_count: usize,
) -> (PageKey, BlockId) {
    // Create page
    doc.get_or_create_page(date_str.to_string());
    let page_key = PageKey::from_name(date_str);

    // Create first block with content
    let first_block_id = doc.create_block();
    let text = format!("[{}] Block 0: ", date_str) + &"x".repeat(80);
    if let Some(block) = doc.get_block_mut(&first_block_id) {
        block.insert_text(0, &text);
    }
    doc.add_root_block_to_page(&page_key, first_block_id);

    // Create additional blocks
    for i in 1..block_count {
        let block_id = doc.create_block();
        let text = format!("[{}] Block {}: ", date_str, i) + &"x".repeat(80);
        if let Some(block) = doc.get_block_mut(&block_id) {
            block.insert_text(0, &text);
        }
        doc.add_root_block_to_page(&page_key, block_id);
    }

    (page_key, first_block_id)
}

/// Create document with N consecutive journal days, each with `blocks_per_day` blocks.
/// Returns (Document, first_block_of_specified_page).
fn create_journal_doc_with_cursor(
    day_count: usize,
    blocks_per_day: usize,
    cursor_page: &str,
) -> (Document, BlockId) {
    let mut doc = Document::new();
    let base_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();

    let mut target_block: Option<BlockId> = None;

    for i in 0..day_count {
        let date = base_date + chrono::Duration::days(i as i64);
        let date_str = sinota::core::journal::format_journal_filename(date);
        let (_, first_block) = create_journal_page(&mut doc, &date_str, blocks_per_day);
        if date_str == cursor_page {
            target_block = Some(first_block);
        }
    }

    let block_id = target_block.expect("Cursor page should exist in created range");
    (doc, block_id)
}

// ============================================================================
// Initial Load Benchmarks
// ============================================================================

fn bench_toggle_journal_stream(c: &mut Criterion) {
    let mut group = c.benchmark_group("initial_load");

    // Test with 7, 30, 90 days - each day has 5 blocks with ~100 chars
    for day_count in [7, 30, 90] {
        group.bench_function(
            BenchmarkId::new("toggle", format!("{}_days", day_count)),
            |b| {
                b.iter_batched(
                    || {
                        // Start on the latest journal page
                        let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap()
                            + chrono::Duration::days((day_count - 1) as i64);
                        let date_str = sinota::core::journal::format_journal_filename(date);
                        let (doc, first_block) =
                            create_journal_doc_with_cursor(day_count, 5, &date_str);
                        let page_key = PageKey::from_name(&date_str);
                        let cursor = Cursor::new(first_block, 0);
                        let mut exec = CommandExecutor::with_document_and_cursor(
                            doc,
                            cursor,
                            Rc::new(RefCell::new(LinkIndex::new())),
                            300,
                        );
                        exec.view_mode = ViewMode::SinglePage(page_key);
                        exec
                    },
                    |mut exec| {
                        black_box(exec.execute(Command::ToggleJournalStream));
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

// ============================================================================
// Incremental Load Benchmarks
// ============================================================================

fn bench_extend_stream(c: &mut Criterion) {
    let mut group = c.benchmark_group("incremental_load");

    // Extend from 7 days to 14 days (add 7 days)
    group.bench_function("extend_upward_7_days", |b| {
        b.iter_batched(
            || {
                let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 8).unwrap();
                let end_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 14).unwrap();
                let cursor_page = sinota::core::journal::format_journal_filename(start_date);
                let (doc, first_block) = create_journal_doc_with_cursor(30, 5, &cursor_page);
                let cursor = Cursor::new(first_block, 0);
                let mut exec = CommandExecutor::with_document_and_cursor(
                    doc,
                    cursor,
                    Rc::new(RefCell::new(LinkIndex::new())),
                    300,
                );
                exec.view_mode = ViewMode::JournalStream {
                    anchor_date: start_date,
                    loaded_range: DateRange::new(start_date, end_date),
                };
                exec
            },
            |mut exec| {
                black_box(exec.execute(Command::ExtendStreamUpward));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("extend_downward_7_days", |b| {
        b.iter_batched(
            || {
                let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 8).unwrap();
                let end_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 14).unwrap();
                let cursor_page = sinota::core::journal::format_journal_filename(end_date);
                let (doc, first_block) = create_journal_doc_with_cursor(30, 5, &cursor_page);
                let cursor = Cursor::new(first_block, 0);
                let mut exec = CommandExecutor::with_document_and_cursor(
                    doc,
                    cursor,
                    Rc::new(RefCell::new(LinkIndex::new())),
                    300,
                );
                exec.view_mode = ViewMode::JournalStream {
                    anchor_date: end_date,
                    loaded_range: DateRange::new(start_date, end_date),
                };
                exec
            },
            |mut exec| {
                black_box(exec.execute(Command::ExtendStreamDownward));
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

// ============================================================================
// Navigation Benchmarks
// ============================================================================

fn bench_day_jumps(c: &mut Criterion) {
    let mut group = c.benchmark_group("navigation");

    // Jump within loaded range (no extension needed)
    group.bench_function("jump_next_day_within_range", |b| {
        b.iter_batched(
            || {
                let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
                let end_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 14).unwrap();
                let cursor_page = sinota::core::journal::format_journal_filename(
                    chrono::NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
                );
                let (doc, first_block) = create_journal_doc_with_cursor(14, 5, &cursor_page);
                let cursor = Cursor::new(first_block, 0);
                let mut exec = CommandExecutor::with_document_and_cursor(
                    doc,
                    cursor,
                    Rc::new(RefCell::new(LinkIndex::new())),
                    300,
                );
                exec.view_mode = ViewMode::JournalStream {
                    anchor_date: chrono::NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
                    loaded_range: DateRange::new(start_date, end_date),
                };
                exec
            },
            |mut exec| {
                black_box(exec.execute(Command::JumpToNextDay));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("jump_previous_day_within_range", |b| {
        b.iter_batched(
            || {
                let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
                let end_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 14).unwrap();
                let cursor_page = sinota::core::journal::format_journal_filename(
                    chrono::NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
                );
                let (doc, first_block) = create_journal_doc_with_cursor(14, 5, &cursor_page);
                let cursor = Cursor::new(first_block, 0);
                let mut exec = CommandExecutor::with_document_and_cursor(
                    doc,
                    cursor,
                    Rc::new(RefCell::new(LinkIndex::new())),
                    300,
                );
                exec.view_mode = ViewMode::JournalStream {
                    anchor_date: chrono::NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
                    loaded_range: DateRange::new(start_date, end_date),
                };
                exec
            },
            |mut exec| {
                black_box(exec.execute(Command::JumpToPreviousDay));
            },
            BatchSize::SmallInput,
        );
    });

    // MoveDown across multiple days (cross-day navigation)
    group.bench_function("move_down_across_7_days", |b| {
        b.iter_batched(
            || {
                let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
                let end_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 7).unwrap();
                let cursor_page = sinota::core::journal::format_journal_filename(end_date);
                let (doc, first_block) = create_journal_doc_with_cursor(7, 5, &cursor_page);
                let cursor = Cursor::new(first_block, 0);
                let mut exec = CommandExecutor::with_document_and_cursor(
                    doc,
                    cursor,
                    Rc::new(RefCell::new(LinkIndex::new())),
                    300,
                );
                exec.view_mode = ViewMode::JournalStream {
                    anchor_date: end_date,
                    loaded_range: DateRange::new(start_date, end_date),
                };
                exec.set_wrap_width(80);
                exec
            },
            |mut exec| {
                // Move down through all blocks (35 blocks × ~2 lines each)
                for _ in 0..70 {
                    exec.execute(Command::MoveDown);
                }
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_toggle_journal_stream,
    bench_extend_stream,
    bench_day_jumps,
);
criterion_main!(benches);
