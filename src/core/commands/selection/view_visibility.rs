//! Which blocks the current view shows, for block selection
//! (`spec/20-editor-interaction.md` §11.2).

use crate::core::commands::CommandExecutor;
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::{
    DateRange, SinglePageCursorContext, StreamCursorContext, ViewMode, parse_journal_date,
};

impl CommandExecutor {
    /// Whether the view shows `block_id` as a block which can be selected. A
    /// block hidden by a collapsed ancestor counts as shown, because a range
    /// only grows onto siblings of a shown block.
    pub(in crate::core::commands) fn view_shows_block(&self, block_id: BlockId) -> bool {
        match &self.view_mode {
            ViewMode::SinglePage(page_key) => match self.single_page_cursor_context {
                SinglePageCursorContext::MainContent => {
                    self.block_page_key(block_id).as_ref() == Some(page_key)
                        || self.is_backlink_subtree_block_for_page(page_key, block_id)
                }
                SinglePageCursorContext::Backlinks => {
                    self.is_backlink_subtree_block_for_page(page_key, block_id)
                }
            },
            ViewMode::JournalStream { loaded_range, .. } => match &self.stream_cursor_context {
                StreamCursorContext::MainContent => {
                    self.stream_shows_day_of(loaded_range, block_id)
                }
                StreamCursorContext::Backlinks { host_page_key } => {
                    self.is_backlink_subtree_block_for_page(host_page_key, block_id)
                }
            },
            ViewMode::BlockExcerpt { root_block_id, .. } => {
                self.is_within_excerpt(*root_block_id, block_id)
            }
            // Only the tagged blocks themselves are listed, without children.
            ViewMode::TagTarget { tag_key } => self
                .link_index
                .borrow()
                .blocks_by_tag(tag_key)
                .contains(&block_id),
            // Only task rows are selectable.
            ViewMode::TasksOverview { .. } => self
                .collect_tasks_overview_projection()
                .iter()
                .any(|row| row.source_block_id() == Some(block_id)),
            // These list pages and property values, no blocks.
            ViewMode::NamespaceTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => false,
        }
    }

    fn block_page_key(&self, block_id: BlockId) -> Option<PageKey> {
        self.document
            .find_page_of_block(&block_id)
            .map(|page| page.key.clone())
    }

    fn stream_shows_day_of(&self, loaded_range: &DateRange, block_id: BlockId) -> bool {
        self.block_page_key(block_id)
            .and_then(|key| parse_journal_date(key.as_str()))
            .is_some_and(|date| loaded_range.contains(date))
    }
}
