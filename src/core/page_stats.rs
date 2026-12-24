//! Page statistics computation and caching for status bar display.
//!
//! This module provides efficient computation and formatting of page-level statistics:
//! - Character count (raw text length)
//! - Backlink count (number of blocks linking to this page)
//! - Last modified time (file mtime)

use std::time::{Duration, SystemTime};

use crate::core::document::{BlockId, Document, Page, PageKey};
use crate::core::index::LinkIndex;

/// Statistics for a single page, used by the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageStats {
    /// Total character count (raw text, including formatting markers)
    pub char_count: usize,
    /// Number of blocks that link to this page
    pub backlink_count: usize,
    /// Last modified time (file mtime)
    pub last_modified: Option<SystemTime>,
}

impl PageStats {
    /// Create empty statistics (for initialization)
    pub fn empty() -> Self {
        Self {
            char_count: 0,
            backlink_count: 0,
            last_modified: None,
        }
    }

    /// Compute statistics for a page
    ///
    /// Computes:
    /// - Character count: sum of all block text lengths (raw, including formatting)
    /// - Backlink count: number of blocks that link to this page (from LinkIndex)
    /// - Last modified: file mtime from filesystem
    ///
    /// Returns None if the page doesn't exist in the document.
    pub fn compute(
        document: &Document,
        link_index: &LinkIndex,
        page_key: &PageKey,
        workspace_dir: &std::path::Path,
        persistence_config: &crate::core::config::PersistenceConfig,
    ) -> Option<Self> {
        // Get the page
        let page = document.get_page(page_key)?;

        // Compute character count: sum of all block text lengths (recursive)
        let mut char_count = 0;
        for &root_id in &page.root_blocks {
            Self::count_chars_recursive(document, root_id, &mut char_count);
        }

        // Compute backlink count: query LinkIndex
        let backlink_count = link_index.get_page_backlinks(page_key).len();

        // Compute last modified: read file mtime from filesystem
        let last_modified = Self::read_file_mtime(page, workspace_dir, persistence_config);

        Some(Self {
            char_count,
            backlink_count,
            last_modified,
        })
    }

    /// Recursively count characters in a block and all its children
    fn count_chars_recursive(document: &Document, block_id: BlockId, total: &mut usize) {
        if let Some(block) = document.get_block(&block_id) {
            *total += block.text_len_bytes();
            for &child_id in &block.children {
                Self::count_chars_recursive(document, child_id, total);
            }
        }
    }

    /// Read file mtime from filesystem
    ///
    /// Returns None if the file doesn't exist or mtime cannot be read.
    fn read_file_mtime(
        page: &Page,
        workspace_dir: &std::path::Path,
        persistence_config: &crate::core::config::PersistenceConfig,
    ) -> Option<SystemTime> {
        use crate::core::persistence::page_file_path_for_page;

        // ensure_dirs = false because this is a read operation (get file mtime)
        let file_path = page_file_path_for_page(
            page,
            workspace_dir,
            persistence_config,
            false, // ensure_dirs: don't create directories for read operations
        )
        .ok()?;

        std::fs::metadata(&file_path)
            .ok()
            .and_then(|m| m.modified().ok())
    }

    /// Format character count with thousand abbreviations (k, M)
    ///
    /// Rules:
    /// - < 1,000: "999 chars"
    /// - < 10,000: "9.9k chars"
    /// - < 100,000: "99k chars"
    /// - < 1,000,000: "999k chars"
    /// - >= 1,000,000: "9.9M chars"
    pub fn format_char_count(count: usize) -> String {
        if count < 1_000 {
            format!("{} chars", count)
        } else if count < 10_000 {
            format!("{:.1}k chars", count as f64 / 1_000.0)
        } else if count < 1_000_000 {
            format!("{}k chars", count / 1_000)
        } else {
            format!("{:.1}M chars", count as f64 / 1_000_000.0)
        }
    }

    /// Format backlink count with singular/plural
    ///
    /// Rules:
    /// - 0: "0 backlinks"
    /// - 1: "1 backlink"
    /// - 2+: "N backlinks"
    pub fn format_backlink_count(count: usize) -> String {
        if count == 1 {
            "1 backlink".to_string()
        } else {
            format!("{} backlinks", count)
        }
    }

