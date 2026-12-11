# Sinota Performance Benchmarks

This directory contains Criterion-based benchmarks for measuring and tracking Sinota's performance.

## Running Benchmarks

All benchmarks require the `perf` feature flag:

```bash
# Run all benchmarks
cargo bench --features perf

# Run a specific benchmark suite
cargo bench --bench cache_invalidation --features perf
cargo bench --bench undo_redo --features perf
cargo bench --bench rendering_pipeline --features perf
cargo bench --bench core_editing --features perf
cargo bench --bench wrap_nav --features perf
cargo bench --bench journal_stream --features perf
cargo bench --bench markdown_perf --features perf
cargo bench --bench autosave_pipeline --features perf

# Run benchmarks in test mode (quick validation)
cargo bench --bench cache_invalidation --features perf -- --test
```

## Benchmark Suites

### cache_invalidation.rs
**Purpose:** Measure cache invalidation performance for WrapCache

**Benchmarks:**
- `CacheInvalidation/Individual` - Individual block invalidations (100, 1000, 10000 blocks)
- `CacheInvalidation/Batch` - Batch cache clearing (100, 1000, 10000 blocks)
- `CacheInvalidation/Lookup` - Cache lookup performance with warm cache (100, 1000, 10000 blocks)

**Related to:** OPT-5 (Cache Manager Abstraction)

### undo_redo.rs
**Purpose:** Measure undo/redo system performance with delta-based transactions

**Benchmarks:**
- `UndoRedo/Sequence` - Sequential undo/redo operations (10, 50, 100, 500 transactions)
- `UndoRedo/LargeBlocks` - Undo with large text blocks (1k, 5k, 10k, 50k chars)
- `UndoRedo/Structural` - Undo/redo with structural changes (10, 50, 100 operations)
- `UndoRedo/StackGrowth` - Memory usage of undo stack (100, 500, 1000 transactions)

**Related to:** OPT-6 (Delta-based Undo/Redo)

### rendering_pipeline.rs
**Purpose:** Measure rendering pipeline performance and cache hit rates

**Benchmarks:**
- `Rendering/WrapColdCache` - Wrap cache with cold cache (10, 50, 100, 500 blocks)
- `Rendering/WrapWarmCache` - Wrap cache with warm cache (10, 50, 100, 500 blocks)
- `Rendering/Viewport` - Viewport rendering simulation (10, 50, 100, 500 blocks)

**Related to:** OPT-7 (Rendering Pipeline Optimization)

### core_editing.rs
**Purpose:** Core editing operations performance

**Benchmarks:**
- `InsertText` - Text insertion (100 chars, 5k chars, 50k chars)
- `SplitBlock` - Block splitting (5k chars, 50k chars)
- `Undo_InsertText` - Undo text insertion
- `Undo_SplitBlock` - Undo block split
- `GraphemeStepping` - Unicode grapheme stepping (ASCII, emoji, CJK, mixed)

### wrap_nav.rs
**Purpose:** Text wrapping and navigation performance

**Benchmarks:**
- Wrapping performance for different text sizes
- Navigation within wrapped text

### journal_stream.rs
**Purpose:** Journal stream operations performance

**Benchmarks:**
- Journal page creation and navigation
- Stream filtering and sorting

### markdown_perf.rs
**Purpose:** Markdown parsing and rendering performance

**Benchmarks:**
- Markdown parsing
- Inline formatting
- Link resolution

### autosave_pipeline.rs
**Purpose:** Measure autosave scheduling and persistence write costs

**Benchmarks:**
- `autosave_pipeline/prepare_request` - Main-thread autosave snapshot preparation
- `autosave_pipeline/write_prepared_pages` - Background worker write path for prepared pages
- `autosave_pipeline/save_dirty_pages_sync` - Synchronous dirty-page save baseline

## Interpreting Results

Criterion generates detailed reports in `target/criterion/`:
- HTML reports with graphs and statistics
- Comparison with previous runs
- Statistical analysis of performance changes

Key metrics:
- **Time:** Mean execution time with confidence intervals
- **Throughput:** Operations per second
- **Change:** Performance change compared to baseline

## Performance Targets

Based on OPT-11 (Code Optimization & Refactoring):

- **Cache hit rate:** >90% for typical editing workflows
- **Undo/redo:** <10ms for typical operations
- **Rendering:** <16ms for viewport updates (60 FPS target)
- **Text insertion:** <1ms for typical edits

## Adding New Benchmarks

1. Create a new `.rs` file in `benches/`
2. Add benchmark entry to `Cargo.toml`:
   ```toml
   [[bench]]
   name = "your_benchmark"
   harness = false
   ```
3. Use Criterion's benchmark structure:
   ```rust
   use criterion::{criterion_group, criterion_main, Criterion};
   
   fn bench_something(c: &mut Criterion) {
       c.bench_function("name", |b| b.iter(|| {
           // benchmark code
       }));
   }
   
   criterion_group!(benches, bench_something);
   criterion_main!(benches);
   ```

## Notes

- Benchmarks use `black_box()` to prevent compiler optimizations
- Use `iter_batched()` for setup/teardown separation
- Group related benchmarks with `benchmark_group()`
- Use parameterized benchmarks for testing different sizes
