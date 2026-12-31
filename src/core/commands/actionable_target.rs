use super::{CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey, PageOrigin};
use crate::core::format::{LinkTarget, detect_link_at_cursor};
use crate::core::journal::{format_journal_filename, parse_journal_link_target};
use crate::core::page_query::{
    PageCandidateOrigin, PageMatchSource, PageMatchTier, PageQueryMatch, PageQueryOptions,
    format_ambiguity_opening_warning, resolve_page_query_with_index, should_warn_on_ambiguity,
};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{ViewState, ViewTarget};

#[derive(Debug, Clone)]
pub(crate) enum ActionableTargetOutcome {
    NoTarget,
    ExistingPage {
        query: String,
        selected_match: PageQueryMatch,
    },
    AmbiguousPage {
        query: String,
        selected_match: PageQueryMatch,
    },
    MissingPage {
        query: String,
        create_origin: PageOrigin,
    },
    ExistingBlock {
        block_id: BlockId,
        page_key: PageKey,
    },
    MissingBlock {
        block_id: BlockId,
    },
    PropertyValueTarget {
        property_key: String,
        property_value: String,
    },
    External {
        url: String,
    },
    Video {
        url: String,
    },
}

impl ActionableTargetOutcome {
    fn is_external(&self) -> bool {
        matches!(self, Self::External { .. } | Self::Video { .. })
    }
}

