//! Cross-page duplicate block ID repair (spec 95 §10.3).
//!
//! Block IDs are unique across the workspace. When an incoming page carries a
//! block ID that another page already owns, the incoming block becomes a
//! temporary-ID copy: it gets a new ID and is no longer written as `id::`. It
//! gets the ID back once the block which kept it has disappeared.

use std::collections::HashMap;
use std::path::Path;

use crate::core::config::PersistenceConfig;
use crate::core::document::{Block, BlockId, BlockIdType, Document, Page, PageKey};
use crate::core::logging::LogLevel;

use super::PageFile;

/// Give every block of `blocks` whose ID is owned by another page a new
/// temporary ID, keeping parent, children and `root_blocks` consistent.
///
/// `owner_of` returns the key of the page that keeps an ID, or `None` when the
/// ID is free. Nothing is marked dirty and nothing is saved.
///
/// Returns `(copy, former)` for each changed block, to be recorded with
/// [`Document::record_copied_ids`].
#[must_use]
pub(crate) fn make_cross_page_duplicates_temporary(
    page: &mut Page,
    blocks: &mut HashMap<BlockId, Block>,
    owner_of: impl Fn(&BlockId) -> Option<String>,
) -> Vec<(BlockId, BlockId)> {
    let mut copies = Vec::new();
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
        copies.push((new_id, old_id));

        crate::log_event!(
            LogLevel::Warn,
            "DUPLICATE_BLOCK_ID",
            "id" => old_id.as_uuid(),
            "kept_by" => owner,
            "copy_on" => page.key.as_str()
        );
    }
    copies
}

/// A block which has got its former ID back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReturnedId {
    pub(crate) copy: BlockId,
    pub(crate) former: BlockId,
    pub(crate) page_key: PageKey,
}

/// Give each released ID to the first of its copies in the load order (spec 95
/// §10.3). A page whose file no longer holds the `id::` line becomes dirty.
pub(crate) fn return_released_block_ids(
    document: &mut Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> Vec<ReturnedId> {
    let mut returned = Vec::new();
    for (former, copies) in document.take_returnable_ids() {
        let first = copies
            .into_iter()
            .filter_map(|copy| {
                let page = document.find_page_of_block(&copy)?;
                let order = super::load::page_load_order(page, workspace_dir, config);
                Some((order, copy, page.key.clone()))
            })
            .min_by(|a, b| super::load::compare_load_order(&a.0, &b.0));
        let Some((_, copy, page_key)) = first else {
            continue;
        };
        if !document.give_back_block_id(copy, former) {
            continue;
        }
        if file_lacks_id(document, &page_key, former, workspace_dir, config) {
            document.mark_page_dirty(&page_key);
        }
        crate::log_event!(
            LogLevel::Info,
            "BLOCK_ID_RETURNED",
            "id" => former.as_uuid(),
            "page" => page_key.as_str()
        );
        returned.push(ReturnedId {
            copy,
            former,
            page_key,
        });
    }
    returned
}

/// Whether the page file was written without the `id::` line of `id`. A missing
/// file and one changed outside are left to the file handling.
fn file_lacks_id(
    document: &Document,
    page_key: &PageKey,
    id: BlockId,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> bool {
    let Some(page) = document.get_page(page_key) else {
        return false;
    };
    // What a disconnected drive holds is unknown: the line is written again.
    if super::disconnected_folder(document, page, workspace_dir, config).is_some() {
        return true;
    }
    let Ok(path) = super::page_file_path_for_page(page, workspace_dir, config, false) else {
        return false;
    };
    match super::read_external_modification(page, &path) {
        Ok(true) => false,
        Ok(false) => PageFile::load_from_file(&path)
            .map_or(true, |file| !file.permanent_block_ids.contains(&id)),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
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
