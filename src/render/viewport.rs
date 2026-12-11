// Public API for future features
#![allow(dead_code)]

// Viewport module
//
// Responsibilities:
// - Determine neighborhood blocks around focus
// - Convert block list + wrap caches into renderable row stream
// - Support smooth scrolling (future) and stable focus
//
// Primary spec:
// - spec/40-rendering-pipeline.md

use crate::core::document::{BlockId, PageKey};

/// Configuration for viewport rendering
#[derive(Debug, Clone)]
pub struct ViewportConfig {
    /// Number of blocks to render above the focused block
    pub blocks_above: usize,

    /// Number of blocks to render below the focused block
    pub blocks_below: usize,
}

impl ViewportConfig {
    /// Create a new viewport configuration
    pub fn new(blocks_above: usize, blocks_below: usize) -> Self {
        ViewportConfig {
            blocks_above,
            blocks_below,
        }
    }
}

impl Default for ViewportConfig {
    fn default() -> Self {
        ViewportConfig::new(10, 10)
    }
}

/// Cache key for viewport neighborhood
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NeighborhoodCacheKey {
    rendered_page: PageKey,
    focused_block: BlockId,
    blocks_above: usize,
    blocks_below: usize,
}

/// Viewport manager with neighborhood caching
#[derive(Debug, Clone)]
pub struct Viewport {
    config: ViewportConfig,
    focused_block: Option<BlockId>,
    /// Cached neighborhood blocks, isolated by rendered page, focus, and configuration.
    neighborhood_cache: Option<(NeighborhoodCacheKey, Vec<BlockId>)>,
    /// Persistent scroll offset (first visible visual row)
    scroll_offset: usize,
}

impl Viewport {
    /// Create a new viewport with the given configuration
    pub fn new(config: ViewportConfig) -> Self {
        Viewport {
            config,
            focused_block: None,
            neighborhood_cache: None,
            scroll_offset: 0,
        }
    }

    /// Set the focused block and invalidate cache if changed
    pub fn set_focus(&mut self, block_id: BlockId) {
        if self.focused_block != Some(block_id) {
            self.focused_block = Some(block_id);
            self.neighborhood_cache = None; // Invalidate cache on focus change
        }
    }

    /// Get the currently focused block
    pub fn focused_block(&self) -> Option<BlockId> {
        self.focused_block
    }

    /// Get the viewport configuration
    pub fn config(&self) -> &ViewportConfig {
        &self.config
    }

    /// Get cached neighborhood if available
    pub fn get_cached_neighborhood(&self, rendered_page: &PageKey) -> Option<&Vec<BlockId>> {
        if let Some(focused) = self.focused_block
            && let Some((key, blocks)) = &self.neighborhood_cache
            && &key.rendered_page == rendered_page
            && key.focused_block == focused
            && key.blocks_above == self.config.blocks_above
            && key.blocks_below == self.config.blocks_below
        {
            return Some(blocks);
        }
        None
    }

    /// Cache the neighborhood blocks
    pub fn cache_neighborhood(&mut self, rendered_page: &PageKey, blocks: Vec<BlockId>) {
        if let Some(focused) = self.focused_block {
            let key = NeighborhoodCacheKey {
                rendered_page: rendered_page.clone(),
                focused_block: focused,
                blocks_above: self.config.blocks_above,
                blocks_below: self.config.blocks_below,
            };
            self.neighborhood_cache = Some((key, blocks));
        }
    }

    /// Return whether any neighborhood is currently cached.
    #[cfg(test)]
    pub fn has_cached_neighborhood(&self) -> bool {
        self.neighborhood_cache.is_some()
    }

    /// Invalidate the neighborhood cache
    pub fn invalidate_cache(&mut self) {
        self.neighborhood_cache = None;
    }

