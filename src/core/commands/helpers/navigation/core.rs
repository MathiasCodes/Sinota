use crate::core::commands::CommandExecutor;
use crate::core::document::{BlockId, PageKey};
use crate::core::journal::format_journal_filename;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};
#[cfg(feature = "perf")]
use crate::perf_nav_blocks_considered;

use super::missing_blocks::NO_TARGET;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::core::commands) struct SinglePageNavTarget {
    pub block_id: BlockId,
    pub context: SinglePageCursorContext,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::core::commands) struct StreamNavTarget {
    pub block_id: BlockId,
    pub context: StreamCursorContext,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn first_block_in_view(&self) -> Option<BlockId> {
        match &self.view_mode {
            ViewMode::SinglePage(page_key) => self.document.get_page(page_key).and_then(|p| {
                self.first_existing_block(
                    self.document.displayed_root_blocks(p).iter().copied(),
                    "first_block_in_view.root",
                )
            }),
            ViewMode::JournalStream { loaded_range, .. } => {
                for date in loaded_range.iter_newest_first() {
                    let page_name = format_journal_filename(date);
                    let page_key = PageKey::from_name(&page_name);
                    if let Some(page) = self.document.get_page(&page_key)
                        && let Some(root) = self.first_existing_block(
                            self.document.displayed_root_blocks(page).iter().copied(),
                            "first_block_in_view.root",
                        )
                    {
                        return Some(root);
                    }
                }
                None
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => None,
            // BEV-7: BlockExcerpt navigation boundary — root block is first and last.
            ViewMode::BlockExcerpt { root_block_id, .. } => Some(*root_block_id),
        }
    }

    /// Get the last block in the current view
    pub(in crate::core::commands) fn last_block_in_view(&self) -> Option<BlockId> {
        match &self.view_mode {
            ViewMode::SinglePage(page_key) => self.document.get_page(page_key).and_then(|p| {
                self.first_existing_block(
                    self.document.displayed_root_blocks(p).iter().rev().copied(),
                    "last_block_in_view.root",
                )
            }),
            ViewMode::JournalStream { loaded_range, .. } => {
                for date in loaded_range.iter_oldest_first() {
                    let page_name = format_journal_filename(date);
                    let page_key = PageKey::from_name(&page_name);
                    if let Some(page) = self.document.get_page(&page_key)
                        && let Some(root) = self.first_existing_block(
                            self.document
                                .displayed_root_blocks(page)
                                .iter()
                                .rev()
                                .copied(),
                            "last_block_in_view.root",
                        )
                    {
                        // Use deepest last descendant to mirror MoveUp behavior
                        return self.deepest_last_descendant(root);
                    }
                }
                None
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => None,
            // BEV-7: BlockExcerpt navigation boundary — root block is first and last at this stage.
            ViewMode::BlockExcerpt { root_block_id, .. } => {
                let root =
                    self.first_existing_block([*root_block_id], "last_block_in_view.excerpt_root")?;
                self.deepest_last_descendant(root).or(Some(root))
            }
        }
    }

    /// Find the previous block in visual order (depth-first) within the same page.
    pub(in crate::core::commands) fn previous_block_in_page(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        let block = self.nav_block(block_id, "previous_block_in_page.current", NO_TARGET)?;
        #[cfg(feature = "perf")]
        let mut visited = 0usize;

        if let Some(parent_id) = block.parent {
            let parent = self.nav_block(parent_id, "previous_block_in_page.parent", NO_TARGET)?;
            #[cfg(feature = "perf")]
            {
                visited += 1;
            }
            let Some(idx) = parent.children.iter().position(|&id| id == block_id) else {
                self.log_unlisted_block(block_id, "previous_block_in_page.parent_children");
                return None;
            };
            if let Some(prev) = self.first_existing_block(
                parent.children[..idx].iter().rev().copied(),
                "previous_block_in_page.sibling",
            ) {
                let desc = self.deepest_last_descendant(prev);
                #[cfg(feature = "perf")]
                {
                    perf_nav_blocks_considered!(visited);
                }
                return desc;
            } else {
                #[cfg(feature = "perf")]
                {
                    perf_nav_blocks_considered!(visited + 1);
                }
                return Some(parent_id);
            }
        }

        // A root block without a page is not an error and is not logged.
        let page = self.document.find_page_of_block(&block_id)?;
        let Some(pos) = page.root_blocks.iter().position(|&id| id == block_id) else {
            self.log_unlisted_block(block_id, "previous_block_in_page.page_roots");
            return None;
        };
        let hidden = self.document.hidden_root_count(page).min(pos);
        if let Some(prev) = self.first_existing_block(
            page.root_blocks[hidden..pos].iter().rev().copied(),
            "previous_block_in_page.root",
        ) {
            #[cfg(feature = "perf")]
            {
                visited += 1;
            }
            let desc = self.deepest_last_descendant(prev);
            #[cfg(feature = "perf")]
            {
                perf_nav_blocks_considered!(visited);
            }
            return desc;
        }

        #[cfg(feature = "perf")]
        {
            perf_nav_blocks_considered!(visited);
        }
        None
    }

    /// Find the next block in visual order (depth-first) within the same page.
    pub(in crate::core::commands) fn next_block_in_page(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        let page_roots = self
            .nav_page_of_block(block_id, "next_block_in_page")?
            .root_blocks
            .clone();
        #[cfg(feature = "perf")]
        let mut visited = 0usize;

        let block = self.nav_block(block_id, "next_block_in_page.current", NO_TARGET)?;
        if !block.collapsed
            && let Some(first_child) = self
                .first_existing_block(block.children.iter().copied(), "next_block_in_page.child")
        {
            #[cfg(feature = "perf")]
            {
                perf_nav_blocks_considered!(visited + 1);
            }
            return Some(first_child);
        }
        #[cfg(feature = "perf")]
        {
            visited += 1;
        }
        let mut current = block_id;
        loop {
            let current_block = self.nav_block(current, "next_block_in_page.current", NO_TARGET)?;
            if let Some(parent_id) = current_block.parent {
                #[cfg(feature = "perf")]
                {
                    visited += 1;
                }
                let parent = self.nav_block(parent_id, "next_block_in_page.parent", NO_TARGET)?;
                let Some(idx) = parent.children.iter().position(|&id| id == current) else {
                    self.log_unlisted_block(current, "next_block_in_page.parent_children");
                    return None;
                };
                if let Some(next_sibling) = self.first_existing_block(
                    parent.children[idx + 1..].iter().copied(),
                    "next_block_in_page.sibling",
                ) {
                    #[cfg(feature = "perf")]
                    {
                        perf_nav_blocks_considered!(visited);
                    }
                    return Some(next_sibling);
                }
                current = parent_id;
                continue;
            }

            // at root level
            let Some(root_idx) = page_roots.iter().position(|&id| id == current) else {
                self.log_unlisted_block(current, "next_block_in_page.page_roots");
                return None;
            };
            #[cfg(feature = "perf")]
            {
                visited += 1;
            }
            let next = self.first_existing_block(
                page_roots[root_idx + 1..].iter().copied(),
                "next_block_in_page.root",
            );
            #[cfg(feature = "perf")]
            {
                perf_nav_blocks_considered!(visited);
            }
            return next;
        }
    }

    /// Traverse to the deepest last descendant (depth-first) of a block.
    pub(in crate::core::commands) fn deepest_last_descendant(
        &self,
        mut block_id: BlockId,
    ) -> Option<BlockId> {
        let mut relation = "deepest_last_descendant.start";
        loop {
            let block = self.nav_block(block_id, relation, NO_TARGET)?;
            relation = "deepest_last_descendant.child";
            if block.collapsed {
                return Some(block_id);
            }
            if let Some(last_child) = self.first_existing_block(
                block.children.iter().rev().copied(),
                "deepest_last_descendant.child",
            ) {
                block_id = last_child;
            } else {
                return Some(block_id);
            }
        }
    }

    /// Find the previous block in the journal stream (crosses day boundaries).
    /// Returns None if at the start of the stream.
    ///
    /// Note: The stream is displayed newest-first (newest day at top).
    /// So "previous" (MoveUp) means going to a NEWER day (visually above).
    pub(in crate::core::commands) fn previous_block_in_stream(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        use crate::core::view_mode::parse_journal_date;

        // First try within the same page
        if let Some(prev) = self.previous_block_in_page(block_id) {
            return Some(prev);
        }

        // At start of page, try previous day in VISUAL order (newer day = above)
        let page = self.document.find_page_of_block(&block_id)?;
        let current_date = parse_journal_date(page.key.as_str())?;

        // Check if we have a stream state with next (newer) day
        if let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode {
            // Collect dates newer than current, sorted oldest-first (so we get the closest one first)
            let mut candidates: Vec<_> = loaded_range
                .iter_oldest_first()
                .filter(|&d| d > current_date)
                .collect();
            // Sort so the closest (smallest date > current) comes first
            candidates.sort();

            for date in candidates {
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                // Per spec 11.5: All days with existing page files are navigable,
                // even if empty. Only days with NO file are skipped.
                if let Some(prev_page) = self.document.get_page(&page_key)
                    && let Some(last_root) = self.first_existing_block(
                        self.document
                            .displayed_root_blocks(prev_page)
                            .iter()
                            .rev()
                            .copied(),
                        "previous_block_in_stream.root",
                    )
                {
                    return self.deepest_last_descendant(last_root);
                }
            }
        }

        None
    }

    /// Find the next block in the journal stream (crosses day boundaries).
    /// Returns None if at the end of the stream.
    ///
    /// Note: The stream is displayed newest-first (newest day at top).
    /// So "next" (MoveDown) means going to an OLDER day (visually below).
    pub(in crate::core::commands) fn next_block_in_stream(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        use crate::core::view_mode::parse_journal_date;

        // First try within the same page
        if let Some(next) = self.next_block_in_page(block_id) {
            return Some(next);
        }

        // At end of page, try next day in VISUAL order (older day = below)
        let page = self.document.find_page_of_block(&block_id)?;
        let current_date = parse_journal_date(page.key.as_str())?;

        // Check if we have a stream state with previous (older) day
        if let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode {
            // Collect dates older than current, sorted newest-first (so we get the closest one first)
            let mut candidates: Vec<_> = loaded_range
                .iter_newest_first()
                .filter(|&d| d < current_date)
                .collect();
            // Sort descending so the closest (largest date < current) comes first
            candidates.sort_by(|a, b| b.cmp(a));

            for date in candidates {
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                // Per spec 11.5: All days with existing page files are navigable,
                // even if empty. Only days with NO file are skipped.
                if let Some(next_page) = self.document.get_page(&page_key)
                    && let Some(first_root) = self.first_existing_block(
                        self.document
                            .displayed_root_blocks(next_page)
                            .iter()
                            .copied(),
                        "next_block_in_stream.root",
                    )
                {
                    return Some(first_root);
                }
            }
        }

        None
    }
}
