use super::executor::CommandExecutor;
use super::types::{
    BoundaryDirection, Command, CommandResult, EditorMode, Invalidation, InvalidationSet,
};
use crate::core::navigation_history::HistoryEntry;
use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};

enum SelectedSourceReferenceTarget {
    Source {
        page_key: crate::core::document::PageKey,
        block_id: Option<crate::core::document::BlockId>,
    },
    Target(ViewTarget),
}

impl CommandExecutor {
    pub(super) fn sync_active_pane_from_runtime(&mut self) {
        let pane_id = self.pane_state.active_pane();
        let target = self.current_view_target();
        let pane_state = self
            .pane_state
            .pane(pane_id)
            .filter(|pane| pane.target == target)
            .map(|pane| pane.state.clone());
        let mut state = self.save_view_state_for_history();
        if let Some(pane_state) = pane_state {
            // JournalStream is a shared target key, but the active slot owns
            // its scroll position. Do not pull a sibling stream's scroll from
            // the legacy target-keyed view-state store during synchronization.
            state.scroll_top = pane_state.scroll_top;
            state.source_reveal_block = pane_state.source_reveal_block;
        }
        let pane = PaneViewState {
            target,
            state,
            navigation_history: self.navigation_history.clone(),
        };
        let pane_was_set = self.pane_state.set_pane(pane_id, pane);
        debug_assert!(pane_was_set);
    }

    pub(crate) fn reconcile_panes_after_external_document_change(&mut self) -> bool {
        self.sync_active_pane_from_runtime();
        let changed = {
            let link_index = self.link_index.borrow();
            self.pane_state
                .reconcile_after_external_document_change(&self.document, &link_index)
        };
        if changed {
            let active_state = &self
                .pane_state
                .pane(self.pane_state.active_pane())
                .expect("active pane always exists")
                .state;
            self.editor_mode = active_state.editor_mode.clone();
            self.single_page_cursor_context = active_state.single_page_cursor_context;
        }
        changed
    }

    pub(super) fn execute_open_current_target_in_reference_pane(&mut self) -> CommandResult {
        self.replace_reference_pane(
            self.current_view_target(),
            self.save_view_state_for_history(),
        )
    }