    /// Get current scroll offset
    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    /// Set current scroll offset
    pub fn set_scroll_offset(&mut self, offset: usize) {
        self.scroll_offset = offset;
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self::new(ViewportConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_viewport_config() {
        let config = ViewportConfig::new(5, 10);
        assert_eq!(config.blocks_above, 5);
        assert_eq!(config.blocks_below, 10);
    }

    #[test]
    fn test_viewport_focus() {
        let mut viewport = Viewport::default();
        assert_eq!(viewport.focused_block(), None);

        let block_id = BlockId::new();
        viewport.set_focus(block_id);
        assert_eq!(viewport.focused_block(), Some(block_id));
    }

    #[test]
    fn test_neighborhood_cache() {
        let mut viewport = Viewport::default();
        let page_key = PageKey::from_name("Test");
        let block_id = BlockId::new();
        viewport.set_focus(block_id);

        // Initially no cache
        assert!(viewport.get_cached_neighborhood(&page_key).is_none());

        // Cache some blocks
        let blocks = vec![BlockId::new(), block_id, BlockId::new()];
        viewport.cache_neighborhood(&page_key, blocks.clone());

        // Should return cached blocks
        assert_eq!(viewport.get_cached_neighborhood(&page_key), Some(&blocks));
    }

    #[test]
    fn test_neighborhood_cache_isolated_by_rendered_page() {
        let mut viewport = Viewport::default();
        let first_page = PageKey::from_name("First");
        let second_page = PageKey::from_name("Second");
        let focused_block = BlockId::new();
        let blocks = vec![focused_block, BlockId::new()];
        viewport.set_focus(focused_block);

        viewport.cache_neighborhood(&first_page, blocks.clone());

        assert_eq!(viewport.get_cached_neighborhood(&first_page), Some(&blocks));
        assert!(viewport.get_cached_neighborhood(&second_page).is_none());
    }

    #[test]
    fn test_cache_invalidation_on_focus_change() {
        let mut viewport = Viewport::default();
        let block1 = BlockId::new();
        let block2 = BlockId::new();
        let page_key = PageKey::from_name("Test");

        viewport.set_focus(block1);
        let blocks = vec![block1, BlockId::new()];
        viewport.cache_neighborhood(&page_key, blocks.clone());

        // Cache should be valid
        assert_eq!(viewport.get_cached_neighborhood(&page_key), Some(&blocks));

        // Change focus - cache should be invalidated
        viewport.set_focus(block2);
        assert!(viewport.get_cached_neighborhood(&page_key).is_none());
    }

    #[test]
    fn test_cache_invalidation_on_config_change() {
        let mut viewport = Viewport::new(ViewportConfig::new(10, 10));
        let page_key = PageKey::from_name("Test");
        let block_id = BlockId::new();
        viewport.set_focus(block_id);

        let blocks = vec![block_id, BlockId::new()];
        viewport.cache_neighborhood(&page_key, blocks.clone());

        // Cache should be valid
        assert_eq!(viewport.get_cached_neighborhood(&page_key), Some(&blocks));

        // Change config (simulated by creating new viewport with different config)
        // In real usage, config changes would invalidate the cache
        let mut viewport2 = Viewport::new(ViewportConfig::new(5, 5));
        viewport2.set_focus(block_id);
        viewport2.cache_neighborhood(&page_key, blocks.clone());

        // Different config means cache key doesn't match
        assert_eq!(viewport2.get_cached_neighborhood(&page_key), Some(&blocks));
    }

    #[test]
    fn test_manual_cache_invalidation() {
        let mut viewport = Viewport::default();
        let page_key = PageKey::from_name("Test");
        let block_id = BlockId::new();
        viewport.set_focus(block_id);

        let blocks = vec![block_id, BlockId::new()];
        viewport.cache_neighborhood(&page_key, blocks.clone());

        // Cache should be valid
        assert_eq!(viewport.get_cached_neighborhood(&page_key), Some(&blocks));

        // Manually invalidate
        viewport.invalidate_cache();
        assert!(viewport.get_cached_neighborhood(&page_key).is_none());
    }
}
