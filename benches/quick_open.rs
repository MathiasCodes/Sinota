use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use sinota::core::document::Document;
use sinota::ui::quick_open::{filter_blocks_into, filter_pages_into};

fn build_doc(page_count: usize, blocks_per_page: usize) -> Document {
    let mut doc = Document::new();
    for i in 0..page_count {
        let page = doc.get_or_create_page(format!("Page {}", i));
        let page_key = page.key.clone();
        for block_index in 0..blocks_per_page {
            let block_text = format!(
                "Navigation note {}:{} with alpha search term and workspace context",
                i, block_index
            );
            let block_id = doc.create_block_with_text(&block_text);
            doc.add_root_block_to_page(&page_key, block_id);
        }
    }
    doc
}

fn bench_filter_pages(c: &mut Criterion) {
    let mut group = c.benchmark_group("quick_open_filter_pages");
    let sizes = [100usize, 1_000, 10_000, 25_000];
    for &page_count in &sizes {
        group.bench_function(BenchmarkId::from_parameter(page_count), |b| {
            let doc = build_doc(page_count, 0);
            let mut out = Vec::new();
            b.iter_batched(
                || (),
                |_| {
                    filter_pages_into(&doc, "page", 20, &mut out);
                    out.clear();
                },
                BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

fn bench_filter_blocks(c: &mut Criterion) {
    let mut group = c.benchmark_group("quick_open_filter_blocks");
    let scenarios = [(100usize, 5usize), (1_000, 5), (2_500, 8)];
    for &(page_count, blocks_per_page) in &scenarios {
        let label = format!("{}x{}", page_count, blocks_per_page);
        group.bench_function(BenchmarkId::from_parameter(label), |b| {
            let doc = build_doc(page_count, blocks_per_page);
            let mut out = Vec::new();
            b.iter_batched(
                || (),
                |_| {
                    filter_blocks_into(&doc, "navigation", 20, &mut out);
                    out.clear();
                },
                BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, bench_filter_pages, bench_filter_blocks);
criterion_main!(benches);
