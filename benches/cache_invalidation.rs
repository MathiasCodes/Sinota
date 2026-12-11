// Cache invalidation performance benchmarks
//
// Benchmarks for cache invalidation strategies: individual vs batch invalidation
//
// Run with: cargo bench --features perf

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use sinota::core::document::{BlockId, Document};
use sinota::render::wrap::{RenderMode, WrapCache, WrappedBlock};

/// Create a document with N blocks
fn create_document_with_blocks(count: usize) -> (Document, Vec<BlockId>) {
    let mut doc = Document::new();
    let page_key = doc.get_or_create_page("test-page".to_string()).key.clone();
    let mut block_ids = Vec::with_capacity(count);

    for i in 0..count {
        let block_id = doc.create_block_with_text(&format!("Block {}", i));
        doc.add_root_block_to_page(&page_key, block_id);
        block_ids.push(block_id);
    }

    (doc, block_ids)
}

/// Benchmark individual cache invalidations (WrapCache)
fn bench_individual_invalidation(c: &mut Criterion) {
    let mut group = c.benchmark_group("CacheInvalidation/Individual");

    for size in [100, 1000, 10000] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let (_doc, block_ids) = create_document_with_blocks(size);
                    let cache = WrapCache::new();
                    (cache, block_ids)
                },
                |(mut cache, block_ids)| {
                    // Invalidate each block individually
                    for block_id in block_ids {
                        cache.invalidate_block(black_box(block_id));
                    }
                },
                criterion::BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

/// Benchmark batch cache invalidation (clear all)
fn bench_batch_invalidation(c: &mut Criterion) {
    let mut group = c.benchmark_group("CacheInvalidation/Batch");

    for size in [100, 1000, 10000] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let (doc, block_ids) = create_document_with_blocks(size);
                    let mut cache = WrapCache::new();
                    // Pre-populate cache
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
                    cache
                },
                |mut cache| {
                    // Clear entire cache at once
                    cache.clear();
                },
                criterion::BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

/// Benchmark cache lookup performance (cold vs warm)
fn bench_cache_lookup(c: &mut Criterion) {
    let mut group = c.benchmark_group("CacheInvalidation/Lookup");

    for size in [100, 1000, 10000] {
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let (doc, block_ids) = create_document_with_blocks(size);
                    let mut cache = WrapCache::new();
                    // Pre-populate cache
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
                    (cache, block_ids, doc)
                },
                |(cache, block_ids, doc)| {
                    // Lookup all blocks (should be cache hits)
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
                },
                criterion::BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_individual_invalidation,
    bench_batch_invalidation,
    bench_cache_lookup
);
criterion_main!(benches);
