use super::super::types::BoundaryDirection;
use super::core::CommandExecutor;
use crate::core::commands::EditorMode;
use crate::core::commands::offset_validity::stored_cursor_offset;
use crate::core::document::BlockId;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

impl CommandExecutor {
    /// Temporarily project a pane's stored view state into the legacy active-view
    /// fields for rendering. Rendering is read-only; active command state is
    /// restored before this method returns.
    pub fn with_render_pane_state<T>(
        &mut self,
        target: &crate::core::view_state::ViewTarget,
        state: &crate::core::view_state::ViewState,
        render: impl FnOnce(&mut Self) -> T,
    ) -> T {
        use crate::core::view_mode::ViewMode;

        let previous_view_mode = self.view_mode.clone();
        let previous_editor_mode = self.editor_mode.clone();
        let previous_property_position = self.property_browse_row_position;
        let previous_namespace_tag_position = self.namespace_tag_row_position;
        let previous_stream_context = self.stream_cursor_context.clone();
        let previous_single_page_context = self.single_page_cursor_context;
        let journal_state = state
            .journal_stream_state
            .clone()
            .or_else(|| match &self.view_mode {
                ViewMode::JournalStream {
                    anchor_date,
                    loaded_range,
                } => Some(crate::core::view_state::JournalStreamViewState {
                    anchor_date: *anchor_date,
                    loaded_range: loaded_range.clone(),
                    stream_cursor_context: self.stream_cursor_context.clone(),
                }),
                _ => None,
            });
        self.stream_cursor_context = journal_state
            .as_ref()
            .map(|journal_state| journal_state.stream_cursor_context.clone())
            .unwrap_or(crate::core::view_mode::StreamCursorContext::MainContent);
        self.single_page_cursor_context = state.single_page_cursor_context;

        self.view_mode = match target {
            crate::core::view_state::ViewTarget::SinglePage(page_key) => {
                ViewMode::SinglePage(page_key.clone())
            }
            crate::core::view_state::ViewTarget::JournalStream => {
                let journal_state = journal_state.expect("journal pane state must include a range");
                ViewMode::JournalStream {
                    anchor_date: journal_state.anchor_date,
                    loaded_range: journal_state.loaded_range,
                }
            }
            crate::core::view_state::ViewTarget::TasksOverview => ViewMode::TasksOverview {
                page_title: "Tasks".to_string(),
            },
            crate::core::view_state::ViewTarget::NamespaceTarget(namespace_key) => {
                ViewMode::NamespaceTarget {
                    namespace_key: namespace_key.clone(),
                }
            }
            crate::core::view_state::ViewTarget::TagTarget(tag_key) => ViewMode::TagTarget {
                tag_key: tag_key.clone(),
            },
            crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key) => {
                ViewMode::PropertyKeyTarget {
                    property_key: property_key.clone(),
                }
            }
            crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => ViewMode::PropertyValueTarget {
                property_key: property_key.clone(),
                property_value: property_value.clone(),
            },
            crate::core::view_state::ViewTarget::BlockExcerpt {
                source_page,
                root_block_id,
            } => ViewMode::BlockExcerpt {
                source_page: source_page.clone(),
                root_block_id: *root_block_id,
            },
        };
        self.editor_mode = state.editor_mode.clone();
        self.property_browse_row_position = state.property_browse_row_position;
        self.namespace_tag_row_position = state.namespace_tag_row_position;
        let result = render(self);
        self.view_mode = previous_view_mode;
        self.editor_mode = previous_editor_mode;
        self.property_browse_row_position = previous_property_position;
        self.namespace_tag_row_position = previous_namespace_tag_position;
        self.stream_cursor_context = previous_stream_context;
        self.single_page_cursor_context = previous_single_page_context;
        result
    }
    fn stream_range_has_page(&self, date: chrono::NaiveDate) -> bool {
        let page_name = crate::core::journal::format_journal_filename(date);
        let page_key = PageKey::from_name(&page_name);
        self.document.get_page(&page_key).is_some()
    }

    fn normalize_stream_range_to_loaded_pages(
        &self,
        range: crate::core::view_mode::DateRange,
    ) -> crate::core::view_mode::DateRange {
        let Some(start) = range
            .iter_oldest_first()
            .find(|date| self.stream_range_has_page(*date))
        else {
            return range;
        };
        let end = range
            .iter_newest_first()
            .find(|date| self.stream_range_has_page(*date))
            .unwrap_or(start);
        crate::core::view_mode::DateRange::new(start, end)
    }

    pub fn cursor_block_id(&self) -> BlockId {
        self.editor_mode.cursor_block_id_or_panic()
    }

    /// Current selected block (Select mode)
    pub fn selected_block(&self) -> Option<BlockId> {
        self.editor_mode.selected_block()
    }

    #[cfg(test)]
    pub fn set_editor_mode_for_test(&mut self, mode: EditorMode) {
        self.editor_mode = mode;
    }

    /// Get the currently active block ID (mode-agnostic)
    ///
    /// Returns the block that should be focused in the viewport:
    /// - In Edit mode: the block containing the cursor
    /// - In Select mode: the selected block (if any)
    /// - In Visual mode: the anchor block
    ///
    /// This is useful for viewport focus management that works across all modes.
    pub fn active_block_id(&self) -> Option<BlockId> {
        match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select { selected_block, .. } => *selected_block,
            EditorMode::Visual { anchor, .. } => Some(anchor.block_id),
        }
    }

    /// Get today's date in the configured timezone
    pub fn today_date(&self) -> chrono::NaiveDate {
        let utc_now = (self.now_fn)();
        let local_now = utc_now.with_timezone(&self.journal_tz);
        local_now.date_naive()
    }

    /// Enforce maximum loaded days limit in journal stream mode.
    /// Removes oldest or newest days when loaded_range exceeds max_loaded_days.
    ///
    /// Strategy: Remove from opposite end of cursor position
    /// - If cursor in newer half: remove oldest days
    /// - If cursor in older half: remove newest days
    ///
    /// Returns true if days were unloaded, false otherwise.
    pub fn enforce_max_loaded_days(&mut self, max_loaded_days: usize) -> bool {
        self.enforce_max_loaded_days_for_boundary(max_loaded_days, None)
    }

    /// Enforce maximum loaded days limit in journal stream mode.
    ///
    /// If `preserve_boundary` is provided, unloading removes days from the opposite side:
    /// - `Some(BoundaryDirection::Oldest)` removes newest days (keep older loaded content)
    /// - `Some(BoundaryDirection::Newest)` removes oldest days (keep newer loaded content)
    ///
    /// This is used after stream extension commands so newly loaded content is kept visible
    /// regardless of the cursor position.
    pub fn enforce_max_loaded_days_for_boundary(
        &mut self,
        max_loaded_days: usize,
        preserve_boundary: Option<BoundaryDirection>,
    ) -> bool {
        use crate::core::view_mode::ViewMode;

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
            | ViewMode::BlockExcerpt { .. } => return false,
        };

        let days_loaded = loaded_range.len();
        if days_loaded <= max_loaded_days {
            return false; // No unloading needed
        }

        // Calculate how many days to remove
        let days_to_remove = days_loaded - max_loaded_days;

        // Determine cursor's current date
        let cursor_date = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                // Get page from cursor's block
                let block_id = cursor.block_id;
                if let Some(page) = self.document.find_page_of_block(&block_id) {
                    // Try to parse page key as date
                    use crate::core::view_mode::parse_journal_date;
                    parse_journal_date(page.key.as_str())
                } else {
                    None
                }
            }
            EditorMode::Select { selected_block, .. } => {
                // Get page from selected block (if any)
                if let Some(block_id) = selected_block {
                    if let Some(page) = self.document.find_page_of_block(block_id) {
                        use crate::core::view_mode::parse_journal_date;
                        parse_journal_date(page.key.as_str())
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };

        // Calculate cursor's relative position in range (0.0 = oldest, 1.0 = newest)
        let cursor_position = if let Some(date) = cursor_date {
            if loaded_range.contains(date) {
                let days_from_start = (date - loaded_range.start).num_days();
                let total_days = (loaded_range.end - loaded_range.start).num_days();
                if total_days > 0 {
                    days_from_start as f64 / total_days as f64
                } else {
                    0.5 // Single day range, use middle
                }
            } else {
                0.5 // Cursor outside range, use middle
            }
        } else {
            0.5 // Can't determine cursor date, use middle
        };

        // Remove from opposite end of preserved boundary (if given), otherwise cursor position.
        let mut new_range = loaded_range.clone();
        match preserve_boundary {
            Some(BoundaryDirection::Oldest) => {
                // Keep older side loaded -> remove newest days
                new_range.end = new_range
                    .end
                    .checked_add_signed(chrono::Duration::days(-(days_to_remove as i64)))
                    .unwrap_or(new_range.end);
            }
            Some(BoundaryDirection::Newest) => {
                // Keep newer side loaded -> remove oldest days
                new_range.start = new_range
                    .start
                    .checked_add_signed(chrono::Duration::days(days_to_remove as i64))
                    .unwrap_or(new_range.start);
            }
            None if cursor_position > 0.5 => {
                // Cursor in newer half: remove oldest days
                new_range.start = new_range
                    .start
                    .checked_add_signed(chrono::Duration::days(days_to_remove as i64))
                    .unwrap_or(new_range.start);
            }
            None => {
                // Cursor in older half: remove newest days
                new_range.end = new_range
                    .end
                    .checked_add_signed(chrono::Duration::days(-(days_to_remove as i64)))
                    .unwrap_or(new_range.end);
            }
        }

        if let Some(cursor_date) = cursor_date {
            if cursor_date < new_range.start {
                new_range.start = cursor_date;
            }
            if cursor_date > new_range.end {
                new_range.end = cursor_date;
            }
        }

        new_range = self.normalize_stream_range_to_loaded_pages(new_range);

        // Update view mode with new range
        self.view_mode = ViewMode::JournalStream {
            anchor_date,
            loaded_range: new_range,
        };

        true // Days were unloaded
    }

    /// Rebuild the link index from the current document state.
    ///
    /// This is a test-support method used by integration tests to ensure
    /// the link index is up-to-date after programmatic document modifications.
    /// In production, the link index is maintained automatically by the main loop.
    #[doc(hidden)]
    #[cfg(debug_assertions)]
    pub fn rebuild_link_index(&mut self) {
        self.link_index
            .borrow_mut()
            .rebuild_from_document_with_schemes(&self.document, &self.link_schemes);
    }

    /// Get a shared reference to the link index.
    ///
    /// Runtime command dispatch uses this to derive linked-page move previews,
    /// and tests reuse the same accessor for verification.
    #[doc(hidden)]
    pub fn link_index(&self) -> &Rc<RefCell<LinkIndex>> {
        &self.link_index
    }

    /// Return backlink source block IDs for the given page key.
    pub fn page_backlink_block_ids(
        &self,
        page_key: &crate::core::document::PageKey,
    ) -> Vec<crate::core::document::BlockId> {
        self.link_index.borrow().get_page_backlinks(page_key)
    }

    /// Backlink blocks of `page_key` in rendered order: source pages sorted by
    /// the configured backlinks sort order, blocks in document order.
    pub fn page_backlink_block_ids_in_render_order(
        &self,
        page_key: &crate::core::document::PageKey,
    ) -> Vec<crate::core::document::BlockId> {
        let backlink_ids = self.page_backlink_block_ids(page_key);
        crate::core::backlinks::group_backlinks_by_page(
            &self.document,
            self.backlinks_sort_order,
            &backlink_ids,
        )
        .into_iter()
        .flat_map(|(_, block_ids)| block_ids)
        .collect()
    }

    /// Determine the current view target (SinglePage(PageKey) or JournalStream)
    pub fn current_view_target(&self) -> crate::core::view_state::ViewTarget {
        match &self.view_mode {
            crate::core::view_mode::ViewMode::SinglePage(pk) => {
                crate::core::view_state::ViewTarget::SinglePage(pk.clone())
            }
            crate::core::view_mode::ViewMode::JournalStream { .. } => {
                crate::core::view_state::ViewTarget::JournalStream
            }
            crate::core::view_mode::ViewMode::TasksOverview { .. } => {
                crate::core::view_state::ViewTarget::TasksOverview
            }
            crate::core::view_mode::ViewMode::NamespaceTarget { namespace_key } => {
                crate::core::view_state::ViewTarget::NamespaceTarget(namespace_key.clone())
            }
            crate::core::view_mode::ViewMode::TagTarget { tag_key } => {
                crate::core::view_state::ViewTarget::TagTarget(tag_key.clone())
            }
            crate::core::view_mode::ViewMode::PropertyKeyTarget { property_key } => {
                crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key.clone())
            }
            crate::core::view_mode::ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key: property_key.clone(),
                property_value: property_value.clone(),
            },
            crate::core::view_mode::ViewMode::BlockExcerpt {
                source_page,
                root_block_id,
            } => crate::core::view_state::ViewTarget::BlockExcerpt {
                source_page: source_page.clone(),
                root_block_id: *root_block_id,
            },
        }
    }

    pub fn property_browse_row_position(&self) -> Option<usize> {
        self.property_browse_row_position
    }

    pub fn namespace_tag_row_position(&self) -> Option<usize> {
        self.namespace_tag_row_position
    }

    /// Save the current editor mode/scroll into the view_state_store keyed by current target
    /// This always overwrites any existing state for the current target
    pub fn save_current_view_state(&mut self, scroll_top: usize) {
        let target = self.current_view_target();
        // Capture preferred_visual_x from cursor if in Edit mode
        let preferred_visual_x = self.editor_mode.cursor().and_then(|c| c.preferred_visual_x);
        let task_position = if matches!(target, crate::core::view_state::ViewTarget::TasksOverview)
        {
            let rows = self.collect_tasks_overview_projection();
            rows.iter()
                .filter_map(crate::core::view_mode::TasksOverviewProjectionRow::source_block_id)
                .position(|block_id| Some(block_id) == self.editor_mode.selected_block())
        } else {
            None
        };
        let property_browse_row_position = match &target {
            crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key) => {
                let link_index = self.link_index.borrow();
                let row_count =
                    crate::core::view_mode::collect_property_key_rows(&link_index, property_key)
                        .len();
                crate::core::view_mode::remap_property_browse_row_position(
                    row_count,
                    self.property_browse_row_position,
                )
            }
            crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let link_index = self.link_index.borrow();
                let row_count = crate::core::view_mode::collect_property_value_rows(
                    &self.document,
                    &link_index,
                    property_key,
                    property_value,
                )
                .len();
                crate::core::view_mode::remap_property_browse_row_position(
                    row_count,
                    self.property_browse_row_position,
                )
            }
            _ => None,
        };
        let namespace_tag_row_position = match &self.view_mode {
            crate::core::view_mode::ViewMode::NamespaceTarget { .. }
            | crate::core::view_mode::ViewMode::TagTarget { .. } => {
                let link_index = self.link_index.borrow();
                let row_count = crate::core::view_mode::collect_namespace_tag_rows(
                    &self.view_mode,
                    &self.document,
                    &link_index,
                    self.backlinks_sort_order,
                )
                .len();
                crate::core::view_mode::remap_namespace_tag_row_position(
                    row_count,
                    self.namespace_tag_row_position,
                )
            }
            _ => None,
        };
        let journal_stream_state = match &self.view_mode {
            crate::core::view_mode::ViewMode::JournalStream {
                anchor_date,
                loaded_range,
            } => Some(crate::core::view_state::JournalStreamViewState {
                anchor_date: *anchor_date,
                loaded_range: loaded_range.clone(),
                stream_cursor_context: self.stream_cursor_context.clone(),
            }),
            _ => None,
        };
        let mut state = crate::core::view_state::ViewState::new(
            self.editor_mode.clone(),
            scroll_top,
            preferred_visual_x,
        )
        .with_tasks_overview_task_position(task_position)
        .with_property_browse_row_position(property_browse_row_position)
        .with_namespace_tag_row_position(namespace_tag_row_position)
        .with_journal_stream_state(journal_stream_state)
        .with_single_page_cursor_context(self.single_page_cursor_context);
        if let Some(mut pane) = self.pane_state.pane(self.pane_state.active_pane()).cloned()
            && pane.target == target
        {
            state.source_reveal_block = pane.state.source_reveal_block;
            pane.state = state.clone();
            let active_pane = self.pane_state.active_pane();
            let pane_was_set = self.pane_state.set_pane(active_pane, pane);
            debug_assert!(pane_was_set);
        }
        self.view_state_store.insert(target, state);
    }

    pub fn activate_view_target(
        &mut self,
        target: &crate::core::view_state::ViewTarget,
    ) -> crate::core::commands::CommandResult {
        use crate::core::commands::types::{CommandResult, EditorMode};
        use crate::core::view_mode::ViewMode;

        match target {
            crate::core::view_state::ViewTarget::SinglePage(page_key) => {
                self.single_page_cursor_context =
                    crate::core::view_mode::SinglePageCursorContext::MainContent;
                let first_block_id =
                    match crate::core::commands::page_open::initial_single_page_block_id(
                        &mut self.document,
                        page_key,
                    ) {
                        Some(block_id) => block_id,
                        None => return CommandResult::failure(),
                    };

                let new_view_mode = ViewMode::single_page(page_key.clone());
                if self.view_mode != new_view_mode {
                    self.push_to_navigation_history();
                }

                // Carry-over per spec/20-editor-interaction.md §2.3.1 (c).
                // Forced-Select arms below set Select directly per §2.3.1 (a).
                let source_mode = self.editor_mode.clone();
                self.editor_mode = source_mode.carry_over_to(first_block_id);

                let mut invalidations = crate::core::commands::types::InvalidationSet::new();
                if self.view_mode != new_view_mode {
                    self.view_mode = new_view_mode;
                    invalidations.add_viewport();
                }

                if let Some(scroll_top) = self.restore_view_state_for(target) {
                    CommandResult::success_with_scroll(invalidations, scroll_top)
                } else {
                    CommandResult::success(invalidations)
                }
            }
            crate::core::view_state::ViewTarget::TasksOverview => {
                self.execute_open_tasks_overview()
            }
            crate::core::view_state::ViewTarget::NamespaceTarget(namespace_key) => {
                let new_view_mode = ViewMode::namespace_target(namespace_key.clone());
                if self.view_mode != new_view_mode {
                    self.push_to_navigation_history();
                }

                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position = None;
                self.namespace_tag_row_position = {
                    let link_index = self.link_index.borrow();
                    crate::core::view_mode::remap_namespace_tag_row_position(
                        crate::core::view_mode::collect_namespace_rows(
                            &self.document,
                            &link_index,
                            namespace_key,
                        )
                        .len(),
                        Some(0),
                    )
                };

                let mut invalidations = crate::core::commands::types::InvalidationSet::new();
                if self.view_mode != new_view_mode {
                    self.view_mode = new_view_mode;
                    invalidations.add_viewport();
                }

                if let Some(scroll_top) = self.restore_view_state_for(target) {
                    CommandResult::success_with_scroll(invalidations, scroll_top)
                } else {
                    CommandResult::success(invalidations)
                }
            }
            crate::core::view_state::ViewTarget::TagTarget(tag_key) => {
                let new_view_mode = ViewMode::tag_target(tag_key.clone());
                if self.view_mode != new_view_mode {
                    self.push_to_navigation_history();
                }

                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position = None;
                self.namespace_tag_row_position = {
                    let link_index = self.link_index.borrow();
                    crate::core::view_mode::remap_namespace_tag_row_position(
                        crate::core::view_mode::collect_tag_rows(
                            &self.document,
                            &link_index,
                            tag_key,
                            self.backlinks_sort_order,
                        )
                        .len(),
                        Some(0),
                    )
                };

                let mut invalidations = crate::core::commands::types::InvalidationSet::new();
                if self.view_mode != new_view_mode {
                    self.view_mode = new_view_mode;
                    invalidations.add_viewport();
                }

                if let Some(scroll_top) = self.restore_view_state_for(target) {
                    CommandResult::success_with_scroll(invalidations, scroll_top)
                } else {
                    CommandResult::success(invalidations)
                }
            }
            crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key) => {
                let new_view_mode = ViewMode::property_key_target(property_key.clone());
                if self.view_mode != new_view_mode {
                    self.push_to_navigation_history();
                }

                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };

                let mut invalidations = crate::core::commands::types::InvalidationSet::new();
                if self.view_mode != new_view_mode {
                    self.view_mode = new_view_mode;
                    invalidations.add_viewport();
                }

                if let Some(scroll_top) = self.restore_view_state_for(target) {
                    CommandResult::success_with_scroll(invalidations, scroll_top)
                } else {
                    CommandResult::success(invalidations)
                }
            }
            crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let new_view_mode =
                    ViewMode::property_value_target(property_key.clone(), property_value.clone());
                if self.view_mode != new_view_mode {
                    self.push_to_navigation_history();
                }

                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };

                let mut invalidations = crate::core::commands::types::InvalidationSet::new();
                if self.view_mode != new_view_mode {
                    self.view_mode = new_view_mode;
                    invalidations.add_viewport();
                }

                if let Some(scroll_top) = self.restore_view_state_for(target) {
                    CommandResult::success_with_scroll(invalidations, scroll_top)
                } else {
                    CommandResult::success(invalidations)
                }
            }
            crate::core::view_state::ViewTarget::JournalStream => CommandResult::failure(),
            // BlockExcerpt is transient — navigation history should never emit it,
            // but if it does, treat as failure.
            crate::core::view_state::ViewTarget::BlockExcerpt { .. } => CommandResult::failure(),
        }
    }

    /// Try to restore a stored ViewState for `target`.
    /// Returns true if a stored state was found and applied (after fallbacks), false otherwise.
    /// Also returns the stored scroll_top for UI restoration.
    pub fn restore_view_state_for(
        &mut self,
        target: &crate::core::view_state::ViewTarget,
    ) -> Option<usize> {
        let state = self.view_state_store.remove(target)?;
        self.restore_view_state(target, state)
    }

    /// Apply one caller-owned view state without consulting the target-keyed
    /// legacy store. Split View uses this for targets, such as JournalStream,
    /// that can exist in both pane slots concurrently.
    pub(in crate::core::commands) fn restore_view_state(
        &mut self,
        target: &crate::core::view_state::ViewTarget,
        state: crate::core::view_state::ViewState,
    ) -> Option<usize> {
        let scroll_top = self.apply_view_state(target, state);
        self.leave_hidden_frontmatter();
        scroll_top
    }

    /// Move cursor or selection from a hidden frontmatter line of a journal
    /// page to the first content block of that page. Only the main content of
    /// a single page or of the Journal Stream hides these lines; in a
    /// backlinks section or as excerpt root they are visible.
    pub(crate) fn leave_hidden_frontmatter(&mut self) {
        use crate::core::commands::types::EditorMode;
        use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};

        let in_main_content = match &self.view_mode {
            ViewMode::SinglePage(_) => {
                self.single_page_cursor_context == SinglePageCursorContext::MainContent
            }
            ViewMode::JournalStream { .. } => {
                self.stream_cursor_context == StreamCursorContext::MainContent
            }
            _ => false,
        };
        let Some(active) = self.active_block_id() else {
            return;
        };
        if !in_main_content || !self.document.is_hidden_frontmatter(&active) {
            return;
        }
        let Some(page_key) = self
            .document
            .find_page_of_block(&active)
            .map(|page| page.key.clone())
        else {
            return;
        };
        let Some((content, _)) = self.document.ensure_displayed_root_block(&page_key) else {
            return;
        };
        match &mut self.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => {
                cursor.block_id = content;
                cursor.byte_offset = 0;
                *char_selection = None;
            }
            EditorMode::Select { .. } | EditorMode::Visual { .. } => {
                self.editor_mode = EditorMode::Select {
                    selected_block: Some(content),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }
        }
    }

    fn apply_view_state(
        &mut self,
        target: &crate::core::view_state::ViewTarget,
        state: crate::core::view_state::ViewState,
    ) -> Option<usize> {
        use crate::core::commands::types::EditorMode;
        use crate::core::cursor::Cursor;

        let scroll_top = state.scroll_top;
        let preferred_visual_x = state.preferred_visual_x;
        self.namespace_tag_row_position = None;

        // Apply state with fallback rules per spec/20-editor-interaction.md
        match target {
            crate::core::view_state::ViewTarget::SinglePage(page_key) => {
                let stored_context = state.single_page_cursor_context;
                // If Edit mode and cursor refers to a block that's still present in the page, restore it
                match state.editor_mode.clone() {
                    EditorMode::Edit { mut cursor, .. } => {
                        self.single_page_cursor_context =
                            crate::core::view_mode::SinglePageCursorContext::MainContent;
                        // Check that the block exists and belongs to the page
                        if let Some(block) = self.document.get_block(&cursor.block_id)
                            && let Some(page) = self.document.find_page_of_block(&cursor.block_id)
                            && &page.key == page_key
                        {
                            cursor.byte_offset =
                                stored_cursor_offset(&block.text, cursor.byte_offset);
                            // Restore preferred_visual_x
                            cursor.preferred_visual_x = preferred_visual_x;
                            self.editor_mode = EditorMode::Edit {
                                cursor,
                                char_selection: None,
                            };
                            return Some(scroll_top);
                        }

                        // Fallback: pick first root block on page if present
                        if let Some(page) = self.document.get_page(page_key)
                            && let Some(b) = page
                                .root_blocks
                                .iter()
                                .find(|block_id| {
                                    self.document
                                        .get_block(block_id)
                                        .is_some_and(|block| !block.is_property_block())
                                })
                                .copied()
                                .or_else(|| page.root_blocks.first().copied())
                        {
                            let mut cursor = Cursor::new(b, 0);
                            // Restore preferred_visual_x even in fallback
                            cursor.preferred_visual_x = preferred_visual_x;
                            self.editor_mode = EditorMode::Edit {
                                cursor,
                                char_selection: None,
                            };
                            return Some(scroll_top);
                        }

                        // No blocks: default to Select with no selection
                        self.editor_mode = EditorMode::Select {
                            selected_block: None,
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        Some(scroll_top)
                    }
                    EditorMode::Select { selected_block, .. } => {
                        // Restore either an authored occurrence or an indexed Backlinks occurrence.
                        if let Some(sel) = selected_block {
                            let valid = match stored_context {
                                crate::core::view_mode::SinglePageCursorContext::MainContent => {
                                    self.document
                                        .find_page_of_block(&sel)
                                        .is_some_and(|page| &page.key == page_key)
                                }
                                crate::core::view_mode::SinglePageCursorContext::Backlinks => {
                                    self.is_backlink_subtree_block_for_page(page_key, sel)
                                }
                            };
                            if valid {
                                self.single_page_cursor_context = stored_context;
                                self.editor_mode = EditorMode::Select {
                                    selected_block: Some(sel),
                                    multi_block_selection: None,
                                    table_row_selection: None,
                                };
                                return Some(scroll_top);
                            }
                        }
                        // A stored block which is gone falls back to the first
                        // content block (§2.3.3); no selection stays none.
                        let fallback = selected_block.and_then(|_| {
                            let page = self.document.get_page(page_key)?;
                            page.root_blocks
                                .iter()
                                .find(|block_id| {
                                    self.document
                                        .get_block(block_id)
                                        .is_some_and(|block| !block.is_property_block())
                                })
                                .or_else(|| page.root_blocks.first())
                                .copied()
                        });
                        self.single_page_cursor_context =
                            crate::core::view_mode::SinglePageCursorContext::MainContent;
                        self.editor_mode = EditorMode::Select {
                            selected_block: fallback,
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        Some(scroll_top)
                    }
                    _ => {
                        // For Visual or other modes, just restore best-effort by switching into Select none
                        self.single_page_cursor_context =
                            crate::core::view_mode::SinglePageCursorContext::MainContent;
                        self.editor_mode = EditorMode::Select {
                            selected_block: None,
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        Some(scroll_top)
                    }
                }
            }
            crate::core::view_state::ViewTarget::JournalStream => {
                if let Some(journal_state) = &state.journal_stream_state {
                    self.view_mode = crate::core::view_mode::ViewMode::JournalStream {
                        anchor_date: journal_state.anchor_date,
                        loaded_range: journal_state.loaded_range.clone(),
                    };
                    self.stream_cursor_context = journal_state.stream_cursor_context.clone();
                }
                if let crate::core::view_mode::StreamCursorContext::Backlinks { host_page_key } =
                    self.stream_cursor_context.clone()
                {
                    let valid_backlink = match &state.editor_mode {
                        EditorMode::Select {
                            selected_block: Some(sel),
                            ..
                        } => self.is_backlink_subtree_block_for_page(&host_page_key, *sel),
                        _ => false,
                    };
                    if !valid_backlink {
                        self.stream_cursor_context =
                            crate::core::view_mode::StreamCursorContext::MainContent;
                        let keep_edit = matches!(
                            &state.editor_mode,
                            EditorMode::Edit { cursor, .. }
                                if self
                                    .document
                                    .find_page_of_block(&cursor.block_id)
                                    .is_some_and(|page| page.key.is_journal())
                        );
                        if !keep_edit {
                            self.editor_mode = EditorMode::Select {
                                selected_block: None,
                                multi_block_selection: None,
                                table_row_selection: None,
                            };
                            return Some(scroll_top);
                        }
                    }
                }

                // JournalStream default is Edit at first block of Today's journal
                match state.editor_mode.clone() {
                    EditorMode::Edit { mut cursor, .. }
                        if self.document.get_block(&cursor.block_id).is_some() =>
                    {
                        if let Some(block) = self.document.get_block(&cursor.block_id) {
                            cursor.byte_offset =
                                stored_cursor_offset(&block.text, cursor.byte_offset);
                        }
                        // Restore preferred_visual_x
                        cursor.preferred_visual_x = preferred_visual_x;
                        self.editor_mode = EditorMode::Edit {
                            cursor,
                            char_selection: None,
                        };
                        return Some(scroll_top);
                    }
                    EditorMode::Select {
                        selected_block: Some(sel),
                        ..
                    } if self.document.get_block(&sel).is_some() => {
                        self.editor_mode = EditorMode::Select {
                            selected_block: Some(sel),
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        return Some(scroll_top);
                    }
                    _ => {}
                }

                // Fallback: first block of the stored anchor day if present,
                // otherwise today's journal first block.
                let preferred_day = state
                    .journal_stream_state
                    .as_ref()
                    .map(|journal| journal.anchor_date)
                    .unwrap_or_else(|| self.today_date());
                // Inline ensure_journal_page behavior (ensure page exists and has name/display)
                {
                    use crate::core::config::AppConfig;
                    use crate::core::journal::{
                        format_journal_display_name, format_journal_filename,
                    };
                    let page_name = format_journal_filename(preferred_day);
                    let page_key = crate::core::document::PageKey::from_name(&page_name);
                    let config = AppConfig::default();
                    let display_name = format_journal_display_name(
                        preferred_day,
                        &config.persistence.journal_title_template,
                    );
                    let _ = self
                        .document
                        .get_or_create_page_with_key(page_key.clone(), display_name);
                    if let Some(page) = self.document.get_page(&page_key)
                        && !page.root_blocks.is_empty()
                    {
                        let b = page.root_blocks[0];
                        let mut cursor = Cursor::new(b, 0);
                        // Restore preferred_visual_x even in fallback
                        cursor.preferred_visual_x = preferred_visual_x;
                        self.editor_mode = EditorMode::Edit {
                            cursor,
                            char_selection: None,
                        };
                        return Some(scroll_top);
                    }
                }

                // Ultimate fallback: select none
                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position = None;
                Some(scroll_top)
            }
            crate::core::view_state::ViewTarget::TasksOverview => {
                let available_tasks = self.collect_tasks_overview_projection();
                let task_ids: Vec<_> = available_tasks
                    .iter()
                    .filter_map(crate::core::view_mode::TasksOverviewProjectionRow::source_block_id)
                    .collect();
                let first_task = task_ids.first().copied();
                let preferred = state
                    .editor_mode
                    .selected_block()
                    .filter(|candidate| task_ids.contains(candidate));
                let positioned = state
                    .tasks_overview_task_position
                    .and_then(|position| task_ids.get(position).copied())
                    .or_else(|| {
                        if state.tasks_overview_task_position.is_some() {
                            task_ids.last().copied()
                        } else {
                            None
                        }
                    });
                // TasksOverview never restores Edit mode; force Select mode on entry.
                self.editor_mode = EditorMode::Select {
                    selected_block: preferred.or(positioned).or(first_task),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position = None;
                Some(scroll_top)
            }
            crate::core::view_state::ViewTarget::NamespaceTarget(_)
            | crate::core::view_state::ViewTarget::TagTarget(_) => {
                // Namespace/tag target views are virtual and read-only; always restore
                // into Select mode without block selection.
                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position = None;
                let link_index = self.link_index.borrow();
                let row_count = crate::core::view_mode::collect_namespace_tag_rows(
                    &self.view_mode,
                    &self.document,
                    &link_index,
                    self.backlinks_sort_order,
                )
                .len();
                self.namespace_tag_row_position =
                    crate::core::view_mode::remap_namespace_tag_row_position(
                        row_count,
                        state.namespace_tag_row_position,
                    );
                Some(scroll_top)
            }
            crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key) => {
                let link_index = self.link_index.borrow();
                let row_count =
                    crate::core::view_mode::collect_property_key_rows(&link_index, property_key)
                        .len();
                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position =
                    crate::core::view_mode::remap_property_browse_row_position(
                        row_count,
                        state.property_browse_row_position,
                    );
                Some(scroll_top)
            }
            crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let link_index = self.link_index.borrow();
                let row_count = crate::core::view_mode::collect_property_value_rows(
                    &self.document,
                    &link_index,
                    property_key,
                    property_value,
                )
                .len();
                self.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                self.property_browse_row_position =
                    crate::core::view_mode::remap_property_browse_row_position(
                        row_count,
                        state.property_browse_row_position,
                    );
                Some(scroll_top)
            }
            // BlockExcerpt is transient and never persisted, so it should never appear in
            // the view state store. Return None to fall back to the default startup mode.
            crate::core::view_state::ViewTarget::BlockExcerpt { .. } => None,
        }
    }
}
