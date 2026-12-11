use std::collections::HashMap;

use crate::core::document::{Block, BlockId};

pub(super) fn split_property_and_content_roots(
    root_blocks: &[BlockId],
    blocks: &HashMap<BlockId, &Block>,
) -> (Vec<BlockId>, Vec<BlockId>) {
    let mut property_blocks = Vec::new();
    let mut content_root_blocks = Vec::new();

    for root_id in root_blocks {
        if let Some(block) = blocks.get(root_id) {
            if block.is_property_block() {
                property_blocks.push(*root_id);
            } else {
                content_root_blocks.push(*root_id);
            }
        }
    }

    (property_blocks, content_root_blocks)
}

pub(super) fn frontmatter_lines_from_property_blocks(
    property_blocks: &[BlockId],
    blocks: &HashMap<BlockId, &Block>,
) -> Vec<String> {
    let mut frontmatter_lines = Vec::new();

    for block_id in property_blocks {
        if let Some(block) = blocks.get(block_id) {
            frontmatter_lines.push(block.text.to_string());
        }
    }

    while frontmatter_lines.last().is_some_and(|line| line.is_empty()) {
        frontmatter_lines.pop();
    }

    frontmatter_lines
}

pub(super) fn property_block_ids_from_frontmatter(
    frontmatter_lines: &[String],
    blocks: &mut HashMap<BlockId, Block>,
) -> Vec<BlockId> {
    let mut property_block_ids = Vec::new();

    for line in frontmatter_lines {
        let property_block = Block::new_property(line);
        let block_id = property_block.id;
        blocks.insert(block_id, property_block);
        property_block_ids.push(block_id);
    }

    property_block_ids
}
