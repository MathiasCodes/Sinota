use super::{
    BlockStructureOp, Command, CommandExecutor, CommandResult, EditorMode, Invalidation,
    InvalidationSet, TransactionDelta,
};
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};
use std::collections::HashSet;

impl CommandExecutor {
    /// Execute a command and return the result
    ///
    /// # Important: Command Implementation Pattern
    ///
    /// Every mutating command MUST record its own transaction. Do NOT delegate to other
    /// mutating commands, as this will record the wrong command in the undo stack.
    ///
    /// **Correct pattern:**
    /// ```rust,ignore
    /// pub(super) fn execute_my_command(&mut self) -> CommandResult {
    ///     // 1. Save state BEFORE mutation
    ///     let before_state = self.document.clone();
    ///     let before_mode = self.editor_mode.clone();
    ///
    ///     // 2. Perform mutation
    ///     // ... modify document, cursor, etc. ...
    ///
    ///     // 3. Record transaction with CORRECT command
    ///     self.record_transaction(Command::MyCommand, before_state, before_mode);
    ///
    ///     CommandResult::success(invalidations)
    /// }
    /// ```
    ///
    /// **Anti-Pattern (FORBIDDEN):**
    /// ```rust,ignore
    /// pub(super) fn execute_command_a(&mut self) -> CommandResult {
    ///     // ❌ WRONG: This records CommandB, not CommandA!
    ///     self.execute_command_b(data)
    /// }
    /// ```
    ///
    /// See: spec/50-command-model.md (Section 4.3), DECISIONS.md (D015)
    pub fn execute(&mut self, command: Command) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = crate::core::perf::CommandTimer::new();

        self.sync_active_pane_from_runtime();
        let pre_command_visibility_fix =
            if matches!(command, Command::OpenSelectedSourceInReferencePane) {
                false
            } else {
                self.ensure_visible_selection()
            };
        // The text can have changed since the offsets were taken, for example
        // by an external reload.
        let pre_command_offset_fix = self.normalize_edit_offsets();

        let previous_view_target = self.current_view_target();
        let remaps_tasks_projection = matches!(
            command,
            Command::CycleTaskStatus
                | Command::StartTaskTracking
                | Command::PauseTaskTracking
                | Command::FinishTaskTracking
                | Command::SetTaskDue { .. }
                | Command::SetTaskPriority { .. }
                | Command::Undo
                | Command::Redo
        );
        let tasks_rows_before = if remaps_tasks_projection
            && matches!(self.view_mode, ViewMode::TasksOverview { .. })
        {
            Some(self.collect_tasks_overview_projection())
        } else {
            None
        };
        let selected_before = if tasks_rows_before.is_some() {
            self.editor_mode.selected_block()
        } else {
            None
        };
        let restores_tasks_selection = matches!(command, Command::Undo | Command::Redo);

        if matches!(self.view_mode, ViewMode::TasksOverview { .. })
            && matches!(
                command,
                Command::InsertText { .. }
                    | Command::SplitBlock
                    | Command::DeleteBackward
                    | Command::DeleteForward
                    | Command::DeleteWordBackward
                    | Command::DeleteWordForward
            )
        {
            return CommandResult::success(InvalidationSet::new());
        }

        // Track if this command changes text or switches pages
        let invalidates_stats = matches!(
            command,
            Command::InsertText { .. }
                | Command::InsertPageLink { .. }
                | Command::InsertTagAutocomplete { .. }
                | Command::InsertPropertyAutocomplete { .. }
                | Command::InsertContentBlockKeyAutocomplete { .. }
                | Command::DeleteBackward
                | Command::DeleteForward
                | Command::DeleteWordBackward
                | Command::DeleteWordForward
                | Command::SplitBlock
                | Command::CycleTaskStatus
                | Command::StartTaskTracking
                | Command::PauseTaskTracking
                | Command::FinishTaskTracking
                | Command::SetTaskDue { .. }
                | Command::SetTaskPriority { .. }
                | Command::ToggleNumberedList
                | Command::MergeWithPrevious
                | Command::Indent
                | Command::Outdent
                | Command::DeleteSelectionSubtree
                | Command::OpenTodayJournal
                | Command::OpenJournalDate { .. }
                | Command::OpenPreviousDay
                | Command::OpenNextDay
                | Command::ToggleJournalStream
                | Command::JumpToPreviousDay
                | Command::JumpToNextDay
                | Command::JumpToJournalDate { .. }
                | Command::OpenPageByName { .. }
                | Command::OpenTasksOverview
                | Command::OpenBlockExcerpt
                | Command::OpenTableEditor { .. }
                | Command::ConfirmTableEdit { .. }
                | Command::OpenTaskSourceFromSelection
                | Command::ConfirmRenamePage { .. }
                | Command::ConfirmDeletePage
                | Command::ConfirmMovePageToWorkspace { .. }
                | Command::OpenPageAndJumpToBlock { .. }
                | Command::Undo
                | Command::Redo
        );

