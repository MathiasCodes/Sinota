use std::path::Path;

use criterion::{BatchSize, BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::config::AppConfig;
use sinota::core::document::{Document, PageKey};
use sinota::core::persistence::{
    PreparedPageSave, prepare_page_save, save_dirty_pages, write_prepared_page_save,
};
use tempfile::TempDir;

const BLOCKS_PER_PAGE: usize = 12;
const MISSING_CONFIG_PATH: &str = "/tmp/sinota-bench-missing-config.toml";

fn build_dirty_document(page_count: usize) -> Document {
    let mut document = Document::new();

    for page_index in 0..page_count {
        let page_name = format!("Benchmark Page {:03}", page_index);
        let page_key = document.get_or_create_page(page_name).key.clone();

        for block_index in 0..BLOCKS_PER_PAGE {
            let text = format!(
                "Block {} on page {} carries enough Markdown-ish text, [[Page Link {}]], and repeated words to exercise autosave preparation and file writing paths.",
                block_index,
                page_index,
                block_index % 5
            );
            let block_id = document.create_block_with_text(&text);
            document.add_root_block_to_page(&page_key, block_id);
        }

        document.mark_page_dirty(&page_key);
    }

    document
}

fn bench_config() -> AppConfig {
    AppConfig::load_from_path(Path::new(MISSING_CONFIG_PATH))
}

fn dirty_page_keys(document: &Document) -> Vec<PageKey> {
    document
        .get_dirty_pages()
        .into_iter()
        .map(|page| page.key.clone())
        .collect()
}

fn prepare_dirty_pages(
    document: &mut Document,
    workspace_dir: &std::path::Path,
    config: &AppConfig,
) -> Vec<PreparedPageSave> {
    dirty_page_keys(document)
        .into_iter()
        .map(|page_key| {
            prepare_page_save(document, &page_key, workspace_dir, config)
                .expect("prepare_page_save should succeed in benchmarks")
        })
        .collect()
}

fn bench_autosave_prepare(c: &mut Criterion) {
    let mut group = c.benchmark_group("autosave_pipeline/prepare_request");
    let config = bench_config();

    for &page_count in &[1usize, 10, 50] {
        group.bench_with_input(
            BenchmarkId::new("dirty_pages", page_count),
            &page_count,
            |b, &page_count| {
                b.iter_batched(
                    || {
                        let temp_dir = TempDir::new().expect("tempdir should be available");
                        let document = build_dirty_document(page_count);
                        (temp_dir, document)
                    },
                    |(temp_dir, mut document)| {
                        let prepared = prepare_dirty_pages(&mut document, temp_dir.path(), &config);
                        black_box(prepared);
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

fn bench_autosave_write(c: &mut Criterion) {
    let mut group = c.benchmark_group("autosave_pipeline/write_prepared_pages");
    let config = bench_config();

    for &page_count in &[1usize, 10, 50] {
        group.bench_with_input(
            BenchmarkId::new("dirty_pages", page_count),
            &page_count,
            |b, &page_count| {
                b.iter_batched(
                    || {
                        let temp_dir = TempDir::new().expect("tempdir should be available");
                        let mut document = build_dirty_document(page_count);
                        let prepared = prepare_dirty_pages(&mut document, temp_dir.path(), &config);
                        (temp_dir, prepared)
                    },
                    |(_temp_dir, prepared)| {
                        for page in &prepared {
                            black_box(
                                write_prepared_page_save(page)
                                    .expect("write_prepared_page_save should succeed"),
                            );
                        }
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

fn bench_sync_save_dirty_pages(c: &mut Criterion) {
    let mut group = c.benchmark_group("autosave_pipeline/save_dirty_pages_sync");
    let config = bench_config();

    for &page_count in &[1usize, 10, 50] {
        group.bench_with_input(
            BenchmarkId::new("dirty_pages", page_count),
            &page_count,
            |b, &page_count| {
                b.iter_batched(
                    || {
                        let temp_dir = TempDir::new().expect("tempdir should be available");
                        let document = build_dirty_document(page_count);
                        (temp_dir, document)
                    },
                    |(temp_dir, mut document)| {
                        black_box(
                            save_dirty_pages(&mut document, temp_dir.path(), &config)
                                .expect("save_dirty_pages should succeed"),
                        );
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_autosave_prepare,
    bench_autosave_write,
    bench_sync_save_dirty_pages
);
criterion_main!(benches);
