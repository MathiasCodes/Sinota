use super::{CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::page_name_validation::validate_page_name;
use crate::core::page_query::{
    PageQueryOptions, format_ambiguity_opening_warning, resolve_page_query_with_index,
    should_warn_on_ambiguity,
};
use crate::core::view_mode::{PropertyBrowseTarget, ViewMode, parse_property_target_query};

impl CommandExecutor {
    /// Reject a page name that cannot be stored when the page does not exist
    /// yet. Sets an error status and returns `true` when the name is rejected;
    /// existing pages are never validated.
    pub(super) fn reject_invalid_new_page_name(&mut self, name: &str) -> bool {
        if self.document.get_page(&PageKey::from_name(name)).is_some() {
            return false;
        }
        match validate_page_name(name) {
            Ok(_) => false,
            Err(error) => {
                self.set_status_error(error.message());
                true
            }
        }
    }

    pub(super) fn execute_open_page_by_name_in_reference_pane(
        &mut self,
        query: String,
        mount_alias: Option<String>,
    ) -> CommandResult {
        let resolution = {
            let link_index = self.link_index.borrow();
            resolve_page_query_with_index(
                &self.document,
                Some(&link_index),
                &query,
                PageQueryOptions::default(),
            )
        };
        let target_name = resolution
            .selected
            .as_ref()
            .map(|selected| selected.display_name.clone())
            .unwrap_or_else(|| query.clone());
        if self.reject_invalid_new_page_name(&target_name) {
            return CommandResult::failure();
        }
        let origin = mount_alias.map_or(
            crate::core::document::PageOrigin::LocalNormal,
            |mount_alias| crate::core::document::PageOrigin::Mounted {
                mount_alias,
                relative_path: std::path::PathBuf::from(crate::core::persistence::page_filename(
                    &target_name,
                )),
            },
        );
        // A mount has no journal folder, so a date is a plain name there.
        if !matches!(origin, crate::core::document::PageOrigin::Mounted { .. }) {
            self.ensure_journal_page_if_day(&target_name);
        }
        let (page_key, _, created_block) = match self
            .document
            .ensure_page_with_root_block_with_origin(&target_name, origin)
        {
            Some(result) => result,
            None => return CommandResult::failure(),
        };
        // The cursor stays in the other pane, so the page to save is named.
        let created_in = created_block.map(|_| page_key.clone());
        let mut result = self.replace_reference_pane(
            crate::core::view_state::ViewTarget::SinglePage(page_key),
            crate::core::view_state::ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            ),
        );
        if let Some(block_id) = created_block {
            result.invalidations.add_block(block_id);
        }
        if let Some(page_key) = created_in {
            result.invalidations.add_page(page_key);
        }
        result
    }

    pub(super) fn execute_open_page_by_name(&mut self, query: String) -> CommandResult {
        // Capture the source editor mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c). Only used on the
        // existing-page path; newly created pages force Edit per (b).
        let source_mode = self.editor_mode.clone();

        if let Some(property_target) = parse_property_target_query(&query) {
            return self.open_property_target(property_target);
        }

        if let Some(tag_key) = parse_tag_target_query(&query) {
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
                        &tag_key,
                        self.backlinks_sort_order,
                    )
                    .len(),
                    Some(0),
                )
            };

            let mut invalidations = InvalidationSet::new();
            if self.view_mode != new_view_mode {
                self.view_mode = new_view_mode;
                invalidations.add_viewport();
            }

            let restored_scroll = self
                .restore_view_state_for(&crate::core::view_state::ViewTarget::TagTarget(tag_key));
            if let Some(scroll_top) = restored_scroll {
                return CommandResult::success_with_scroll(invalidations, scroll_top);
            }
            return CommandResult::success(invalidations);
        }

        let canonical_query = PageKey::from_name(&query);
        let tasks_key = PageKey::from_name(&self.tasks_config.page_title);
        if self.tasks_config.enabled && canonical_query == tasks_key {
            return self.execute_open_tasks_overview();
        }

        let query_options = PageQueryOptions {
            include_virtual_targets: true,
            ..PageQueryOptions::default()
        };
        let resolution = {
            let link_index = self.link_index.borrow();
            resolve_page_query_with_index(&self.document, Some(&link_index), &query, query_options)
        };
        let warn_on_ambiguity = should_warn_on_ambiguity(&resolution);

        let mut invalidations = InvalidationSet::new();
        let target_key: PageKey;
        // Tracks whether this command actually creates the target page (either
        // by materializing a virtual page or by the no-match fallback). Used to
        // pick forced Edit (newly created) vs. carry-over (existing) per spec
        // §2.3.1 (b)/(c).
        let mut page_newly_created = false;

        if let Some(selected) = resolution.selected {
            let is_virtual_without_page = matches!(
                selected.origin,
                crate::core::page_query::PageCandidateOrigin::Virtual
            ) && self.document.get_page(&selected.page_key).is_none();

            if is_virtual_without_page {
                // Check if this virtual page has namespace descendants (child pages)
                let has_namespace_descendants = !self
                    .link_index
                    .borrow()
                    .pages_in_namespace(&selected.page_key)
                    .is_empty();
                if has_namespace_descendants {
                    // Virtual page with descendants -> open as namespace target view
                    let new_view_mode = ViewMode::namespace_target(selected.page_key.clone());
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
                                &selected.page_key,
                            )
                            .len(),
                            Some(0),
                        )
                    };

                    if self.view_mode != new_view_mode {
                        self.view_mode = new_view_mode;
                        invalidations.add_viewport();
                    }

                    let restored_scroll = self.restore_view_state_for(
                        &crate::core::view_state::ViewTarget::NamespaceTarget(
                            selected.page_key.clone(),
                        ),
                    );
                    if let Some(scroll_top) = restored_scroll {
                        return CommandResult::success_with_scroll(invalidations, scroll_top);
                    }
                    return CommandResult::success(invalidations);
                }
                // Virtual page without descendants -> create the page (fall through below)
            }

            if warn_on_ambiguity {
                self.set_status_warning(format_ambiguity_opening_warning(
                    &query,
                    &selected.display_name,
                ));
            }

            // For virtual pages without descendants, we need to create the page
            if is_virtual_without_page {
                if self.reject_invalid_new_page_name(&selected.display_name) {
                    return CommandResult::failure();
                }
                self.ensure_journal_page_if_day(&selected.display_name);
                let (_, _, created_block) = match self
                    .document
                    .ensure_page_with_root_block(&selected.display_name)
                {
                    Some(result) => result,
                    None => return CommandResult::failure(),
                };
                if let Some(block_id) = created_block {
                    invalidations.add_block(block_id);
                    invalidations.add_viewport();
                }
                page_newly_created = true;
            }
            target_key = selected.page_key;
        } else {
            // No match found - create a new page with the query as name
            if self.reject_invalid_new_page_name(&query) {
                return CommandResult::failure();
            }
            self.ensure_journal_page_if_day(&query);
            let (page_key, _, created_block) =
                match self.document.ensure_page_with_root_block(&query) {
                    Some(result) => result,
                    None => return CommandResult::failure(),
                };
            if let Some(block_id) = created_block {
                invalidations.add_block(block_id);
                invalidations.add_viewport();
            }
            target_key = page_key;
            page_newly_created = true;
        }

        let first_block_id = match initial_single_page_block_id(&mut self.document, &target_key) {
            Some(id) => id,
            None => return CommandResult::failure(),
        };

        let new_view_mode = ViewMode::single_page(target_key.clone());
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }

        // Newly created pages force Edit (spec §2.3.1 (b)); existing pages
        // carry over the source mode (spec §2.3.1 (c)). A subsequent
        // restore_view_state_for call may overwrite this with stored state.
        self.editor_mode = if page_newly_created {
            EditorMode::Edit {
                cursor: Cursor::new(first_block_id, 0),
                char_selection: None,
            }
        } else {
            source_mode.carry_over_to(first_block_id)
        };
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;
        if self.view_mode != new_view_mode {
            self.view_mode = new_view_mode;
            invalidations.add_viewport();
        }
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;

        let restored_scroll = self
            .restore_view_state_for(&crate::core::view_state::ViewTarget::SinglePage(target_key));

        if let Some(scroll_top) = restored_scroll {
            CommandResult::success_with_scroll(invalidations, scroll_top)
        } else {
            CommandResult::success(invalidations)
        }
    }

    pub(super) fn execute_open_page_and_jump_to_block(
        &mut self,
        page_key: PageKey,
        block_id: BlockId,
    ) -> CommandResult {
        if self.document.get_block(&block_id).is_none() {
            return CommandResult::failure();
        }

        if self.document.get_page(&page_key).is_none() {
            return CommandResult::failure();
        }

        let block_page = match self.document.find_page_of_block(&block_id) {
            Some(p) => p,
            None => return CommandResult::failure(),
        };

        if block_page.key != page_key {
            return CommandResult::failure();
        }

        // Capture the source mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c).
        let source_mode = self.editor_mode.clone();

        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }

        self.view_mode = new_view_mode;
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;
        self.expand_collapsed_ancestors_for_block(block_id);

        self.editor_mode = source_mode.carry_over_to(block_id);
        self.leave_hidden_frontmatter();
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;

        self.undo_stack.clear();
        self.redo_stack.clear();

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    fn open_property_target(&mut self, property_target: PropertyBrowseTarget) -> CommandResult {
        let (new_view_mode, view_target) = match property_target {
            PropertyBrowseTarget::Key { property_key } => (
                ViewMode::property_key_target(property_key.clone()),
                crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key),
            ),
            PropertyBrowseTarget::Value {
                property_key,
                property_value,
            } => (
                ViewMode::property_value_target(property_key.clone(), property_value.clone()),
                crate::core::view_state::ViewTarget::PropertyValueTarget {
                    property_key,
                    property_value,
                },
            ),
        };

        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }

        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = match &new_view_mode {
            ViewMode::PropertyKeyTarget { property_key } => {
                let link_index = self.link_index.borrow();
                crate::core::view_mode::remap_property_browse_row_position(
                    crate::core::view_mode::collect_property_key_rows(&link_index, property_key)
                        .len(),
                    Some(0),
                )
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let link_index = self.link_index.borrow();
                crate::core::view_mode::remap_property_browse_row_position(
                    crate::core::view_mode::collect_property_value_rows(
                        &self.document,
                        &link_index,
                        property_key,
                        property_value,
                    )
                    .len(),
                    Some(0),
                )
            }
            _ => None,
        };
        self.namespace_tag_row_position = None;

        let mut invalidations = InvalidationSet::new();
        if self.view_mode != new_view_mode {
            self.view_mode = new_view_mode;
            invalidations.add_viewport();
        }

        if let Some(scroll_top) = self.restore_view_state_for(&view_target) {
            CommandResult::success_with_scroll(invalidations, scroll_top)
        } else {
            CommandResult::success(invalidations)
        }
    }
}

/// Block on which a page is opened: its first content block. A journal page
/// without one gets an empty block, because it displays no frontmatter.
pub(super) fn initial_single_page_block_id(
    document: &mut crate::core::document::Document,
    page_key: &PageKey,
) -> Option<BlockId> {
    if page_key.is_journal() {
        return document
            .ensure_displayed_root_block(page_key)
            .map(|(block_id, _)| block_id);
    }
    let page = document.get_page(page_key)?;
    page.root_blocks
        .iter()
        .find(|block_id| {
            document
                .get_block(block_id)
                .is_some_and(|block| !block.is_property_block())
        })
        .copied()
        .or_else(|| page.root_blocks.first().copied())
}

fn parse_tag_target_query(query: &str) -> Option<String> {
    let trimmed = query.trim();
    let (prefix, tag_part) = trimmed.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("tag") {
        return None;
    }
    let canonical = tag_part
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if canonical.is_empty() {
        return None;
    }
    Some(canonical)
}
