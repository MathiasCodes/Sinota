//! `ToggleNumberedList` (`spec/194-numbered-lists.md` §5) and its undo step.

use crate::core::commands::executor::CommandExecutor;
use crate::core::commands::transaction_recording::deleted_block_entries;
use crate::core::commands::types::{Command, CommandResult, EditorMode, InvalidationSet};
use crate::core::commands::{DeletedBlockEntry, TransactionDelta};
use crate::core::document::{Block, BlockId, ListOwner, PageKey};
use crate::core::format::{
    NUMBERING_LINE, add_numbering_line, list_property_line, remove_numbering_lines,
};
use crate::core::text::TextBuffer;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};

impl CommandExecutor {
    /// Edited or selected blocks whose lists `ToggleNumberedList` acts on, or
    /// `None` where the command is unavailable: outside single page, Journal
    /// Stream and block excerpt, in backlinks and on frontmatter lines.
    pub(crate) fn numbered_list_toggle_blocks(&self) -> Option<Vec<BlockId>> {
        let blocks = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => vec![cursor.block_id],
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => match multi_block_selection {
                Some(selection) => selection.selected_block_ids.clone(),
                None => vec![(*selected_block)?],
            },
            EditorMode::Visual { .. } => return None,
        };
        let in_document_view = |block_id: &BlockId| match &self.view_mode {
            ViewMode::SinglePage(page_key) => {
                self.single_page_cursor_context != SinglePageCursorContext::Backlinks
                    && self
                        .document
                        .find_page_of_block(block_id)
                        .is_some_and(|page| page.key == *page_key)
            }
            ViewMode::JournalStream { .. } => !matches!(
                self.stream_cursor_context,
                StreamCursorContext::Backlinks { .. }
            ),
            ViewMode::BlockExcerpt { .. } => true,
            _ => false,
        };
        let available = !blocks.is_empty()
            && blocks.iter().all(|block_id| {
                in_document_view(block_id)
                    && self
                        .document
                        .get_block(block_id)
                        .is_some_and(|block| !block.is_property_block())
            });
        available.then_some(blocks)
    }

    pub(in crate::core::commands) fn execute_toggle_numbered_list(&mut self) -> CommandResult {
        let no_op =
            || CommandResult::success(InvalidationSet::new()).with_shared_document_mutation(false);
        let Some(mut blocks) = self.numbered_list_toggle_blocks() else {
            return no_op();
        };
        // Only lists inside the excerpt count: the owner of its root lies
        // outside, as do blocks a selection picked up beside it.
        if let ViewMode::BlockExcerpt { root_block_id, .. } = &self.view_mode {
            let root = *root_block_id;
            blocks.retain(|block_id| *block_id != root && self.is_within_excerpt(root, *block_id));
        }
        let mut owners: Vec<ListOwner> = Vec::new();
        for block_id in &blocks {
            if let Some(owner) = self.document.list_owner_of(block_id)
                && !owners.contains(&owner)
            {
                owners.push(owner);
            }
        }
        let Some(first) = owners.first() else {
            return no_op();
        };
        let switch_on = self.document.numbered_list_items(first).is_none();

        let mut texts: Vec<(BlockId, String)> = Vec::new();
        let mut added_to_pages: Vec<PageKey> = Vec::new();
        let mut removed_lines: Vec<BlockId> = Vec::new();
        for owner in &owners {
            if switch_on && self.document.numbered_list_items(owner).is_some() {
                continue;
            }
            match owner {
                ListOwner::Block(id) => {
                    let Some(block) = self.document.get_block(id) else {
                        continue;
                    };
                    let text = block.text_content();
                    let updated = if switch_on {
                        add_numbering_line(&text)
                    } else {
                        remove_numbering_lines(&text)
                    };
                    texts.extend(updated.map(|updated| (*id, updated)));
                }
                ListOwner::Page(key) if switch_on => added_to_pages.push(key.clone()),
                ListOwner::Page(key) => removed_lines.extend(self.frontmatter_numbering_lines(key)),
            }
        }
        if texts.is_empty() && added_to_pages.is_empty() && removed_lines.is_empty() {
            return no_op();
        }

        let before_mode = self.editor_mode.clone();
        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();

        let mut old_texts = Vec::new();
        for (block_id, updated) in texts {
            let Some(block) = self.document.get_block_mut(&block_id) else {
                continue;
            };
            old_texts.push((block_id, block.text.clone()));
            block.text = TextBuffer::from_str(&updated);
            block.increment_revision();
            self.wrap_cache.invalidate_block(block_id);
            invalidations.add_block(block_id);
        }

        // Entries of removed lines need their positions from before removal.
        let mut frontmatter = deleted_block_entries(&self.document, removed_lines.clone());
        for entry in &frontmatter {
            self.remove_frontmatter_entry(entry);
        }
        let mut added_lines = Vec::new();
        for page_key in added_to_pages {
            added_lines.extend(self.append_frontmatter_numbering_line(&page_key));
        }
        frontmatter.extend(deleted_block_entries(&self.document, added_lines.clone()));
        for block_id in removed_lines.into_iter().chain(added_lines) {
            invalidations.add_block(block_id);
        }

        self.record_transaction_with_delta(
            Command::ToggleNumberedList,
            TransactionDelta::ListNumbering {
                texts: old_texts,
                frontmatter,
            },
            before_mode,
        );
        CommandResult::success(invalidations)
    }

    /// All numbering lines in the frontmatter of a page.
    fn frontmatter_numbering_lines(&self, page_key: &PageKey) -> Vec<BlockId> {
        let Some(page) = self.document.get_page(page_key) else {
            return Vec::new();
        };
        page.root_blocks
            .iter()
            .map_while(|id| {
                self.document
                    .get_block(id)
                    .filter(|block| block.is_property_block())
            })
            .filter(|block| {
                // A line with children would orphan them.
                block.children.is_empty() && list_property_line(&block.text_content()) == Some(true)
            })
            .map(|block| block.id)
            .collect()
    }

    fn append_frontmatter_numbering_line(&mut self, page_key: &PageKey) -> Option<BlockId> {
        let end = self
            .document
            .get_page(page_key)?
            .root_blocks
            .iter()
            .take_while(|id| {
                self.document
                    .get_block(id)
                    .is_some_and(Block::is_property_block)
            })
            .count();
        let line = Block::new_property(NUMBERING_LINE);
        let id = line.id;
        self.document.insert_block(line);
        self.document
            .insert_root_block_at(page_key, end, id)
            .then_some(id)
    }

    fn remove_frontmatter_entry(&mut self, entry: &DeletedBlockEntry) {
        // The page may have been renamed since the entry was stored.
        if let Some(page_key) = self.page_key_of(&entry.block.id) {
            self.document
                .remove_root_block_from_page(&page_key, &entry.block.id);
            self.document.mark_page_dirty(&page_key);
        }
        self.document.remove_block(&entry.block.id);
    }

    fn page_key_of(&self, block_id: &BlockId) -> Option<PageKey> {
        self.document
            .find_page_of_block(block_id)
            .map(|page| page.key.clone())
    }

    /// Swap the stored texts in and toggle the presence of the stored
    /// frontmatter lines: present lines are removed, absent ones restored.
    pub(in crate::core::commands) fn apply_list_numbering_delta(
        &mut self,
        texts: &[(BlockId, TextBuffer)],
        frontmatter: &[DeletedBlockEntry],
    ) {
        for (block_id, text) in texts {
            if let Some(block) = self.document.get_block_mut(block_id) {
                block.text = text.clone();
                block.increment_revision();
            }
            if let Some(page_key) = self.page_key_of(block_id) {
                self.document.mark_page_dirty(&page_key);
            }
        }
        let (present, absent): (Vec<_>, Vec<_>) = frontmatter
            .iter()
            .partition(|entry| self.document.get_block(&entry.block.id).is_some());
        for entry in present {
            self.remove_frontmatter_entry(entry);
        }
        // Entries of one page are stored in ascending position.
        for entry in absent {
            let (Some(page_key), Some(index)) = (&entry.page_key, entry.index_in_roots) else {
                continue;
            };
            // Without its page, as after a rename, the line stays away
            // rather than becoming a block which no page holds.
            let Some(end) = self
                .document
                .get_page(page_key)
                .map(|page| page.root_blocks.len())
            else {
                continue;
            };
            self.document.insert_block_with_id(entry.block.clone());
            self.document
                .insert_root_block_at(page_key, index.min(end), entry.block.id);
        }
    }

    /// Delta which reverses [`Self::apply_list_numbering_delta`]; taken before
    /// that delta is applied.
    pub(in crate::core::commands) fn inverse_list_numbering_delta(
        &self,
        texts: &[(BlockId, TextBuffer)],
        frontmatter: &[DeletedBlockEntry],
    ) -> TransactionDelta {
        TransactionDelta::ListNumbering {
            texts: texts
                .iter()
                .filter_map(|(id, _)| {
                    self.document
                        .get_block(id)
                        .map(|block| (*id, block.text.clone()))
                })
                .collect(),
            frontmatter: frontmatter.to_vec(),
        }
    }
}
