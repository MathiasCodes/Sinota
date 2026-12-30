use super::{Block, BlockId, Document, Page, PageKey};

impl Document {
    fn parent_chain_has_cycle(&self, start_block_id: BlockId) -> bool {
        let mut slow = Some(start_block_id);
        let mut fast = self
            .blocks
            .get(&start_block_id)
            .and_then(|block| block.parent);

        while let (Some(slow_id), Some(fast_id)) = (slow, fast) {
            if slow_id == fast_id {
                return true;
            }

            slow = self.blocks.get(&slow_id).and_then(|block| block.parent);
            fast = self
                .blocks
                .get(&fast_id)
                .and_then(|block| block.parent)
                .and_then(|parent_id| self.blocks.get(&parent_id).and_then(|block| block.parent));
        }

        false
    }

    /// Walk up the parent chain with circular reference detection.
    pub fn walk_parent_chain<F, R>(&self, start_block_id: BlockId, mut visitor: F) -> Option<R>
    where
        F: FnMut(&Block, usize) -> std::ops::ControlFlow<R>,
    {
        use std::ops::ControlFlow;

        crate::core::logging::log_parent_walk_start(&format!("{:?}", start_block_id));

        if self.parent_chain_has_cycle(start_block_id) {
            crate::core::logging::log_data_integrity_error(&format!(
                "Circular parent reference detected at block {:?}",
                start_block_id
            ));
            crate::core::logging::log_parent_walk_end(0, false);
            return None;
        }

        let mut current = start_block_id;
        let mut depth = 0;
        let mut found_root = false;

        let result = loop {
            let block = self.blocks.get(&current);
            if block.is_none() {
                break None;
            }
            let block = block.unwrap();

            match visitor(block, depth) {
                ControlFlow::Continue(()) => {}
                ControlFlow::Break(result) => {
                    break Some(result);
                }
            }

            match block.parent {
                Some(parent) => {
                    current = parent;
                    depth += 1;
                }
                None => {
                    found_root = true;
                    break None;
                }
            }
        };

        crate::core::logging::log_parent_walk_end(depth, found_root);

        result
    }

    /// Number of frontmatter lines at the start of the page.
    pub fn frontmatter_len(&self, page_key: &PageKey) -> usize {
        self.get_page(page_key).map_or(0, |page| {
            page.root_blocks
                .iter()
                .take_while(|id| self.get_block(id).is_some_and(Block::is_property_block))
                .count()
        })
    }

    /// Find the page that contains the given block (by walking to the root block).
    pub fn find_page_of_block(&self, block_id: &BlockId) -> Option<&Page> {
        use std::ops::ControlFlow;

        let root_id = self.walk_parent_chain(*block_id, |block, _depth| {
            if block.parent.is_none() {
                ControlFlow::Break(block.id)
            } else {
                ControlFlow::Continue(())
            }
        })?;

        let page_key = self.root_block_page_index.get(&root_id)?;
        self.pages.get(page_key)
    }
}
