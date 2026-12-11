use std::collections::HashMap;

use crate::core::document::{Block, BlockId, BlockIdType, Page};
use crate::core::markdown::parser::ParsedBlock;

/// Convert a Block hierarchy to ParsedBlock hierarchy for Markdown serialization.
pub(super) fn block_to_parsed_block(
    block: &Block,
    blocks: &HashMap<BlockId, &Block>,
) -> ParsedBlock {
    let mut parsed = ParsedBlock {
        id: block.id.as_uuid(),
        text: block.text_content(),
        indent_level: 0,
        properties: HashMap::new(),
        line_number: 0,
        children: Vec::new(),
        is_property: block.is_property_block(),
    };

    if block.is_permanent() {
        parsed
            .properties
            .insert("id".to_string(), block.id.as_uuid().to_string());
    }
    if block.collapsed {
        parsed
            .properties
            .insert("collapsed".to_string(), "true".to_string());
    }

    for child_id in &block.children {
        if let Some(child_block) = blocks.get(child_id) {
            parsed
                .children
                .push(block_to_parsed_block(child_block, blocks));
        }
    }

    parsed
}

/// Convert a Page and its blocks to ParsedBlock hierarchy for Markdown serialization.
pub(super) fn page_to_parsed_blocks(
    page: &Page,
    blocks: &HashMap<BlockId, &Block>,
) -> Vec<ParsedBlock> {
    let mut root_blocks = Vec::new();

    for root_id in &page.root_blocks {
        if let Some(root_block) = blocks.get(root_id) {
            root_blocks.push(block_to_parsed_block(root_block, blocks));
        }
    }

    root_blocks
}

/// Convert ParsedBlock hierarchy to Block collection.
///
/// Returns `(blocks_map, root_block_ids)`.
pub(super) fn parsed_blocks_to_blocks(
    parsed_blocks: &[ParsedBlock],
    parent_id: Option<BlockId>,
) -> (HashMap<BlockId, Block>, Vec<BlockId>) {
    let mut blocks = HashMap::new();
    let mut root_ids = Vec::new();

    for parsed in parsed_blocks {
        let (block_id, id_type) = if let Some(id_str) = parsed.properties.get("id") {
            if let Some(permanent_id) = BlockId::from_str(id_str) {
                (permanent_id, BlockIdType::Permanent)
            } else {
                (BlockId::from_uuid(parsed.id), BlockIdType::Temporary)
            }
        } else {
            (BlockId::from_uuid(parsed.id), BlockIdType::Temporary)
        };

        root_ids.push(block_id);

        let mut block = Block::with_id_text_and_type(block_id, &parsed.text, id_type);
        if let Some(collapsed_value) = parsed.properties.get("collapsed") {
            block.collapsed = collapsed_value == "true";
        }
        block.parent = parent_id;

        let (child_blocks, child_ids) = parsed_blocks_to_blocks(&parsed.children, Some(block_id));
        block.children = child_ids;

        blocks.insert(block_id, block);
        blocks.extend(child_blocks);
    }

    (blocks, root_ids)
}
