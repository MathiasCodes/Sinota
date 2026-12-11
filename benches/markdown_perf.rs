// Markdown persistence performance benchmarks
//
// Benchmarks for Markdown parsing and serialization performance.
// Target: Parse and serialize 1000-block files in <50ms each.
//
// Run with: cargo bench --bench markdown_perf

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use sinota::core::document::{Block, Page};
use sinota::core::markdown::parse_markdown_file;
use sinota::core::markdown::parser::ParsedBlock;
use sinota::core::markdown::serializer::serialize_to_markdown;
use sinota::core::persistence::PageFile;
use std::collections::HashMap;

/// Generate a large Markdown file with the specified number of blocks
fn generate_large_markdown(block_count: usize) -> String {
    let mut lines = Vec::new();

    // Create a hierarchy: 10 root blocks, each with (block_count/10 - 1) children
    let roots = 10;
    let children_per_root = (block_count / roots).saturating_sub(1);

    for root_idx in 0..roots {
        // Root block
        lines.push(format!("- Root block {}", root_idx + 1));

        // Children
        for child_idx in 0..children_per_root {
            lines.push(format!(
                "\t- Child block {}.{}",
                root_idx + 1,
                child_idx + 1
            ));
        }
    }

    lines.join("\n") + "\n"
}

/// Generate a large block hierarchy for serialization
fn generate_large_block_hierarchy(block_count: usize) -> Vec<ParsedBlock> {
    let mut blocks = Vec::new();

    // Create a hierarchy: 10 root blocks, each with (block_count/10 - 1) children
    let roots = 10;
    let children_per_root = (block_count / roots).saturating_sub(1);

    for root_idx in 0..roots {
        // Root block
        let mut root = ParsedBlock::new(format!("Root block {}", root_idx + 1), 0, root_idx + 1);

        // Children
        for child_idx in 0..children_per_root {
            let child = ParsedBlock::new(
                format!("Child block {}.{}", root_idx + 1, child_idx + 1),
                1,
                root_idx * children_per_root + child_idx + roots + 1,
            );
            root.children.push(child);
        }

        blocks.push(root);
    }

    blocks
}

/// Benchmark parsing a 1000-block Markdown file
fn bench_parse_1000_blocks(c: &mut Criterion) {
    let markdown = generate_large_markdown(1000);

    c.bench_function("parse_1000_blocks", |b| {
        b.iter(|| {
            let result = parse_markdown_file(black_box(&markdown));
            black_box(result);
        });
    });
}

/// Benchmark serializing a 1000-block document
fn bench_serialize_1000_blocks(c: &mut Criterion) {
    let blocks = generate_large_block_hierarchy(1000);

    c.bench_function("serialize_1000_blocks", |b| {
        b.iter(|| {
            let markdown = serialize_to_markdown(black_box(&blocks));
            black_box(markdown);
        });
    });
}

/// Benchmark full round-trip: parse -> serialize -> parse
fn bench_roundtrip_1000_blocks(c: &mut Criterion) {
    let markdown = generate_large_markdown(1000);

    c.bench_function("roundtrip_1000_blocks", |b| {
        b.iter(|| {
            // Parse
            let result = parse_markdown_file(black_box(&markdown));

            // Serialize
            let serialized = serialize_to_markdown(&result.blocks);

            // Parse again
            let result2 = parse_markdown_file(&serialized);

            black_box(result2);
        });
    });
}

/// Benchmark PageFile save/load cycle with 1000 blocks
fn bench_pagefile_save_load_1000_blocks(c: &mut Criterion) {
    use std::fs;

    // Create temp directory
    let temp_dir = std::env::temp_dir().join("sinota_bench_markdown");
    fs::create_dir_all(&temp_dir).unwrap();
    let file_path = temp_dir.join("bench_page.md");

    // Create a page with 1000 blocks
    let mut page = Page::new("Benchmark Page".to_string());
    let mut all_blocks = Vec::new();
    let mut blocks_map = HashMap::new();

    // Create 10 root blocks, each with 99 children
    for root_idx in 0..10 {
        let root = Block::with_text(&format!("Root block {}", root_idx + 1));
        page.root_blocks.push(root.id);

        let mut root_with_children = root.clone();

        for child_idx in 0..99 {
            let child =
                Block::with_text(&format!("Child block {}.{}", root_idx + 1, child_idx + 1));
            root_with_children.children.push(child.id);
            all_blocks.push(child);
        }

        all_blocks.push(root_with_children);
    }

    for block in &all_blocks {
        blocks_map.insert(block.id, block);
    }

    c.bench_function("pagefile_save_load_1000_blocks", |b| {
        b.iter(|| {
            // Save
            let page_file = PageFile::from_page(&page, &blocks_map);
            page_file.save_to_file(&file_path).unwrap();

            // Load
            let loaded = PageFile::load_from_file(&file_path).unwrap();
            black_box(loaded);
        });
    });

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

criterion_group!(
    benches,
    bench_parse_1000_blocks,
    bench_serialize_1000_blocks,
    bench_roundtrip_1000_blocks,
    bench_pagefile_save_load_1000_blocks
);
criterion_main!(benches);
