use super::{Block, BlockId, Document, Page, PageKey};

impl Document {
    /// Get all property blocks for a page.
    pub fn get_property_blocks(&self, page_key: &PageKey) -> Vec<(BlockId, String, String)> {
        let mut properties = Vec::new();

        if let Some(page) = self.pages.get(page_key) {
            for block_id in &page.root_blocks {
                if let Some(block) = self.blocks.get(block_id) {
                    if !block.is_property_block() {
                        break;
                    }

                    let (key, value) = match block.parse_property_line() {
                        Some((key, value)) => (key, value),
                        None => (String::new(), String::new()),
                    };
                    properties.push((*block_id, key, value));
                }
            }
        }

        properties
    }

    /// Get a specific property value by key.
    pub fn get_property_value(&self, page_key: &PageKey, key: &str) -> Option<String> {
        let key_lower = key.to_lowercase();

        if let Some(page) = self.pages.get(page_key) {
            for block_id in &page.root_blocks {
                if let Some(block) = self.blocks.get(block_id) {
                    if !block.is_property_block() {
                        break;
                    }

                    if let Some((block_key, value)) = block.parse_property_line()
                        && block_key.to_lowercase() == key_lower
                    {
                        return Some(value);
                    }
                }
            }
        }

        None
    }

    /// Collect canonical page aliases for lookup from `alias::` property blocks.
    pub fn get_aliases_for_lookup(&self, page_key: &PageKey) -> Vec<PageKey> {
        let mut aliases = Vec::new();

        let Some(page) = self.pages.get(page_key) else {
            return aliases;
        };

        if page.key.is_journal() {
            return aliases;
        }

        for block_id in &page.root_blocks {
            let Some(block) = self.blocks.get(block_id) else {
                continue;
            };

            if !block.is_property_block() {
                break;
            }

            let Some((key, value)) = block.parse_property_line() else {
                continue;
            };

            if !key.eq_ignore_ascii_case("alias") {
                continue;
            }

            for entry in value.split(',') {
                let trimmed = entry.trim();
                if trimmed.is_empty() {
                    continue;
                }
                aliases.push(PageKey::from_name(trimmed));
            }
        }

        aliases
    }

    /// Get a page by its key.
    pub fn get_page(&self, key: &PageKey) -> Option<&Page> {
        self.pages.get(key)
    }

    /// Get a page by name (creates PageKey internally).
    pub fn get_page_by_name(&self, name: &str) -> Option<&Page> {
        let key = PageKey::from_name(name);
        self.pages.get(&key)
    }

    /// Iterate over all pages in the document.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.pages.values()
    }

    /// Iterate over all blocks in the document.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.blocks.values()
    }

    /// Get all blocks belonging to a page (recursively).
    pub fn blocks_for_page(&self, page_key: &PageKey) -> Vec<&Block> {
        let page = match self.pages.get(page_key) {
            Some(p) => p,
            None => return vec![],
        };

        let mut result = Vec::new();
        let mut to_visit: Vec<BlockId> = page.root_blocks.clone();

        while let Some(block_id) = to_visit.pop() {
            if let Some(block) = self.blocks.get(&block_id) {
                result.push(block);
                to_visit.extend(block.children.iter().copied());
            }
        }

        result
    }

    /// Get all dirty pages (pages with unsaved changes).
    pub fn get_dirty_pages(&self) -> Vec<&Page> {
        self.pages
            .values()
            .filter(|p| p.dirty && !p.is_default())
            .collect()
    }

    /// Get count of dirty pages.
    pub fn dirty_page_count(&self) -> usize {
        self.pages
            .values()
            .filter(|p| p.dirty && !p.is_default())
            .count()
    }
}
