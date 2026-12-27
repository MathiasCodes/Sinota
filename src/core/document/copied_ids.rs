//! Former IDs of blocks which became temporary-ID copies (spec 95 §10.3).
//!
//! A copy gets its ID back once the block which kept it has disappeared with
//! its page or with a reloaded file. Single block deletion releases nothing,
//! because Undo can restore that block.

use super::{Block, BlockId, BlockIdType, Document};

impl Document {
    /// Remember the former ID of each block which got a temporary one, as
    /// `(copy, former)`.
    pub(crate) fn record_copied_ids(&mut self, copies: Vec<(BlockId, BlockId)>) {
        self.copied_ids.extend(copies);
    }

    /// Note the IDs of blocks which are about to be removed with their page or
    /// replaced by a reload. Call it before the blocks are removed.
    pub(crate) fn release_block_ids(&mut self, ids: &[BlockId]) {
        for id in ids {
            if self.get_block(id).is_some_and(Block::is_permanent)
                && self.copied_ids.values().any(|former| former == id)
            {
                self.released_ids.insert(*id);
            }
        }
    }

    pub(crate) fn has_released_ids(&self) -> bool {
        !self.released_ids.is_empty()
    }

    /// The released IDs which no block holds any more, each with its copies
    /// which have not received a permanent ID meanwhile.
    pub(crate) fn take_returnable_ids(&mut self) -> Vec<(BlockId, Vec<BlockId>)> {
        let mut released: Vec<BlockId> = self.released_ids.drain().collect();
        released.sort_by_key(BlockId::as_uuid);
        released
            .into_iter()
            .filter(|former| !self.blocks.contains_key(former))
            .map(|former| {
                let copies = self
                    .copied_ids
                    .iter()
                    .filter(|(copy, id)| {
                        **id == former && self.blocks.get(copy).is_some_and(|b| !b.is_permanent())
                    })
                    .map(|(copy, _)| *copy)
                    .collect();
                (former, copies)
            })
            .collect()
    }

    /// Make `former` the permanent ID of the block `copy`, keeping parent,
    /// children and `root_blocks` consistent. Fails if `former` is in use.
    pub(crate) fn give_back_block_id(&mut self, copy: BlockId, former: BlockId) -> bool {
        if self.blocks.contains_key(&former) {
            return false;
        }
        let Some(mut block) = self.blocks.remove(&copy) else {
            return false;
        };
        block.id = former;
        block.id_type = BlockIdType::Permanent;

        for child_id in &block.children {
            if let Some(child) = self.blocks.get_mut(child_id) {
                child.parent = Some(former);
            }
        }
        if let Some(parent) = block.parent.and_then(|id| self.blocks.get_mut(&id)) {
            for child in &mut parent.children {
                if *child == copy {
                    *child = former;
                }
            }
        } else if let Some(page_key) = self.root_block_page_index.remove(&copy) {
            if let Some(page) = self.pages.get_mut(&page_key) {
                for root in &mut page.root_blocks {
                    if *root == copy {
                        *root = former;
                    }
                }
            }
            self.root_block_page_index.insert(former, page_key);
        }

        self.blocks.insert(former, block);
        self.permanent_block_ids.insert(former);
        self.copied_ids.remove(&copy);
        self.bump_workspace_generation();
        true
    }
}
