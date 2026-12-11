// Rendering pipeline performance benchmarks
//
// Benchmarks for the complete rendering pipeline with cache hit rate measurement
//
// Run with: cargo bench --features perf

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::commands::EditorMode;
use sinota::core::config::VisualConfig;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::format::FormatCache;
use sinota::core::index::LinkIndex;
use sinota::render::viewport::{Viewport, ViewportConfig};
use sinota::render::wrap::{RenderMode, WrapCache, WrappedBlock};
use sinota::ui::renderer::{SyntaxHighlightCache, ViewportRenderer};
use std::cell::RefCell;
use std::rc::Rc;

/// Create a document with N blocks of varying sizes
fn create_document_with_content(block_count: usize) -> (Document, Vec<BlockId>) {
    let mut doc = Document::new();
    let page_key = doc.get_or_create_page("test-page".to_string()).key.clone();
    let mut block_ids = Vec::with_capacity(block_count);

    for i in 0..block_count {
        // Vary block sizes: short, medium, long
        let text = match i % 3 {
            0 => format!("Short block {}", i),
            1 => format!(
                "Medium length block {} with some additional content to make it wrap on narrow terminals",
                i
            ),
            _ => format!(
                "This is a very long block {} that contains a lot of text and will definitely wrap multiple times on most terminal widths. It includes various formatting like **bold** and *italic* and [[page links]] to test the complete rendering pipeline.",
                i
            ),
        };

        let block_id = doc.create_block_with_text(&text);
        doc.add_root_block_to_page(&page_key, block_id);
        block_ids.push(block_id);
    }

    (doc, block_ids)
}

/// Benchmark wrap cache performance with cold cache
fn bench_wrap_cold_cache(c: &mut Criterion) {
    let mut group = c.benchmark_group("Rendering/WrapColdCache");

    for size in [10, 50, 100, 500] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let (doc, block_ids) = create_document_with_content(size);
                    let cache = WrapCache::new();
                    (doc, block_ids, cache)
                },
                |(doc, block_ids, mut cache)| {
                    // Wrap all blocks with cold cache (cache misses)
                    for block_id in &block_ids {
                        if let Some(block) = doc.get_block(block_id) {
                            // Try to get from cache (will miss)
                            let _ =
                                cache.get(*block_id, 80, block.revision, RenderMode::FocusedRaw);
                            // Insert a wrapped block
                            cache.insert(WrappedBlock::new(
                                *block_id,
                                block.revision,
                                80,
                                RenderMode::FocusedRaw,
                            ));
                        }
                    }
                    black_box(&cache);
                },
                criterion::BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

/// Benchmark wrap cache performance with warm cache (cache hits)
fn bench_wrap_warm_cache(c: &mut Criterion) {
    let mut group = c.benchmark_group("Rendering/WrapWarmCache");

    for size in [10, 50, 100, 500] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let (doc, block_ids) = create_document_with_content(size);
                    let mut cache = WrapCache::new();

                    // Warm up the cache
                    for block_id in &block_ids {
                        if let Some(block) = doc.get_block(block_id) {
                            cache.insert(WrappedBlock::new(
                                *block_id,
                                block.revision,
                                80,
                                RenderMode::FocusedRaw,
                            ));
                        }
                    }

                    (doc, block_ids, cache)
                },
                |(doc, block_ids, cache)| {
                    // Access all blocks with warm cache (should be cache hits)
                    for block_id in &block_ids {
                        if let Some(block) = doc.get_block(block_id) {
                            let _ = black_box(cache.get(
                                *block_id,
                                80,
                                block.revision,
                                RenderMode::FocusedRaw,
                            ));
                        }
                    }
                    black_box(&cache);
                },
                criterion::BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

