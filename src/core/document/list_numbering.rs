//! Lists of the document and whether they are numbered
//! (`spec/194-numbered-lists.md` §2 and §3).

use super::{Block, BlockId, Document, PageKey};
use crate::core::format::{effective_numbering_line, list_property_line};

/// Owner of a list: a block owns its children, a page its root content blocks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListOwner {
    Block(BlockId),
    Page(PageKey),
}

impl Document {
    /// Owner of the list containing `block_id`. Frontmatter lines belong to
    /// no list.
    pub fn list_owner_of(&self, block_id: &BlockId) -> Option<ListOwner> {
        let block = self.get_block(block_id)?;
        if block.is_property_block() {
            return None;
        }
        match block.parent {
            Some(parent) => Some(ListOwner::Block(parent)),
            None => self
                .find_page_of_block(block_id)
                .map(|page| ListOwner::Page(page.key.clone())),
        }
    }

    /// Frontmatter block that numbers the root blocks of a page: the last
    /// `list::` line, if its value is `numbered`.
    pub fn page_numbering_block(&self, page_key: &PageKey) -> Option<BlockId> {
        self.get_page(page_key)?
            .root_blocks
            .iter()
            .map_while(|id| self.get_block(id).filter(|block| block.is_property_block()))
            .filter_map(|block| {
                list_property_line(&block.text_content()).map(|numbered| (block.id, numbered))
            })
            .last()
            .and_then(|(id, numbered)| numbered.then_some(id))
    }

    /// Items of the list of `owner` in document order, if it is numbered.
    pub fn numbered_list_items(&self, owner: &ListOwner) -> Option<&[BlockId]> {
        match owner {
            ListOwner::Block(id) => {
                let block: &Block = self.get_block(id)?;
                effective_numbering_line(&block.text_content())?;
                Some(&block.children)
            }
            ListOwner::Page(key) => {
                self.page_numbering_block(key)?;
                let roots = &self.get_page(key)?.root_blocks;
                let frontmatter = roots
                    .iter()
                    .take_while(|id| self.get_block(id).is_some_and(Block::is_property_block))
                    .count();
                Some(&roots[frontmatter..])
            }
        }
    }
}