    /// Duration until `format_relative_time(time)` would produce a different string.
    ///
    /// Returns `None` once the age has crossed the 4-week boundary, because the
    /// formatter switches to an absolute date that does not change on an
    /// interactive timescale. The caller can use the returned duration as a
    /// deadline for scheduling the next re-render of the status bar.
    pub fn next_relative_time_change(time: SystemTime) -> Option<Duration> {
        const MIN: u64 = 60;
        const HOUR: u64 = 60 * MIN;
        const DAY: u64 = 24 * HOUR;
        const WEEK: u64 = 7 * DAY;
        const FOUR_WEEKS: u64 = 4 * WEEK;

        let elapsed_secs = SystemTime::now()
            .duration_since(time)
            .unwrap_or(Duration::ZERO)
            .as_secs();

        let secs_until_change = if elapsed_secs < MIN {
            MIN - elapsed_secs
        } else if elapsed_secs < HOUR {
            MIN - (elapsed_secs % MIN)
        } else if elapsed_secs < DAY {
            HOUR - (elapsed_secs % HOUR)
        } else if elapsed_secs < WEEK {
            DAY - (elapsed_secs % DAY)
        } else if elapsed_secs < FOUR_WEEKS {
            WEEK - (elapsed_secs % WEEK)
        } else {
            return None;
        };

        Some(Duration::from_secs(secs_until_change))
    }