        let statically_mutates_document = command.mutates_shared_document();

        let executed_command = command.clone();
        // Opening or entering is no edit. For these commands a changed
        // workspace generation shows that something was created or expanded.
        let generation_before_open = matches!(
            command,
            Command::GoToPageProperty
                | Command::OpenPageByName { .. }
                | Command::OpenPageByNameInReferencePane { .. }
                | Command::OpenPageAndJumpToBlock { .. }
                | Command::EnterEditFromSelection
                | Command::OpenJournalAtDate { .. }
                | Command::JumpToJournalDate { .. }
                | Command::JumpToTodayAndEdit
        )
        .then(|| self.document.workspace_generation());
        let mut result = match command {
            // Navigation commands - these don't mutate the document
            Command::MoveLeft => self.execute_move_left(),
            Command::MoveRight => self.execute_move_right(),
            Command::MoveUp => self.execute_move_up(),
            Command::MoveDown => self.execute_move_down(),
            Command::MoveWordLeft => self.execute_move_word_left(),
            Command::MoveWordRight => self.execute_move_word_right(),
            Command::Home => match self.editor_mode {
                EditorMode::Select { .. } => self.execute_select_home(),
                _ => self.execute_home(),
            },
            Command::End => match self.editor_mode {
                EditorMode::Select { .. } => self.execute_select_end(),
                _ => self.execute_end(),
            },
            Command::DocumentHome => self.execute_document_home(),
            Command::DocumentEnd => self.execute_document_end(),
            Command::GoToPageProperty => self.execute_goto_page_property(),

            // Text editing commands - these will be implemented in C3
            Command::InsertText { text } => self.execute_insert_text(text),
            Command::InsertPageLink { title } => self.execute_insert_page_link(title),
            Command::InsertTagAutocomplete { tag } => self.execute_insert_tag_autocomplete(tag),
            Command::InsertPropertyAutocomplete { replacement } => {
                self.execute_insert_property_autocomplete(replacement)
            }
            Command::InsertContentBlockKeyAutocomplete { replacement } => {
                self.execute_insert_content_block_key_autocomplete(replacement)
            }
            Command::DeleteBackward => self.execute_delete_backward(),
            Command::DeleteForward => self.execute_delete_forward(),
            Command::DeleteWordBackward => self.execute_delete_word_backward(),
            Command::DeleteWordForward => self.execute_delete_word_forward(),

            // Block operations - these will be implemented in C4 and C5
            Command::SplitBlock => self.execute_split_block(),
            Command::CycleTaskStatus => self.execute_cycle_task_status(),
            Command::StartTaskTracking => self.execute_task_tracking_action(
                super::editing::task_tracking::TaskTrackingAction::Start,
            ),
            Command::PauseTaskTracking => self.execute_task_tracking_action(
                super::editing::task_tracking::TaskTrackingAction::Pause,
            ),
            Command::FinishTaskTracking => self.execute_task_tracking_action(
                super::editing::task_tracking::TaskTrackingAction::Finish,
            ),

            Command::SetTaskDue {
                source_page,
                source_block,
                due_date,
                original_text,
            } => self.execute_set_task_due(source_page, source_block, due_date, original_text),
            Command::SetTaskPriority {
                source_page,
                source_block,
                priority,
                original_text,
            } => self.execute_set_task_priority(source_page, source_block, priority, original_text),
            Command::MergeWithPrevious => self.execute_merge_with_previous(),

            // Tree operations - these will be implemented in C6
            Command::Indent => self.execute_indent(),
            Command::Outdent => self.execute_outdent(),

            // Journal commands - these will be implemented in Phase F
            Command::OpenTodayJournal => self.execute_open_today_journal(),
            Command::OpenJournalDate { date } => self.execute_open_journal_date(date),
            Command::OpenPreviousDay => self.execute_open_previous_day(),
            Command::OpenNextDay => self.execute_open_next_day(),
            Command::ToggleJournalStream => self.execute_toggle_journal_stream(),
            Command::OpenJournalAtDate { date } => self.execute_open_journal_at_date(date),
            Command::JumpToPreviousDay => self.execute_jump_to_previous_day(),
            Command::JumpToNextDay => self.execute_jump_to_next_day(),
            Command::JumpToJournalDate { date } => self.execute_jump_to_journal_date(date),
            Command::ExtendStreamUpward => self.execute_extend_stream_upward(),
            Command::ExtendStreamDownward => self.execute_extend_stream_downward(),
            Command::JumpToTodayAndEdit => self.execute_jump_to_today_and_edit(),
            Command::OpenPageByName { query } => self.execute_open_page_by_name(query),
            Command::OpenPageByNameInReferencePane { query, mount_alias } => {
                self.execute_open_page_by_name_in_reference_pane(query, mount_alias)
            }
            Command::OpenConfigFile => self.execute_open_config_file(),
            Command::OpenTasksOverview => self.execute_open_tasks_overview(),
            Command::OpenTaskDueDialog => CommandResult::failure(),
            Command::OpenTaskPriorityDialog => CommandResult::failure(),
            Command::ToggleTasksOverviewGrouping => {
                if self.view_mode.is_tasks_overview() {
                    self.toggle_tasks_overview_grouping();
                    CommandResult::success({
                        let mut invalidations = InvalidationSet::new();
                        invalidations.add_viewport();
                        invalidations
                    })
                } else {
                    CommandResult::success(InvalidationSet::new())
                }
            }
            Command::ToggleTasksOverviewCompleted => {
                if self.view_mode.is_tasks_overview() {
                    self.toggle_tasks_overview_completed();
                    CommandResult::success({
                        let mut invalidations = InvalidationSet::new();
                        invalidations.add_viewport();
                        invalidations
                    })
                } else {
                    CommandResult::success(InvalidationSet::new())
                }
            }
            Command::OpenBlockExcerpt => self.execute_open_block_excerpt(),
            Command::OpenTableEditor { available_width } => {
                self.execute_open_table_editor(available_width)
            }
            Command::TableMoveCursorUp
            | Command::TableMoveCursorDown
            | Command::TableMoveCursorLeft
            | Command::TableMoveCursorRight
            | Command::TableNextCell
            | Command::TablePrevCell
            | Command::TableEnterCellEdit
            | Command::TableCloseEditor
            | Command::TableInsertRowBelow
            | Command::TableInsertRowAbove
            | Command::TableInsertColRight
            | Command::TableInsertColLeft
            | Command::TableDeleteRow
            | Command::TableDeleteCol
            | Command::TableMoveRowUp
            | Command::TableMoveRowDown
            | Command::TableMoveColLeft
            | Command::TableMoveColRight
            | Command::TableCycleAlignment => CommandResult::success(InvalidationSet::new()),
            Command::ConfirmTableEdit {
                block_id,
                byte_range,
                new_table_markdown,
            } => self.execute_confirm_table_edit(block_id, byte_range, new_table_markdown),
            Command::OpenRenamePageDialog => self.execute_open_rename_page_dialog(),
            Command::ConfirmRenamePage { new_name } => self.execute_confirm_rename_page(new_name),
            Command::OpenDeletePageDialog => self.execute_open_delete_page_dialog(),
            Command::ConfirmDeletePage => self.execute_confirm_delete_page(),
            Command::OpenMovePageToWorkspaceDialog => {
                self.execute_open_move_page_to_workspace_dialog()
            }
            Command::MovePageToWorkspaceSelectAllLinkedPages
            | Command::MovePageToWorkspaceDeselectAllLinkedPages => {
                CommandResult::success(InvalidationSet::new())
            }
            Command::ConfirmMovePageToWorkspace {
                target_workspace_path,
                target_workspace_creation_confirmed,
                keep_placeholder_page,
                linked_page_keys,
                placeholder_text,
            } => self.execute_confirm_move_page_to_workspace(
                target_workspace_path,
                target_workspace_creation_confirmed,
                keep_placeholder_page,
                linked_page_keys,
                placeholder_text,
            ),
            Command::OpenPageAndJumpToBlock { page_key, block_id } => {
                self.execute_open_page_and_jump_to_block(page_key, block_id)
            }
            Command::SwitchWorkspace => CommandResult::failure(),

            // History commands - these will be implemented in C2
            Command::Undo => self.execute_undo(),
            Command::Redo => self.execute_redo(),

            // Selection / mode commands
            Command::EnterSelectionMode => self.execute_enter_selection_mode(),
            Command::EnterEditFromSelection => self.execute_enter_edit_from_selection(),
            Command::OpenTaskSourceFromSelection => self.execute_open_task_source_from_selection(),
            Command::ClearSelection => self.execute_clear_selection(),
            Command::SelectNextBlock => self.execute_select_next_block(),
            Command::SelectPrevBlock => self.execute_select_prev_block(),
            Command::SelectPageUp => self.execute_select_page_up(),
            Command::SelectPageDown => self.execute_select_page_down(),
            Command::MoveSelectionUp => self.execute_move_selection_up(),
            Command::MoveSelectionDown => self.execute_move_selection_down(),
            Command::DeleteSelectionSubtree => self.execute_delete_selection_subtree(),
            Command::ToggleBlockCollapse => self.execute_toggle_block_collapse(),
            Command::ToggleNumberedList => self.execute_toggle_numbered_list(),
            Command::CollapseBlock => self.execute_collapse_block(),
            Command::ExpandBlock => self.execute_expand_block(),

            // Character-wise selection commands (v0.5, Initiative 32)
            Command::ExtendSelectionLeft => self.execute_extend_selection_left(),
            Command::ExtendSelectionRight => self.execute_extend_selection_right(),
            Command::ExtendSelectionUp => self.execute_extend_selection_up(),
            Command::ExtendSelectionDown => self.execute_extend_selection_down(),
            Command::ExtendSelectionHome => self.execute_extend_selection_home(),
            Command::ExtendSelectionEnd => self.execute_extend_selection_end(),
            Command::ExtendSelectionWordLeft => self.execute_extend_selection_word_left(),
            Command::ExtendSelectionWordRight => self.execute_extend_selection_word_right(),
            Command::DeleteSelection => self.execute_delete_selection(),
            Command::ReplaceSelection { text } => self.execute_replace_selection(text),
            Command::ExtendBlockSelectionUp => self.execute_extend_block_selection_up(),
            Command::ExtendBlockSelectionDown => self.execute_extend_block_selection_down(),
            Command::DeleteMultiBlockSelection => self.execute_delete_multi_block_selection(),
            Command::IndentMultiBlockSelection => self.execute_indent_multi_block_selection(),
            Command::OutdentMultiBlockSelection => self.execute_outdent_multi_block_selection(),

            // Clipboard commands (Initiative 33)
            Command::CopySelection => self.execute_copy_selection(),
            Command::CutSelection => self.execute_cut_selection(),
            Command::PasteFromClipboard => self.execute_paste_from_clipboard(),
            Command::CopyCodeBlockToClipboard => self.execute_copy_code_block_to_clipboard(),
            Command::CopyBlockSelection => self.execute_copy_block_selection(),
            Command::CutBlockSelection => self.execute_cut_block_selection(),
            Command::PasteBlocksFromClipboard => self.execute_paste_blocks_from_clipboard(),
            Command::ApplyTemplate { template } => self.execute_apply_template(template),

            // Block reference commands
            Command::CopyBlockReference => self.execute_copy_block_reference(),

            // Link navigation commands
            Command::OpenActionableTarget => self.execute_actionable_target_active(),
            Command::OpenActionableTargetInReferencePane => {
                self.execute_actionable_target_in_reference_pane()
            }
            Command::FollowLink => self.execute_follow_link(),
            Command::FollowLinkInReferencePane => self.execute_follow_link_in_reference_pane(),
            Command::OpenFirstLink => self.execute_open_first_link(),
            Command::OpenLinkAtIndex { index } => self.execute_open_link_at_index(index),
            Command::DismissAlerts => self.execute_dismiss_alerts(),
            Command::OpenPageSearch | Command::FindNextMatch | Command::FindPreviousMatch => {
                CommandResult::success(InvalidationSet::new())
            }

            // Navigation history commands (Initiative 36)
            Command::NavigateBack => self.execute_navigate_back(),
            Command::NavigateForward => self.execute_navigate_forward(),

            // Split View / Reference Pane commands (Initiative 165)
            Command::OpenCurrentTargetInReferencePane => {
                self.execute_open_current_target_in_reference_pane()
            }
            Command::OpenInReferencePane { target } => self.execute_open_in_reference_pane(target),
            Command::OpenSelectedSourceInReferencePane => {
                self.execute_open_selected_source_in_reference_pane()
            }
            Command::CloseReferencePane => self.execute_close_reference_pane(),
            Command::FocusOtherPane => self.execute_focus_other_pane(),
            Command::ScrollReferencePaneUp => self.execute_scroll_reference_pane(-3),
            Command::ScrollReferencePaneDown => self.execute_scroll_reference_pane(3),

            // Mouse commands (Initiative 31)
            Command::ClickToPosition {
                block_id,
                char_offset,
            } => self.execute_click_to_position(block_id, char_offset),

            // Git commands (Initiative 48)
            Command::GitCommit => self.execute_git_commit(),
            Command::GitPullRebase => self.execute_git_pull_rebase(),
            Command::GitFetch => self.execute_git_fetch(),
        };

