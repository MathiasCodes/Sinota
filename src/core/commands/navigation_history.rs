// Navigation history commands (Initiative 36)
//
// Responsibilities:
// - Execute NavigateBack and NavigateForward commands
// - Restore ViewTarget and ViewState from history
// - Return restored scroll_top for UI integration
//
// Primary spec: spec/67-navigation-history.md

use super::executor::CommandExecutor;
use super::offset_validity::restore_stored_cursor;
use super::types::{CommandResult, Invalidation, InvalidationSet};
use crate::core::navigation_history::HistoryEntry;
use crate::core::view_mode::TasksOverviewProjectionRow;
use crate::core::view_state::ViewTarget;

impl CommandExecutor {
    /// Navigate back to previous view target
    ///
    /// Behavior:
    /// 1. Save current view state
    /// 2. Push current state to forward stack
    /// 3. Pop most recent entry from back stack
    /// 4. Restore ViewTarget and ViewState from popped entry
    /// 5. Return restored scroll_top for UI integration
    ///
    /// Edge case: If back stack is empty, command fails
    pub(super) fn execute_navigate_back(&mut self) -> CommandResult {
        // Check if we can go back
        if !self.navigation_history.can_go_back() {
            // No history to navigate back to - fail
            return CommandResult::failure();
        }

        // Save current view state
        let current_target = self.current_view_target();
        let current_state = self.save_view_state_for_history();
        let current_entry = HistoryEntry::new(current_target, current_state);

        // Navigate back in history
        let previous_entry = match self.navigation_history.navigate_back(current_entry) {
            Some(entry) => entry,
            None => {
                // Should not happen since we checked can_go_back(), but handle gracefully
                return CommandResult::success(InvalidationSet::new());
            }
        };

        // Restore the previous view target and state
        self.restore_from_history_entry(&previous_entry);

        // Return success with restored scroll_top and viewport invalidation
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success_with_scroll(invalidations, previous_entry.state.scroll_top)
    }

    /// Navigate forward to next view target (after navigating back)
    ///
    /// Behavior:
    /// 1. Save current view state
    /// 2. Push current state to back stack
    /// 3. Pop most recent entry from forward stack
    /// 4. Restore ViewTarget and ViewState from popped entry
    /// 5. Return restored scroll_top for UI integration
    ///
    /// Edge case: If forward stack is empty, command fails
    pub(super) fn execute_navigate_forward(&mut self) -> CommandResult {
        // Check if we can go forward
        if !self.navigation_history.can_go_forward() {
            // No forward history - fail
            return CommandResult::failure();
        }

        // Save current view state
        let current_target = self.current_view_target();
        let current_state = self.save_view_state_for_history();
        let current_entry = HistoryEntry::new(current_target, current_state);

        // Navigate forward in history
        let next_entry = match self.navigation_history.navigate_forward(current_entry) {
            Some(entry) => entry,
            None => {
                // Should not happen since we checked can_go_forward(), but handle gracefully
                return CommandResult::success(InvalidationSet::new());
            }
        };

        // Restore the next view target and state
        self.restore_from_history_entry(&next_entry);

        // Return success with restored scroll_top and viewport invalidation
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success_with_scroll(invalidations, next_entry.state.scroll_top)
    }

    /// Restore the previous back-history target without leaving the current
    /// target in forward history.
    pub(super) fn restore_previous_history_target_without_current(
        &mut self,
        current_page_key: &crate::core::document::PageKey,
    ) -> Option<usize> {
        if !self.navigation_history.can_go_back() {
            return None;
        }

        let current_target = self.current_view_target();
        let current_state = self.save_view_state_for_history();
        let current_entry = HistoryEntry::new(current_target, current_state);
        let previous_entry = self.navigation_history.navigate_back(current_entry)?;

        // The moved-away current page must not become a forward-history target.
        self.navigation_history
            .remove_single_page_target(current_page_key);

        self.restore_from_history_entry(&previous_entry);
        Some(previous_entry.state.scroll_top)
    }