/// Benchmark the real single-page viewport renderer on large pages.
fn bench_viewport_rendering(c: &mut Criterion) {
    let mut group = c.benchmark_group("Rendering/Viewport");

    for size in [100, 1_000, 5_000] {
        group.bench_with_input(
            BenchmarkId::new("single_page_neighborhood", size),
            &size,
            |b, &size| {
                b.iter_batched(
                    || {
                        let (doc, block_ids) = create_document_with_content(size);
                        let focus_index = size / 2;
                        let focus_block = block_ids[focus_index];
                        let page_key = PageKey::from_name("test-page");
                        let editor_mode = EditorMode::Select {
                            selected_block: Some(focus_block),
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        let mut viewport = Viewport::new(ViewportConfig::default());
                        viewport.set_focus(focus_block);
                        let wrap_cache = WrapCache::new();
                        let format_cache = FormatCache::new();
                        let highlight_cache = SyntaxHighlightCache::new();
                        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
                        link_index.borrow_mut().rebuild_from_document(&doc);
                        (
                            doc,
                            page_key,
                            editor_mode,
                            wrap_cache,
                            format_cache,
                            highlight_cache,
                            viewport,
                            link_index,
                        )
                    },
                    |(
                        doc,
                        page_key,
                        editor_mode,
                        mut wrap_cache,
                        mut format_cache,
                        mut highlight_cache,
                        mut viewport,
                        link_index,
                    )| {
                        let visual_config = VisualConfig::default();
                        let link_index_ref = link_index.borrow();
                        let mut renderer = ViewportRenderer::new(
                            &doc,
                            &editor_mode,
                            &mut wrap_cache,
                            &mut format_cache,
                            &mut highlight_cache,
                            &mut viewport,
                            80,
                            &visual_config,
                            &link_index_ref,
                        );
                        black_box(renderer.build_page_visual_rows(Some(&page_key)));
                    },
                    criterion::BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

fn build_single_block_renderer(
    text: &str,
) -> (
    Document,
    sinota::core::document::PageKey,
    EditorMode,
    WrapCache,
    FormatCache,
    SyntaxHighlightCache,
    Viewport,
    Rc<RefCell<LinkIndex>>,
) {
    let mut document = Document::new();
    let page = document.get_or_create_page("Benchmark Page".to_string());
    let page_key = page.key.clone();
    let block_id = document.create_block_with_text(text);
    document.add_root_block_to_page(&page_key, block_id);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);

    let mut viewport = Viewport::new(ViewportConfig::default());
    viewport.set_focus(block_id);

    (
        document,
        page_key,
        EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        },
        WrapCache::new(),
        FormatCache::new(),
        SyntaxHighlightCache::new(),
        viewport,
        link_index,
    )
}

fn bench_get_or_wrap_block_path(c: &mut Criterion) {
    let mut group = c.benchmark_group("Rendering/GetOrWrapBlockPath");
    let widths = [60usize, 100usize];
    let text = "This benchmark block contains enough Markdown-ish text, [[links]], and unicode like cafe to exercise the real viewport wrapping path.";

    for &wrap_width in &widths {
        group.bench_with_input(
            BenchmarkId::new("cold_cache", wrap_width),
            &wrap_width,
            |b, &wrap_width| {
                b.iter_batched(
                    || build_single_block_renderer(text),
                    |(
                        document,
                        page_key,
                        editor_mode,
                        mut wrap_cache,
                        mut format_cache,
                        mut highlight_cache,
                        mut viewport,
                        link_index,
                    )| {
                        let visual_config = VisualConfig::default();
                        let link_index_ref = link_index.borrow();
                        let mut renderer = ViewportRenderer::new(
                            &document,
                            &editor_mode,
                            &mut wrap_cache,
                            &mut format_cache,
                            &mut highlight_cache,
                            &mut viewport,
                            wrap_width,
                            &visual_config,
                            &link_index_ref,
                        );
                        black_box(renderer.build_page_visual_rows(Some(&page_key)));
                    },
                    criterion::BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new("warm_cache", wrap_width),
            &wrap_width,
            |b, &wrap_width| {
                b.iter_batched(
                    || build_single_block_renderer(text),
                    |(
                        document,
                        page_key,
                        editor_mode,
                        mut wrap_cache,
                        mut format_cache,
                        mut highlight_cache,
                        mut viewport,
                        link_index,
                    )| {
                        let visual_config = VisualConfig::default();
                        {
                            let link_index_ref = link_index.borrow();
                            let mut warm_renderer = ViewportRenderer::new(
                                &document,
                                &editor_mode,
                                &mut wrap_cache,
                                &mut format_cache,
                                &mut highlight_cache,
                                &mut viewport,
                                wrap_width,
                                &visual_config,
                                &link_index_ref,
                            );
                            black_box(warm_renderer.build_page_visual_rows(Some(&page_key)));
                        }

                        let link_index_ref = link_index.borrow();
                        let mut renderer = ViewportRenderer::new(
                            &document,
                            &editor_mode,
                            &mut wrap_cache,
                            &mut format_cache,
                            &mut highlight_cache,
                            &mut viewport,
                            wrap_width,
                            &visual_config,
                            &link_index_ref,
                        );
                        black_box(renderer.build_page_visual_rows(Some(&page_key)));
                    },
                    criterion::BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

/// Compare warm active-pane row preparation with the former two-pane
/// recollection and the incremental inactive-pane prepared-row reuse path.
fn bench_split_view_cursor_row_preparation(c: &mut Criterion) {
    const BLOCK_COUNT: usize = 5_000;
    const PANE_WIDTH: usize = 59;

    let (document, block_ids) = create_document_with_content(BLOCK_COUNT);
    let focus_block = block_ids[BLOCK_COUNT / 2];
    let page_key = PageKey::from_name("test-page");
    let editor_mode = EditorMode::Select {
        selected_block: Some(focus_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let visual_config = VisualConfig::default();
    let link_index = LinkIndex::new();

    let mut single_wrap_cache = WrapCache::new();
    let mut single_format_cache = FormatCache::new();
    let mut single_highlight_cache = SyntaxHighlightCache::new();
    let mut single_viewport = Viewport::new(ViewportConfig::default());
    single_viewport.set_focus(focus_block);
    let mut single_renderer = ViewportRenderer::new(
        &document,
        &editor_mode,
        &mut single_wrap_cache,
        &mut single_format_cache,
        &mut single_highlight_cache,
        &mut single_viewport,
        PANE_WIDTH,
        &visual_config,
        &link_index,
    );
    black_box(single_renderer.build_page_visual_rows(Some(&page_key)));

    let mut split_full_wrap_cache = WrapCache::new();
    let mut split_full_format_cache = FormatCache::new();
    let mut split_full_highlight_cache = SyntaxHighlightCache::new();
    let mut split_full_viewport = Viewport::new(ViewportConfig::default());
    split_full_viewport.set_focus(focus_block);
    let mut split_full_renderer = ViewportRenderer::new(
        &document,
        &editor_mode,
        &mut split_full_wrap_cache,
        &mut split_full_format_cache,
        &mut split_full_highlight_cache,
        &mut split_full_viewport,
        PANE_WIDTH,
        &visual_config,
        &link_index,
    );
    black_box(split_full_renderer.build_page_visual_rows(Some(&page_key)));

    let mut split_incremental_wrap_cache = WrapCache::new();
    let mut split_incremental_format_cache = FormatCache::new();
    let mut split_incremental_highlight_cache = SyntaxHighlightCache::new();
    let mut split_incremental_viewport = Viewport::new(ViewportConfig::default());
    split_incremental_viewport.set_focus(focus_block);
    let mut split_incremental_renderer = ViewportRenderer::new(
        &document,
        &editor_mode,
        &mut split_incremental_wrap_cache,
        &mut split_incremental_format_cache,
        &mut split_incremental_highlight_cache,
        &mut split_incremental_viewport,
        PANE_WIDTH,
        &visual_config,
        &link_index,
    );
    let prepared_inactive_rows =
        black_box(split_incremental_renderer.build_page_visual_rows(Some(&page_key))).0;

    let mut group = c.benchmark_group("Rendering/SplitViewCursorRows");
    group.sample_size(20);
    group.warm_up_time(std::time::Duration::from_secs(1));
    group.bench_function("single_pane_warm", |b| {
        b.iter(|| {
            black_box(single_renderer.build_page_visual_rows(Some(&page_key)));
        });
    });
    group.bench_function("split_full_recollection", |b| {
        b.iter(|| {
            black_box(split_full_renderer.build_page_visual_rows(Some(&page_key)));
            black_box(split_full_renderer.build_page_visual_rows(Some(&page_key)));
        });
    });
    group.bench_function("split_incremental_inactive_reuse", |b| {
        b.iter(|| {
            black_box(split_incremental_renderer.build_page_visual_rows(Some(&page_key)));
            black_box(&prepared_inactive_rows);
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_wrap_cold_cache,
    bench_wrap_warm_cache,
    bench_viewport_rendering,
    bench_get_or_wrap_block_path,
    bench_split_view_cursor_row_preparation
);
criterion_main!(benches);
