use crate::core::commands::CommandExecutor;
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};

use super::core::{SinglePageNavTarget, StreamNavTarget};

impl CommandExecutor {
    fn next_stream_nav_target_with_virtual_sections_once(
        &self,
        block_id: BlockId,
        current_context: &StreamCursorContext,
    ) -> Option<StreamNavTarget> {
        use crate::core::view_mode::parse_journal_date;

        if let StreamCursorContext::Backlinks { host_page_key } = current_context {
            let ordered = self.backlink_render_order_for_page(host_page_key);
            if let Some(pos) = ordered.iter().position(|&id| id == block_id) {
                if let Some(next) = ordered.get(pos + 1) {
                    return Some(StreamNavTarget {
                        block_id: *next,
                        context: current_context.clone(),
                    });
                }

                // At end of backlinks for this day, move to first block of next day.
                let current_date = parse_journal_date(host_page_key.as_str())?;
                let next_block = self.next_stream_day_first_block(current_date)?;
                return Some(StreamNavTarget {
                    block_id: next_block,
                    context: StreamCursorContext::MainContent,
                });
            }
        }

        let page =
            self.nav_page_of_block(block_id, "next_stream_nav_target_with_virtual_sections")?;

        // 1. Try within same page's real blocks
        if let Some(next) = self.next_block_in_page(block_id) {
            return Some(StreamNavTarget {
                block_id: next,
                context: StreamCursorContext::MainContent,
            });
        }

        // 2. At end of page, check if backlinks exist for this page
        if let Some(first_backlink) = self.first_backlink_for_page(&page.key) {
            return Some(StreamNavTarget {
                block_id: first_backlink,
                context: StreamCursorContext::Backlinks {
                    host_page_key: page.key.clone(),
                },
            });
        }

        // 3. Cross to next day in stream (use existing stream crossing logic)
        let current_date = parse_journal_date(page.key.as_str())?;
        let next_block = self.next_stream_day_first_block(current_date)?;
        Some(StreamNavTarget {
            block_id: next_block,
            context: StreamCursorContext::MainContent,
        })
    }

    pub(in crate::core::commands) fn backlink_render_order_for_page(
        &self,
        page_key: &PageKey,
    ) -> Vec<BlockId> {
        let backlink_ids = self.link_index.borrow().get_page_backlinks(page_key);
        if backlink_ids.is_empty() {
            return Vec::new();
        }

        let grouped = crate::core::backlinks::group_backlinks_by_page(
            &self.document,
            self.backlinks_sort_order,
            &backlink_ids,
        );

        let mut ordered = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (_source_page, block_ids) in grouped {
            for block_id in block_ids {
                self.collect_subtree_unique(block_id, &mut ordered, &mut seen);
            }
        }
        ordered
    }

    /// Whether `block_id` lies in a backlink subtree rendered on `page_key`,
    /// including descendants currently hidden by a collapsed backlink block.
    pub(in crate::core::commands) fn is_backlink_subtree_block_for_page(
        &self,
        page_key: &PageKey,
        block_id: BlockId,
    ) -> bool {
        let backlink_ids = self.link_index.borrow().get_page_backlinks(page_key);
        crate::core::backlinks::is_in_backlink_subtree(&self.document, &backlink_ids, block_id)
    }

    /// Collect a block and its descendants in render order, skipping duplicates.
    fn collect_subtree_unique(
        &self,
        block_id: BlockId,
        ordered: &mut Vec<BlockId>,
        seen: &mut std::collections::HashSet<BlockId>,
    ) {
        if !seen.insert(block_id) {
            return;
        }
        ordered.push(block_id);
        if let Some(block) = self.document.get_block(&block_id) {
            if block.collapsed {
                return;
            }
            for child_id in &block.children {
                self.collect_subtree_unique(*child_id, ordered, seen);
            }
        }
    }

    /// Get the first backlink block for a page, if any.
    pub(in crate::core::commands) fn first_backlink_for_page(
        &self,
        page_key: &PageKey,
    ) -> Option<BlockId> {
        self.backlink_render_order_for_page(page_key)
            .first()
            .copied()
    }

