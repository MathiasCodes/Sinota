// Public API for future features
#![allow(dead_code)]

// Cache for syntax highlighting results keyed by (block_id, revision, theme,
// render text variant).
//
// We cache per logical line to avoid re-running syntect on every render pass.
// Entries are invalidated automatically when a block revision changes
// (different cache key) or explicitly via `invalidate_block`.

use crate::core::cache::{BlockCache, CacheKey, RenderTextVariant};
use crate::core::commands::InvalidationSet;
use crate::core::document::BlockId;
use crate::ui::renderer::types::VisualSpan;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CachedHighlightLine {
    /// Start offset of the line in display coordinates
    pub display_start: usize,
    /// End offset (exclusive) of the line in display coordinates
    pub display_end: usize,
    /// Visual spans covering the full logical line (offsets relative to line start)
    pub spans: Vec<VisualSpan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct HighlightCacheKey {
    block_id: BlockId,
    revision: u64,
    theme: String,
    variant: RenderTextVariant,
}

impl CacheKey for HighlightCacheKey {
    fn block_id(&self) -> BlockId {
        self.block_id
    }
}

/// Highlight cache keyed by block, revision, and theme name.
#[derive(Debug, Default)]
pub struct SyntaxHighlightCache {
    cache: BlockCache<HighlightCacheKey, HashMap<usize, CachedHighlightLine>>,
}

impl SyntaxHighlightCache {
    pub fn new() -> Self {
        Self {
            cache: BlockCache::new(),
        }
    }

    /// Retrieve a cached line if present.
    pub fn get_line(
        &self,
        block_id: BlockId,
        revision: u64,
        theme: &str,
        variant: RenderTextVariant,
        line_idx: usize,
    ) -> Option<&CachedHighlightLine> {
        let key = HighlightCacheKey {
            block_id,
            revision,
            theme: theme.to_string(),
            variant,
        };
        self.cache.get(&key).and_then(|lines| lines.get(&line_idx))
    }

    /// Insert a highlighted line into the cache.
    pub fn insert_line(
        &mut self,
        block_id: BlockId,
        revision: u64,
        theme: &str,
        variant: RenderTextVariant,
        line_idx: usize,
        line: CachedHighlightLine,
    ) {
        let key = HighlightCacheKey {
            block_id,
            revision,
            theme: theme.to_string(),
            variant,
        };
        if !self.cache.contains_key(&key) {
            // Drop stale revisions/themes for this block before inserting the
            // first line for a new revision/theme; other text variants of the
            // same revision and theme stay cached.
            self.cache.retain(|cached| {
                cached.block_id != block_id
                    || (cached.revision == revision && cached.theme == theme)
            });
        }
        let entry = self.cache.get(&key).cloned().unwrap_or_else(HashMap::new);
        let mut entry = entry;
        entry.insert(line_idx, line);
        self.cache.insert(key, entry);
    }

    /// Invalidate all cached lines for a block.
    pub fn invalidate_block(&mut self, block_id: BlockId) {
        self.cache.invalidate_block(block_id);
    }

    /// Clear the cache entirely.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Apply command invalidations (same pattern as other caches).
    pub fn apply_invalidations(&mut self, invalidations: &InvalidationSet) {
        for inv in &invalidations.invalidations {
            if let crate::core::commands::Invalidation::Block(block_id) = inv {
                self.invalidate_block(*block_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(display_start: usize) -> CachedHighlightLine {
        CachedHighlightLine {
            display_start,
            display_end: display_start + 4,
            spans: Vec::new(),
        }
    }

    #[test]
    fn text_variants_of_one_block_revision_and_theme_stay_apart() {
        use RenderTextVariant::{Source, TaskCockpit, TaskCockpitCompact};

        let mut cache = SyntaxHighlightCache::new();
        let block_id = BlockId::new();

        cache.insert_line(block_id, 1, "theme", Source, 2, line(30));
        assert!(
            cache
                .get_line(block_id, 1, "theme", TaskCockpit, 2)
                .is_none()
        );
        cache.insert_line(block_id, 1, "theme", TaskCockpit, 2, line(12));

        let start = |cache: &SyntaxHighlightCache, variant| {
            cache
                .get_line(block_id, 1, "theme", variant, 2)
                .map(|line| line.display_start)
        };
        assert_eq!(start(&cache, Source), Some(30));
        assert_eq!(start(&cache, TaskCockpit), Some(12));
        assert_eq!(start(&cache, TaskCockpitCompact), None);
        cache.insert_line(block_id, 1, "theme", TaskCockpitCompact, 2, line(17));
        assert_eq!(start(&cache, TaskCockpitCompact), Some(17));
        assert_eq!(start(&cache, TaskCockpit), Some(12));

        // A new revision drops stale entries of every variant.
        cache.insert_line(block_id, 2, "theme", Source, 2, line(31));
        assert_eq!(start(&cache, TaskCockpit), None);
        assert_eq!(start(&cache, Source), None);

        cache.insert_line(block_id, 2, "theme", TaskCockpit, 2, line(13));
        cache.invalidate_block(block_id);
        assert!(cache.get_line(block_id, 2, "theme", Source, 2).is_none());
        assert!(
            cache
                .get_line(block_id, 2, "theme", TaskCockpit, 2)
                .is_none()
        );
    }
}
