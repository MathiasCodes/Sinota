use chrono::NaiveDate;

use super::ViewportRenderer;
use crate::core::document::{BlockId, PageKey};

impl<'a> ViewportRenderer<'a> {
    /// Collect blocks in the neighborhood around the focused block
    ///
    /// Single-page rendering currently keeps the full page available in
    /// depth-first order so row indices, scrolling, and mouse mapping remain
    /// stable across focus movement.
    ///
    /// Uses cached result if available and valid, otherwise computes and caches.
    ///
    /// # Arguments
    /// * `page_key` - Optional page key to collect blocks from. If None, uses the page of the focused block.
    pub fn collect_neighborhood(&mut self, page_key: Option<&PageKey>) -> Vec<BlockId> {
        let page = if let Some(key) = page_key {
            match self.document.get_page(key) {
                Some(p) => p,
                None => {
                    crate::core::logging::log_neighborhood_end(0);
                    return Vec::new();
                }
            }
        } else {
            let focus_id = match self.viewport.focused_block() {
                Some(id) => id,
                None => return Vec::new(),
            };

            match self.document.find_page_of_block(&focus_id) {
                Some(p) => p,
                None => {
                    crate::core::logging::log_neighborhood_end(0);
                    return Vec::new();
                }
            }
        };
        let rendered_page = page.key.clone();

        if let Some(cached) = self.viewport.get_cached_neighborhood(&rendered_page) {
            return cached.clone();
        }

        let focused_block = self.viewport.focused_block();

        if let Some(focus_id) = focused_block {
            crate::core::logging::log_neighborhood_start(&format!("{:?}", focus_id));
        } else if let Some(key) = page_key {
            crate::core::logging::log_neighborhood_start(key.as_str());
        }

        let blocks = self.collect_page_blocks(page);

        self.viewport
            .cache_neighborhood(&rendered_page, blocks.clone());

        let count = blocks.len();
        crate::core::logging::log_neighborhood_end(count);

        blocks
    }

    fn collect_page_blocks(&self, page: &crate::core::document::Page) -> Vec<BlockId> {
        let mut all_blocks = Vec::new();
        for &root_id in &page.root_blocks {
            self.collect_dfs(root_id, &mut all_blocks);
        }
        all_blocks
    }

    /// Collect blocks in depth-first order starting from a root
    ///
    /// Uses iterative approach with explicit stack to avoid stack overflow
    /// on deeply nested block hierarchies. Includes circular reference detection
    /// to prevent infinite loops.
    ///
    /// Circuit breaker: If more than 10 circular references are detected in a single
    /// DFS traversal, the traversal is aborted to prevent performance degradation.
    /// Collect blocks in depth-first order starting from `root_id`.
    /// `pub(super)` so that sibling submodules (e.g. `page_rows`) can call it.
    pub(super) fn collect_dfs(&self, root_id: BlockId, out: &mut Vec<BlockId>) {
        crate::core::logging::log_dfs_start(&format!("{:?}", root_id));

        let initial_count = out.len();
        let mut stack = vec![root_id];
        let mut visited = std::collections::HashSet::new();
        let mut circular_ref_count = 0;
        const MAX_CIRCULAR_REFS: usize = 10;

        while let Some(block_id) = stack.pop() {
            if !visited.insert(block_id) {
                circular_ref_count += 1;
                crate::core::logging::log_data_integrity_error(&format!(
                    "Circular child reference detected at block {:?} during DFS traversal (count: {})",
                    block_id, circular_ref_count
                ));

                if circular_ref_count >= MAX_CIRCULAR_REFS {
                    crate::core::logging::log_data_integrity_error(&format!(
                        "Circuit breaker triggered: {} circular references detected in DFS from {:?}. Aborting traversal.",
                        circular_ref_count, root_id
                    ));
                    break;
                }

                continue;
            }

            out.push(block_id);
            if let Some(block) = self.document.get_block(&block_id) {
                if block.collapsed {
                    continue;
                }
                for &child_id in block.children.iter().rev() {
                    stack.push(child_id);
                }
            }
        }

        let blocks_added = out.len() - initial_count;
        crate::core::logging::log_dfs_end(blocks_added);
    }

    /// Collect blocks for journal stream mode.
    /// Returns StreamBlocks including DateHeaders before each day's blocks.
    /// Days are sorted newest-first by default.
    pub fn collect_journal_stream_blocks(
        &self,
        date_range: &crate::core::view_mode::DateRange,
        newest_first: bool,
        today: NaiveDate,
    ) -> Vec<crate::core::view_mode::StreamBlock> {
        use crate::core::view_mode::{StreamBlock, parse_journal_date};

        let mut result = Vec::new();
        #[cfg(feature = "perf")]
        let mut header_count = 0usize;

        crate::perf_stream_days_loaded!(date_range.len());

        let dates: Vec<NaiveDate> = if newest_first {
            date_range.iter_newest_first().collect()
        } else {
            date_range.iter_oldest_first().collect()
        };

        for date in dates {
            let page_name = crate::core::journal::format_journal_filename(date);
            let page_key = PageKey::from_name(&page_name);

            if let Some(page) = self.document.get_page(&page_key)
                && parse_journal_date(page.key.as_str()).is_some()
            {
                let mut page_blocks = Vec::new();
                for &root_id in &page.root_blocks {
                    self.collect_dfs(root_id, &mut page_blocks);
                }

                let _ = today;

                result.push(StreamBlock::date_header(date));
                #[cfg(feature = "perf")]
                {
                    header_count += 1;
                }

                for block_id in page_blocks {
                    result.push(StreamBlock::content_block(block_id, page_key.clone(), date));
                }
            }
        }

        crate::perf_stream_blocks_collected!(result.len());
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_stream_headers_rendered(header_count);

        result
    }
}
