use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use sinota::core::autocomplete::page_link_suggestions_with_meta_with_index_limited;
use sinota::core::document::{BlockId, Document};
use sinota::core::index::LinkIndex;

fn build_document_and_index(page_count: usize) -> (Document, LinkIndex) {
    let mut document = Document::new();
    for index in 0..page_count {
        document.get_or_create_page(format!("Project {:05}", index));
    }

    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&document);
    (document, link_index)
}

fn bench_pages_by_prefix(c: &mut Criterion) {
    let mut group = c.benchmark_group("page_prefix_lookup");
    for &page_count in &[100usize, 1_000, 5_000, 10_000] {
        let (_document, link_index) = build_document_and_index(page_count);
        group.bench_function(BenchmarkId::new("pages_by_prefix", page_count), |b| {
            b.iter(|| {
                let _ = link_index.pages_by_prefix("project");
            });
        });
    }
    group.finish();
}

fn bench_page_link_autocomplete_prefix(c: &mut Criterion) {
    let mut group = c.benchmark_group("page_link_autocomplete_prefix");
    let active_block_id = BlockId::new();
    for &page_count in &[100usize, 1_000, 5_000, 10_000] {
        let (document, link_index) = build_document_and_index(page_count);
        group.bench_function(BenchmarkId::new("limited_prefix", page_count), |b| {
            b.iter(|| {
                let _ = page_link_suggestions_with_meta_with_index_limited(
                    &document,
                    &link_index,
                    "project",
                    active_block_id,
                    10,
                );
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_pages_by_prefix,
    bench_page_link_autocomplete_prefix
);
criterion_main!(benches);
