use crate::core::document::{Block, BlockId};

/// Find a block in the new blocks that best matches the content of the old block.
///
/// Uses fuzzy matching on the first 50 characters of block content.
/// Returns the BlockId of the best match, or None if no good match is found.
pub(super) fn find_matching_block(
    old_block: &Block,
    new_blocks: &std::collections::HashMap<BlockId, Block>,
) -> Option<BlockId> {
    if old_block.text.is_empty() {
        // Empty block - don't try to match
        return None;
    }

    let mut best_match: Option<(BlockId, usize)> = None;

    for (block_id, block) in new_blocks {
        // Simple matching: count matching characters at the start.
        let matching_chars = old_block.text.matching_prefix_chars(&block.text, 50);

        // Update best match if this is better
        match best_match {
            None => {
                if matching_chars > 0 {
                    best_match = Some((*block_id, matching_chars));
                }
            }
            Some((_, best_count)) => {
                if matching_chars > best_count {
                    best_match = Some((*block_id, matching_chars));
                }
            }
        }
    }

    // Only return a match if we matched at least 10 characters
    // This avoids false positives from very short matches
    best_match.and_then(
        |(block_id, count)| {
            if count >= 10 { Some(block_id) } else { None }
        },
    )
}