    /// Format relative time from SystemTime to now
    ///
    /// Rules:
    /// - < 60 seconds: "just now"
    /// - < 60 minutes: "Xm ago"
    /// - < 24 hours: "Xh ago"
    /// - < 7 days: "Xd ago"
    /// - < 4 weeks: "Xw ago"
    /// - Older: Absolute date ("Dec 31")
    pub fn format_relative_time(time: SystemTime) -> String {
        let now = SystemTime::now();

        // Handle future times (shouldn't happen, but be defensive)
        let elapsed = match now.duration_since(time) {
            Ok(d) => d,
            Err(_) => return "just now".to_string(),
        };

        let secs = elapsed.as_secs();

        if secs < 60 {
            "just now".to_string()
        } else if secs < 3600 {
            // < 60 minutes
            format!("{}m ago", secs / 60)
        } else if secs < 86400 {
            // < 24 hours
            format!("{}h ago", secs / 3600)
        } else if secs < 604800 {
            // < 7 days
            format!("{}d ago", secs / 86400)
        } else if secs < 2_419_200 {
            // < 4 weeks (28 days)
            format!("{}w ago", secs / 604800)
        } else {
            // Older: format as absolute date (e.g., "2024-01-15")
            use chrono::{DateTime, Local};
            let datetime: DateTime<Local> = time.into();
            datetime.format("%Y-%m-%d").to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_format_char_count() {
        assert_eq!(PageStats::format_char_count(0), "0 chars");
        assert_eq!(PageStats::format_char_count(999), "999 chars");
        assert_eq!(PageStats::format_char_count(1_000), "1.0k chars");
        assert_eq!(PageStats::format_char_count(1_500), "1.5k chars");
        assert_eq!(PageStats::format_char_count(9_999), "10.0k chars");
        assert_eq!(PageStats::format_char_count(10_000), "10k chars");
        assert_eq!(PageStats::format_char_count(99_999), "99k chars");
        assert_eq!(PageStats::format_char_count(100_000), "100k chars");
        assert_eq!(PageStats::format_char_count(999_999), "999k chars");
        assert_eq!(PageStats::format_char_count(1_000_000), "1.0M chars");
        assert_eq!(PageStats::format_char_count(1_500_000), "1.5M chars");
    }

    #[test]
    fn test_format_backlink_count() {
        assert_eq!(PageStats::format_backlink_count(0), "0 backlinks");
        assert_eq!(PageStats::format_backlink_count(1), "1 backlink");
        assert_eq!(PageStats::format_backlink_count(2), "2 backlinks");
        assert_eq!(PageStats::format_backlink_count(100), "100 backlinks");
    }

    #[test]
    fn test_format_relative_time() {
        let now = SystemTime::now();

        // Just now
        assert_eq!(PageStats::format_relative_time(now), "just now");

        // Minutes ago
        let two_min_ago = now - Duration::from_secs(120);
        assert_eq!(PageStats::format_relative_time(two_min_ago), "2m ago");

        // Hours ago
        let five_hours_ago = now - Duration::from_secs(5 * 3600);
        assert_eq!(PageStats::format_relative_time(five_hours_ago), "5h ago");

        // Days ago
        let three_days_ago = now - Duration::from_secs(3 * 86400);
        assert_eq!(PageStats::format_relative_time(three_days_ago), "3d ago");

        // Weeks ago
        let two_weeks_ago = now - Duration::from_secs(14 * 86400);
        assert_eq!(PageStats::format_relative_time(two_weeks_ago), "2w ago");

        // Long ago (> 4 weeks) - now shows absolute date
        let long_ago = now - Duration::from_secs(30 * 86400);
        let result = PageStats::format_relative_time(long_ago);
        // Should be formatted as YYYY-MM-DD (e.g., "2026-01-05")
        assert!(
            result.len() == 10,
            "Expected date format YYYY-MM-DD, got: {}",
            result
        );
        assert!(
            result.contains('-'),
            "Expected date with dashes, got: {}",
            result
        );

        // Future time (defensive)
        let future = now + Duration::from_secs(3600);
        assert_eq!(PageStats::format_relative_time(future), "just now");
    }

    #[test]
    fn test_next_relative_time_change_just_now_bucket() {
        let now = SystemTime::now();

        // Fresh: next change is at the 60s boundary.
        let d = PageStats::next_relative_time_change(now).unwrap();
        assert!(d.as_secs() <= 60 && d.as_secs() >= 59);

        // 30s old: 30s until the "just now" → "1m ago" transition.
        let d = PageStats::next_relative_time_change(now - Duration::from_secs(30)).unwrap();
        assert!(d.as_secs() >= 29 && d.as_secs() <= 31);
    }

    #[test]
    fn test_next_relative_time_change_minute_bucket() {
        let now = SystemTime::now();

        // 59s old: 1s until "just now" → "1m ago".
        let d = PageStats::next_relative_time_change(now - Duration::from_secs(59)).unwrap();
        assert!(d.as_secs() <= 2);

        // 90s old ("1m ago"): 30s until "2m ago".
        let d = PageStats::next_relative_time_change(now - Duration::from_secs(90)).unwrap();
        assert!(d.as_secs() >= 29 && d.as_secs() <= 31);
    }

    #[test]
    fn test_next_relative_time_change_hour_bucket() {
        let now = SystemTime::now();

        // 1h10m old ("1h ago"): ~50m until "2h ago".
        let age = Duration::from_secs(3600 + 10 * 60);
        let d = PageStats::next_relative_time_change(now - age).unwrap();
        assert!(d.as_secs() >= 50 * 60 - 1 && d.as_secs() <= 50 * 60 + 1);
    }

    #[test]
    fn test_next_relative_time_change_day_bucket() {
        let now = SystemTime::now();

        // 1d6h old ("1d ago"): 18h until "2d ago".
        let age = Duration::from_secs(86400 + 6 * 3600);
        let d = PageStats::next_relative_time_change(now - age).unwrap();
        assert!(d.as_secs() >= 18 * 3600 - 1 && d.as_secs() <= 18 * 3600 + 1);
    }

    #[test]
    fn test_next_relative_time_change_week_bucket() {
        let now = SystemTime::now();

        // 8d old ("1w ago"): 6d until "2w ago".
        let age = Duration::from_secs(8 * 86400);
        let d = PageStats::next_relative_time_change(now - age).unwrap();
        assert!(d.as_secs() >= 6 * 86400 - 1 && d.as_secs() <= 6 * 86400 + 1);
    }

    #[test]
    fn test_next_relative_time_change_absolute_date_is_none() {
        let now = SystemTime::now();

        // > 4 weeks: formatter shows absolute date, no interactive re-render needed.
        let age = Duration::from_secs(30 * 86400);
        assert!(PageStats::next_relative_time_change(now - age).is_none());
    }

    #[test]
    fn test_next_relative_time_change_future_time_is_defensive() {
        let now = SystemTime::now();

        // Future mtime (clock skew / filesystem quirk): treat as age 0, fire at 60s.
        let d = PageStats::next_relative_time_change(now + Duration::from_secs(3600)).unwrap();
        assert!(d.as_secs() <= 60 && d.as_secs() >= 59);
    }

    #[test]
    fn test_compute_empty_page() {
        use crate::core::config::AppConfig;
        use crate::core::document::Document;
        use crate::core::index::LinkIndex;
        use crate::core::workspace_state::default_workspace_dir;

        let mut doc = Document::new();
        let page_key = crate::core::document::PageKey::from_name("Test Page");
        doc.get_or_create_page("Test Page".to_string());

        let index = LinkIndex::new();
        let config = AppConfig::default();
        let workspace_dir = default_workspace_dir();

        let stats =
            PageStats::compute(&doc, &index, &page_key, &workspace_dir, &config.persistence)
                .unwrap();
        assert_eq!(stats.char_count, 0);
        assert_eq!(stats.backlink_count, 0);
        // last_modified will be None if file doesn't exist
    }

    #[test]
    fn test_compute_with_blocks() {
        use crate::core::config::AppConfig;
        use crate::core::document::Document;
        use crate::core::index::LinkIndex;
        use crate::core::workspace_state::default_workspace_dir;

        let mut doc = Document::new();
        let page_key = crate::core::document::PageKey::from_name("Test Page");
        doc.get_or_create_page("Test Page".to_string());

        // Create blocks with text
        let block1 = doc.create_block_with_text("Hello"); // 5 chars
        let block2 = doc.create_block_with_text("World!"); // 6 chars
        doc.add_root_block_to_page(&page_key, block1);
        doc.add_root_block_to_page(&page_key, block2);

        let index = LinkIndex::new();
        let config = AppConfig::default();
        let workspace_dir = default_workspace_dir();

        let stats =
            PageStats::compute(&doc, &index, &page_key, &workspace_dir, &config.persistence)
                .unwrap();
        assert_eq!(stats.char_count, 11); // 5 + 6
        assert_eq!(stats.backlink_count, 0);
    }

    #[test]
    fn test_compute_with_nested_blocks() {
        use crate::core::config::AppConfig;
        use crate::core::document::Document;
        use crate::core::index::LinkIndex;
        use crate::core::workspace_state::default_workspace_dir;

        let mut doc = Document::new();
        let page_key = crate::core::document::PageKey::from_name("Test Page");
        doc.get_or_create_page("Test Page".to_string());

        // Create nested blocks
        let root = doc.create_block_with_text("Root"); // 4 chars
        let child1 = doc.create_block_with_text("Child1"); // 6 chars
        let child2 = doc.create_block_with_text("Child2"); // 6 chars

        doc.add_root_block_to_page(&page_key, root);
        doc.set_parent(&child1, Some(root));
        doc.set_parent(&child2, Some(root));

        let index = LinkIndex::new();
        let config = AppConfig::default();
        let workspace_dir = default_workspace_dir();

        let stats =
            PageStats::compute(&doc, &index, &page_key, &workspace_dir, &config.persistence)
                .unwrap();
        assert_eq!(stats.char_count, 16); // 4 + 6 + 6
        assert_eq!(stats.backlink_count, 0);
    }

    #[test]
    fn test_compute_reads_the_time_of_the_page_own_file() {
        use crate::core::config::AppConfig;
        use crate::core::persistence::load_document;

        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("README.md");
        std::fs::write(&path, "- text\n").unwrap();
        let config = AppConfig::default();
        let document = load_document(workspace.path(), &config).unwrap();

        let stats = PageStats::compute(
            &document,
            &LinkIndex::new(),
            &PageKey::from_name("README"),
            workspace.path(),
            &config.persistence,
        )
        .unwrap();

        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(stats.last_modified, Some(modified));
    }

    #[test]
    fn test_compute_nonexistent_page() {
        use crate::core::config::AppConfig;
        use crate::core::document::Document;
        use crate::core::index::LinkIndex;
        use crate::core::workspace_state::default_workspace_dir;

        let doc = Document::new();
        let page_key = crate::core::document::PageKey::from_name("Nonexistent");
        let index = LinkIndex::new();
        let config = AppConfig::default();
        let workspace_dir = default_workspace_dir();

        let stats =
            PageStats::compute(&doc, &index, &page_key, &workspace_dir, &config.persistence);
        assert!(stats.is_none());
    }
}