        if let Some(generation) = generation_before_open
            && result.shared_document_mutation.is_none()
        {
            result.shared_document_mutation =
                Some(self.document.workspace_generation() != generation);
        }

        if self.current_view_target() != previous_view_target
            && !matches!(self.view_mode, ViewMode::JournalStream { .. })
        {
            self.property_return_state = None;
            self.stream_cursor_context = StreamCursorContext::MainContent;
        }
        if !matches!(self.view_mode, ViewMode::SinglePage(_)) {
            self.single_page_cursor_context = SinglePageCursorContext::MainContent;
        }

        if result.success
            && remaps_tasks_projection
            && matches!(self.view_mode, ViewMode::TasksOverview { .. })
        {
            if let Some(previous_rows) = tasks_rows_before.as_deref() {
                let selected_for_remap = if restores_tasks_selection {
                    self.editor_mode.selected_block().or(selected_before)
                } else {
                    selected_before
                };
                self.remap_tasks_overview_selection_after_rebuild(
                    selected_for_remap,
                    previous_rows,
                );
            }
            result.invalidations.add_viewport();
        }

        // Invalidate page stats if this command changes text or switches pages
        if invalidates_stats && result.success {
            self.page_stats_dirty = true;
        }

        let mutates_document = result
            .shared_document_mutation
            .unwrap_or(statically_mutates_document);
        let additive_link_materialization = result.shared_document_mutation == Some(true)
            && Self::is_non_undoable_link_command(&executed_command);

