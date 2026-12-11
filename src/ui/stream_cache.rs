// Stream block cache for journal stream rendering
//
// Caches the result of collect_journal_stream_blocks() to avoid
// re-collecting blocks on every render cycle.

use crate::core::commands::types::{Invalidation, InvalidationSet};
use crate::core::document::{Document, PageKey};
use crate::core::view_mode::{DateRange, StreamBlock};
use chrono::NaiveDate;
use std::collections::HashMap;
use std::collections::VecDeque;

/// Cache key for stream blocks
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StreamCacheKey {
    /// Date range of loaded days
    range: DateRange,
    /// Whether blocks are sorted newest-first
    newest_first: bool,
}

const STREAM_CACHE_MAX_ENTRIES: usize = 64;

#[derive(Debug)]
struct StreamCacheEntry {
    blocks: Vec<StreamBlock>,
    sequence: u64,
}

/// Cache for collected stream blocks
///
/// Stores the result of collect_journal_stream_blocks() to avoid
/// re-collecting blocks on every render when nothing has changed.
#[derive(Debug)]
pub struct StreamBlockCache {
    cache: HashMap<StreamCacheKey, StreamCacheEntry>,
    insertion_order: VecDeque<(u64, StreamCacheKey)>,
    next_sequence: u64,
}

impl StreamBlockCache {
    /// Create a new empty stream block cache
    pub fn new() -> Self {
        StreamBlockCache {
            cache: HashMap::new(),
            insertion_order: VecDeque::new(),
            next_sequence: 0,
        }
    }

    /// Get cached stream blocks, or None if not cached
    pub fn get(&self, range: &DateRange, newest_first: bool) -> Option<&Vec<StreamBlock>> {
        let key = StreamCacheKey {
            range: range.clone(),
            newest_first,
        };
        self.cache.get(&key).map(|entry| &entry.blocks)
    }

    /// Insert stream blocks into the cache
    pub fn insert(&mut self, range: DateRange, newest_first: bool, blocks: Vec<StreamBlock>) {
        let key = StreamCacheKey {
            range,
            newest_first,
        };
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.insertion_order.push_back((sequence, key.clone()));
        self.cache
            .insert(key, StreamCacheEntry { blocks, sequence });
        self.evict_excess_entries();
    }

    /// Number of cached entries.
    pub fn len(&self) -> usize {
        self.cache.len()
    }

    /// Return true when the cache has no entries.
    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }

    /// Clear the entire cache
    pub fn clear(&mut self) {
        self.cache.clear();
        self.insertion_order.clear();
    }

    /// Invalidate cached ranges that include the given journal date.
    pub fn invalidate_date(&mut self, date: NaiveDate) {
        self.cache.retain(|key, _| !key.range.contains(date));
    }

    /// Invalidate cached ranges affected by a page change.
    pub fn invalidate_page(&mut self, page_key: &PageKey) {
        if let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str()) {
            self.invalidate_date(date);
        }
    }

    /// Apply invalidations from command execution
    ///
    /// Invalidation rules:
    /// - affected journal pages: remove only overlapping cached ranges
    /// - Block(id): fall back to document lookup when no page metadata is present
    /// - Viewport/Layout: keep cache (render/layout changes don't affect block collection)
    pub fn apply_invalidations(&mut self, invalidations: &InvalidationSet, document: &Document) {
        let mut affected_dates = Vec::new();

        for page_key in &invalidations.affected_pages {
            if let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str()) {
                affected_dates.push(date);
            }
        }

        for inv in &invalidations.invalidations {
            match inv {
                Invalidation::Block(block_id) => {
                    let Some(page_key) =
                        document.find_page_of_block(block_id).map(|page| &page.key)
                    else {
                        continue;
                    };
                    if let Some(date) =
                        crate::core::view_mode::parse_journal_date(page_key.as_str())
                    {
                        affected_dates.push(date);
                    }
                }
                Invalidation::Viewport | Invalidation::Layout => {}
            }
        }

        affected_dates.sort_unstable();
        affected_dates.dedup();
        for date in affected_dates {
            self.invalidate_date(date);
        }
    }

    fn evict_excess_entries(&mut self) {
        while self.cache.len() > STREAM_CACHE_MAX_ENTRIES {
            let Some((sequence, key)) = self.insertion_order.pop_front() else {
                break;
            };

            let should_remove = self
                .cache
                .get(&key)
                .is_some_and(|entry| entry.sequence == sequence);
            if should_remove {
                self.cache.remove(&key);
            }
        }
    }
}

