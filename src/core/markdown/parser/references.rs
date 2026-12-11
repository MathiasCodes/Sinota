use std::collections::{HashMap, HashSet};

use super::ParsedBlock;
use uuid::Uuid;

/// Build a map of all blocks by their UUID.
pub(super) fn build_block_map(blocks: &[ParsedBlock]) -> HashMap<Uuid, &ParsedBlock> {
    let mut map = HashMap::new();
    build_block_map_recursive(blocks, &mut map);
    map
}

fn build_block_map_recursive<'a>(
    blocks: &'a [ParsedBlock],
    map: &mut HashMap<Uuid, &'a ParsedBlock>,
) {
    for block in blocks {
        map.insert(block.id, block);
        build_block_map_recursive(&block.children, map);
    }
}

/// Extract all block references from a ParsedBlock tree.
pub(super) fn extract_block_references(blocks: &[ParsedBlock]) -> HashSet<String> {
    let mut references = HashSet::new();
    extract_block_references_recursive(blocks, &mut references);
    references
}

fn extract_block_references_recursive(blocks: &[ParsedBlock], references: &mut HashSet<String>) {
    for block in blocks {
        let block_refs = parse_block_refs_from_text(&block.text);
        references.extend(block_refs);
        extract_block_references_recursive(&block.children, references);
    }
}

/// Parse block references from text.
pub(super) fn parse_block_refs_from_text(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i + 1 < len {
        if bytes[i] == b'('
            && bytes[i + 1] == b'('
            && let Some(rel_end) = text[i + 2..].find("))")
        {
            let end = i + 2 + rel_end;
            let content = &text[i + 2..end];
            result.push(content.to_string());
            i = end + 2;
            continue;
        }
        i += 1;
    }

    result
}
