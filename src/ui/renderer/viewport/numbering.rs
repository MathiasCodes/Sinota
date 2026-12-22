//! Block prefixes of numbered lists (`spec/194-numbered-lists.md` §4).
//!
//! A renderer borrows the document for one render pass, so each list is
//! examined once per pass and its positions are kept.

use std::collections::HashMap;
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

use crate::core::document::{Block, BlockId, ListOwner};
use crate::core::format::{number_marker_width, number_prefix_width};
use crate::ui::renderer::BlockPrefix;

use super::ViewportRenderer;

/// 1-based positions of the items of one numbered list.
pub(super) type ListPositions = Rc<HashMap<BlockId, usize>>;

impl<'a> ViewportRenderer<'a> {
    /// Position of `block_id` and length of its list, if the list is numbered.
    fn list_number(&self, block_id: &BlockId) -> Option<(usize, usize)> {
        let owner = self.document.list_owner_of(block_id)?;
        let positions = self.list_positions(owner)?;
        positions
            .get(block_id)
            .map(|position| (*position, positions.len()))
    }

    fn list_positions(&self, owner: ListOwner) -> Option<ListPositions> {
        self.numbered_lists
            .borrow_mut()
            .entry(owner)
            .or_insert_with_key(|owner| {
                let items = self.document.numbered_list_items(owner)?;
                Some(Rc::new(items.iter().copied().zip(1..).collect()))
            })
            .clone()
    }

    /// Prefix carried by every visual row of `block`. Cockpit task rows keep
    /// their bullet (§4.4).
    pub(super) fn block_prefix(&self, block: &Block) -> BlockPrefix {
        match self.list_number(&block.id) {
            Some((position, count)) if !self.text_variant.is_task_cockpit() => {
                BlockPrefix::numbered(position, count, block.collapsed, self.config)
            }
            _ => self.bullet_prefix(block),
        }
    }

    /// The bullet of `block`, whether or not its list is numbered.
    fn bullet_prefix(&self, block: &Block) -> BlockPrefix {
        BlockPrefix::for_block(block.collapsed, self.config)
    }

    /// [`Self::block_prefix`] for a block known by its id.
    pub(super) fn block_prefix_of(&self, block_id: &BlockId) -> BlockPrefix {
        self.document.get_block(block_id).map_or_else(
            || BlockPrefix::for_block(false, self.config),
            |block| self.block_prefix(block),
        )
    }

    /// [`Self::bullet_prefix`] for a block known by its id.
    pub(super) fn bullet_prefix_of(&self, block_id: &BlockId) -> BlockPrefix {
        self.document.get_block(block_id).map_or_else(
            || BlockPrefix::for_block(false, self.config),
            |block| self.bullet_prefix(block),
        )
    }

    /// Columns by which the number of `block_id` narrows its text (§4.2).
    ///
    /// Cockpit task and child rows are wrapped to the width left beside their
    /// painted prefix, so nothing more is taken from them.
    pub(super) fn list_text_inset(&self, block_id: &BlockId) -> usize {
        if self.text_variant.is_task_cockpit() || self.plain_callouts {
            return 0;
        }
        self.list_number(block_id).map_or(0, |(_, count)| {
            number_prefix_width(count, number_marker_width(&self.config.collapsed_bullet))
                .saturating_sub(UnicodeWidthStr::width(self.config.standard_bullet.as_str()))
        })
    }

    /// Width left for the text of `block_id` beside its prefix.
    pub(super) fn block_text_width(&self, block_id: &BlockId) -> usize {
        self.wrap_width
            .saturating_sub(self.list_text_inset(block_id))
            .max(1)
    }
}
