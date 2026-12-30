//! Pasting on a frontmatter line (`spec/70-clipboard-integration.md` §5.2):
//! the new blocks become root blocks behind the last frontmatter line.

use crate::core::commands::executor::CommandExecutor;
use crate::core::commands::{Command, CommandResult, EditorMode, InvalidationSet};
use crate::core::document::{BlockId, PageKey};
use crate::core::markdown::parse_markdown_file;
use crate::core::markdown::parser::ParsedBlock;

impl CommandExecutor {
    /// The page of `block_id` if it is a frontmatter line.
    pub(super) fn frontmatter_page_of(&self, block_id: BlockId) -> Option<PageKey> {
        let block = self.document.get_block(&block_id)?;
        if !block.is_property_block() || block.parent.is_some() {
            return None;
        }
        self.document
            .find_page_of_block(&block_id)
            .map(|page| page.key.clone())
    }

    pub(super) fn create_block_trees_from_parsed(
        &mut self,
        blocks: &[ParsedBlock],
        inserted: &mut Vec<BlockId>,
    ) -> Vec<BlockId> {
        blocks
            .iter()
            .map(|parsed| self.create_block_tree_from_parsed(parsed, inserted))
            .collect()
    }

    /// Make `roots` root blocks of the page, directly behind its frontmatter.
    pub(super) fn insert_behind_frontmatter(
        &mut self,
        page_key: &PageKey,
        roots: &[BlockId],
    ) -> Result<(), CommandResult> {
        let start = self.document.frontmatter_len(page_key);
        for (offset, &root_id) in roots.iter().enumerate() {
            if !self
                .document
                .insert_root_block_at(page_key, start + offset, root_id)
            {
                return Err(CommandResult::failure());
            }
        }
        Ok(())
    }

    /// Select-mode paste next to the frontmatter line(s). `replaced` are the
    /// roots of the empty line or selection which the new blocks replace.
    pub(super) fn paste_blocks_behind_frontmatter(
        &mut self,
        page_key: &PageKey,
        replaced: &[BlockId],
        text: &str,
    ) -> CommandResult {
        let parsed = Self::clipboard_text_is_blocks(text).then(|| parse_markdown_file(text).blocks);
        if parsed.as_ref().is_some_and(Vec::is_empty) {
            return CommandResult::success(InvalidationSet::new());
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let mut inserted_blocks = Vec::new();
        let roots = match parsed {
            Some(blocks) => self.create_block_trees_from_parsed(&blocks, &mut inserted_blocks),
            None => {
                let block_id = self.document.create_block_with_text(text);
                inserted_blocks.push(block_id);
                vec![block_id]
            }
        };

        let mut invalidations = InvalidationSet::new();
        for &root_id in replaced {
            let mut to_delete = Vec::new();
            self.collect_subtree(root_id, &mut to_delete);
            for &block_id in to_delete.iter().rev() {
                self.remove_block_from_document(block_id);
                self.wrap_cache.invalidate_block(block_id);
                invalidations.add_block(block_id);
            }
        }

        if let Err(result) = self.insert_behind_frontmatter(page_key, &roots) {
            return result;
        }
        if !replaced.is_empty() {
            self.editor_mode = EditorMode::Select {
                selected_block: roots.first().copied(),
                multi_block_selection: None,
                table_row_selection: None,
            };
        }

        for &block_id in &inserted_blocks {
            self.wrap_cache.invalidate_block(block_id);
            invalidations.add_block(block_id);
        }
        invalidations.add_viewport();

        self.record_transaction(Command::PasteBlocksFromClipboard, before_state, before_mode);

        CommandResult::success(invalidations)
    }
}
