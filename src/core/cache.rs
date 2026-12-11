// Public API for future features
#![allow(dead_code)]

// Cache abstraction for block-based caches
//
// Provides a common interface for caches that store data keyed by block ID
// and revision, with support for invalidation strategies.

use crate::core::document::BlockId;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

/// Which presentation of a block's text a render cache entry was derived
/// from.
///
/// Block-keyed render caches include the variant in their key so that a
/// presentation-only text derived from a block never serves, or is served
/// from, the entries of its ordinary rendering. Block invalidation and
/// clearing still remove every variant of a block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RenderTextVariant {
    /// The block's source text, as rendered in pages, streams and backlinks.
    #[default]
    Source,
    /// The task cockpit Task column text (`spec/180-task-cockpit.md` §3.4).
    TaskCockpit,
    /// The task cockpit compact-layout text for narrow viewports: like
    /// [`Self::TaskCockpit`], but keeping the leading status keyword
    /// (`spec/180-task-cockpit.md` §3.4, narrow viewports).
    TaskCockpitCompact,
}

impl RenderTextVariant {
    /// Whether this is one of the task cockpit presentations.
    pub fn is_task_cockpit(self) -> bool {
        matches!(self, Self::TaskCockpit | Self::TaskCockpitCompact)
    }
}

/// Trait for cache keys that include a block ID
pub trait CacheKey: Clone + Eq + Hash {
    /// Get the block ID from this cache key
    fn block_id(&self) -> BlockId;
}

/// Generic block-based cache with invalidation support
///
/// This provides common cache operations for any cache that stores data
/// keyed by block ID and revision.
#[derive(Debug, Clone)]
pub struct BlockCache<K: CacheKey, V> {
    cache: HashMap<K, CacheEntry<V>>,
    insertion_order: VecDeque<(u64, K)>,
    max_entries: Option<usize>,
    next_sequence: u64,
}

#[derive(Debug, Clone)]
struct CacheEntry<V> {
    value: V,
    sequence: u64,
}

impl<K: CacheKey, V> BlockCache<K, V> {
    /// Create a new empty cache
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            insertion_order: VecDeque::new(),
            max_entries: None,
            next_sequence: 0,
        }
    }

    /// Create a new cache with an explicit maximum number of entries.
    pub fn with_capacity_limit(max_entries: usize) -> Self {
        Self {
            cache: HashMap::new(),
            insertion_order: VecDeque::new(),
            max_entries: Some(max_entries.max(1)),
            next_sequence: 0,
        }
    }

    /// Get a value from the cache
    pub fn get(&self, key: &K) -> Option<&V> {
        self.cache.get(key).map(|entry| &entry.value)
    }

    /// Insert a value into the cache
    pub fn insert(&mut self, key: K, value: V) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.insertion_order.push_back((sequence, key.clone()));
        self.cache.insert(key, CacheEntry { value, sequence });
        self.evict_excess_entries();
    }

    /// Check if a key exists in the cache
    pub fn contains_key(&self, key: &K) -> bool {
        self.cache.contains_key(key)
    }

    /// Number of cached entries
    pub fn len(&self) -> usize {
        self.cache.len()
    }

    /// Check if the cache is empty
    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }

    /// Invalidate all entries for a specific block
    pub fn invalidate_block(&mut self, block_id: BlockId) {
        self.cache.retain(|key, _| key.block_id() != block_id);
    }

    /// Keep only the entries whose key satisfies `keep`.
    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.cache.retain(|key, _| keep(key));
    }

    /// Clear the entire cache
    pub fn clear(&mut self) {
        self.cache.clear();
        self.insertion_order.clear();
    }

    fn evict_excess_entries(&mut self) {
        let Some(max_entries) = self.max_entries else {
            return;
        };

        while self.cache.len() > max_entries {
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

impl<K: CacheKey, V> Default for BlockCache<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct TestKey {
        block_id: BlockId,
        revision: u64,
    }

    impl CacheKey for TestKey {
        fn block_id(&self) -> BlockId {
            self.block_id
        }
    }

    #[test]
    fn test_cache_basic_operations() {
        let mut cache = BlockCache::<TestKey, String>::new();
        let block_id = BlockId::new();
        let key = TestKey {
            block_id,
            revision: 1,
        };

        // Insert and get
        cache.insert(key.clone(), "value".to_string());
        assert_eq!(cache.get(&key), Some(&"value".to_string()));
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn test_cache_invalidate_block() {
        let mut cache = BlockCache::<TestKey, String>::new();
        let block1 = BlockId::new();
        let block2 = BlockId::new();

        cache.insert(
            TestKey {
                block_id: block1,
                revision: 1,
            },
            "v1".to_string(),
        );
        cache.insert(
            TestKey {
                block_id: block1,
                revision: 2,
            },
            "v2".to_string(),
        );
        cache.insert(
            TestKey {
                block_id: block2,
                revision: 1,
            },
            "v3".to_string(),
        );

        assert_eq!(cache.len(), 3);

        // Invalidate block1
        cache.invalidate_block(block1);
        assert_eq!(cache.len(), 1);
        assert!(
            cache
                .get(&TestKey {
                    block_id: block1,
                    revision: 1
                })
                .is_none()
        );
        assert!(
            cache
                .get(&TestKey {
                    block_id: block2,
                    revision: 1
                })
                .is_some()
        );
    }

    #[test]
    fn test_cache_clear() {
        let mut cache = BlockCache::<TestKey, String>::new();
        let block_id = BlockId::new();

        cache.insert(
            TestKey {
                block_id,
                revision: 1,
            },
            "v1".to_string(),
        );
        cache.insert(
            TestKey {
                block_id,
                revision: 2,
            },
            "v2".to_string(),
        );

        assert_eq!(cache.len(), 2);
        cache.clear();
        assert_eq!(cache.len(), 0);
        assert!(cache.is_empty());
    }

    #[test]
    fn test_cache_capacity_limit_evicts_oldest_live_entry() {
        let mut cache = BlockCache::<TestKey, String>::with_capacity_limit(2);
        let block1 = BlockId::new();
        let block2 = BlockId::new();
        let block3 = BlockId::new();

        cache.insert(
            TestKey {
                block_id: block1,
                revision: 1,
            },
            "v1".to_string(),
        );
        cache.insert(
            TestKey {
                block_id: block2,
                revision: 1,
            },
            "v2".to_string(),
        );
        cache.insert(
            TestKey {
                block_id: block3,
                revision: 1,
            },
            "v3".to_string(),
        );

        assert_eq!(cache.len(), 2);
        assert!(
            cache
                .get(&TestKey {
                    block_id: block1,
                    revision: 1
                })
                .is_none()
        );
        assert!(
            cache
                .get(&TestKey {
                    block_id: block2,
                    revision: 1
                })
                .is_some()
        );
        assert!(
            cache
                .get(&TestKey {
                    block_id: block3,
                    revision: 1
                })
                .is_some()
        );
    }
}
