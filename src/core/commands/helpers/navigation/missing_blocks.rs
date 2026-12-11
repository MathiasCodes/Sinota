//! Lookups for navigation that log block IDs missing from the document.
//!
//! Navigation never returns a missing block: list entries that are missing
//! from the document are skipped and logged as `NAVIGATION_ERROR` entries
//! (spec 11 §4.1, §5 AC2).

use std::collections::HashSet;

use crate::core::commands::CommandExecutor;
use crate::core::document::{Block, BlockId, Page};
use crate::core::logging::log_navigation_error;

/// Action logged when the lookup ends navigation without a target.
pub(super) const NO_TARGET: &str = "no_target";
/// Action logged when navigation skips a missing block in a list.
pub(super) const SKIPPED: &str = "skipped";

impl CommandExecutor {
    /// Look up a block referenced during navigation; log it when missing.
    pub(super) fn nav_block(
        &self,
        block_id: BlockId,
        context: &str,
        action: &str,
    ) -> Option<&Block> {
        let block = self.document.get_block(&block_id);
        if block.is_none() {
            log_navigation_error(block_id, context, action);
        }
        block
    }

    /// First block of `ids` that exists in the document. Missing entries are
    /// logged with action `skipped` and passed over.
    pub(super) fn first_existing_block(
        &self,
        ids: impl IntoIterator<Item = BlockId>,
        context: &str,
    ) -> Option<BlockId> {
        ids.into_iter()
            .find(|&id| self.nav_block(id, context, SKIPPED).is_some())
    }

    /// Log a block that exists but is not listed where its parent or page
    /// says it should be.
    pub(super) fn log_unlisted_block(&self, block_id: BlockId, context: &str) {
        log_navigation_error(block_id, context, NO_TARGET);
    }

    /// Find the page of `block_id`; when there is none, log the block or the
    /// first ancestor that is missing from the document.
    ///
    /// A block whose parent chain is complete but ends outside any page is not
    /// an error and is not logged.
    pub(super) fn nav_page_of_block(&self, block_id: BlockId, function: &str) -> Option<&Page> {
        let page = self.document.find_page_of_block(&block_id);
        if page.is_none() {
            self.log_missing_in_parent_chain(block_id, function);
        }
        page
    }

    fn log_missing_in_parent_chain(&self, block_id: BlockId, function: &str) {
        let mut current = block_id;
        let mut relation = "current";
        let mut visited = HashSet::new();
        while visited.insert(current) {
            let Some(block) = self.document.get_block(&current) else {
                log_navigation_error(current, &format!("{function}.{relation}"), NO_TARGET);
                return;
            };
            let Some(parent_id) = block.parent else {
                return;
            };
            current = parent_id;
            relation = "parent";
        }
    }
}
