use crate::core::cursor::Cursor;

use super::super::executor::CommandExecutor;
use super::super::types::{CommandResult, EditorMode, Invalidation, InvalidationSet};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_toggle_journal_stream(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::ModeToggleTimer::new();

        use crate::core::view_mode::{DateRange, ViewMode, find_recent_journal_files};

        // Capture the source mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c). Only used by the exit
        // branch (JournalStream → SinglePage anchor) when no stored
        // ViewState is restored. The enter branch keeps forced Edit per
        // §2.3.1 (b) — Alt+J is the journaling write shortcut.
        let source_mode = self.editor_mode.clone();

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);

        match self.view_mode.clone() {
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => {
                // Note: Current view state is saved by main.rs before command execution (NAV-3)

                // Push current view state to navigation history before switching (NH-3)
                self.push_to_navigation_history();

                // Per spec 11.2: Always determine Today from OS when entering stream
                let today = self.today_date();
                let anchor_date = today;

                // Find the 6 most recent journal files before Today
                let recent_files = find_recent_journal_files(&self.document, today, today, 6);

                // Calculate loaded_range
                // Start = oldest of the 7 entries (or Today if no files exist)
                // End = Today
                let range_start = recent_files.last().copied().unwrap_or(today);
                let loaded_range = DateRange::new(range_start, today);

                // Create page for Today if it doesn't exist
                let today_page_name = crate::core::journal::format_journal_filename(today);
                let today_page_key = crate::core::document::PageKey::from_name(&today_page_name);
                let materialised_today_page = self.document.get_page(&today_page_key).is_none();
                let today_page_key = self.ensure_journal_page(today);

                // Ensure Today has at least one root block
                let materialised_today_root_block = self
                    .document
                    .get_page(&today_page_key)
                    .is_some_and(|page| page.root_blocks.is_empty());
                if materialised_today_root_block {
                    let block_id = self.document.create_block();
                    self.document
                        .add_root_block_to_page(&today_page_key, block_id);
                }

                // Place cursor in first block of Today (will be overridden by restore if stored)
                let today_page = self.document.get_page(&today_page_key).unwrap();
                self.editor_mode = EditorMode::Edit {
                    cursor: Cursor::new(today_page.root_blocks[0], 0),
                    char_selection: None,
                };

                // Switch to JournalStream mode
                self.view_mode = ViewMode::JournalStream {
                    anchor_date,
                    loaded_range,
                };

                // In Split View, JournalStream is shared as a ViewTarget but
                // not as runtime state. Restore only this pane's own saved
                // stream entry; the legacy target-keyed record may belong to
                // the sibling stream. Single-pane restoration remains unchanged.
                let journal_target = crate::core::view_state::ViewTarget::JournalStream;
                let split_view_open = self.pane_state.reference().is_some();
                let pane_saved_state = if split_view_open {
                    let active_pane = self.pane_state.active_pane();
                    self.pane_state.pane(active_pane).and_then(|pane| {
                        pane.navigation_history
                            .most_recent_state_for(&journal_target)
                    })
                } else {
                    None
                };
                let restored_scroll = if let Some(state) = pane_saved_state {
                    self.restore_view_state(&journal_target, state)
                } else if split_view_open {
                    None
                } else {
                    self.restore_view_state_for(&journal_target)
                };

                if split_view_open {
                    let active_pane = self.pane_state.active_pane();
                    let mut pane = self
                        .pane_state
                        .pane(active_pane)
                        .expect("active pane always exists")
                        .clone();
                    pane.target = journal_target;
                    pane.state = crate::core::view_state::ViewState::new(
                        self.editor_mode.clone(),
                        restored_scroll.unwrap_or(0),
                        self.editor_mode
                            .cursor()
                            .and_then(|cursor| cursor.preferred_visual_x),
                    )
                    .with_journal_stream_state(Some(
                        crate::core::view_state::JournalStreamViewState {
                            anchor_date: match self.view_mode {
                                ViewMode::JournalStream { anchor_date, .. } => anchor_date,
                                _ => unreachable!(
                                    "entering Journal Stream sets the stream view mode"
                                ),
                            },
                            loaded_range: match &self.view_mode {
                                ViewMode::JournalStream { loaded_range, .. } => {
                                    loaded_range.clone()
                                }
                                _ => unreachable!(
                                    "entering Journal Stream sets the stream view mode"
                                ),
                            },
                            stream_cursor_context: self.stream_cursor_context.clone(),
                        },
                    ));
                    let pane_was_set = self.pane_state.set_pane(active_pane, pane);
                    debug_assert!(pane_was_set);
                }

                // Without a restored stream state the stream starts at the
                // top; the previous view's offset must not carry over
                // (spec/40-rendering-pipeline.md §3.3, per-view scroll_top).
                CommandResult::success_with_scroll(invalidations, restored_scroll.unwrap_or(0))
                    .with_shared_document_mutation(
                        materialised_today_page || materialised_today_root_block,
                    )
            }
            ViewMode::JournalStream { anchor_date, .. } => {
                // Note: Current view state is saved by main.rs before command execution (NAV-3)

                // Push current view state to navigation history before switching (NH-3)
                self.push_to_navigation_history();

                // Switch back to SinglePage for the anchor date
                let anchor = anchor_date;
                let anchor_page_name = crate::core::journal::format_journal_filename(anchor);
                let anchor_page_key = crate::core::document::PageKey::from_name(&anchor_page_name);
                let materialised_anchor_page = self.document.get_page(&anchor_page_key).is_none();
                let page_key = self.ensure_journal_page(anchor);

                self.view_mode = ViewMode::SinglePage(page_key.clone());

                // Try to restore a stored SinglePage state for the anchor page
                let restored_scroll = self.restore_view_state_for(
                    &crate::core::view_state::ViewTarget::SinglePage(page_key.clone()),
                );

                // If nothing restored, carry over the source mode onto the
                // anchor page's first block per spec §2.3.1 (c).
                if restored_scroll.is_none() {
                    let page = self.document.get_page(&page_key).unwrap();
                    if !page.root_blocks.is_empty() {
                        self.editor_mode = source_mode.carry_over_to(page.root_blocks[0]);
                    }
                }

                // Without stored state the page starts at the top; the
                // stream's offset must not carry over (spec/40 §3.3).
                CommandResult::success_with_scroll(invalidations, restored_scroll.unwrap_or(0))
                    .with_shared_document_mutation(materialised_anchor_page)
            }
        }
    }
}
