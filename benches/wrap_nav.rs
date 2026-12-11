use sinota::core::index::LinkIndex;
// PX2 performance benches: wrap, mapping, MoveUp/Down.
// Run with: cargo bench --features perf

use criterion::{BatchSize, BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::config::VisualConfig;
use sinota::core::document::PageKey;
use sinota::core::format::{build_display_mapping, parse_block_format};
use sinota::render::wrap::{RenderMode, WrappedBlock};
use sinota::ui::renderer::apply_table_layout_to_mapping;
use std::cell::RefCell;
use std::rc::Rc;

fn bench_wrap_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("wrap_sizes");
    let cases = [
        ("small_100", 100usize),
        ("medium_5k", 5_000),
        ("large_50k", 50_000),
    ];

    for (name, len) in cases {
        group.bench_function(BenchmarkId::new("wrap", name), |b| {
            let text = "a".repeat(len);
            b.iter(|| {
                black_box(WrappedBlock::from_text(
                    sinota::core::document::BlockId::new(),
                    1,
                    80,
                    RenderMode::FocusedRaw,
                    &text,
                    None,
                ))
            });
        });
    }
    group.finish();
}

fn bench_wrap_unicode(c: &mut Criterion) {
    c.bench_function("wrap_unicode_heavy", |b| {
        let text = "😀e\u{0301}世".repeat(400); // ~1200 graphemes
        b.iter(|| {
            black_box(WrappedBlock::from_text(
                sinota::core::document::BlockId::new(),
                1,
                40,
                RenderMode::FocusedRaw,
                &text,
                None,
            ))
        });
    });
}

fn bench_move_down_single_block(c: &mut Criterion) {
    c.bench_function("move_down_single_block", |b| {
        b.iter_batched(
            || {
                let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 300);
                exec.set_wrap_width(20);
                exec.execute(Command::InsertText {
                    text: "abcdefghijklmnopqrstuvwxyz".repeat(300), // big block
                });
                exec
            },
            |mut exec| {
                for _ in 0..5000 {
                    exec.execute(Command::MoveDown);
                }
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_move_down_many_blocks(c: &mut Criterion) {
    c.bench_function("move_down_many_blocks", |b| {
        b.iter_batched(
            || {
                let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 300);
                exec.set_wrap_width(40);
                let page_key = PageKey::from_name("default");
                // create many short sibling blocks
                for _ in 0..10_000 {
                    let id = exec.document.create_block();
                    exec.document.add_root_block_to_page(&page_key, id);
                    exec.document
                        .get_block_mut(&id)
                        .unwrap()
                        .insert_text(0, "xyz");
                }
                exec
            },
            |mut exec| {
                for _ in 0..5000 {
                    exec.execute(Command::MoveDown);
                }
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_resize_rewrap(c: &mut Criterion) {
    let mut group = c.benchmark_group("resize_rewrap");

    group.bench_function(BenchmarkId::new("cold_new_width", 50usize), |b| {
        b.iter_batched(
            || {
                let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 300);
                exec.set_wrap_width(80);
                exec.execute(Command::InsertText {
                    text: "abcdefghijklmnopqrstuvwxyz".repeat(400),
                });
                exec.execute(Command::MoveDown); // warm only the starting width
                exec
            },
            |mut exec| {
                exec.set_wrap_width(50);
                exec.execute(Command::MoveDown); // forces the first wrap at width 50
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function(BenchmarkId::new("cached_width_reuse", 50usize), |b| {
        b.iter_batched(
            || {
                let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 300);
                exec.set_wrap_width(80);
                exec.execute(Command::InsertText {
                    text: "abcdefghijklmnopqrstuvwxyz".repeat(400),
                });
                exec.execute(Command::MoveDown); // warm width 80
                exec.set_wrap_width(50);
                exec.execute(Command::MoveDown); // warm width 50
                exec.set_wrap_width(80);
                exec
            },
            |mut exec| {
                exec.set_wrap_width(50);
                exec.execute(Command::MoveDown); // should reuse the cached width-50 entry
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn build_table_block(row_count: usize) -> String {
    let mut out = String::from("| Name | Owner | Notes |\n| --- | --- | --- |\n");
    for i in 0..row_count {
        out.push_str(&format!(
            "| Row {i} | Team {} | This is a long table cell value for wrap mapping validation |\n",
            i % 10
        ));
    }
    out
}

fn bench_table_mapping_wrap(c: &mut Criterion) {
    let mut group = c.benchmark_group("table_mapping_wrap");
    let config = VisualConfig::default();
    let cases = [("table_20_rows", 20usize), ("table_80_rows", 80usize)];

    for (name, rows) in cases {
        let text = build_table_block(rows);
        group.bench_function(BenchmarkId::new("non_focused", name), |b| {
            b.iter(|| {
                let block_id = sinota::core::document::BlockId::new();
                let parsed = parse_block_format(
                    block_id,
                    1,
                    &text,
                    &sinota::core::config::LinkSchemeTable::default(),
                );
                let mapping = build_display_mapping(&text, &parsed, None, false);
                let table_mapping =
                    apply_table_layout_to_mapping(&text, &mapping, &config.table, 80);
                let display_text = table_mapping.display_text.clone();
                black_box(
                    WrappedBlock::from_text(
                        block_id,
                        1,
                        80,
                        RenderMode::NonFocusedDisplay,
                        &display_text,
                        Some(table_mapping),
                    )
                    .expect("table wrap benchmark should produce wrapped block"),
                )
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_wrap_sizes,
    bench_wrap_unicode,
    bench_move_down_single_block,
    bench_move_down_many_blocks,
    bench_resize_rewrap,
    bench_table_mapping_wrap
);
criterion_main!(benches);