impl CommandExecutor {
    /// Resolve an Edit-mode cursor target or a migrated selected source-backed row.
    pub(crate) fn resolve_actionable_target(&self) -> ActionableTargetOutcome {
        let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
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
                    let page = self
                        .document
                        .get_page(page_key)
                        .expect("selected namespace page was validated");
                    return ActionableTargetOutcome::ExistingPage {
                        query: page_key.as_str().to_string(),
                        selected_match: PageQueryMatch {
                            page_key: page_key.clone(),
                            display_name: page.display_name.clone(),
                            tier: PageMatchTier::Exact,
                            source: PageMatchSource::Name,
                            origin: PageCandidateOrigin::Existing,
                        },
                    };
                }
                if let Some((page_key, block_id)) = identity.tag_source() {
                    return ActionableTargetOutcome::ExistingBlock {
                        block_id,
                        page_key: page_key.clone(),
                    };
                }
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
                    return ActionableTargetOutcome::PropertyValueTarget {
                        property_key: property_key.to_string(),
                        property_value: property_value.to_string(),
                    };
                }
                if let Some(page_key) = identity.source_page_key() {
                    let page = self
                        .document
                        .get_page(page_key)
                        .expect("selected property source page was validated");
                    return ActionableTargetOutcome::ExistingPage {
                        query: page_key.as_str().to_string(),
                        selected_match: PageQueryMatch {
                            page_key: page_key.clone(),
                            display_name: page.display_name.clone(),
                            tier: PageMatchTier::Exact,
                            source: PageMatchSource::Name,
                            origin: PageCandidateOrigin::Existing,
                        },
                    };
                }
            }
            if let Some((page_key, block_id)) = self.selected_query_result_source() {
                return match block_id {
                    Some(block_id)
                        if self
                            .document
                            .find_page_of_block(&block_id)
                            .is_some_and(|page| page.key == page_key) =>
                    {
                        ActionableTargetOutcome::ExistingBlock { block_id, page_key }
                    }
                    None => self
                        .document
                        .get_page(&page_key)
                        .map(|page| ActionableTargetOutcome::ExistingPage {
                            query: page_key.as_str().to_string(),
                            selected_match: PageQueryMatch {
                                page_key,
                                display_name: page.display_name.clone(),
                                tier: PageMatchTier::Exact,
                                source: PageMatchSource::Name,
                                origin: PageCandidateOrigin::Existing,
                            },
                        })
                        .unwrap_or(ActionableTargetOutcome::NoTarget),
                    Some(_) => ActionableTargetOutcome::NoTarget,
                };
            }
            return self
                .selected_tasks_overview_source()
                .or_else(|| self.selected_backlink_source_in_rendered_context())
                .map(
                    |(page_key, block_id)| ActionableTargetOutcome::ExistingBlock {
                        block_id,
                        page_key,
                    },
                )
                .unwrap_or(ActionableTargetOutcome::NoTarget);
        };
        let Some(block) = self.document.get_block(&cursor.block_id) else {
            return ActionableTargetOutcome::NoTarget;
        };
        let Some(target) = detect_link_at_cursor(
            &block.text.to_string(),
            cursor.byte_offset,
            &self.link_schemes,
        ) else {
            return ActionableTargetOutcome::NoTarget;
        };

        self.resolve_link_target(target, cursor.block_id)
    }

    pub(super) fn resolve_link_target(
        &self,
        target: LinkTarget,
        source_block_id: BlockId,
    ) -> ActionableTargetOutcome {
        match target {
            LinkTarget::PageLink(query) => {
                let source_mount =
                    self.document
                        .find_page_of_block(&source_block_id)
                        .and_then(|page| match &page.origin {
                            PageOrigin::Mounted { mount_alias, .. } => Some(mount_alias.clone()),
                            _ => None,
                        });
                // A date means the journal day, as in the link index. No other
                // page is looked up by its text.
                if let Some(date) = parse_journal_link_target(query.trim()) {
                    let query = format_journal_filename(date);
                    let page_key = PageKey::from_name(&query);
                    if let Some(page) = self.document.get_page(&page_key) {
                        return ActionableTargetOutcome::ExistingPage {
                            query,
                            selected_match: PageQueryMatch {
                                page_key,
                                display_name: page.display_name.clone(),
                                tier: PageMatchTier::Exact,
                                source: PageMatchSource::Name,
                                origin: PageCandidateOrigin::Existing,
                            },
                        };
                    }
                    // A mount has no journals, so the date stays a name there.
                    if source_mount.is_none() {
                        return ActionableTargetOutcome::MissingPage {
                            query,
                            create_origin: PageOrigin::LocalNormal,
                        };
                    }
                }
                let resolution = {
                    let index = self.link_index.borrow();
                    resolve_page_query_with_index(
                        &self.document,
                        Some(&index),
                        &query,
                        PageQueryOptions::default(),
                    )
                };
                if let Some(selected) = resolution.selected.as_ref() {
                    if should_warn_on_ambiguity(&resolution) {
                        return ActionableTargetOutcome::AmbiguousPage {
                            query,
                            selected_match: selected.clone(),
                        };
                    }
                    return ActionableTargetOutcome::ExistingPage {
                        query,
                        selected_match: selected.clone(),
                    };
                }

                let create_origin = source_mount
                    .map(|mount_alias| PageOrigin::Mounted {
                        mount_alias,
                        relative_path: std::path::PathBuf::from(
                            crate::core::persistence::page_filename(&query),
                        ),
                    })
                    .unwrap_or(PageOrigin::LocalNormal);
                ActionableTargetOutcome::MissingPage {
                    query,
                    create_origin,
                }
            }
            LinkTarget::BlockRef(block_id) => self
                .document
                .find_page_of_block(&block_id)
                .map(|page| ActionableTargetOutcome::ExistingBlock {
                    page_key: page.key.clone(),
                    block_id,
                })
                .unwrap_or(ActionableTargetOutcome::MissingBlock { block_id }),
            LinkTarget::HttpLink(url) => ActionableTargetOutcome::External { url },
            LinkTarget::Video(url) => ActionableTargetOutcome::Video { url },
        }
    }

    pub(crate) fn has_actionable_target(&self) -> bool {
        !matches!(
            self.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        )
    }

    pub(crate) fn actionable_target_is_external(&self) -> bool {
        self.resolve_actionable_target().is_external()
    }

    pub(super) fn execute_actionable_target_active(&mut self) -> CommandResult {
        let outcome = self.resolve_actionable_target();
        if matches!(self.view_mode, ViewMode::NamespaceTarget { .. })
            && let ActionableTargetOutcome::ExistingPage { selected_match, .. } = &outcome
        {
            return self
                .open_selected_namespace_page(selected_match.page_key.clone())
                .with_shared_document_mutation(false);
        }
        if matches!(self.view_mode, ViewMode::TagTarget { .. })
            && let ActionableTargetOutcome::ExistingBlock { page_key, block_id } = &outcome
        {
            return self
                .open_selected_tag_source(page_key.clone(), *block_id)
                .with_shared_document_mutation(false);
        }
        if self.has_selected_query_result_row_selection() {
            match &outcome {
                ActionableTargetOutcome::ExistingPage { selected_match, .. } => {
                    return self
                        .open_query_result_source(selected_match.page_key.clone(), None)
                        .with_shared_document_mutation(false);
                }
                ActionableTargetOutcome::ExistingBlock { page_key, block_id } => {
                    return self
                        .open_query_result_source(page_key.clone(), Some(*block_id))
                        .with_shared_document_mutation(false);
                }
                _ => {}
            }
        }
        if matches!(self.view_mode, ViewMode::PropertyKeyTarget { .. })
            && let ActionableTargetOutcome::PropertyValueTarget {
                property_key,
                property_value,
            } = &outcome
        {
            return self
                .open_selected_property_value_target(property_key.clone(), property_value.clone())
                .with_shared_document_mutation(false);
        }
        if matches!(self.view_mode, ViewMode::PropertyValueTarget { .. })
            && let ActionableTargetOutcome::ExistingPage { selected_match, .. } = &outcome
        {
            return self
                .open_selected_property_source_page(selected_match.page_key.clone())
                .with_shared_document_mutation(false);
        }
        if let (
            Some((selected_page, selected_block)),
            ActionableTargetOutcome::ExistingBlock { page_key, block_id },
        ) = (self.selected_tasks_overview_source(), &outcome)
            && selected_page == *page_key
            && selected_block == *block_id
        {
            return self
                .execute_open_task_source_from_selection()
                .with_shared_document_mutation(false);
        }
        if let (
            Some((selected_page, selected_block)),
            ActionableTargetOutcome::ExistingBlock { page_key, block_id },
        ) = (
            self.selected_backlink_source_in_rendered_context(),
            &outcome,
        ) && selected_page == *page_key
            && selected_block == *block_id
        {
            return self
                .open_backlink_source(selected_page, selected_block)
                .with_shared_document_mutation(false);
        }
        self.execute_actionable_target_outcome(outcome, false)
    }

    pub(super) fn execute_actionable_target_in_reference_pane(&mut self) -> CommandResult {
        let outcome = self.resolve_actionable_target();
        if matches!(self.view_mode, ViewMode::NamespaceTarget { .. })
            && let ActionableTargetOutcome::ExistingPage { selected_match, .. } = &outcome
        {
            return self
                .open_source_in_reference_pane(selected_match.page_key.clone(), None)
                .with_shared_document_mutation(false);
        }
        if matches!(self.view_mode, ViewMode::TagTarget { .. })
            && let ActionableTargetOutcome::ExistingBlock { page_key, block_id } = &outcome
        {
            return self
                .open_source_in_reference_pane(page_key.clone(), Some(*block_id))
                .with_shared_document_mutation(false);
        }
        if self.has_selected_query_result_row_selection() {
            match &outcome {
                ActionableTargetOutcome::ExistingPage { selected_match, .. } => {
                    return self
                        .open_source_in_reference_pane(selected_match.page_key.clone(), None)
                        .with_shared_document_mutation(false);
                }
                ActionableTargetOutcome::ExistingBlock { page_key, block_id } => {
                    return self
                        .open_source_in_reference_pane(page_key.clone(), Some(*block_id))
                        .with_shared_document_mutation(false);
                }
                _ => {}
            }
        }
        if matches!(self.view_mode, ViewMode::PropertyKeyTarget { .. })
            && let ActionableTargetOutcome::PropertyValueTarget {
                property_key,
                property_value,
            } = &outcome
        {
            return self
                .execute_open_in_reference_pane(ViewTarget::PropertyValueTarget {
                    property_key: property_key.clone(),
                    property_value: property_value.clone(),
                })
                .with_shared_document_mutation(false);
        }
        if matches!(self.view_mode, ViewMode::PropertyValueTarget { .. })
            && let ActionableTargetOutcome::ExistingPage { selected_match, .. } = &outcome
        {
            return self
                .open_source_in_reference_pane(selected_match.page_key.clone(), None)
                .with_shared_document_mutation(false);
        }
        if let (
            Some((selected_page, selected_block)),
            ActionableTargetOutcome::ExistingBlock { page_key, block_id },
        ) = (self.selected_tasks_overview_source(), &outcome)
            && selected_page == *page_key
            && selected_block == *block_id
        {
            return self
                .open_source_in_reference_pane(selected_page, Some(selected_block))
                .with_shared_document_mutation(false);
        }
        if let (
            Some((selected_page, selected_block)),
            ActionableTargetOutcome::ExistingBlock { page_key, block_id },
        ) = (
            self.selected_backlink_source_in_rendered_context(),
            &outcome,
        ) && selected_page == *page_key
            && selected_block == *block_id
        {
            return self
                .open_source_in_reference_pane(selected_page, Some(selected_block))
                .with_shared_document_mutation(false);
        }
        self.execute_actionable_target_outcome(outcome, true)
    }

    pub(super) fn execute_actionable_target_outcome(
        &mut self,
        outcome: ActionableTargetOutcome,
        reference_pane: bool,
    ) -> CommandResult {
        let result = match outcome {
            ActionableTargetOutcome::NoTarget => CommandResult::success(InvalidationSet::new()),
            ActionableTargetOutcome::ExistingPage {
                query: _,
                selected_match,
            } => self.open_resolved_page(
                selected_match.page_key,
                reference_pane,
                true,
                !reference_pane,
            ),
            ActionableTargetOutcome::AmbiguousPage {
                query,
                selected_match,
            } => {
                self.set_status_warning(format_ambiguity_opening_warning(
                    &query,
                    &selected_match.display_name,
                ));
                self.open_resolved_page(
                    selected_match.page_key,
                    reference_pane,
                    true,
                    !reference_pane,
                )
            }
            ActionableTargetOutcome::MissingPage {
                query,
                create_origin,
            } => {
                if self.reject_invalid_new_page_name(&query) {
                    return CommandResult::failure().with_shared_document_mutation(false);
                }
                // A mount has no journal folder, so a date is a plain name there.
                if !matches!(create_origin, PageOrigin::Mounted { .. }) {
                    self.ensure_journal_page_if_day(&query);
                }
                let Some((page_key, _, created_block)) = self
                    .document
                    .ensure_page_with_root_block_with_origin(&query, create_origin)
                else {
                    return CommandResult::failure().with_shared_document_mutation(false);
                };
                debug_assert_eq!(page_key, PageKey::from_name(&query));
                let mut result =
                    self.open_resolved_page(page_key.clone(), reference_pane, false, true);
                if let Some(block_id) = created_block {
                    result.invalidations.add_block(block_id);
                }
                result.invalidations.add_page(page_key);
                return result.with_shared_document_mutation(true);
            }
            ActionableTargetOutcome::ExistingBlock { page_key, block_id } => {
                self.open_resolved_block(page_key, block_id, reference_pane)
            }
            ActionableTargetOutcome::MissingBlock { block_id: _ } => {
                self.set_status_warning("Block not found".to_string());
                CommandResult::success(InvalidationSet::new())
            }
            ActionableTargetOutcome::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let target = ViewTarget::PropertyValueTarget {
                    property_key,
                    property_value,
                };
                if reference_pane {
                    self.execute_open_in_reference_pane(target)
                } else {
                    CommandResult::success(InvalidationSet::new())
                }
            }
            ActionableTargetOutcome::External { url } | ActionableTargetOutcome::Video { url } => {
                if reference_pane {
                    CommandResult::success(InvalidationSet::new())
                } else {
                    self.handle_http_link_open_result(&url, Self::open_url_in_browser(&url))
                }
            }
        };
        result.with_shared_document_mutation(false)
    }

    fn open_resolved_page(
        &mut self,
        page_key: PageKey,
        reference_pane: bool,
        restore_stored_state: bool,
        clear_undo_redo: bool,
    ) -> CommandResult {
        let target = ViewTarget::SinglePage(page_key.clone());
        if clear_undo_redo {
            self.undo_stack.clear();
            self.redo_stack.clear();
        }
        if reference_pane {
            return self.replace_reference_pane(target, unselected_view_state());
        }
        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.editor_mode = unselected_mode();
        let restored_scroll = restore_stored_state
            .then(|| self.restore_view_state_for(&target))
            .flatten();
        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        match restored_scroll {
            Some(scroll) => CommandResult::success_with_scroll(invalidations, scroll),
            None => CommandResult::success(invalidations),
        }
    }

    fn open_resolved_block(
        &mut self,
        page_key: PageKey,
        block_id: BlockId,
        reference_pane: bool,
    ) -> CommandResult {
        if reference_pane {
            return self.replace_reference_pane(
                ViewTarget::SinglePage(page_key),
                unselected_view_state().with_source_reveal_block(Some(block_id)),
            );
        }
        self.undo_stack.clear();
        self.redo_stack.clear();
        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 0),
            char_selection: None,
        };
        self.leave_hidden_frontmatter();
        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }
}

fn unselected_mode() -> EditorMode {
    EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    }
}

fn unselected_view_state() -> ViewState {
    ViewState::new(unselected_mode(), 0, None)
}