        // Mark affected pages as dirty if document was mutated.
        // This must be mode-independent for autosave eligibility (Edit + Select).
        if result.success && mutates_document {
            let affected_pages =
                self.mark_dirty_pages_after_mutation(&executed_command, &result.invalidations);
            result.invalidations.extend_pages(affected_pages);
        }

        if result.success
            && mutates_document
            && !additive_link_materialization
            && self.sanitize_editor_mode_after_mutation()
        {
            result.invalidations.add_viewport();
        }

        if result.success && self.ensure_visible_selection() {
            result.invalidations.add_viewport();
        }

        // Mutations, Undo/Redo and restored views must not leave an invalid
        // offset for rendering.
        if self.normalize_edit_offsets() {
            result.invalidations.add_viewport();
        }

        if pre_command_visibility_fix || pre_command_offset_fix {
            result.invalidations.add_viewport();
        }

        if result.success && mutates_document {
            self.sync_link_index_after_mutation(&executed_command, &result.invalidations);
        }

        if result.success {
            self.refresh_page_link_autocomplete();
            self.refresh_tag_autocomplete();
            self.refresh_property_autocomplete();
            self.refresh_content_block_key_autocomplete(matches!(
                &executed_command,
                Command::InsertText { .. }
            ));
        }

        self.sync_active_pane_from_runtime();
        if result.success && mutates_document && {
            let link_index = self.link_index.borrow();
            self.pane_state
                .normalize_document_references(&self.document, &link_index)
        } {
            self.editor_mode = self
                .pane_state
                .pane(self.pane_state.active_pane())
                .expect("active pane always exists")
                .state
                .editor_mode
                .clone();
            result.invalidations.add_viewport();
        }

