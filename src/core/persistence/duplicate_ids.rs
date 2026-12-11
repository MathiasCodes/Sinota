//! Cross-page duplicate block ID repair (spec 95 §10.3).
//!
//! Block IDs are unique across the workspace. When an incoming page carries a
//! block ID that another page already owns, the incoming block becomes a
//! temporary-ID copy: it gets a new ID and is no longer written as `id::`.

use std::collections::HashMap;

use crate::core::document::{Block, BlockId, BlockIdType, Page, PageKey};
use crate::core::logging::LogLevel;

/// Give every block of `blocks` whose ID is owned by another page a new
/// temporary ID, keeping parent, children and `root_blocks` consistent.
///
/// `owner_of` returns the key of the page that keeps an ID, or `None` when the
/// ID is free. Nothing is marked dirty and nothing is saved.
pub(crate) fn make_cross_page_duplicates_temporary(
    page: &mut Page,
    blocks: &mut HashMap<BlockId, Block>,
    owner_of: impl Fn(&BlockId) -> Option<String>,
) {
    let mut duplicates: Vec<(BlockId, String)> = blocks
        .keys()
        .filter_map(|id| owner_of(id).map(|owner| (*id, owner)))
        .collect();
    duplicates.sort_by_key(|(id, _)| id.as_uuid());

    for (old_id, owner) in duplicates {
        let Some(mut block) = blocks.remove(&old_id) else {
            continue;
        };
        let new_id = BlockId::new();
        block.id = new_id;
        block.id_type = BlockIdType::Temporary;

        for child_id in &block.children {
            if let Some(child) = blocks.get_mut(child_id) {
                child.parent = Some(new_id);
            }
        }
        match block.parent {
            Some(parent_id) => {
                if let Some(parent) = blocks.get_mut(&parent_id) {
                    for child in &mut parent.children {
                        if *child == old_id {
                            *child = new_id;
                        }
                    }
                }
            }
            None => {
                for root in &mut page.root_blocks {
                    if *root == old_id {
                        *root = new_id;
                    }
                }
            }
        }
        blocks.insert(new_id, block);

        crate::log_event!(
            LogLevel::Warn,
            "DUPLICATE_BLOCK_ID",
            "id" => old_id.as_uuid(),
            "kept_by" => owner,
            "copy_on" => page.key.as_str()
        );
    }
}

/// Log duplicates that were repaired inside one file. The page keeps the ID
/// and holds the copy, so its key is logged for both.
pub(crate) fn log_within_file_duplicates(page_key: &PageKey, repaired: &[BlockId]) {
    for id in repaired {
        crate::log_event!(
            LogLevel::Warn,
            "DUPLICATE_BLOCK_ID",
            "id" => id.as_uuid(),
            "kept_by" => page_key.as_str(),
            "copy_on" => page_key.as_str()
        );
    }
}
