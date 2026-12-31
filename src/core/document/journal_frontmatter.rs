//! Journal pages do not display their frontmatter. Cursor and selection must
//! never reach these lines, so navigation works on the displayed root blocks.

use super::{Block, BlockId, Document, Page, PageKey};

impl Document {
    /// Root blocks of `page` that views display: all of them, except the
    /// leading frontmatter lines of a journal page.
    pub fn displayed_root_blocks<'a>(&self, page: &'a Page) -> &'a [BlockId] {
        &page.root_blocks[self.hidden_root_count(page)..]
    }

    /// Number of leading root blocks of `page` that views do not display.
    pub fn hidden_root_count(&self, page: &Page) -> usize {
        if !page.key.is_journal() {
            return 0;
        }
        page.root_blocks
            .iter()
            .take_while(|id| self.get_block(id).is_some_and(Block::is_property_block))
            .count()
    }

    /// Whether `block_id` is a frontmatter line of a journal page.
    pub fn is_hidden_frontmatter(&self, block_id: &BlockId) -> bool {
        self.get_block(block_id)
            .is_some_and(Block::is_property_block)
            && self
                .find_page_of_block(block_id)
                .is_some_and(|page| page.key.is_journal())
    }

    /// Block on which a lost cursor or selection lands: the first displayed
    /// root block which is no property line, else the first displayed one.
    /// `None` if the page is missing or has no such block.
    pub fn first_content_block(&self, page_key: &PageKey) -> Option<BlockId> {
        let displayed = self.displayed_root_blocks(self.get_page(page_key)?);
        displayed
            .iter()
            .find(|id| {
                self.get_block(id)
                    .is_some_and(|block| !block.is_property_block())
            })
            .or_else(|| displayed.first())
            .copied()
    }

    /// First displayed root block of a page, appending an empty one when there
    /// is none. The flag tells whether the block was created.
    pub fn ensure_displayed_root_block(&mut self, page_key: &PageKey) -> Option<(BlockId, bool)> {
        let page = self.get_page(page_key)?;
        if let Some(&first) = self.displayed_root_blocks(page).first() {
            return Some((first, false));
        }
        let block_id = self.create_block();
        self.add_root_block_to_page(page_key, block_id)
            .then_some((block_id, true))
    }
}