impl Default for StreamBlockCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn test_cache_hit() {
        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range.clone(), true, blocks.clone());

        let cached = cache.get(&range, true);
        assert!(cached.is_some());
        assert_eq!(cached.unwrap().len(), 1);
    }

    #[test]
    fn test_cache_miss_different_range() {
        let mut cache = StreamBlockCache::new();
        let range1 = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );
        let range2 = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 14).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range1, true, blocks);

        assert!(cache.get(&range2, true).is_none());
    }

    #[test]
    fn test_cache_miss_different_order() {
        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range.clone(), true, blocks);

        assert!(cache.get(&range, false).is_none());
    }

    #[test]
    fn test_invalidation_block() {
        let mut document = Document::new();
        let page_key = document
            .get_or_create_page("2025_12_07".to_string())
            .key
            .clone();
        let block_id = document.create_block_with_text("hello");
        document.add_root_block_to_page(&page_key, block_id);
        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range.clone(), true, blocks);
        assert!(cache.get(&range, true).is_some());

        // Block invalidation should clear the cache
        let mut inv_set = InvalidationSet::new();
        inv_set.add_block(block_id);
        cache.apply_invalidations(&inv_set, &document);

        assert!(cache.get(&range, true).is_none());
    }

    #[test]
    fn test_invalidation_viewport() {
        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range.clone(), true, blocks);
        assert!(cache.get(&range, true).is_some());

        // Viewport invalidation should clear the cache
        let mut inv_set = InvalidationSet::new();
        inv_set.add_viewport();
        let document = Document::new();
        cache.apply_invalidations(&inv_set, &document);

        assert!(cache.get(&range, true).is_some());
    }

    #[test]
    fn test_invalidation_layout_preserves_cache() {
        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        let blocks = vec![StreamBlock::date_header(
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        )];

        cache.insert(range.clone(), true, blocks);
        assert!(cache.get(&range, true).is_some());

        // Layout invalidation should NOT clear the cache
        let mut inv_set = InvalidationSet::new();
        inv_set.add_layout();
        let document = Document::new();
        cache.apply_invalidations(&inv_set, &document);

        assert!(cache.get(&range, true).is_some());
    }

    #[test]
    fn test_invalidation_only_removes_overlapping_journal_ranges() {
        let mut document = Document::new();
        let page_one = document
            .get_or_create_page("2025_12_02".to_string())
            .key
            .clone();
        let page_two = document
            .get_or_create_page("2025_12_06".to_string())
            .key
            .clone();
        let block_one = document.create_block_with_text("first");
        let block_two = document.create_block_with_text("second");
        document.add_root_block_to_page(&page_one, block_one);
        document.add_root_block_to_page(&page_two, block_two);

        let mut cache = StreamBlockCache::new();
        let early_range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 3).unwrap(),
        );
        let late_range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 5).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );

        cache.insert(
            early_range.clone(),
            true,
            vec![StreamBlock::content_block(
                block_one,
                page_one.clone(),
                NaiveDate::from_ymd_opt(2025, 12, 2).unwrap(),
            )],
        );
        cache.insert(
            late_range.clone(),
            true,
            vec![StreamBlock::content_block(
                block_two,
                page_two.clone(),
                NaiveDate::from_ymd_opt(2025, 12, 6).unwrap(),
            )],
        );

        let mut inv_set = InvalidationSet::new();
        inv_set.add_block(block_one);
        cache.apply_invalidations(&inv_set, &document);

        assert!(cache.get(&early_range, true).is_none());
        assert!(cache.get(&late_range, true).is_some());
    }

    #[test]
    fn test_non_journal_pages_do_not_invalidate_stream_cache() {
        let mut document = Document::new();
        let page_key = document
            .get_or_create_page("Projects".to_string())
            .key
            .clone();
        let block_id = document.create_block_with_text("hello");
        document.add_root_block_to_page(&page_key, block_id);

        let mut cache = StreamBlockCache::new();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
        );
        cache.insert(
            range.clone(),
            true,
            vec![StreamBlock::date_header(
                NaiveDate::from_ymd_opt(2025, 12, 7).unwrap(),
            )],
        );

        let mut inv_set = InvalidationSet::new();
        inv_set.add_block(block_id);
        cache.apply_invalidations(&inv_set, &document);

        assert!(cache.get(&range, true).is_some());
    }

    #[test]
    fn test_stream_cache_capacity_is_bounded() {
        let mut cache = StreamBlockCache::new();

        for day in 1..=(STREAM_CACHE_MAX_ENTRIES as u32 + 4) {
            let start = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
            let date = start + chrono::Duration::days(day as i64);
            cache.insert(
                DateRange::single(date),
                true,
                vec![StreamBlock::date_header(date)],
            );
        }

        assert_eq!(cache.len(), STREAM_CACHE_MAX_ENTRIES);
    }
}