    /// Get the last backlink block for a page, if any.
    pub(in crate::core::commands) fn last_backlink_for_page(
        &self,
        page_key: &PageKey,
    ) -> Option<BlockId> {
        self.backlink_render_order_for_page(page_key)
            .last()
            .copied()
    }

    /// Get the last real block in a page (not including backlinks).
    fn last_block_in_page(&self, page_key: &PageKey) -> Option<BlockId> {
        let page = self.document.get_page(page_key)?;
        let last_root = self.document.displayed_root_blocks(page).last().copied()?;
        self.deepest_last_descendant(last_root)
    }

    pub(in crate::core::commands) fn single_page_home_target(&self) -> Option<SinglePageNavTarget> {
        let ViewMode::SinglePage(page_key) = &self.view_mode else {
            return None;
        };
        let page = self.document.get_page(page_key)?;
        self.document
            .displayed_root_blocks(page)
            .first()
            .copied()
            .map(|block_id| SinglePageNavTarget {
                block_id,
                context: SinglePageCursorContext::MainContent,
            })
    }

    pub(in crate::core::commands) fn single_page_end_target(
        &self,
        current: Option<BlockId>,
        current_context: SinglePageCursorContext,
    ) -> Option<SinglePageNavTarget> {
        let ViewMode::SinglePage(page_key) = &self.view_mode else {
            return None;
        };
        let last_main = self.last_block_in_page(page_key);
        let last_backlink = self.last_backlink_for_page(page_key);

        if current.is_none() || current_context == SinglePageCursorContext::Backlinks {
            return last_backlink
                .map(|block_id| SinglePageNavTarget {
                    block_id,
                    context: SinglePageCursorContext::Backlinks,
                })
                .or_else(|| {
                    last_main.map(|block_id| SinglePageNavTarget {
                        block_id,
                        context: SinglePageCursorContext::MainContent,
                    })
                });
        }

        if current == last_main
            && let Some(block_id) = last_backlink
        {
            return Some(SinglePageNavTarget {
                block_id,
                context: SinglePageCursorContext::Backlinks,
            });
        }

        last_main
            .map(|block_id| SinglePageNavTarget {
                block_id,
                context: SinglePageCursorContext::MainContent,
            })
            .or_else(|| {
                last_backlink.map(|block_id| SinglePageNavTarget {
                    block_id,
                    context: SinglePageCursorContext::Backlinks,
                })
            })
    }

    /// Navigate to next block, including virtual sections (backlinks).
    /// Returns None if at the absolute end (no more blocks or backlinks).
    pub(in crate::core::commands) fn next_block_with_virtual_sections(
        &self,
        block_id: BlockId,
        current_context: SinglePageCursorContext,
    ) -> Option<SinglePageNavTarget> {
        use crate::core::view_mode::ViewMode;

        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key,
            ViewMode::JournalStream { .. } => {
                return self
                    .next_block_in_stream_with_virtual_sections(block_id)
                    .map(|block_id| SinglePageNavTarget {
                        block_id,
                        context: current_context,
                    });
            }
            // BEV-7: Navigate within the excerpt subtree only (spec §7.1).
            // next_block_in_page is used but the result is guarded to stay within the excerpt.
            ViewMode::BlockExcerpt { root_block_id, .. } => {
                let next = self.next_block_in_page(block_id)?;
                return if self.is_within_excerpt(*root_block_id, next) {
                    Some(SinglePageNavTarget {
                        block_id: next,
                        context: current_context,
                    })
                } else {
                    None // At the last block in the excerpt — do not escape.
                };
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => return None,
        };

        // Occurrence context, not block ownership or membership, determines which
        // duplicate is active.
        let ordered = self.backlink_render_order_for_page(current_page_key);
        if current_context == SinglePageCursorContext::Backlinks {
            let pos = ordered.iter().position(|&id| id == block_id)?;
            return ordered
                .get(pos + 1)
                .copied()
                .map(|block_id| SinglePageNavTarget {
                    block_id,
                    context: SinglePageCursorContext::Backlinks,
                });
        }

        // 1. Try within current page's real blocks.
        if let Some(next) = self.next_block_in_page(block_id) {
            return Some(SinglePageNavTarget {
                block_id: next,
                context: SinglePageCursorContext::MainContent,
            });
        }

        // 2. At end of page, check if backlinks exist.
        let owning_page = self.document.find_page_of_block(&block_id)?;
        if &owning_page.key != current_page_key {
            return None;
        }
        ordered
            .first()
            .copied()
            .map(|block_id| SinglePageNavTarget {
                block_id,
                context: SinglePageCursorContext::Backlinks,
            })
    }