        result
    }

    pub fn handle_resize(&mut self) -> CommandResult {
        self.wrap_cache.invalidate_width_change();
        let mut invalidations = InvalidationSet::new();
        invalidations.add_layout();
        CommandResult::success(invalidations)
    }

    fn execute_dismiss_alerts(&mut self) -> CommandResult {
        self.clear_status_alert();
        let mut invalidations = InvalidationSet::new();
        invalidations.add_layout();
        CommandResult::success(invalidations)
    }

    /// Children of `changed` blocks whose index membership differs from what
    /// the template status of their ancestors requires
    /// (`spec/179-block-templates.md`).
    fn children_with_stale_membership(&self, changed: &HashSet<BlockId>) -> Vec<BlockId> {
        use crate::core::templates::{is_in_template_subtree, template_name};

        let index = self.link_index.borrow();
        let mut stale = Vec::new();
        for &block_id in changed {
            let Some(block) = self.document.get_block(&block_id) else {
                continue;
            };
            if block.children.is_empty() {
                continue;
            }
            let parent_excluded = is_in_template_subtree(&self.document, block_id);
            for &child in &block.children {
                let excluded = parent_excluded
                    || self
                        .document
                        .get_block(&child)
                        .is_some_and(|child| template_name(&child.text_content()).is_some());
                if index.is_indexed_source(&child) == excluded {
                    stale.push(child);
                }
            }
        }
        stale
    }

    fn sync_link_index_after_mutation(
        &mut self,
        command: &Command,
        invalidations: &InvalidationSet,
    ) {
        if matches!(
            command,
            Command::ConfirmRenamePage { .. }
                | Command::ConfirmDeletePage
                | Command::ConfirmMovePageToWorkspace { .. }
        ) {
            return;
        }

        if matches!(
            command,
            Command::Undo
                | Command::Redo
                | Command::OpenActionableTarget
                | Command::OpenActionableTargetInReferencePane
                | Command::FollowLink
                | Command::FollowLinkInReferencePane
                | Command::OpenFirstLink
                | Command::OpenLinkAtIndex { .. }
        ) {
            self.link_index
                .borrow_mut()
                .rebuild_from_document_with_schemes(&self.document, &self.link_schemes);
            return;
        }

        let mut dirty_block_ids = HashSet::new();
        let mut removed_block_ids = HashSet::new();

        for invalidation in &invalidations.invalidations {
            if let Invalidation::Block(block_id) = invalidation {
                dirty_block_ids.insert(*block_id);
            }
        }

        let mut structural_change = matches!(
            command,
            Command::Indent
                | Command::Outdent
                | Command::IndentMultiBlockSelection
                | Command::OutdentMultiBlockSelection
                | Command::MoveSelectionUp
                | Command::MoveSelectionDown
                | Command::DeleteSelectionSubtree
                | Command::DeleteMultiBlockSelection
                | Command::CutBlockSelection
                | Command::PasteBlocksFromClipboard
        );
        if structural_change {
            let mut pending: Vec<_> = dirty_block_ids.iter().copied().collect();
            while let Some(block_id) = pending.pop() {
                if let Some(block) = self.document.get_block(&block_id) {
                    for child in &block.children {
                        if dirty_block_ids.insert(*child) {
                            pending.push(*child);
                        }
                    }
                }
            }
        }

        if let Some(transaction) = self.undo_stack.last()
            && transaction.command == *command
        {
            match &transaction.delta {
                TransactionDelta::TextEdit { block_id, .. } => {
                    dirty_block_ids.insert(*block_id);
                }
                TransactionDelta::ExcerptRootClear {
                    root_block_id,
                    children,
                    ..
                } => {
                    dirty_block_ids.insert(*root_block_id);
                    dirty_block_ids.extend(children.iter().map(|entry| entry.block.id));
                }
                TransactionDelta::BlockStructure { operation } => match operation {
                    BlockStructureOp::UndoMerge {
                        merged_block_id,
                        deleted_block,
                        ..
                    } => {
                        structural_change = true;
                        dirty_block_ids.insert(*merged_block_id);
                        removed_block_ids.insert(deleted_block.id);
                    }
                    BlockStructureOp::UndoSplit {
                        original_block_id, ..
                    } => {
                        structural_change = true;
                        dirty_block_ids.insert(*original_block_id);
                    }
                },
                TransactionDelta::TreeOperation { block_id, .. } => {
                    structural_change = true;
                    dirty_block_ids.insert(*block_id);
                }
                TransactionDelta::TreeOperationMulti { entries } => {
                    structural_change = true;
                    dirty_block_ids.extend(entries.iter().map(|entry| entry.block_id));
                }
                // A step holds removed and created blocks; the loop below
                // drops the links of those which no longer exist.
                TransactionDelta::DeleteBlocks { blocks } => {
                    dirty_block_ids.extend(blocks.iter().map(|entry| entry.block.id));
                }
                _ => {}
            }
        }

        if structural_change {
            let mut pending: Vec<_> = dirty_block_ids.iter().copied().collect();
            while let Some(block_id) = pending.pop() {
                if let Some(block) = self.document.get_block(&block_id) {
                    for child in &block.children {
                        if dirty_block_ids.insert(*child) {
                            pending.push(*child);
                        }
                    }
                }
            }
        }

        // A changed template status reaches the whole subtree.
        let mut pending = self.children_with_stale_membership(&dirty_block_ids);
        while let Some(block_id) = pending.pop() {
            dirty_block_ids.insert(block_id);
            if let Some(block) = self.document.get_block(&block_id) {
                pending.extend(block.children.iter().copied());
            }
        }

        let mut index = self.link_index.borrow_mut();
        for block_id in removed_block_ids {
            index.remove_block_links(&block_id);
            dirty_block_ids.remove(&block_id);
        }

        for block_id in dirty_block_ids {
            if let Some(block) = self.document.get_block(&block_id) {
                let indexed =
                    !crate::core::templates::is_in_template_subtree(&self.document, block_id);
                if !index.update_cached_block_membership(block_id, block.revision, indexed) {
                    let links = crate::core::index::BlockLinks::from_text_with_schemes(
                        &block.text_content(),
                        block.revision,
                        &self.link_schemes,
                    );
                    index.set_block_links_with_membership(block_id, links, indexed);
                }
            } else {
                index.remove_block_links(&block_id);
            }
        }
    }

    fn mark_dirty_pages_after_mutation(
        &mut self,
        executed_command: &Command,
        invalidations: &InvalidationSet,
    ) -> HashSet<PageKey> {
        let mut dirty_pages: HashSet<PageKey> =
            invalidations.affected_pages.iter().cloned().collect();
        dirty_pages.extend(self.touched_pages_for_executed_mutation(executed_command));

        if dirty_pages.is_empty() {
            dirty_pages.extend(self.collect_pages_from_editor_mode(&self.editor_mode));
        }

        for page_key in &dirty_pages {
            self.document.mark_page_dirty(page_key);
        }

        dirty_pages
    }

    fn touched_pages_for_executed_mutation(&self, executed_command: &Command) -> HashSet<PageKey> {
        let transaction = match executed_command {
            Command::Undo => self.redo_stack.last(),
            Command::Redo => self.undo_stack.last(),
            _ => self
                .undo_stack
                .last()
                .filter(|entry| entry.command == *executed_command),
        };

        transaction
            .map(|entry| entry.touched_pages.clone())
            .unwrap_or_default()
    }

    fn collect_pages_from_editor_mode(&self, mode: &EditorMode) -> HashSet<PageKey> {
        let mut pages = HashSet::new();

        let mut add_block_page = |block_id: BlockId| {
            if let Some(page_key) = self
                .document
                .find_page_of_block(&block_id)
                .map(|page| page.key.clone())
            {
                pages.insert(page_key);
            }
        };

        match mode {
            EditorMode::Edit { cursor, .. } => add_block_page(cursor.block_id),
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                if let Some(block_id) = selected_block {
                    add_block_page(*block_id);
                }
                if let Some(selection) = multi_block_selection {
                    add_block_page(selection.anchor_block_id);
                    for block_id in &selection.selected_block_ids {
                        add_block_page(*block_id);
                    }
                }
            }
            EditorMode::Visual { anchor, .. } => add_block_page(anchor.block_id),
        }

        pages
    }
}
