// Public API for future features
#![allow(dead_code)]

// Index module
//
// Responsibilities:
// - Incremental parsing of outgoing links per block
// - Reverse index for backlinks (page & block)
// - Page registry (canonicalization + display name)
// - Query API for backlinks and autocomplete hooks
//
// Primary spec:
// - spec/61-indexing-links-backlinks.md
// - Link syntax source: spec/60-content-formatting.md (Formatting & Markup Specification)

use crate::core::config::LinkSchemeTable;
use crate::core::document::{BlockId, PageKey};
#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};

#[cfg(test)]
thread_local! {
    static LINK_PARSE_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_link_parse_count() {
    LINK_PARSE_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn link_parse_count() -> usize {
    LINK_PARSE_COUNT.with(Cell::get)
}

mod parsing;
mod property_index;
use parsing::{
    dedupe_preserve_order, parse_block_refs, parse_page_link_mentions, parse_tag_mentions,
};
use property_index::PropertyBrowseIndex;
pub use property_index::PropertyValueMatch;

/// Forward links from a block
#[derive(Debug, Clone, PartialEq)]
pub struct BlockLinks {
    /// Revision of the block when these links were extracted
    pub revision: u64,

    /// Page links found in this block
    pub pages: Vec<PageKey>,

    /// First-seen display names per linked page key in this block.
    pub page_display_names: Vec<(PageKey, String)>,

    /// Block references found in this block
    pub blocks: Vec<BlockId>,

    /// Tags found in this block (canonical lowercase keys)
    pub tags: Vec<String>,

    /// First-seen display names per canonical tag key in this block.
    pub tag_display_names: Vec<(String, String)>,
}

impl BlockLinks {
    /// Create a new empty BlockLinks
    pub fn new(revision: u64) -> Self {
        BlockLinks {
            revision,
            pages: Vec::new(),
            page_display_names: Vec::new(),
            blocks: Vec::new(),
            tags: Vec::new(),
            tag_display_names: Vec::new(),
        }
    }

    /// Extract page links and block references from raw text.
    /// Dedupe results while preserving first-seen order.
    pub fn from_text(text: &str, revision: u64) -> Self {
        Self::from_text_with_schemes(text, revision, &LinkSchemeTable::default())
    }

    /// Extract links using the effective link scheme table.
    pub fn from_text_with_schemes(text: &str, revision: u64, schemes: &LinkSchemeTable) -> Self {
        #[cfg(test)]
        LINK_PARSE_COUNT.with(|count| count.set(count.get() + 1));
        let page_mentions = parse_page_link_mentions(text);
        let pages = page_mentions.iter().map(|m| m.key.clone()).collect();
        let page_display_names = page_mentions
            .into_iter()
            .map(|m| (m.key, m.display_name))
            .collect();
        let blocks = parse_block_refs(text);
        let tag_mentions = parse_tag_mentions(text, schemes);
        let tags = tag_mentions.iter().map(|m| m.key.clone()).collect();
        let tag_display_names = tag_mentions
            .into_iter()
            .map(|m| (m.key, m.display_name))
            .collect();

        BlockLinks {
            revision,
            pages,
            page_display_names,
            blocks,
            tags,
            tag_display_names,
        }
    }

    /// Convenience to check if this link set is for a specific revision
    pub fn is_revision(&self, revision: u64) -> bool {
        self.revision == revision
    }
}

/// Link index for the document
#[derive(Debug)]
pub struct LinkIndex {
    /// Forward links: block_id -> BlockLinks
    forward_links: HashMap<BlockId, BlockLinks>,

    /// Whether each block currently contributes to reverse link/tag indices.
    indexed_sources: HashSet<BlockId>,

    /// Reverse index: page -> blocks that link to it
    page_backlinks: HashMap<PageKey, Vec<BlockId>>,

    /// Reverse index: block -> blocks that reference it
    block_backlinks: HashMap<BlockId, Vec<BlockId>>,

    /// Reverse index: canonical tag key -> blocks containing that tag
    tag_backlinks: HashMap<String, Vec<BlockId>>,

    /// First-seen source display names for canonical tag keys.
    tag_display_sources: HashMap<String, Vec<(BlockId, String)>>,

    /// Page registry: canonical key -> display name
    page_registry: HashMap<PageKey, String>,

    /// Sorted page registry for prefix lookups.
    page_registry_sorted: BTreeMap<String, String>,

    /// First-seen source display names for linked page targets by canonical key.
    page_display_sources: HashMap<PageKey, Vec<(BlockId, String)>>,

    /// Namespace index: namespace key -> descendant concrete pages
    namespace_children: HashMap<PageKey, Vec<PageKey>>,

    /// Workspace-wide property browse index for key/value virtual targets.
    property_index: PropertyBrowseIndex,

    /// Number of full rebuilds performed (test-only visibility for hot-path guards).
    #[cfg(test)]
    rebuild_count: usize,

    /// Number of namespace rebuilds performed (test-only visibility for startup hot-path guards).
    #[cfg(test)]
    namespace_rebuild_count: usize,
}

impl LinkIndex {
    /// Create a new empty link index
    pub fn new() -> Self {
        LinkIndex {
            forward_links: HashMap::new(),
            indexed_sources: HashSet::new(),
            page_backlinks: HashMap::new(),
            block_backlinks: HashMap::new(),
            tag_backlinks: HashMap::new(),
            tag_display_sources: HashMap::new(),
            page_registry: HashMap::new(),
            page_registry_sorted: BTreeMap::new(),
            page_display_sources: HashMap::new(),
            namespace_children: HashMap::new(),
            property_index: PropertyBrowseIndex::default(),
            #[cfg(test)]
            rebuild_count: 0,
            #[cfg(test)]
            namespace_rebuild_count: 0,
        }
    }

    /// Get backlinks for a page
    pub fn get_page_backlinks(&self, page_key: &PageKey) -> Vec<BlockId> {
        self.page_backlinks
            .get(page_key)
            .cloned()
            .unwrap_or_default()
    }

    /// Get backlinks for a block
    pub fn get_block_backlinks(&self, block_id: &BlockId) -> Vec<BlockId> {
        self.block_backlinks
            .get(block_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Get source blocks for a canonical/non-canonical tag key.
    pub fn blocks_by_tag(&self, tag_key: &str) -> Vec<BlockId> {
        self.tag_backlinks
            .get(&tag_key.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default()
    }

    /// Get descendant concrete pages for a namespace key.
    pub fn pages_in_namespace(&self, namespace_key: &PageKey) -> Vec<PageKey> {
        self.namespace_children
            .get(namespace_key)
            .cloned()
            .unwrap_or_default()
    }

    /// List available namespace targets in canonical order.
    pub fn namespace_targets(&self) -> Vec<PageKey> {
        let mut targets: Vec<PageKey> = self.namespace_children.keys().cloned().collect();
        targets.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        targets
    }

    /// List available canonical tag keys in deterministic order.
    pub fn tag_targets(&self) -> Vec<String> {
        let mut targets: Vec<String> = self.tag_backlinks.keys().cloned().collect();
        targets.sort();
        targets
    }

    /// Resolve the stored display spelling for a canonical/non-canonical tag key.
    pub fn display_name_for_tag_target(&self, tag_key: &str) -> Option<String> {
        self.tag_display_sources
            .get(&tag_key.to_lowercase())
            .and_then(|sources| sources.first().map(|(_, name)| name.clone()))
    }

    /// List known property keys in deterministic canonical order.
    pub fn property_keys(&self) -> Vec<String> {
        self.property_index.property_keys()
    }

    /// Return true when a property key is known to the current workspace index.
    pub fn has_property_key(&self, key: &str) -> bool {
        self.property_index.has_property_key(key)
    }

    /// List all pages that currently expose a given property key.
    pub fn pages_with_property_key(&self, key: &str) -> Vec<PageKey> {
        self.property_index.pages_with_property_key(key)
    }

    /// List known values for a property key with deterministic display forms and page sets.
    pub fn property_values(&self, key: &str) -> Vec<PropertyValueMatch> {
        self.property_index.property_values(key)
    }

    /// List all pages matching a property key/value target.
    pub fn pages_with_property_value(&self, key: &str, value: &str) -> Vec<PageKey> {
        self.property_index.pages_with_property_value(key, value)
    }

    /// Set forward links for a block (overwrites existing entry)
    pub fn set_block_links(&mut self, block_id: BlockId, links: BlockLinks) {
        self.set_block_links_with_membership(block_id, links, true);
    }

    /// Update reverse-index membership from cached forward links without reparsing text.
    /// Returns false when the cache is absent or belongs to another block revision.
    pub fn update_cached_block_membership(
        &mut self,
        block_id: BlockId,
        revision: u64,
        is_indexed: bool,
    ) -> bool {
        let Some(links) = self.forward_links.get(&block_id) else {
            return false;
        };
        if links.revision != revision {
            return false;
        }
        let cached = links.clone();
        self.set_block_links_with_membership(block_id, cached, is_indexed);
        true
    }

    /// Set forward links while independently tracking reverse-index membership.
    /// Membership changes are applied even when the block revision is unchanged.
    pub fn set_block_links_with_membership(
        &mut self,
        block_id: BlockId,
        links: BlockLinks,
        is_indexed: bool,
    ) {
        if let Some(existing) = self.forward_links.get(&block_id)
            && existing.revision == links.revision
            && self.indexed_sources.contains(&block_id) == is_indexed
        {
            return;
        }

        // Prepare new sets for delta calculation
        let mut new_links = links.clone();
        dedupe_preserve_order(&mut new_links.pages);
        dedupe_preserve_order(&mut new_links.blocks);
        dedupe_preserve_order(&mut new_links.tags);

        let new_pages: HashSet<_> = if is_indexed {
            new_links.pages.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let new_blocks: HashSet<_> = if is_indexed {
            new_links.blocks.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let new_tags: HashSet<_> = if is_indexed {
            new_links.tags.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let new_display_names: HashMap<_, _> = if is_indexed {
            new_links.page_display_names.iter().cloned().collect()
        } else {
            HashMap::new()
        };
        let new_tag_display_names: HashMap<_, _> = if is_indexed {
            new_links.tag_display_names.iter().cloned().collect()
        } else {
            HashMap::new()
        };

        // Fetch old sets if present
        let was_indexed = self.indexed_sources.contains(&block_id);
        let (old_pages, old_blocks, old_tags) =
            if was_indexed && let Some(old) = self.forward_links.get(&block_id) {
                (
                    old.pages.iter().cloned().collect::<HashSet<_>>(),
                    old.blocks.iter().cloned().collect::<HashSet<_>>(),
                    old.tags.iter().cloned().collect::<HashSet<_>>(),
                )
            } else {
                (HashSet::new(), HashSet::new(), HashSet::new())
            };
        let old_display_names: HashMap<_, _> = if was_indexed {
            self.forward_links
                .get(&block_id)
                .map(|old| old.page_display_names.iter().cloned().collect())
                .unwrap_or_default()
        } else {
            HashMap::new()
        };
        let old_tag_display_names: HashMap<_, _> = if was_indexed {
            self.forward_links
                .get(&block_id)
                .map(|old| old.tag_display_names.iter().cloned().collect())
                .unwrap_or_default()
        } else {
            HashMap::new()
        };

        // Compute deltas
        let added_pages: Vec<_> = new_pages.difference(&old_pages).cloned().collect();
        let removed_pages: Vec<_> = old_pages.difference(&new_pages).cloned().collect();

        let added_blocks: Vec<_> = new_blocks.difference(&old_blocks).cloned().collect();
        let removed_blocks: Vec<_> = old_blocks.difference(&new_blocks).cloned().collect();

        let added_tags: Vec<_> = new_tags.difference(&old_tags).cloned().collect();
        let removed_tags: Vec<_> = old_tags.difference(&new_tags).cloned().collect();

        // Apply page backlink deltas
        for page in removed_pages {
            if let Some(vec) = self.page_backlinks.get_mut(&page) {
                vec.retain(|id| id != &block_id);
                if vec.is_empty() {
                    self.page_backlinks.remove(&page);
                }
            }
        }
        for page in added_pages {
            let entry = self.page_backlinks.entry(page).or_default();
            entry.push(block_id);
            dedupe_preserve_order(entry);
        }

        // Apply block backlink deltas
        for target in removed_blocks {
            if let Some(vec) = self.block_backlinks.get_mut(&target) {
                vec.retain(|id| id != &block_id);
                if vec.is_empty() {
                    self.block_backlinks.remove(&target);
                }
            }
        }
        for target in added_blocks {
            let entry = self.block_backlinks.entry(target).or_default();
            entry.push(block_id);
            dedupe_preserve_order(entry);
        }

        // Apply tag backlink deltas
        for tag in removed_tags {
            if let Some(vec) = self.tag_backlinks.get_mut(&tag) {
                vec.retain(|id| id != &block_id);
                if vec.is_empty() {
                    self.tag_backlinks.remove(&tag);
                }
            }
        }
        for tag in added_tags {
            let entry = self.tag_backlinks.entry(tag).or_default();
            entry.push(block_id);
            dedupe_preserve_order(entry);
        }

        for (key, old_display) in &old_tag_display_names {
            match new_tag_display_names.get(key) {
                Some(new_display) if new_display == old_display => {}
                _ => self.remove_tag_display_source(key, &block_id),
            }
        }
        for (key, new_display) in new_tag_display_names {
            if old_tag_display_names.get(&key) != Some(&new_display) {
                self.add_tag_display_source(key, block_id, new_display);
            }
        }

        // Maintain virtual-target display name sources.
        for (key, old_display) in &old_display_names {
            match new_display_names.get(key) {
                Some(new_display) if new_display == old_display => {}
                _ => self.remove_page_display_source(key, &block_id),
            }
        }
        for (key, new_display) in new_display_names {
            if old_display_names.get(&key) != Some(&new_display) {
                self.add_page_display_source(key, block_id, new_display);
            }
        }

        // Persist new forward links
        self.forward_links.insert(block_id, new_links);
        if is_indexed {
            self.indexed_sources.insert(block_id);
        } else {
            self.indexed_sources.remove(&block_id);
        }
    }

    /// Remove a block's forward links and clean up reverse indices
    pub fn remove_block_links(&mut self, block_id: &BlockId) {
        if let Some(old) = self.forward_links.remove(block_id) {
            self.indexed_sources.remove(block_id);
            for page in old.pages {
                if let Some(vec) = self.page_backlinks.get_mut(&page) {
                    vec.retain(|id| id != block_id);
                    if vec.is_empty() {
                        self.page_backlinks.remove(&page);
                    } else {
                        dedupe_preserve_order(vec);
                    }
                }
            }

            for target in old.blocks {
                if let Some(vec) = self.block_backlinks.get_mut(&target) {
                    vec.retain(|id| id != block_id);
                    if vec.is_empty() {
                        self.block_backlinks.remove(&target);
                    } else {
                        dedupe_preserve_order(vec);
                    }
                }
            }

            for tag in old.tags {
                if let Some(vec) = self.tag_backlinks.get_mut(&tag) {
                    vec.retain(|id| id != block_id);
                    if vec.is_empty() {
                        self.tag_backlinks.remove(&tag);
                    } else {
                        dedupe_preserve_order(vec);
                    }
                }
            }

            for (tag_key, _) in old.tag_display_names {
                self.remove_tag_display_source(&tag_key, block_id);
            }

            for (page_key, _) in old.page_display_names {
                self.remove_page_display_source(&page_key, block_id);
            }
        }
    }

    /// Whether the block currently contributes to the reverse indices.
    pub(crate) fn is_indexed_source(&self, block_id: &BlockId) -> bool {
        self.indexed_sources.contains(block_id)
    }

    /// Get forward links for a block
    pub fn get_block_links(&self, block_id: &BlockId) -> Option<&BlockLinks> {
        self.forward_links.get(block_id)
    }

    /// Register a page in the registry
    pub fn register_page(&mut self, key: PageKey, display_name: String) {
        self.insert_page_registry_entry(key, display_name);
        self.rebuild_namespace_children();
    }

    /// Remove a page from the registry.
    pub fn unregister_page(&mut self, key: &PageKey) {
        self.remove_page_registry_entry(key);
        self.rebuild_namespace_children();
    }

    /// Rename/remap a page entry in the registry.
    ///
    /// If `old_key == new_key`, updates only the display name.
    pub fn remap_page_registration(
        &mut self,
        old_key: &PageKey,
        new_key: &PageKey,
        new_display_name: String,
    ) {
        if old_key == new_key {
            self.insert_page_registry_entry(new_key.clone(), new_display_name);
            return;
        }

        self.remove_page_registry_entry(old_key);
        self.insert_page_registry_entry(new_key.clone(), new_display_name);
        self.rebuild_namespace_children();
    }

    /// Get pages matching a prefix (for autocomplete)
    pub fn pages_by_prefix(&self, prefix: &str) -> Vec<(PageKey, String)> {
        let canonical_prefix = PageKey::from_name(prefix);
        let prefix_key = canonical_prefix.as_str();
        self.page_registry_sorted
            .range(prefix_key.to_string()..)
            .take_while(|(key, _)| key.starts_with(prefix_key))
            .map(|(key, name)| (PageKey::from_name(key), name.clone()))
            .collect()
    }

    /// Resolve user-facing display name for a page target.
    ///
    /// Existing pages use page-registry display names. Virtual targets select
    /// the "best" display name from indexed source blocks using a heuristic:
    /// 1. Prefer names starting with an uppercase letter (Title Case)
    /// 2. Among candidates with same casing preference, sort alphabetically
    ///
    /// This ensures deterministic, human-friendly display names regardless of
    /// the order in which blocks were indexed.
    pub fn display_name_for_page_target(&self, key: &PageKey) -> Option<String> {
        if let Some(name) = self.page_registry.get(key) {
            return Some(name.clone());
        }
        self.page_display_sources
            .get(key)
            .and_then(|sources| select_best_display_name(sources))
    }

    /// Enumerate backlink-tracked page targets that do not exist as real pages.
    ///
    /// Returned keys are sorted canonically for deterministic composition.
    pub fn virtual_page_targets(&self, existing_pages: &HashSet<PageKey>) -> Vec<PageKey> {
        let mut targets: Vec<PageKey> = self
            .page_backlinks
            .keys()
            .filter(|key| !existing_pages.contains(*key))
            .cloned()
            .collect();
        targets.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        targets
    }

    /// Rebuild index from a document
    ///
    /// Clears all existing entries and rebuilds from scratch.
    /// Iterates all blocks, parses links, and populates reverse indices.
    /// Also registers all pages in the page registry.
    pub fn rebuild_from_document(&mut self, document: &crate::core::document::Document) {
        self.rebuild_from_document_with_schemes(document, &LinkSchemeTable::default());
    }

    pub fn rebuild_from_document_with_schemes(
        &mut self,
        document: &crate::core::document::Document,
        schemes: &LinkSchemeTable,
    ) {
        #[cfg(test)]
        {
            self.rebuild_count += 1;
        }

        // Clear existing data
        self.forward_links.clear();
        self.indexed_sources.clear();
        self.page_backlinks.clear();
        self.block_backlinks.clear();
        self.tag_backlinks.clear();
        self.tag_display_sources.clear();
        self.page_registry.clear();
        self.page_registry_sorted.clear();
        self.page_display_sources.clear();
        self.namespace_children.clear();
        self.property_index.clear();

        // Register all pages
        for page in document.pages() {
            if page.is_default() {
                continue;
            }
            self.insert_page_registry_entry(page.key.clone(), page.display_name.clone());
        }
        self.rebuild_namespace_children();

        // Parse and index all blocks
        for block in document.blocks() {
            let text = block.text_content();
            let links = BlockLinks::from_text_with_schemes(&text, block.revision, schemes);
            let indexed = !crate::core::templates::is_in_template_subtree(document, block.id);
            self.set_block_links_with_membership(block.id, links, indexed);
        }

        self.property_index.rebuild_from_document(document);
    }

    /// Rebuild index for a specific page
    ///
    /// Removes all index entries for blocks belonging to the specified page,
    /// then re-scans all blocks in the page for references.
    /// This is used when a page is reloaded from disk to ensure indices are correct.
    ///
    /// If `old_block_ids` is provided, removes index entries for those blocks first.
    /// This is useful when a page is reloaded and the old blocks no longer exist.
    ///
    /// Note: This does NOT update the page registry. The page should already be
    /// registered when it was first loaded.
    pub fn rebuild_for_page(
        &mut self,
        page_key: &PageKey,
        document: &crate::core::document::Document,
        old_block_ids: Option<&[BlockId]>,
    ) {
        self.rebuild_for_page_with_schemes(
            page_key,
            document,
            old_block_ids,
            &LinkSchemeTable::default(),
        );
    }

    pub fn rebuild_for_page_with_schemes(
        &mut self,
        page_key: &PageKey,
        document: &crate::core::document::Document,
        old_block_ids: Option<&[BlockId]>,
        schemes: &LinkSchemeTable,
    ) {
        // Remove old index entries if provided (for reloaded pages)
        if let Some(old_ids) = old_block_ids {
            for block_id in old_ids {
                self.remove_block_links(block_id);
            }
        }

        // Get all blocks for this page (current state)
        let blocks = document.blocks_for_page(page_key);

        // Collect block IDs
        let block_ids: Vec<BlockId> = blocks.iter().map(|b| b.id).collect();

        // Remove current index entries for all blocks in this page
        for block_id in &block_ids {
            self.remove_block_links(block_id);
        }

        // Re-index all blocks in this page
        for block in blocks {
            let text = block.text_content();
            let links = BlockLinks::from_text_with_schemes(&text, block.revision, schemes);
            let indexed = !crate::core::templates::is_in_template_subtree(document, block.id);
            self.set_block_links_with_membership(block.id, links, indexed);
        }

        self.property_index.rebuild_for_page(page_key, document);
    }

    #[cfg(test)]
    pub fn rebuild_count(&self) -> usize {
        self.rebuild_count
    }

    #[cfg(test)]
    pub fn namespace_rebuild_count(&self) -> usize {
        self.namespace_rebuild_count
    }

    fn add_page_display_source(
        &mut self,
        page_key: PageKey,
        block_id: BlockId,
        display_name: String,
    ) {
        let sources = self.page_display_sources.entry(page_key).or_default();
        if let Some((_, existing_name)) = sources.iter_mut().find(|(id, _)| *id == block_id) {
            *existing_name = display_name;
            return;
        }
        sources.push((block_id, display_name));
    }

    fn remove_page_display_source(&mut self, page_key: &PageKey, block_id: &BlockId) {
        if let Some(sources) = self.page_display_sources.get_mut(page_key) {
            sources.retain(|(id, _)| id != block_id);
            if sources.is_empty() {
                self.page_display_sources.remove(page_key);
            }
        }
    }

    fn add_tag_display_source(&mut self, tag_key: String, block_id: BlockId, display_name: String) {
        let sources = self.tag_display_sources.entry(tag_key).or_default();
        if let Some((_, existing_name)) = sources.iter_mut().find(|(id, _)| *id == block_id) {
            *existing_name = display_name;
            return;
        }
        sources.push((block_id, display_name));
    }

    fn remove_tag_display_source(&mut self, tag_key: &str, block_id: &BlockId) {
        if let Some(sources) = self.tag_display_sources.get_mut(tag_key) {
            sources.retain(|(id, _)| id != block_id);
            if sources.is_empty() {
                self.tag_display_sources.remove(tag_key);
            }
        }
    }

    fn insert_page_registry_entry(&mut self, key: PageKey, display_name: String) {
        self.page_registry.insert(key.clone(), display_name.clone());
        self.page_registry_sorted
            .insert(key.as_str().to_string(), display_name);
    }

    fn remove_page_registry_entry(&mut self, key: &PageKey) {
        self.page_registry.remove(key);
        self.page_registry_sorted.remove(key.as_str());
    }
}

impl LinkIndex {
    fn rebuild_namespace_children(&mut self) {
        #[cfg(test)]
        {
            self.namespace_rebuild_count += 1;
        }

        let mut concrete_pages: Vec<PageKey> = self.page_registry.keys().cloned().collect();
        concrete_pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));

        let mut namespaces: HashMap<PageKey, Vec<PageKey>> = HashMap::new();
        for page_key in concrete_pages {
            let raw = page_key.as_str();
            if !raw.contains('/') {
                continue;
            }

            let parts: Vec<&str> = raw.split('/').collect();
            for idx in 1..parts.len() {
                let namespace_raw = parts[..idx].join("/");
                let namespace_key = PageKey::from_name(&namespace_raw);
                namespaces
                    .entry(namespace_key)
                    .or_default()
                    .push(page_key.clone());
            }
        }

        for pages in namespaces.values_mut() {
            dedupe_preserve_order(pages);
        }
        self.namespace_children = namespaces;
    }
}

impl Default for LinkIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// Select the best display name from a list of (BlockId, DisplayName) pairs.
///
/// Heuristic:
/// 1. Prefer names starting with an uppercase letter (Title Case)
/// 2. Among candidates with same preference, pick alphabetically first
///
/// This ensures deterministic results regardless of indexing order.
fn select_best_display_name(sources: &[(BlockId, String)]) -> Option<String> {
    if sources.is_empty() {
        return None;
    }

    // Partition into title-case (starts with uppercase) and other
    let (title_case, other): (Vec<_>, Vec<_>) = sources.iter().partition(|(_, name)| {
        name.chars()
            .next()
            .map(|c| c.is_uppercase())
            .unwrap_or(false)
    });

    // Pick from title-case first, then from other
    let candidates = if !title_case.is_empty() {
        title_case
    } else {
        other
    };

    // Sort alphabetically and pick first for determinism
    candidates.into_iter().map(|(_, name)| name.clone()).min()
}

#[cfg(test)]
mod tests;