    /// Helper: Save current view state for history (without storing in view_state_store)
    ///
    /// This retrieves the ViewState from view_state_store (which was saved by main.rs before command execution).
    /// If no state is stored, creates a new ViewState with scroll_top=0.
    pub(super) fn save_view_state_for_history(&self) -> crate::core::view_state::ViewState {
        let current_target = self.current_view_target();

        // Try to get the stored state (saved by main.rs before command execution)
        // Use get() instead of remove() to keep the state in the store for later use
        let mut state = if let Some(state) = self.view_state_store.get(&current_target) {
            state.clone()
        } else {
            // Fallback: create new state with current editor mode and scroll_top=0
            let preferred_visual_x = self.editor_mode.cursor().and_then(|c| c.preferred_visual_x);
            let tasks_overview_task_position =
                if matches!(current_target, ViewTarget::TasksOverview) {
                    let rows = self.collect_tasks_overview_projection();
                    rows.iter()
                        .filter_map(TasksOverviewProjectionRow::source_block_id)
                        .position(|block_id| Some(block_id) == self.editor_mode.selected_block())
                } else {
                    None
                };
            let property_browse_row_position = match &current_target {
                ViewTarget::PropertyKeyTarget(property_key) => {
                    let link_index = self.link_index.borrow();
                    let row_count = crate::core::view_mode::collect_property_key_rows(
                        &link_index,
                        property_key,
                    )
                    .len();
                    crate::core::view_mode::remap_property_browse_row_position(
                        row_count,
                        self.property_browse_row_position,
                    )
                }
                ViewTarget::PropertyValueTarget {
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
            crate::core::view_state::ViewState::new(self.editor_mode.clone(), 0, preferred_visual_x)
                .with_tasks_overview_task_position(tasks_overview_task_position)
                .with_property_browse_row_position(property_browse_row_position)
                .with_namespace_tag_row_position(None)
                .with_journal_stream_state(journal_stream_state)
        };

        // The legacy store is keyed by target, but JournalStream can occupy
        // both pane slots. Its mutable state must always come from the pane
        // currently projected into these runtime fields.
        state.editor_mode = self.editor_mode.clone();
        state.preferred_visual_x = self
            .editor_mode
            .cursor()
            .and_then(|cursor| cursor.preferred_visual_x);
        state.journal_stream_state = match &self.view_mode {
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
        state.single_page_cursor_context = self.single_page_cursor_context;
        state.namespace_tag_row_position = if matches!(
            current_target,
            ViewTarget::NamespaceTarget(_) | ViewTarget::TagTarget(_)
        ) {
            let link_index = self.link_index.borrow();
            crate::core::view_mode::remap_namespace_tag_row_position(
                crate::core::view_mode::collect_namespace_tag_rows(
                    &self.view_mode,
                    &self.document,
                    &link_index,
                    self.backlinks_sort_order,
                )
                .len(),
                self.namespace_tag_row_position,
            )
        } else {
            None
        };

        // Source revelation belongs to the active pane, rather than the shared
        // per-target view-state store. Keep it when this pane is navigated away
        // from so a history restore can reveal the original source again.
        state.source_reveal_block = self
            .pane_state
            .pane(self.pane_state.active_pane())
            .filter(|pane| pane.target == current_target)
            .and_then(|pane| pane.state.source_reveal_block);
        state
    }

    /// Helper: Push current view state to navigation history
    ///
    /// This should be called by navigation commands before switching to a new view target.
    /// It retrieves the current ViewState from view_state_store and pushes it to history.
    pub(super) fn push_to_navigation_history(&mut self) {
        let current_target = self.current_view_target();
        let current_state = self.save_view_state_for_history();
        let entry = HistoryEntry::new(current_target, current_state);
        self.navigation_history.push(entry);
    }

    /// Helper: Restore view target and state from a history entry
    pub(super) fn restore_from_history_entry(&mut self, entry: &HistoryEntry) {
        use crate::core::view_mode::ViewMode;

        // History can outlive an external document replacement. Normalize the
        // copied entry at the restore boundary as a final guard so a stale
        // cursor, selection, visual selection, or source reveal never returns.
        let mut normalized_entry = entry.clone();
        crate::core::view_state::normalize_view_state_references(
            &mut normalized_entry.state,
            &normalized_entry.target,
            &self.document,
            &self.link_index.borrow(),
        );
        let entry = &normalized_entry;
        self.namespace_tag_row_position = None;

        // Install the entry in the active slot before command completion syncs
        // runtime state back into it. In particular, source revelation is
        // pane-local state and must not be discarded while the restored target
        // is briefly different from the pane's previous target.
        let pane = crate::core::view_state::PaneViewState {
            target: entry.target.clone(),
            state: entry.state.clone(),
            navigation_history: self.navigation_history.clone(),
        };
        let active_pane = self.pane_state.active_pane();
        let pane_was_set = self.pane_state.set_pane(active_pane, pane);
        debug_assert!(pane_was_set);

        // Restore view target (ViewMode)
        match &entry.target {
            ViewTarget::SinglePage(page_key) => {
                self.view_mode = ViewMode::single_page(page_key.clone());
                self.single_page_cursor_context = entry.state.single_page_cursor_context;
                self.property_browse_row_position = None;
            }
            ViewTarget::JournalStream => {
                self.property_browse_row_position = None;
                if let Some(journal_state) = &entry.state.journal_stream_state {
                    self.view_mode = ViewMode::JournalStream {
                        anchor_date: journal_state.anchor_date,
                        loaded_range: journal_state.loaded_range.clone(),
                    };
                    self.stream_cursor_context = journal_state.stream_cursor_context.clone();
                } else {
                    // Backward-compatible fallback for older/missing stored state.
                    let utc_now = (self.now_fn)();
                    let local = utc_now.with_timezone(&self.journal_tz);
                    let today = local.date_naive();

                    use crate::core::view_mode::{DateRange, find_recent_journal_files};
                    let recent_files = find_recent_journal_files(&self.document, today, today, 6);
                    let loaded_range = if recent_files.is_empty() {
                        DateRange::single(today)
                    } else {
                        let oldest = recent_files.last().unwrap();
                        DateRange::new(*oldest, today)
                    };

                    self.view_mode = ViewMode::JournalStream {
                        anchor_date: today,
                        loaded_range,
                    };
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
            }
            ViewTarget::TasksOverview => {
                self.view_mode = ViewMode::tasks_overview(self.tasks_config.page_title.clone());
                self.property_browse_row_position = None;
            }
            ViewTarget::NamespaceTarget(namespace_key) => {
                self.view_mode = ViewMode::namespace_target(namespace_key.clone());
                self.property_browse_row_position = None;
            }
            ViewTarget::TagTarget(tag_key) => {
                self.view_mode = ViewMode::tag_target(tag_key.clone());
                self.property_browse_row_position = None;
            }
            ViewTarget::PropertyKeyTarget(property_key) => {
                self.view_mode = ViewMode::property_key_target(property_key.clone());
            }
            ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                self.view_mode =
                    ViewMode::property_value_target(property_key.clone(), property_value.clone());
            }
            ViewTarget::BlockExcerpt { source_page, .. } => {
                // BlockExcerpt is transient — restore to source page instead.
                self.view_mode = ViewMode::single_page(source_page.clone());
                // The stored context may be the backlinks section the excerpt
                // was opened from; the source page shows its main content.
                self.single_page_cursor_context =
                    crate::core::view_mode::SinglePageCursorContext::MainContent;
                self.property_browse_row_position = None;
            }
        }

        // Restore editor mode and cursor position from ViewState.
        // TasksOverview is always Select mode by spec.
        if matches!(
            entry.target,
            ViewTarget::TasksOverview | ViewTarget::NamespaceTarget(_) | ViewTarget::TagTarget(_)
        ) {
            if matches!(
                entry.target,
                ViewTarget::NamespaceTarget(_) | ViewTarget::TagTarget(_)
            ) {
                self.editor_mode = crate::core::commands::EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                let link_index = self.link_index.borrow();
                self.namespace_tag_row_position =
                    crate::core::view_mode::remap_namespace_tag_row_position(
                        crate::core::view_mode::collect_namespace_tag_rows(
                            &self.view_mode,
                            &self.document,
                            &link_index,
                            self.backlinks_sort_order,
                        )
                        .len(),
                        entry.state.namespace_tag_row_position,
                    );
                return;
            }
            let available_tasks = self.collect_tasks_overview_projection();
            let task_ids: Vec<_> = available_tasks
                .iter()
                .filter_map(TasksOverviewProjectionRow::source_block_id)
                .collect();
            let first_task = task_ids.first().copied();
            let preferred = entry
                .state
                .editor_mode
                .selected_block()
                .filter(|candidate| task_ids.contains(candidate));
            let positioned = entry
                .state
                .tasks_overview_task_position
                .and_then(|position| task_ids.get(position).copied())
                .or_else(|| {
                    if entry.state.tasks_overview_task_position.is_some() {
                        task_ids.last().copied()
                    } else {
                        None
                    }
                });
            self.editor_mode = crate::core::commands::EditorMode::Select {
                selected_block: preferred.or(positioned).or(first_task),
                multi_block_selection: None,
                table_row_selection: None,
            };
        } else if let ViewTarget::PropertyKeyTarget(property_key) = &entry.target {
            let link_index = self.link_index.borrow();
            let row_count =
                crate::core::view_mode::collect_property_key_rows(&link_index, property_key).len();
            self.editor_mode = crate::core::commands::EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.property_browse_row_position =
                crate::core::view_mode::remap_property_browse_row_position(
                    row_count,
                    entry.state.property_browse_row_position,
                );
        } else if let ViewTarget::PropertyValueTarget {
            property_key,
            property_value,
        } = &entry.target
        {
            let link_index = self.link_index.borrow();
            let row_count = crate::core::view_mode::collect_property_value_rows(
                &self.document,
                &link_index,
                property_key,
                property_value,
            )
            .len();
            self.editor_mode = crate::core::commands::EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.property_browse_row_position =
                crate::core::view_mode::remap_property_browse_row_position(
                    row_count,
                    entry.state.property_browse_row_position,
                );
        } else {
            self.editor_mode = entry.state.editor_mode.clone();
            restore_stored_cursor(&self.document, &mut self.editor_mode);
            // An excerpt of a journal frontmatter line turns into its day.
            self.leave_hidden_frontmatter();
        }
    }
}
