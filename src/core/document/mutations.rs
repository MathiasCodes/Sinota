use super::{Block, BlockId, Document, Page, PageKey};

impl Document {
    /// Add a property block to a page.
    pub fn add_property_block(&mut self, page_key: &PageKey, line_text: &str) -> Option<BlockId> {
        let insert_pos = self
            .pages
            .get(page_key)
            .map(|page| self.find_property_insert_position(&page.root_blocks))?;

        let block = Block::new_property(line_text);
        let block_id = block.id;
        self.blocks.insert(block_id, block);

        if let Some(page) = self.pages.get_mut(page_key) {
            page.root_blocks.insert(insert_pos, block_id);
            self.root_block_page_index
                .insert(block_id, page_key.clone());
            self.bump_workspace_generation();
            Some(block_id)
        } else {
            None
        }
    }

    fn find_property_insert_position(&self, root_blocks: &[BlockId]) -> usize {
        for (i, block_id) in root_blocks.iter().enumerate() {
            if let Some(block) = self.blocks.get(block_id)
                && !block.is_property_block()
            {
                return i;
            }
        }

        root_blocks.len()
    }

    /// Create or get a page by name.
    pub fn get_or_create_page(&mut self, name: String) -> &Page {
        let key = PageKey::from_name(&name);

        if !self.pages.contains_key(&key) {
            let page = Page::new(name);
            self.pages.insert(key.clone(), page);
            self.bump_workspace_generation();
        }

        self.pages.get(&key).unwrap()
    }

    /// Create or get a page by key with a specific display name.
    pub fn get_or_create_page_with_key(&mut self, key: PageKey, display_name: String) -> &Page {
        if !self.pages.contains_key(&key) {
            let page = Page {
                key: key.clone(),
                display_name,
                origin: if key.is_journal() {
                    super::PageOrigin::LocalJournal
                } else {
                    super::PageOrigin::LocalNormal
                },
                root_blocks: Vec::new(),
                local_path: None,
                mtime: None,
                file_signature: None,
                last_local_save_signature: None,
                line_ending: super::LineEnding::platform_native(),
                dirty: true,
                dirty_generation: 0,
            };
            self.pages.insert(key.clone(), page);
            self.bump_workspace_generation();
        } else if let Some(page) = self.pages.get_mut(&key) {
            page.display_name = display_name;
            self.bump_workspace_generation();
        }

        self.pages.get(&key).unwrap()
    }

    /// Get a mutable reference to a page by its key.
    pub fn get_page_mut(&mut self, key: &PageKey) -> Option<&mut Page> {
        self.pages.get_mut(key)
    }

    /// Move existing root blocks within a page while preserving their relative order.
    pub fn reorder_root_blocks(
        &mut self,
        page_key: &PageKey,
        block_ids: &[BlockId],
        insert_index: usize,
    ) -> bool {
        if block_ids.is_empty() {
            return false;
        }

        let selected_set: std::collections::HashSet<BlockId> = block_ids.iter().copied().collect();
        let Some(page) = self.pages.get_mut(page_key) else {
            return false;
        };

        if selected_set.len() != block_ids.len()
            || !block_ids.iter().all(|id| page.root_blocks.contains(id))
        {
            return false;
        }

        let retained: Vec<BlockId> = page
            .root_blocks
            .iter()
            .copied()
            .filter(|id| !selected_set.contains(id))
            .collect();
        let index = insert_index.min(retained.len());
        let mut reordered = retained;
        reordered.splice(index..index, block_ids.iter().copied());

        if page.root_blocks == reordered {
            return false;
        }

        page.root_blocks = reordered;
        self.bump_workspace_generation();
        true
    }

    /// Rename a page by key while preserving all page data.
    pub fn rename_page(&mut self, old_key: &PageKey, new_display_name: String) -> Option<PageKey> {
        let new_key = PageKey::from_name(&new_display_name);
        if &new_key != old_key && self.pages.contains_key(&new_key) {
            return None;
        }

        let mut page = self.pages.remove(old_key)?;
        for mapped_page_key in self.root_block_page_index.values_mut() {
            if mapped_page_key == old_key {
                *mapped_page_key = new_key.clone();
            }
        }
        page.key = new_key.clone();
        page.display_name = new_display_name;
        page.rename_file_to_display_name();
        page.dirty = true;
        self.pages.insert(new_key.clone(), page);
        self.bump_workspace_generation();
        Some(new_key)
    }

