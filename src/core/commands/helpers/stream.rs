// Journal stream logic helpers
//
// This module contains helper methods for journal stream operations:
// - check_stream_extension
// - is_at_stream_start
// - is_at_stream_end
// - is_cursor_near_boundary

use crate::core::commands::types::BoundaryDirection;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::document::BlockId;

impl CommandExecutor {
    fn visible_stream_boundary_dates(&self) -> Option<(chrono::NaiveDate, chrono::NaiveDate)> {
        use crate::core::document::PageKey;
        use crate::core::view_mode::ViewMode;

        let loaded_range = match &self.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range,
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return None,
        };

        let oldest = loaded_range.iter_oldest_first().find(|date| {
            let page_name = crate::core::journal::format_journal_filename(*date);
            let page_key = PageKey::from_name(&page_name);
            self.document.get_page(&page_key).is_some()
        })?;

        let newest = loaded_range.iter_newest_first().find(|date| {
            let page_name = crate::core::journal::format_journal_filename(*date);
            let page_key = PageKey::from_name(&page_name);
            self.document.get_page(&page_key).is_some()
        })?;

        Some((oldest, newest))
    }

    /// Check if viewport position is near a stream boundary and return an extension command.
    ///
    /// This is used for mouse-wheel scrolling where the cursor does not move, so
    /// cursor-based boundary detection is not reliable.
    ///
    /// # Parameters
    /// - `scroll_offset`: first visible visual row
    /// - `viewport_height`: viewport height in visual rows
    /// - `total_rows`: total number of visual rows in the stream
    /// - `preferred_boundary`: optional direction hint to break ties when both
    ///   boundaries are near (e.g., very short streams)
    pub fn check_stream_extension_for_viewport(
        &self,
        scroll_offset: usize,
        viewport_height: usize,
        total_rows: usize,
        preferred_boundary: Option<BoundaryDirection>,
    ) -> Option<Command> {
        use crate::core::view_mode::ViewMode;

        let loaded_range = match &self.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range,
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return None,
        };

        if viewport_height == 0 || total_rows == 0 {
            return None;
        }

        let today = self.today_date();
        let newest = loaded_range.end;
        let near_threshold_rows = 3usize;

        let last_visible = scroll_offset
            .saturating_add(viewport_height)
            .min(total_rows);
        let rows_from_top = scroll_offset;
        let rows_from_bottom = total_rows.saturating_sub(last_visible);

        let can_extend_upward = newest < today;
        let near_newest_boundary = rows_from_top <= near_threshold_rows;
        let near_oldest_boundary = rows_from_bottom <= near_threshold_rows;

        // For wheel-triggered checks, honor explicit direction hints strictly.
        // This prevents extension loops where repeated wheel-up events can
        // accidentally trigger downward extension after an intermediate jump.
        if let Some(boundary) = preferred_boundary {
            return match boundary {
                BoundaryDirection::Newest => {
                    if near_newest_boundary && can_extend_upward {
                        Some(Command::ExtendStreamUpward)
                    } else {
                        None
                    }
                }
                BoundaryDirection::Oldest => {
                    if near_oldest_boundary {
                        Some(Command::ExtendStreamDownward)
                    } else {
                        None
                    }
                }
            };
        }

        if near_newest_boundary && near_oldest_boundary {
            return match () {
                _ if can_extend_upward => Some(Command::ExtendStreamUpward),
                _ => Some(Command::ExtendStreamDownward),
            };
        }

        if near_newest_boundary && can_extend_upward {
            return Some(Command::ExtendStreamUpward);
        }

        if near_oldest_boundary {
            return Some(Command::ExtendStreamDownward);
        }

        None
    }

    /// Check if the active block is near a stream boundary and return an extension command.
    ///
    /// Per spec 12.2: Downward navigation triggers lazy loading when reaching the oldest loaded day.
    ///
    /// Returns:
    /// - `Some(Command::ExtendStreamDownward)` if near the oldest day (load older days below)
    /// - `Some(Command::ExtendStreamUpward)` if near the newest day (load newer days above, toward today)
    /// - `None` if no extension is needed
    ///
    /// Works in both Edit mode (cursor) and Select mode (selected block).
    ///
    /// Threshold: 3 blocks from the first/last block of the boundary day.
    pub fn check_stream_extension(&self) -> Option<Command> {
        use crate::core::view_mode::ViewMode;

        match &self.view_mode {
            ViewMode::JournalStream { .. } => {}
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return None,
        }

        // Get active block (works in both Edit and Select modes)
        let active_block = self.active_block_id()?;

        // Find which day the active block is on
        let active_page = self.document.find_page_of_block(&active_block)?;

        // Parse active block's date from page key
        let active_date = crate::core::view_mode::parse_journal_date(active_page.key.as_str())?;

        let (oldest, newest) = self.visible_stream_boundary_dates()?;
        let today = self.today_date();
        let displayed = self.document.displayed_root_blocks(active_page);
        let block_count = displayed.len();
        let block_index = displayed
            .iter()
            .position(|&b| b == active_block)
            .unwrap_or(0);

        // Priority: Prefer loading toward today (upward) over loading away from today (downward)
        // Check proximity to newest loaded day first (top of stream)
        // When cursor reaches first blocks of newest day, load newer days (upward, toward today)
        // Don't extend upward if already at today
        if active_date == newest && newest < today {
            // If within first 3 blocks of newest day, OR if this is the first block, extend upward
            let is_near_start = block_index < 3;
            let is_first_block = block_index == 0;
            if is_near_start || is_first_block {
                return Some(Command::ExtendStreamUpward);
            }
        }

        // Per spec 12.2: Check proximity to oldest loaded day (bottom of stream)
        // When cursor reaches last blocks of oldest day, load older days (downward)
        if active_date == oldest {
            // If within last 3 blocks of oldest day, OR if this is the last block, extend downward
            // This ensures we load more even when stuck at the boundary
            let is_near_end = block_count > 0 && block_index >= block_count.saturating_sub(3);
            let is_last_block = block_index == block_count.saturating_sub(1);
            if is_near_end || is_last_block {
                return Some(Command::ExtendStreamDownward);
            }
        }

        None
    }

    /// Check if a block is at the end of the loaded journal stream.
    /// Returns true if the block is on the oldest loaded day and there are no more blocks below it.
    pub(in crate::core::commands) fn is_at_stream_end(&self, block_id: BlockId) -> bool {
        use crate::core::view_mode::{ViewMode, parse_journal_date};

        match &self.view_mode {
            ViewMode::JournalStream { .. } => {}
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return false,
        }

        let page = match self.document.find_page_of_block(&block_id) {
            Some(p) => p,
            None => return false,
        };

        let block_date = match parse_journal_date(page.key.as_str()) {
            Some(d) => d,
            None => return false,
        };

        // Check if on oldest loaded day
        let Some((oldest_visible, _)) = self.visible_stream_boundary_dates() else {
            return false;
        };

        if block_date != oldest_visible {
            return false;
        }

        // Check if this is the last block in the page (or close to it)
        self.next_block_in_page(block_id).is_none()
    }

    /// Check if a block is at the start of the loaded journal stream.
    /// Returns true if the block is on the newest loaded day and there are no more blocks above it.
    pub(in crate::core::commands) fn is_at_stream_start(&self, block_id: BlockId) -> bool {
        use crate::core::view_mode::{ViewMode, parse_journal_date};

        match &self.view_mode {
            ViewMode::JournalStream { .. } => {}
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return false,
        }

        let page = match self.document.find_page_of_block(&block_id) {
            Some(p) => p,
            None => return false,
        };

        let block_date = match parse_journal_date(page.key.as_str()) {
            Some(d) => d,
            None => return false,
        };

        // Check if on newest loaded day
        let Some((_, newest_visible)) = self.visible_stream_boundary_dates() else {
            return false;
        };

        if block_date != newest_visible {
            return false;
        }

        // Check if this is the first block in the page (or close to it)
        self.previous_block_in_page(block_id).is_none()
    }

    /// Detect if cursor is within N blocks of a stream boundary.
    ///
    /// Per spec 13.1: Load triggers occur when cursor is within N blocks of boundary.
    /// Default threshold: N = 3 blocks.
    ///
    /// Returns:
    /// - `Some((true, BoundaryDirection::Oldest))` if near oldest boundary
    /// - `Some((true, BoundaryDirection::Newest))` if near newest boundary
    /// - `None` if not in JournalStream mode or not near any boundary
    ///
    /// Works in both Edit mode (cursor) and Select mode (selected block).
    ///
    /// Threshold: 3 blocks from the first/last block of the boundary day.
    ///
    /// PERF-OPT-4: Optimized with early exits to reduce unnecessary computation.
    pub fn is_cursor_near_boundary(&self, threshold: usize) -> Option<(bool, BoundaryDirection)> {
        use crate::core::view_mode::ViewMode;

        // Early exit: Only works in JournalStream mode
        let loaded_range = match &self.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range,
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return None,
        };

        // Early exit: If only one day loaded, no boundary checks needed
        // (cursor can't be "near" a boundary if there's only one day)
        if loaded_range.start == loaded_range.end {
            return None;
        }

        // Get active block (works in both Edit and Select modes)
        let active_block = self.active_block_id()?;

        // Find which day the active block is on
        let active_page = self.document.find_page_of_block(&active_block)?;

        // Parse active block's date from page key
        let active_date = crate::core::view_mode::parse_journal_date(active_page.key.as_str())?;

        let (oldest, newest) = self.visible_stream_boundary_dates()?;

        // Early exit: If cursor is on a day that's neither oldest nor newest,
        // it can't be near a boundary
        if active_date != oldest && active_date != newest {
            return None;
        }

        let today = self.today_date();
        let displayed = self.document.displayed_root_blocks(active_page);
        let block_count = displayed.len();
        let block_index = displayed
            .iter()
            .position(|&b| b == active_block)
            .unwrap_or(0);

        // Priority: Check proximity to newest loaded day first (top of stream)
        // When cursor is within first N blocks of newest day, we're near the newest boundary
        // Don't report proximity to newest if already at today
        if active_date == newest && newest < today {
            let is_near_start = block_index < threshold;
            let is_first_block = block_index == 0;
            if is_near_start || is_first_block {
                return Some((true, BoundaryDirection::Newest));
            }
        }

        // Check proximity to oldest loaded day (bottom of stream)
        // When cursor is within last N blocks of oldest day, we're near the oldest boundary
        if active_date == oldest {
            let is_near_end =
                block_count > 0 && block_index >= block_count.saturating_sub(threshold);
            let is_last_block = block_index == block_count.saturating_sub(1);
            if is_near_end || is_last_block {
                return Some((true, BoundaryDirection::Oldest));
            }
        }

        None
    }

    /// Automatically trigger stream extension if cursor is near a boundary.
    ///
    /// This method should be called after navigation commands (MoveUp, MoveDown, JumpToNextDay)
    /// to automatically load more days when the cursor approaches a stream boundary.
    ///
    /// Per spec 13.1: Auto-trigger loading when cursor is within N blocks of boundary (N=3).
    ///
    /// Returns:
    /// - `true` if extension was triggered and new days were loaded
    /// - `false` if no extension was needed or no new days were loaded
    ///
    /// Prevents infinite loops by checking if the loaded range actually changed.
    pub(in crate::core::commands) fn auto_trigger_stream_extension(&mut self) -> bool {
        use crate::core::view_mode::ViewMode;

        // Only works in JournalStream mode
        let loaded_range_before = match &self.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return false,
        };

        // Check if cursor is near a boundary
        let (near_boundary, direction) = match self.is_cursor_near_boundary(3) {
            Some((true, dir)) => (true, dir),
            _ => return false,
        };

        if !near_boundary {
            return false;
        }

        // Trigger extension based on boundary direction
        let result = match direction {
            BoundaryDirection::Oldest => self.execute_extend_stream_downward(),
            BoundaryDirection::Newest => self.execute_extend_stream_upward(),
        };

        // Check if extension was successful
        if !result.success {
            return false;
        }

        // Verify that the loaded range actually changed (prevents infinite loops)
        let loaded_range_after = match &self.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range,
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => return false,
        };

        loaded_range_before != *loaded_range_after
    }
}