    /// Navigate to previous block, including virtual sections (backlinks).
    /// Returns None if at the absolute start (no previous blocks).
    pub(in crate::core::commands) fn previous_block_with_virtual_sections(
        &self,
        block_id: BlockId,
        current_context: SinglePageCursorContext,
    ) -> Option<SinglePageNavTarget> {
        use crate::core::view_mode::ViewMode;

        // Get the current page from view mode
        let current_page_key = match &self.view_mode {
            ViewMode::SinglePage(page_key) => page_key,
            ViewMode::JournalStream { .. } => {
                // For journal stream, find the page of the block
                return self
                    .previous_block_in_stream_with_virtual_sections(block_id)
                    .map(|block_id| SinglePageNavTarget {
                        block_id,
                        context: current_context,
                    });
            }
            // BEV-7: Navigate within the excerpt subtree only (spec §7.1).
            ViewMode::BlockExcerpt { root_block_id, .. } => {
                // At the root block — boundary, can't go further up.
                if block_id == *root_block_id {
                    return None;
                }
                // previous_block_in_page is constrained: if the result is within the excerpt
                // (ancestor or descendant of root), return it; otherwise clamp to root.
                return match self.previous_block_in_page(block_id) {
                    Some(prev) if self.is_within_excerpt(*root_block_id, prev) => {
                        Some(SinglePageNavTarget {
                            block_id: prev,
                            context: current_context,
                        })
                    }
                    _ => Some(SinglePageNavTarget {
                        block_id: *root_block_id,
                        context: current_context,
                    }), // Clamp to root block (excerpt top boundary).
                };
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => return None,
        };

        // Check the rendered occurrence, including a self-backlink duplicate.
        let ordered = self.backlink_render_order_for_page(current_page_key);
        if current_context == SinglePageCursorContext::Backlinks {
            let pos = ordered.iter().position(|&id| id == block_id)?;
            if pos > 0 {
                return Some(SinglePageNavTarget {
                    block_id: ordered[pos - 1],
                    context: SinglePageCursorContext::Backlinks,
                });
            }
            return self
                .last_block_in_page(current_page_key)
                .map(|block_id| SinglePageNavTarget {
                    block_id,
                    context: SinglePageCursorContext::MainContent,
                });
        }

        self.previous_block_in_page(block_id)
            .map(|block_id| SinglePageNavTarget {
                block_id,
                context: SinglePageCursorContext::MainContent,
            })
    }

    /// Returns true if `block_id` is within the excerpt rooted at `root_block_id`,
    /// i.e. if `root_block_id` is an ancestor of `block_id` or they are the same block.
    ///
    /// Used for BEV-7 navigation boundary enforcement (spec §7.1).
    pub(in crate::core::commands) fn is_within_excerpt(
        &self,
        root_block_id: BlockId,
        block_id: BlockId,
    ) -> bool {
        use std::ops::ControlFlow;
        // walk_parent_chain visits the block itself (depth 0) then its ancestors.
        // We stop early (Break) when we find root_block_id in the chain.
        self.document
            .walk_parent_chain(block_id, |block, _depth| {
                if block.id == root_block_id {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            })
            .is_some()
    }

    /// Navigate to next block in stream, including virtual sections (backlinks).
    /// Returns None if at the absolute end of the stream.
    pub(in crate::core::commands) fn next_block_in_stream_with_virtual_sections(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        use crate::core::view_mode::parse_journal_date;

        // If current block is in a backlinks section for any day, navigate within that order
        if let Some((page_key, ordered, pos)) = self.find_backlink_in_stream(block_id) {
            if let Some(next) = ordered.get(pos + 1) {
                return Some(*next);
            }

            // At end of backlinks for this day, move to next day
            let current_date = parse_journal_date(page_key.as_str())?;
            return self.next_stream_day_first_block(current_date);
        }

        let page =
            self.nav_page_of_block(block_id, "next_block_in_stream_with_virtual_sections")?;

        // 1. Try within same page's real blocks
        if let Some(next) = self.next_block_in_page(block_id) {
            return Some(next);
        }

        // 2. At end of page, check if backlinks exist for this page
        if let Some(first_backlink) = self.first_backlink_for_page(&page.key) {
            return Some(first_backlink);
        }

        // 3. Cross to next day in stream (use existing stream crossing logic)
        let current_date = parse_journal_date(page.key.as_str())?;
        self.next_stream_day_first_block(current_date)
    }

    pub(in crate::core::commands) fn next_stream_nav_target_with_virtual_sections(
        &self,
        block_id: BlockId,
        current_context: &StreamCursorContext,
    ) -> Option<StreamNavTarget> {
        let anchor_block_id = block_id;
        let mut probe_block_id = block_id;
        let mut probe_context = current_context.clone();

        loop {
            let target = self.next_stream_nav_target_with_virtual_sections_once(
                probe_block_id,
                &probe_context,
            )?;
            if target.block_id != anchor_block_id {
                return Some(target);
            }
            probe_block_id = target.block_id;
            probe_context = target.context;
        }
    }

    /// Navigate to previous block in stream, including virtual sections (backlinks).
    /// Returns None if at the absolute start of the stream.
    pub(in crate::core::commands) fn previous_block_in_stream_with_virtual_sections(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        use crate::core::view_mode::parse_journal_date;

        // Check if this block is a backlink to any journal page in the stream
        if let Some((page_key, ordered, pos)) = self.find_backlink_in_stream(block_id) {
            if pos > 0 {
                return Some(ordered[pos - 1]);
            }
            return self.last_block_in_page(&page_key);
        }

        // Find which page this block belongs to
        let block_page =
            self.nav_page_of_block(block_id, "previous_block_in_stream_with_virtual_sections")?;

        // Try within same page's real blocks
        if let Some(prev) = self.previous_block_in_page(block_id) {
            return Some(prev);
        }

        // Cross to previous day in stream (use existing stream crossing logic)
        let current_date = parse_journal_date(block_page.key.as_str())?;

        self.previous_stream_day_last_block(current_date)
    }

    fn previous_stream_nav_target_with_virtual_sections_once(
        &self,
        block_id: BlockId,
        current_context: &StreamCursorContext,
    ) -> Option<StreamNavTarget> {
        use crate::core::view_mode::parse_journal_date;

        if let StreamCursorContext::Backlinks { host_page_key } = current_context {
            let ordered = self.backlink_render_order_for_page(host_page_key);
            if let Some(pos) = ordered.iter().position(|&id| id == block_id) {
                if pos > 0 {
                    return Some(StreamNavTarget {
                        block_id: ordered[pos - 1],
                        context: current_context.clone(),
                    });
                }
                return Some(StreamNavTarget {
                    block_id: self.last_block_in_page(host_page_key)?,
                    context: StreamCursorContext::MainContent,
                });
            }
        }

        // Find which page this block belongs to
        let block_page =
            self.nav_page_of_block(block_id, "previous_stream_nav_target_with_virtual_sections")?;

        // Try within same page's real blocks
        if let Some(prev) = self.previous_block_in_page(block_id) {
            return Some(StreamNavTarget {
                block_id: prev,
                context: StreamCursorContext::MainContent,
            });
        }

        // Cross to previous day in stream. If that day ends in backlinks, preserve
        // backlink context for the target day.
        let current_date = parse_journal_date(block_page.key.as_str())?;
        let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode else {
            return None;
        };

        let mut candidates: Vec<_> = loaded_range
            .iter_oldest_first()
            .filter(|&d| d > current_date)
            .collect();
        candidates.sort();

        for date in candidates {
            let page_name = crate::core::journal::format_journal_filename(date);
            let page_key = PageKey::from_name(&page_name);
            if self.document.get_page(&page_key).is_none() {
                continue;
            }

            if let Some(last_backlink) = self.last_backlink_for_page(&page_key) {
                return Some(StreamNavTarget {
                    block_id: last_backlink,
                    context: StreamCursorContext::Backlinks {
                        host_page_key: page_key,
                    },
                });
            }

            if let Some(last_root) = self
                .document
                .get_page(&page_key)
                .and_then(|p| self.document.displayed_root_blocks(p).last().copied())
            {
                return Some(StreamNavTarget {
                    block_id: self.deepest_last_descendant(last_root)?,
                    context: StreamCursorContext::MainContent,
                });
            }
        }

        None
    }

    pub(in crate::core::commands) fn previous_stream_nav_target_with_virtual_sections(
        &self,
        block_id: BlockId,
        current_context: &StreamCursorContext,
    ) -> Option<StreamNavTarget> {
        let anchor_block_id = block_id;
        let mut probe_block_id = block_id;
        let mut probe_context = current_context.clone();

        loop {
            let target = self.previous_stream_nav_target_with_virtual_sections_once(
                probe_block_id,
                &probe_context,
            )?;
            if target.block_id != anchor_block_id {
                return Some(target);
            }
            probe_block_id = target.block_id;
            probe_context = target.context;
        }
    }

    /// Find a backlink's host journal page in the current stream, returning its order and position.
    fn find_backlink_in_stream(&self, block_id: BlockId) -> Option<(PageKey, Vec<BlockId>, usize)> {
        use crate::core::view_mode::ViewMode;

        let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode else {
            return None;
        };

        for date in loaded_range.iter_newest_first() {
            let page_name = crate::core::journal::format_journal_filename(date);
            let page_key = PageKey::from_name(&page_name);
            let backlink_ids = self.link_index.borrow().get_page_backlinks(&page_key);
            if !backlink_ids.contains(&block_id) {
                continue;
            }

            let ordered = self.backlink_render_order_for_page(&page_key);
            if let Some(pos) = ordered.iter().position(|&id| id == block_id) {
                return Some((page_key, ordered, pos));
            }
        }

        None
    }

    /// Get the first block of the next day in the current stream (newer -> older).
    fn next_stream_day_first_block(&self, current_date: chrono::NaiveDate) -> Option<BlockId> {
        use crate::core::view_mode::ViewMode;

        if let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode {
            let mut candidates: Vec<_> = loaded_range
                .iter_newest_first()
                .filter(|&d| d < current_date)
                .collect();
            candidates.sort_by(|a, b| b.cmp(a));

            for date in candidates {
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                if let Some(next_page) = self.document.get_page(&page_key)
                    && let Some(first_root) = self.first_existing_block(
                        self.document
                            .displayed_root_blocks(next_page)
                            .iter()
                            .copied(),
                        "next_stream_day_first_block.root",
                    )
                {
                    return Some(first_root);
                }
            }
        }

        None
    }

    /// Get the last block (backlink or real) of the previous day in the stream.
    fn previous_stream_day_last_block(&self, current_date: chrono::NaiveDate) -> Option<BlockId> {
        use crate::core::view_mode::ViewMode;

        if let ViewMode::JournalStream { loaded_range, .. } = &self.view_mode {
            let mut candidates: Vec<_> = loaded_range
                .iter_oldest_first()
                .filter(|&d| d > current_date)
                .collect();
            candidates.sort();

            for date in candidates {
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                if let Some(prev_page) = self.document.get_page(&page_key) {
                    if let Some(last_backlink) = self.last_backlink_for_page(&page_key) {
                        return Some(last_backlink);
                    }
                    if let Some(&last_root) = self.document.displayed_root_blocks(prev_page).last()
                    {
                        return self.deepest_last_descendant(last_root);
                    }
                }
            }
        }

        None
    }
}
