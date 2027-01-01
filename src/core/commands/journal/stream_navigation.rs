use super::super::executor::CommandExecutor;
use super::super::types::{CommandResult, EditorMode, Invalidation, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_jump_to_previous_day(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::DayJumpTimer::new();

        use crate::core::view_mode::{StreamCursorContext, ViewMode, parse_journal_date};

        // Only works in JournalStream mode
        let (anchor_date, loaded_range) = match &self.view_mode {
            ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => (*anchor_date, loaded_range.clone()),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        // Find current day from cursor position
        let cursor_block = match self.editor_mode.cursor() {
            Some(c) => c.block_id,
            None => return CommandResult::failure(), // No cursor in Select mode
        };
        let current_date = self
            .document
            .find_page_of_block(&cursor_block)
            .and_then(|page| parse_journal_date(page.key.as_str()));

        let current_date = match current_date {
            Some(d) => d,
            None => anchor_date, // Fallback to anchor if can't determine
        };

        // Find next (newer) day in loaded range - visually this is "above"
        let next_date = current_date + chrono::Duration::days(1);
        let mut current_range = loaded_range;
        if !current_range.contains(next_date) {
            // Boundary case: lazy-load upward first, then retry jump.
            let extend_result = self.execute_extend_stream_upward();
            if !extend_result.success {
                return CommandResult::failure();
            }
            current_range = match &self.view_mode {
                ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
                ViewMode::SinglePage(_)
                | ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. }
                | ViewMode::BlockExcerpt { .. } => {
                    return CommandResult::failure();
                }
            };

            if !current_range.contains(next_date) {
                // No newer day could be loaded (e.g. already at today boundary).
                return CommandResult::failure();
            }
        }

        // Find first block of next (newer) day
        let page_name = crate::core::journal::format_journal_filename(next_date);
        let page_key = PageKey::from_name(&page_name);
        let Some(first_block) = self.entry_block_of_loaded_day(&page_key) else {
            return CommandResult::failure();
        };

        // Move cursor to first block
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(first_block, 0),
            char_selection: None,
        };
        self.stream_cursor_context = StreamCursorContext::MainContent;
        // Update anchor date
        self.view_mode = ViewMode::JournalStream {
            anchor_date: next_date,
            loaded_range: current_range,
        };

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);

        // Note: Stream extension check removed from here (PERF-OPT-2)
        // Now handled centrally in main.rs after command execution

        CommandResult::success(invalidations)
    }

    /// Jump to first block of next day in journal stream (visually below).
    /// In single-page mode: no-op (returns failure).
    ///
    /// Note: The stream is displayed newest-first (newest day at top).
    /// So "next" (Ctrl+Down) means going to an OLDER day (visually below).
    pub(in crate::core::commands) fn execute_jump_to_next_day(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::DayJumpTimer::new();

        use crate::core::view_mode::{StreamCursorContext, ViewMode, parse_journal_date};

        // Only works in JournalStream mode
        let (anchor_date, loaded_range) = match &self.view_mode {
            ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => (*anchor_date, loaded_range.clone()),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        // Find current day from cursor position
        let cursor_block = match self.editor_mode.cursor() {
            Some(c) => c.block_id,
            None => return CommandResult::failure(), // No cursor in Select mode
        };
        let current_date = self
            .document
            .find_page_of_block(&cursor_block)
            .and_then(|page| parse_journal_date(page.key.as_str()));

        let current_date = match current_date {
            Some(d) => d,
            None => anchor_date, // Fallback to anchor if can't determine
        };

        // Find previous (older) day in loaded range - visually this is "below"
        let prev_date = current_date - chrono::Duration::days(1);
        if !loaded_range.contains(prev_date) {
            // Previous day not loaded or beyond range - fail
            return CommandResult::failure();
        }

        // Find first block of previous (older) day
        let page_name = crate::core::journal::format_journal_filename(prev_date);
        let page_key = PageKey::from_name(&page_name);
        let Some(first_block) = self.entry_block_of_loaded_day(&page_key) else {
            return CommandResult::failure();
        };

        // Move cursor to first block
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(first_block, 0),
            char_selection: None,
        };
        self.stream_cursor_context = StreamCursorContext::MainContent;
        // Update anchor date
        self.view_mode = ViewMode::JournalStream {
            anchor_date: prev_date,
            loaded_range,
        };

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);

        // Note: Stream extension check removed from here (PERF-OPT-2)
        // Now handled centrally in main.rs after command execution

        CommandResult::success(invalidations)
    }

    /// Open Journal Stream at specific date (v1.1).
    /// Switches to Journal Stream mode if not already there.
    /// Scrolls to journal page for the given date.
    /// Sets cursor to first block of that date's page.
    /// Used by QuickOpen when selecting journal page results.
    pub(in crate::core::commands) fn execute_open_journal_at_date(
        &mut self,
        date: chrono::NaiveDate,
    ) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::DayJumpTimer::new();

        use crate::core::view_mode::{DateRange, ViewMode};

        // Capture the source mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c). OpenJournalAtDate is
        // generic navigation, not a write shortcut.
        let source_mode = self.editor_mode.clone();

        let first_block = self.ensure_journal_page_at_date(date);

        self.push_history_before_opening_day(date);

        // Update view mode
        match &self.view_mode {
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                // Switch to JournalStream mode anchored on target date
                self.view_mode = ViewMode::JournalStream {
                    anchor_date: date,
                    loaded_range: DateRange::single(date),
                };
            }
            ViewMode::JournalStream { loaded_range, .. } => {
                // Extend loaded range to include target date
                let mut new_range = loaded_range.clone();
                if date < new_range.start {
                    new_range.extend_start(date);
                } else if date > new_range.end {
                    new_range.extend_end(date);
                }
                self.view_mode = ViewMode::JournalStream {
                    anchor_date: date,
                    loaded_range: new_range,
                };
            }
        }

        self.editor_mode = source_mode.carry_over_to(first_block);
        self.stream_cursor_context = crate::core::view_mode::StreamCursorContext::MainContent;
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    /// Opens the selected Journal date in the inactive pane without changing
    /// the active pane's target, editor mode, or navigation history.
    pub(crate) fn execute_open_journal_at_date_in_reference_pane(
        &mut self,
        date: chrono::NaiveDate,
    ) -> CommandResult {
        use crate::core::view_mode::DateRange;

        self.ensure_journal_page_at_date(date);
        let loaded_range = self
            .inactive_pane()
            .filter(|pane| pane.target == crate::core::view_state::ViewTarget::JournalStream)
            .and_then(|pane| pane.state.journal_stream_state.as_ref())
            .map(|state| {
                let mut range = state.loaded_range.clone();
                if date < range.start {
                    range.extend_start(date);
                } else if date > range.end {
                    range.extend_end(date);
                }
                range
            })
            .unwrap_or_else(|| DateRange::single(date));

        self.replace_reference_pane(
            crate::core::view_state::ViewTarget::JournalStream,
            crate::core::view_state::ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            )
            .with_journal_stream_state(Some(
                crate::core::view_state::JournalStreamViewState {
                    anchor_date: date,
                    loaded_range,
                    stream_cursor_context: crate::core::view_mode::StreamCursorContext::MainContent,
                },
            )),
        )
    }

    /// Add the current view to the navigation history before the day of `date`
    /// is opened in JournalStream (`spec/67-navigation-history.md` §3.1).
    /// Must run before view, editor mode or stream context change. Within
    /// JournalStream the day on which the cursor or selection is already adds
    /// no entry; in a Backlinks section that is the day which owns it.
    fn push_history_before_opening_day(&mut self, date: chrono::NaiveDate) {
        use crate::core::view_mode::{StreamCursorContext, ViewMode, parse_journal_date};

        if let ViewMode::JournalStream { anchor_date, .. } = &self.view_mode {
            let current_day = match &self.stream_cursor_context {
                StreamCursorContext::Backlinks { host_page_key } => {
                    parse_journal_date(host_page_key.as_str())
                }
                StreamCursorContext::MainContent => self.current_journal_date(),
            };
            if current_day.unwrap_or(*anchor_date) == date {
                return;
            }
        }
        self.push_to_navigation_history();
    }

    /// Content block through which a loaded stream day is entered. A day with
    /// only frontmatter gets an empty one; a day without any block is not
    /// entered.
    fn entry_block_of_loaded_day(&mut self, page_key: &PageKey) -> Option<BlockId> {
        if self.document.get_page(page_key)?.root_blocks.is_empty() {
            return None;
        }
        let (block_id, _) = self.document.ensure_displayed_root_block(page_key)?;
        Some(block_id)
    }

    /// Ensure the journal page of `date` exists and return its first content
    /// block.
    fn ensure_journal_page_at_date(&mut self, date: chrono::NaiveDate) -> BlockId {
        let page_key = self.ensure_journal_page(date);
        let (block_id, _) = self
            .document
            .ensure_displayed_root_block(&page_key)
            .expect("journal page was just ensured");
        block_id
    }

    /// Jump to a specific date in journal stream.
    /// If not in JournalStream mode, switches to it first.
    /// Extends the loaded range to include the target date.
    pub(in crate::core::commands) fn execute_jump_to_journal_date(
        &mut self,
        date: chrono::NaiveDate,
    ) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::DayJumpTimer::new();

        use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};

        // Capture the source mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c). JumpToJournalDate is
        // generic navigation, not a write shortcut.
        let source_mode = self.editor_mode.clone();

        // Ensure target page exists and has a block
        let page_key = self.ensure_journal_page(date);

        let Some((first_block, _)) = self.document.ensure_displayed_root_block(&page_key) else {
            return CommandResult::failure();
        };

        self.push_history_before_opening_day(date);

        // Update view mode
        match &self.view_mode {
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                // Switch to JournalStream mode anchored on target date
                // Load 6 most recent journal files before target date (similar to ToggleJournalStream)
                let today = self.today_date();
                let recent_files = crate::core::view_mode::find_recent_journal_files(
                    &self.document,
                    date,
                    today,
                    6,
                );

                // Calculate loaded_range: oldest of the 7 entries (or target date if no files exist)
                let range_start = recent_files.last().copied().unwrap_or(date);
                let loaded_range = DateRange::new(range_start, date);

                self.view_mode = ViewMode::JournalStream {
                    anchor_date: date,
                    loaded_range,
                };
            }
            ViewMode::JournalStream { loaded_range, .. } => {
                // Extend loaded range to include target date
                let mut new_range = loaded_range.clone();
                if date < new_range.start {
                    new_range.extend_start(date);
                } else if date > new_range.end {
                    new_range.extend_end(date);
                }
                self.view_mode = ViewMode::JournalStream {
                    anchor_date: date,
                    loaded_range: new_range,
                };
            }
        }

        self.editor_mode = source_mode.carry_over_to(first_block);
        self.stream_cursor_context = StreamCursorContext::MainContent;
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    /// Extend stream upward by loading newer days (visually above).
    /// Loads up to 7 days after the newest loaded date, but not beyond today.
    /// Only works in JournalStream mode.
    ///
    /// Note: The stream is displayed newest-first (newest day at top).
    /// So "upward" means loading NEWER days (visually above).
    pub(in crate::core::commands) fn execute_extend_stream_upward(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::StreamExtendTimer::new();

        use crate::core::view_mode::{ViewMode, find_next_journal_files};

        // Only works in JournalStream mode
        let (anchor_date, loaded_range) = match &self.view_mode {
            ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => (*anchor_date, loaded_range.clone()),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        let newest = loaded_range.end;
        let today = self.today_date();

        // Can't extend beyond today
        if newest >= today {
            return CommandResult::success(InvalidationSet::new());
        }

        // Keep the existing 7-calendar-day growth behavior, but also bridge to
        // the next existing newer journal entry when sparse gaps would
        // otherwise leave the user stuck on the same boundary day.
        let next_files = find_next_journal_files(&self.document, newest, today, 7);
        let calendar_end = (newest + chrono::Duration::days(7)).min(today);
        let bridged_end = next_files.last().copied().unwrap_or(calendar_end);
        let new_end = bridged_end.max(calendar_end);

        if new_end <= newest {
            return CommandResult::success(InvalidationSet::new());
        }

        let mut new_range = loaded_range.clone();
        new_range.extend_end(new_end);

        self.view_mode = ViewMode::JournalStream {
            anchor_date,
            loaded_range: new_range,
        };

        // Enforce max loaded days limit while preserving the newly loaded side.
        self.enforce_max_loaded_days_for_boundary(
            self.max_loaded_days,
            Some(crate::core::commands::types::BoundaryDirection::Newest),
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    /// Extend stream downward by loading older days (visually below).
    /// Loads up to 7 entries (days with files) before the oldest loaded date.
    /// Only works in JournalStream mode.
    ///
    /// Note: The stream is displayed newest-first (newest day at top).
    /// So "downward" means loading OLDER days (visually below).
    ///
    /// Per spec 12.2: Load next 7 days with files (entry-based, not calendar-based).
    pub(in crate::core::commands) fn execute_extend_stream_downward(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::StreamExtendTimer::new();

        use crate::core::view_mode::{ViewMode, find_recent_journal_files};

        // Only works in JournalStream mode
        let (anchor_date, loaded_range) = match &self.view_mode {
            ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => (*anchor_date, loaded_range.clone()),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        let oldest_loaded = loaded_range.start;
        let today = self.today_date();

        // Find the next 7 journal files before the oldest loaded day
        // Per spec 12.2: Load 7 entries (days with files), not 7 calendar days
        let next_files = find_recent_journal_files(&self.document, oldest_loaded, today, 7);

        // If no more files exist, do nothing
        if next_files.is_empty() {
            return CommandResult::failure();
        }

        // Calculate new loaded_range.start (oldest of newly found files)
        let new_start = next_files.last().copied().unwrap();
        let mut new_range = loaded_range.clone();
        new_range.extend_start(new_start);

        // Update view mode with extended range
        self.view_mode = ViewMode::JournalStream {
            anchor_date,
            loaded_range: new_range,
        };

        // Enforce max loaded days limit while preserving the newly loaded side.
        self.enforce_max_loaded_days_for_boundary(
            self.max_loaded_days,
            Some(crate::core::commands::types::BoundaryDirection::Oldest),
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    /// Jump to today's journal, first block, and enter Edit mode.
    /// Only works in JournalStream mode (no-op in SinglePage mode).
    ///
    /// Behavior:
    /// - Ensures today's journal page exists (creates if needed)
    /// - Ensures at least one block exists (creates if needed)
    /// - Replaces loaded_range with fresh 7-day range (today + 6 most recent files)
    /// - Updates anchor_date to today
    /// - Places cursor at start of first block (position 0)
    /// - Enters Edit mode
    ///
    /// Note: This prevents unbounded range growth when jumping from far past to today.
    pub(in crate::core::commands) fn execute_jump_to_today_and_edit(&mut self) -> CommandResult {
        use crate::core::view_mode::{DateRange, ViewMode, find_recent_journal_files};

        // Only works in JournalStream mode
        match &self.view_mode {
            ViewMode::JournalStream { .. } => {}
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                return CommandResult::failure();
            }
        };

        // Get today's date
        let today = self.today_date();

        let page_key = self.ensure_journal_page(today);

        // Ensure at least one content block exists
        let Some((first_block, _)) = self.document.ensure_displayed_root_block(&page_key) else {
            return CommandResult::failure();
        };

        // Replace loaded_range with fresh 7-day range (today + up to 6 most recent files)
        // This prevents unbounded range growth when jumping from far past to today
        // Note: We take at most 6 files, but the range is limited to 7 days total
        let recent_files = find_recent_journal_files(&self.document, today, today, 6);

        // Calculate range_start: oldest of the recent files, but at most 6 days before today
        // This ensures the range never exceeds 7 days (today + 6 days before)
        let max_range_start = today - chrono::Duration::days(6);
        let range_start = if let Some(&oldest_file) = recent_files.last() {
            // Use the newer of: oldest_file or max_range_start
            if oldest_file > max_range_start {
                oldest_file
            } else {
                max_range_start
            }
        } else {
            // No files found, use today
            today
        };

        let new_range = DateRange::new(range_start, today);

        // Update view mode with new anchor_date and loaded_range
        self.view_mode = ViewMode::JournalStream {
            anchor_date: today,
            loaded_range: new_range,
        };

        // Place cursor at start of first block and enter Edit mode
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(first_block, 0),
            char_selection: None,
        };
        self.stream_cursor_context = crate::core::view_mode::StreamCursorContext::MainContent;

        // Invalidate viewport to show the change
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }
}
