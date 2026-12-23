use crate::core::commands::{Command, CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::end_before_numbering_line;
use crate::core::view_mode::ViewMode;

impl CommandExecutor {
    /// Set the selected block in Select mode
    pub(in crate::core::commands) fn set_selection(&mut self, block_id: BlockId) {
        if let EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } = &mut self.editor_mode
        {
            *selected_block = Some(block_id);
            *multi_block_selection = None;
            *table_row_selection = None;
        }
    }

    /// Clear the selected block in Select mode (stay in Select mode)
    pub(in crate::core::commands) fn clear_selection(&mut self) {
        if let EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } = &mut self.editor_mode
        {
            *selected_block = None;
            *multi_block_selection = None;
            *table_row_selection = None;
        }
    }

    /// Drop a character selection before the cursor leaves it or the text
    /// under it changes, and redraw `block_id`, which held the highlight.
    ///
    /// The anchor is an offset into the cursor's block, so it must not survive
    /// either (`spec/20-editor-interaction.md` §11.1).
    pub(in crate::core::commands) fn drop_char_selection(
        &mut self,
        block_id: BlockId,
        invalidations: &mut InvalidationSet,
    ) {
        if self.editor_mode.has_char_selection() {
            self.editor_mode.clear_char_selection();
            invalidations.add_block(block_id);
        }
    }

    /// Enter selection mode from Edit mode
    ///
    /// CHAR-05: Escape behavior with character selection
    /// - If character selection is active: clear selection, remain in Edit mode
    /// - If no selection: switch to Select mode (existing behavior)
    pub(in crate::core::commands) fn execute_enter_selection_mode(&mut self) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        // CHAR-05: Check for active character selection in Edit mode
        if let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
            && char_selection.is_some()
        {
            // Clear character selection, remain in Edit mode
            *char_selection = None;
            let mut inv = InvalidationSet::new();
            inv.add_block(cursor.block_id);
            return CommandResult::success(inv);
        }

        // Get current cursor block before switching modes
        let current_block = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            EditorMode::Select { selected_block, .. } => {
                // Already in Select mode - use current selection or first block
                match selected_block.or_else(|| self.first_block_in_view()) {
                    Some(block) => block,
                    None => return CommandResult::failure(),
                }
            }
            EditorMode::Visual { .. } => return CommandResult::failure(),
        };

        // Switch to Select mode with current block selected
        self.editor_mode = EditorMode::Select {
            selected_block: Some(current_block),
            multi_block_selection: None,
            table_row_selection: None,
        };
        if matches!(&previous_mode, EditorMode::Select { .. }) {
            return CommandResult::success(super::selection_state_invalidations(
                &previous_mode,
                &self.editor_mode,
            ));
        }
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    /// Enter edit mode from selection mode
    pub(in crate::core::commands) fn execute_enter_edit_from_selection(&mut self) -> CommandResult {
        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            let selected_row = {
                let link_index = self.link_index.borrow();
                self.view_mode.selected_namespace_tag_row_identity(
                    self.namespace_tag_row_position,
                    &self.document,
                    &link_index,
                    self.backlinks_sort_order,
                )
            };
            let Some(selected_row) = selected_row else {
                return CommandResult::success(InvalidationSet::new())
                    .with_shared_document_mutation(false);
            };
            if let Some(page_key) = selected_row.namespace_page_key() {
                return self
                    .open_selected_namespace_page(page_key.clone())
                    .with_shared_document_mutation(false);
            }
            if let Some((page_key, block_id)) = selected_row.tag_source() {
                return self
                    .open_selected_tag_source(page_key.clone(), block_id)
                    .with_shared_document_mutation(false);
            }
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return self.execute_open_task_source_from_selection();
        }

        if let Some((target_page_key, backlink_block_id)) =
            self.selected_backlink_source_in_rendered_context()
        {
            return self.open_backlink_source(target_page_key, backlink_block_id);
        }

        if self.has_selected_query_result_row_selection() {
            if let Some((source_page_key, source_block_id)) = self.selected_query_result_source() {
                return self.open_query_result_source(source_page_key, source_block_id);
            }

            self.editor_mode.clear_table_row_selection();
            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            return CommandResult::success(inv);
        }

        // Get selected block or fallback to first block in view
        let target_block = match &self.editor_mode {
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                if let Some(selection) = multi_block_selection {
                    Some(selection.anchor_block_id)
                } else {
                    selected_block.or_else(|| self.first_block_in_view())
                }
            }
            EditorMode::Edit { .. } => {
                // Already in Edit mode
                return CommandResult::success(InvalidationSet::new());
            }
            EditorMode::Visual { .. } => return CommandResult::failure(),
        };

        let Some(block_id) = target_block else {
            return CommandResult::failure();
        };

        // Place cursor at end of text
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        let end = end_before_numbering_line(&block.text_content());

        // Switch to Edit mode with cursor at end of selected block
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, end),
            char_selection: None,
        };
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    pub(in crate::core::commands) fn open_backlink_source(
        &mut self,
        target_page_key: crate::core::document::PageKey,
        backlink_block_id: crate::core::document::BlockId,
    ) -> CommandResult {
        let source_mode = self.editor_mode.clone();
        let view_target = crate::core::view_state::ViewTarget::SinglePage(target_page_key.clone());
        let new_view_mode = ViewMode::single_page(target_page_key);
        let opens_current_target = self.view_mode == new_view_mode;
        if !opens_current_target {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;
        self.expand_collapsed_ancestors_for_block(backlink_block_id);

        // Rendered backlink rows are read-only. Cross-page source opening follows
        // ordinary target switching: stored ViewState wins, otherwise Select carries over.
        self.editor_mode = source_mode.carry_over_to(backlink_block_id);
        self.undo_stack.clear();
        self.redo_stack.clear();

        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        let restored_scroll_top = self.restore_view_state_for(&view_target);
        if opens_current_target {
            // A self-backlink source is the authored occurrence even when the
            // just-saved state for this target describes its Backlinks occurrence.
            self.single_page_cursor_context =
                crate::core::view_mode::SinglePageCursorContext::MainContent;
            self.editor_mode = source_mode.carry_over_to(backlink_block_id);
        }
        // A source line in journal frontmatter is not displayed on its day.
        self.leave_hidden_frontmatter();
        if let Some(scroll_top) = restored_scroll_top {
            return CommandResult::success_with_scroll(inv, scroll_top);
        }
        CommandResult::success(inv)
    }

    pub(in crate::core::commands) fn open_selected_namespace_page(
        &mut self,
        page_key: PageKey,
    ) -> CommandResult {
        if self.document.get_page(&page_key).is_none() {
            return CommandResult::success(InvalidationSet::new());
        }
        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn open_selected_tag_source(
        &mut self,
        page_key: PageKey,
        block_id: BlockId,
    ) -> CommandResult {
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::success(InvalidationSet::new());
        };
        if self
            .document
            .find_page_of_block(&block_id)
            .is_none_or(|page| page.key != page_key)
        {
            return CommandResult::success(InvalidationSet::new());
        }
        let end_offset = end_before_numbering_line(&block.text_content());

        if page_key.is_journal() {
            let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str()) else {
                return CommandResult::success(InvalidationSet::new());
            };
            if !matches!(
                self.view_mode,
                ViewMode::JournalStream { anchor_date, .. } if anchor_date == date
            ) {
                self.push_to_navigation_history();
            }
            let jump_result = self.execute_jump_to_journal_date(date);
            if !jump_result.success {
                return jump_result;
            }
            self.stream_cursor_context = crate::core::view_mode::StreamCursorContext::MainContent;
            self.expand_collapsed_ancestors_for_block(block_id);
            self.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(block_id, end_offset),
                char_selection: None,
            };
            self.leave_hidden_frontmatter();
            self.property_browse_row_position = None;
            self.namespace_tag_row_position = None;
            return jump_result;
        }

        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.single_page_cursor_context =
            crate::core::view_mode::SinglePageCursorContext::MainContent;
        self.expand_collapsed_ancestors_for_block(block_id);
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, end_offset),
            char_selection: None,
        };
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn open_query_result_source(
        &mut self,
        source_page_key: PageKey,
        source_block_id: Option<BlockId>,
    ) -> CommandResult {
        if let Some(source_block_id) = source_block_id {
            if self.document.get_block(&source_block_id).is_none() {
                return CommandResult::failure();
            }
            let Some(block_page_key) = self
                .document
                .find_page_of_block(&source_block_id)
                .map(|page| page.key.clone())
            else {
                return CommandResult::failure();
            };
            if block_page_key != source_page_key {
                return CommandResult::failure();
            }

            let source_mode = self.editor_mode.clone();
            if source_page_key.is_journal() {
                let Some(date) =
                    crate::core::view_mode::parse_journal_date(source_page_key.as_str())
                else {
                    return CommandResult::failure();
                };

                if !matches!(
                    self.view_mode,
                    ViewMode::JournalStream { anchor_date, .. } if anchor_date == date
                ) {
                    self.push_to_navigation_history();
                }

                let jump_result = self.execute_jump_to_journal_date(date);
                if !jump_result.success {
                    return jump_result;
                }
                self.expand_collapsed_ancestors_for_block(source_block_id);
                self.editor_mode = source_mode.carry_over_to(source_block_id);
                self.leave_hidden_frontmatter();
                self.property_browse_row_position = None;
                self.undo_stack.clear();
                self.redo_stack.clear();

                let mut invalidations = jump_result.invalidations;
                invalidations.add_viewport();
                return CommandResult::success(invalidations);
            }

            let new_view_mode = ViewMode::single_page(source_page_key);
            if self.view_mode != new_view_mode {
                self.push_to_navigation_history();
            }
            self.view_mode = new_view_mode;
            self.expand_collapsed_ancestors_for_block(source_block_id);
            self.editor_mode = source_mode.carry_over_to(source_block_id);
            self.property_browse_row_position = None;
            self.undo_stack.clear();
            self.redo_stack.clear();

            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            return CommandResult::success(inv);
        }

        let first_block_id = crate::core::commands::page_open::initial_single_page_block_id(
            &mut self.document,
            &source_page_key,
        );

        let source_mode = self.editor_mode.clone();
        let view_target = crate::core::view_state::ViewTarget::SinglePage(source_page_key.clone());
        let new_view_mode = ViewMode::single_page(source_page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.editor_mode = if let Some(first_block_id) = first_block_id {
            source_mode.carry_over_to(first_block_id)
        } else {
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            }
        };
        self.undo_stack.clear();
        self.redo_stack.clear();

        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        if let Some(scroll_top) = self.restore_view_state_for(&view_target) {
            return CommandResult::success_with_scroll(inv, scroll_top);
        }
        CommandResult::success(inv)
    }

    /// Clear selection (stay in Select mode but with no block selected)
    pub(in crate::core::commands) fn execute_clear_selection(&mut self) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        // Clear selection (stay in Select mode but with no block selected)
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        CommandResult::success(super::selection_state_invalidations(
            &previous_mode,
            &self.editor_mode,
        ))
    }

    fn execute_set_block_collapsed(
        &mut self,
        target_collapsed: Option<bool>,
        command: Command,
    ) -> CommandResult {
        let mut inv = InvalidationSet::new();

        let target_block = match &self.editor_mode {
            // The cockpit is a read-only virtual view: only the selected,
            // still-eligible source task may be folded (spec 180 §4.6).
            _ if matches!(self.view_mode, ViewMode::TasksOverview { .. }) => self
                .selected_tasks_overview_source()
                .map(|(_, block_id)| block_id),
            EditorMode::Edit { cursor, .. } => {
                let block_id = cursor.block_id;
                self.editor_mode = EditorMode::Select {
                    selected_block: Some(block_id),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                inv.add_viewport();
                Some(block_id)
            }
            EditorMode::Select { selected_block, .. } => {
                selected_block.or_else(|| self.first_block_in_view())
            }
            EditorMode::Visual { .. } => None,
        };

        let Some(block_id) = target_block else {
            return CommandResult::success(inv).with_shared_document_mutation(false);
        };

        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::success(inv).with_shared_document_mutation(false);
        };

        if block.children.is_empty() {
            return CommandResult::success(inv).with_shared_document_mutation(false);
        }

        let new_state = target_collapsed.unwrap_or(!block.collapsed);
        if new_state == block.collapsed {
            return CommandResult::success(inv).with_shared_document_mutation(false);
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        if let Some(block) = self.document.get_block_mut(&block_id) {
            block.collapsed = new_state;
        }

        if let Some(page_key) = self
            .document
            .find_page_of_block(&block_id)
            .map(|page| page.key.clone())
        {
            self.document.mark_page_dirty(&page_key);
        }

        self.record_transaction(command, before_state, before_mode);

        inv.add_block(block_id);
        inv.add_viewport();
        CommandResult::success(inv)
    }

    /// Toggle collapsed state on the selected block.
    pub(in crate::core::commands) fn execute_toggle_block_collapse(&mut self) -> CommandResult {
        self.execute_set_block_collapsed(None, Command::ToggleBlockCollapse)
    }

    /// Collapse selected block (idempotent).
    pub(in crate::core::commands) fn execute_collapse_block(&mut self) -> CommandResult {
        self.execute_set_block_collapsed(Some(true), Command::CollapseBlock)
    }

    /// Expand selected block (idempotent).
    pub(in crate::core::commands) fn execute_expand_block(&mut self) -> CommandResult {
        self.execute_set_block_collapsed(Some(false), Command::ExpandBlock)
    }
}