    pub(super) fn execute_open_in_reference_pane(&mut self, target: ViewTarget) -> CommandResult {
        self.replace_reference_pane(
            target,
            ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            ),
        )
    }

    /// Resolve a selected virtual/source row, then install its ordinary target
    /// through the shared SVR-5 reference-pane replacement path.
    pub(super) fn execute_open_selected_source_in_reference_pane(&mut self) -> CommandResult {
        match self.selected_source_reference_target() {
            Some(SelectedSourceReferenceTarget::Source { page_key, block_id }) => {
                self.open_source_in_reference_pane(page_key, block_id)
            }
            Some(SelectedSourceReferenceTarget::Target(target)) => {
                self.execute_open_in_reference_pane(target)
            }
            None if matches!(
                self.view_mode,
                crate::core::view_mode::ViewMode::NamespaceTarget { .. }
                    | crate::core::view_mode::ViewMode::TagTarget { .. }
            ) =>
            {
                CommandResult::success(InvalidationSet::new())
            }
            None => CommandResult::failure(),
        }
    }

    /// Read-only capability predicate shared with Command List availability.
    pub(crate) fn has_pane_capable_selected_source(&self) -> bool {
        self.selected_source_reference_target().is_some()
    }

    fn selected_source_reference_target(&self) -> Option<SelectedSourceReferenceTarget> {
        if let Some((page_key, block_id)) = self.selected_query_result_source() {
            return Some(SelectedSourceReferenceTarget::Source { page_key, block_id });
        }

        if let Some((page_key, block_id)) = self.selected_tasks_overview_source() {
            return Some(SelectedSourceReferenceTarget::Source {
                page_key,
                block_id: Some(block_id),
            });
        }

        if let Some((page_key, block_id)) =
            self.selected_legacy_backlink_source_in_rendered_context()
        {
            return Some(SelectedSourceReferenceTarget::Source {
                page_key,
                block_id: Some(block_id),
            });
        }

        let selected_property_row = {
            let link_index = self.link_index.borrow();
            self.view_mode.selected_property_browse_row_identity(
                self.property_browse_row_position,
                &self.document,
                &link_index,
            )
        };
        if let Some(identity) = selected_property_row {
            if let Some((property_key, property_value)) = identity.property_value_target() {
                return Some(SelectedSourceReferenceTarget::Target(
                    ViewTarget::PropertyValueTarget {
                        property_key: property_key.to_string(),
                        property_value: property_value.to_string(),
                    },
                ));
            }
            if let Some(page_key) = identity.source_page_key() {
                return Some(SelectedSourceReferenceTarget::Source {
                    page_key: page_key.clone(),
                    block_id: None,
                });
            }
        }

        let selected_namespace_tag_row = {
            let link_index = self.link_index.borrow();
            self.view_mode.selected_namespace_tag_row_identity(
                self.namespace_tag_row_position,
                &self.document,
                &link_index,
                self.backlinks_sort_order,
            )
        };
        if let Some(identity) = selected_namespace_tag_row {
            if let Some(page_key) = identity.namespace_page_key() {
                return Some(SelectedSourceReferenceTarget::Source {
                    page_key: page_key.clone(),
                    block_id: None,
                });
            }
            if let Some((page_key, block_id)) = identity.tag_source() {
                return Some(SelectedSourceReferenceTarget::Source {
                    page_key: page_key.clone(),
                    block_id: Some(block_id),
                });
            }
        }

        match &self.view_mode {
            crate::core::view_mode::ViewMode::BlockExcerpt { .. } => Some(
                SelectedSourceReferenceTarget::Target(self.current_view_target()),
            ),
            _ => None,
        }
    }

    pub(super) fn open_source_in_reference_pane(
        &mut self,
        page_key: crate::core::document::PageKey,
        block_id: Option<crate::core::document::BlockId>,
    ) -> CommandResult {
        if let Some(block_id) = block_id
            && self
                .document
                .find_page_of_block(&block_id)
                .map(|page| &page.key)
                != Some(&page_key)
        {
            return CommandResult::failure();
        }
        let editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        if page_key.is_journal() {
            let Some(anchor_date) = crate::core::view_mode::parse_journal_date(page_key.as_str())
            else {
                return CommandResult::failure();
            };
            return self.replace_reference_pane(
                ViewTarget::JournalStream,
                ViewState::new(editor_mode, 0, None)
                    .with_journal_stream_state(Some(
                        crate::core::view_state::JournalStreamViewState {
                            anchor_date,
                            loaded_range: crate::core::view_mode::DateRange::single(anchor_date),
                            stream_cursor_context:
                                crate::core::view_mode::StreamCursorContext::MainContent,
                        },
                    ))
                    .with_source_reveal_block(block_id),
            );
        }
        self.replace_reference_pane(
            ViewTarget::SinglePage(page_key),
            ViewState::new(editor_mode, 0, None).with_source_reveal_block(block_id),
        )
    }

    pub(super) fn replace_reference_pane(
        &mut self,
        target: ViewTarget,
        state: ViewState,
    ) -> CommandResult {
        let target_pane_id = match self.pane_state.reference() {
            Some(_) => match self.pane_state.active_pane() {
                PaneId::Primary => PaneId::Reference,
                PaneId::Reference => PaneId::Primary,
            },
            None => PaneId::Reference,
        };
        let mut target_pane = self
            .pane_state
            .pane(target_pane_id)
            .cloned()
            .unwrap_or_else(|| PaneViewState::new(target.clone(), state.clone()));

        if target_pane.target != target {
            target_pane.navigation_history.push(HistoryEntry::new(
                target_pane.target.clone(),
                target_pane.state.clone(),
            ));
        }
        target_pane.target = target;
        target_pane.state = state;

        if self.pane_state.reference().is_some() {
            let pane_was_set = self.pane_state.set_pane(target_pane_id, target_pane);
            debug_assert!(pane_was_set);
        } else {
            self.pane_state.set_reference(target_pane);
        }
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    pub(super) fn inactive_pane(&self) -> Option<&PaneViewState> {
        let inactive = match self.pane_state.active_pane() {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        self.pane_state.pane(inactive)
    }

    pub(super) fn execute_close_reference_pane(&mut self) -> CommandResult {
        if self.pane_state.reference().is_none() {
            return CommandResult::failure();
        }
        let active = self
            .pane_state
            .pane(self.pane_state.active_pane())
            .cloned()
            .expect("active pane always exists");

        self.pane_state.set_pane(PaneId::Primary, active);
        self.pane_state.clear_reference();
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    pub(super) fn execute_focus_other_pane(&mut self) -> CommandResult {
        let next_pane = match self.pane_state.active_pane() {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        let Some(next) = self.pane_state.pane(next_pane).cloned() else {
            return CommandResult::failure();
        };

        if !self.pane_state.set_active_pane(next_pane) {
            return CommandResult::failure();
        }
        let restored_scroll_top = next.state.scroll_top;
        self.navigation_history = next.navigation_history;
        self.restore_from_history_entry(&HistoryEntry::new(next.target, next.state));

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success_with_scroll(invalidations, restored_scroll_top)
    }

    /// Scroll the inactive pane while preserving the active pane's target and input state.
    pub(super) fn execute_scroll_reference_pane(&mut self, delta: i32) -> CommandResult {
        let reference_pane = match self.pane_state.active_pane() {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        let Some(mut pane) = self.pane_state.pane(reference_pane).cloned() else {
            return CommandResult::failure();
        };
        pane.state.scroll_top = if delta < 0 {
            pane.state
                .scroll_top
                .saturating_sub(delta.unsigned_abs() as usize)
        } else {
            pane.state.scroll_top.saturating_add(delta as usize)
        };
        let pane_was_set = self.pane_state.set_pane(reference_pane, pane);
        debug_assert!(pane_was_set);

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }

    /// Apply viewport-triggered Journal Stream loading to an inactive pane.
    ///
    /// The legacy executor fields always represent the active pane, so this
    /// deliberately projects only the inactive pane while deciding and applying
    /// its extension. The active target, cursor, selection, and stream state
    /// remain untouched.
    pub(crate) fn extend_inactive_stream_for_viewport(
        &mut self,
        scroll_offset: usize,
        viewport_height: usize,
        total_rows: usize,
        boundary: BoundaryDirection,
    ) -> CommandResult {
        let pane_id = match self.pane_state.active_pane() {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        let Some(mut pane) = self.pane_state.pane(pane_id).cloned() else {
            return CommandResult::failure();
        };

        let previous_view_mode = self.view_mode.clone();
        let previous_editor_mode = self.editor_mode.clone();
        let previous_property_position = self.property_browse_row_position;
        let previous_stream_context = self.stream_cursor_context.clone();

        let pane_state = pane.state.clone();
        let result = self.with_render_pane_state(&pane.target, &pane_state, |executor| {
            let result = executor
                .check_stream_extension_for_viewport(
                    scroll_offset,
                    viewport_height,
                    total_rows,
                    Some(boundary),
                )
                .map(|command| match command {
                    Command::ExtendStreamUpward => executor.execute_extend_stream_upward(),
                    Command::ExtendStreamDownward => executor.execute_extend_stream_downward(),
                    _ => unreachable!("viewport extension only returns stream extension commands"),
                })
                .unwrap_or_else(|| CommandResult::success(InvalidationSet::new()));
            pane.state = executor.save_view_state_for_history();
            result
        });

        // `with_render_pane_state` restores these fields, but keep this explicit
        // guard adjacent to the pane write so future projection changes cannot
        // leak inactive input state into the active pane.
        debug_assert_eq!(self.view_mode, previous_view_mode);
        debug_assert_eq!(self.editor_mode, previous_editor_mode);
        debug_assert_eq!(
            self.property_browse_row_position,
            previous_property_position
        );
        debug_assert_eq!(self.stream_cursor_context, previous_stream_context);
        let pane_was_set = self.pane_state.set_pane(pane_id, pane);
        debug_assert!(pane_was_set);
        result
    }
}