    /// Show a page under another name of the same key, such as another spelling
    /// or the title of a journal page. Returns whether the name changed.
    pub fn set_page_display_name(&mut self, key: &PageKey, display_name: &str) -> bool {
        let Some(page) = self.pages.get_mut(key) else {
            return false;
        };
        if page.display_name == display_name {
            return false;
        }
        page.display_name = display_name.to_string();
        self.bump_workspace_generation();
        true
    }

    /// Add a root block to a page.
    pub fn add_root_block_to_page(&mut self, page_key: &PageKey, block_id: BlockId) -> bool {
        if let Some(page) = self.pages.get_mut(page_key) {
            page.root_blocks.push(block_id);
            self.root_block_page_index
                .insert(block_id, page_key.clone());
            self.bump_workspace_generation();
            true
        } else {
            false
        }
    }

    /// Insert a root block at a specific position in a page.
    pub fn insert_root_block_at(
        &mut self,
        page_key: &PageKey,
        index: usize,
        block_id: BlockId,
    ) -> bool {
        if let Some(page) = self.pages.get_mut(page_key) {
            if index > page.root_blocks.len() {
                return false;
            }
            page.root_blocks.insert(index, block_id);
            self.root_block_page_index
                .insert(block_id, page_key.clone());
            self.bump_workspace_generation();
            true
        } else {
            false
        }
    }

    /// Remove a root block from a page.
    pub fn remove_root_block_from_page(&mut self, page_key: &PageKey, block_id: &BlockId) -> bool {
        if let Some(page) = self.pages.get_mut(page_key)
            && let Some(pos) = page.root_blocks.iter().position(|id| id == block_id)
        {
            page.root_blocks.remove(pos);
            self.root_block_page_index.remove(block_id);
            self.bump_workspace_generation();
            return true;
        }
        false
    }

    /// Remove a page from the document.
    pub fn remove_page(&mut self, page_key: &PageKey) -> bool {
        if let Some(page) = self.pages.remove(page_key) {
            for root_id in page.root_blocks {
                self.root_block_page_index.remove(&root_id);
            }
            self.bump_workspace_generation();
            true
        } else {
            false
        }
    }

    /// Remove a root block from whichever page contains it.
    pub fn remove_root_block(&mut self, block_id: &BlockId) -> bool {
        for page in self.pages.values_mut() {
            if let Some(pos) = page.root_blocks.iter().position(|id| id == block_id) {
                page.root_blocks.remove(pos);
                self.root_block_page_index.remove(block_id);
                self.bump_workspace_generation();
                return true;
            }
        }
        false
    }

    /// Insert a page directly (used for loading from persistence).
    pub fn insert_page(&mut self, page: Page) {
        let page_key = page.key.clone();
        for root_id in &page.root_blocks {
            self.root_block_page_index
                .insert(*root_id, page_key.clone());
        }
        self.pages.insert(page.key.clone(), page);
        self.bump_workspace_generation();
    }

    /// Insert a block directly (used for loading from persistence).
    pub fn insert_block(&mut self, block: Block) {
        self.blocks.insert(block.id, block);
        self.bump_workspace_generation();
    }

    /// Mark a page as dirty (has unsaved changes).
    pub fn mark_page_dirty(&mut self, page_key: &PageKey) {
        let dirty_generation = self.bump_workspace_generation();
        if let Some(page) = self.pages.get_mut(page_key) {
            page.dirty = true;
            page.dirty_generation = dirty_generation;
        }
    }

    /// Mark a page as clean (saved to disk).
    pub fn mark_page_clean(&mut self, page_key: &PageKey) {
        if let Some(page) = self.pages.get_mut(page_key) {
            page.dirty = false;
        }
    }

    /// Mark a page as clean only if no newer dirty transition happened.
    pub fn mark_page_clean_if_generation(&mut self, page_key: &PageKey, dirty_generation: u64) {
        if let Some(page) = self.pages.get_mut(page_key)
            && page.dirty_generation == dirty_generation
        {
            page.dirty = false;
        }
    }

    /// Clear all dirty flags (mark all pages as clean).
    pub fn clear_all_dirty_flags(&mut self) {
        for page in self.pages.values_mut() {
            page.dirty = false;
        }
    }
}
