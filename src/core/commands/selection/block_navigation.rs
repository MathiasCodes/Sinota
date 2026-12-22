use crate::core::commands::{Command, CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::{
    SinglePageCursorContext, ViewMode, collect_namespace_tag_rows, collect_property_key_rows,
    collect_property_value_rows, remap_namespace_tag_row_position,
    remap_property_browse_row_position,
};

use super::table_rows::TableRowNavDirection;

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_select_next_block(&mut self) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        if let Some(result) = self.try_enter_or_step_table_row_selection(TableRowNavDirection::Down)
        {
            return result;
        }

        if matches!(
            self.view_mode,
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. }
        ) {
            return self.select_property_row_relative(1, false);
        }

        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            return self.select_namespace_tag_row_relative(1, false);
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            let task_blocks: Vec<BlockId> = self
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect();

            let next = match self.editor_mode.selected_block() {
                Some(current) => task_blocks
                    .iter()
                    .position(|&id| id == current)
                    .map(|idx| task_blocks.get(idx + 1).copied().unwrap_or(current)),
                None => task_blocks.first().copied(),
            };

            self.editor_mode = EditorMode::Select {
                selected_block: next,
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.table_row_boundary_exit = None;
            return CommandResult::success(super::selection_state_invalidations(
                &previous_mode,
                &self.editor_mode,
            ));
        }

        let current_selected = self.editor_mode.selected_block();

        let next = match current_selected {
            Some(current) => match &self.view_mode {
                ViewMode::SinglePage(_) => self
                    .next_block_with_virtual_sections(current, self.single_page_cursor_context)
                    .map(|target| {
                        self.single_page_cursor_context = target.context;
                        target.block_id
                    }),
                ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. } => self.next_block_in_page(current),
                ViewMode::BlockExcerpt { .. } => self
                    .next_block_with_virtual_sections(current, SinglePageCursorContext::MainContent)
                    .map(|target| target.block_id),
                ViewMode::JournalStream { .. } => self
                    .next_stream_nav_target_with_virtual_sections(
                        current,
                        &self.stream_cursor_context,
                    )
                    .map(|target| {
                        self.stream_cursor_context = target.context;
                        target.block_id
                    }),
            },
            None => {
                if matches!(self.view_mode, ViewMode::SinglePage(_)) {
                    self.single_page_cursor_context =
                        crate::core::view_mode::SinglePageCursorContext::MainContent;
                }
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.first_block_in_view()
            }
        };

        if let Some(block_id) = next {
            self.editor_mode = EditorMode::Select {
                selected_block: Some(block_id),
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.table_row_boundary_exit = None;
            return CommandResult::success(super::selection_state_invalidations(
                &previous_mode,
                &self.editor_mode,
            ));
        }

        // No next block found - in journal stream mode, try to extend downward
        if matches!(self.view_mode, ViewMode::JournalStream { .. })
            && let Some(current) = current_selected
        {
            // Check if we're at the end of the loaded range
            if self.is_at_stream_end(current) {
                // Trigger extension and retry
                let ext_result = self.execute(Command::ExtendStreamDownward);
                if ext_result.success {
                    // Retry finding next block after extension (with virtual sections)
                    if let Some(block_id) = self
                        .next_stream_nav_target_with_virtual_sections(
                            current,
                            &self.stream_cursor_context,
                        )
                        .map(|target| {
                            self.stream_cursor_context = target.context;
                            target.block_id
                        })
                    {
                        self.editor_mode = EditorMode::Select {
                            selected_block: Some(block_id),
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        self.table_row_boundary_exit = None;
                        let mut inv = InvalidationSet::new();
                        inv.add_viewport();
                        return CommandResult::success(inv);
                    }
                }
            }
        }

        CommandResult::success(InvalidationSet::new())
    }

    /// Select previous block in current view
    pub(in crate::core::commands) fn execute_select_prev_block(&mut self) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        if let Some(result) = self.try_enter_or_step_table_row_selection(TableRowNavDirection::Up) {
            return result;
        }

        if matches!(
            self.view_mode,
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. }
        ) {
            return self.select_property_row_relative(-1, true);
        }

        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            return self.select_namespace_tag_row_relative(-1, true);
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            let task_blocks: Vec<BlockId> = self
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect();

            let prev = match self.editor_mode.selected_block() {
                Some(current) => task_blocks.iter().position(|&id| id == current).map(|idx| {
                    idx.checked_sub(1)
                        .and_then(|idx| task_blocks.get(idx).copied())
                        .unwrap_or(current)
                }),
                None => task_blocks.last().copied(),
            };

            self.editor_mode = EditorMode::Select {
                selected_block: prev,
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.table_row_boundary_exit = None;
            return CommandResult::success(super::selection_state_invalidations(
                &previous_mode,
                &self.editor_mode,
            ));
        }

        let current_selected = self.editor_mode.selected_block();

        let prev = match current_selected {
            Some(current) => match &self.view_mode {
                ViewMode::SinglePage(_) => self
                    .previous_block_with_virtual_sections(current, self.single_page_cursor_context)
                    .map(|target| {
                        self.single_page_cursor_context = target.context;
                        target.block_id
                    }),
                ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. } => self.previous_block_in_page(current),
                ViewMode::BlockExcerpt { .. } => self
                    .previous_block_with_virtual_sections(
                        current,
                        SinglePageCursorContext::MainContent,
                    )
                    .map(|target| target.block_id),
                ViewMode::JournalStream { .. } => self
                    .previous_stream_nav_target_with_virtual_sections(
                        current,
                        &self.stream_cursor_context,
                    )
                    .map(|target| {
                        self.stream_cursor_context = target.context;
                        target.block_id
                    }),
            },
            None => {
                if matches!(self.view_mode, ViewMode::SinglePage(_)) {
                    let Some(target) =
                        self.single_page_end_target(None, self.single_page_cursor_context)
                    else {
                        return CommandResult::success(InvalidationSet::new());
                    };
                    self.single_page_cursor_context = target.context;
                    return self.select_target_block(Some(target.block_id));
                }
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.last_block_in_view()
            }
        };

        if let Some(block_id) = prev {
            self.editor_mode = EditorMode::Select {
                selected_block: Some(block_id),
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.table_row_boundary_exit = None;
            return CommandResult::success(super::selection_state_invalidations(
                &previous_mode,
                &self.editor_mode,
            ));
        }

        // No previous block found - in journal stream mode, try to extend upward
        if matches!(self.view_mode, ViewMode::JournalStream { .. })
            && let Some(current) = current_selected
        {
            // Check if we're at the start of the loaded range
            if self.is_at_stream_start(current) {
                // Trigger extension and retry
                let ext_result = self.execute(Command::ExtendStreamUpward);
                if ext_result.success {
                    // Retry finding previous block after extension (with virtual sections)
                    if let Some(block_id) = self
                        .previous_stream_nav_target_with_virtual_sections(
                            current,
                            &self.stream_cursor_context,
                        )
                        .map(|target| {
                            self.stream_cursor_context = target.context;
                            target.block_id
                        })
                    {
                        self.editor_mode = EditorMode::Select {
                            selected_block: Some(block_id),
                            multi_block_selection: None,
                            table_row_selection: None,
                        };
                        self.table_row_boundary_exit = None;
                        let mut inv = InvalidationSet::new();
                        inv.add_viewport();
                        return CommandResult::success(inv);
                    }
                }
            }
        }
        if matches!(self.view_mode, ViewMode::SinglePage(_)) {
            self.single_page_cursor_context =
                crate::core::view_mode::SinglePageCursorContext::MainContent;
        }

        CommandResult::success(InvalidationSet::new())
    }

    pub(in crate::core::commands) fn execute_select_home(&mut self) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        if matches!(
            self.view_mode,
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. }
        ) {
            return self.select_property_boundary(true);
        }

        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            return self.select_namespace_tag_boundary(true);
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return self.select_tasks_boundary(true);
        }

        if matches!(self.view_mode, ViewMode::SinglePage(_)) {
            let Some(target) = self.single_page_home_target() else {
                return CommandResult::success(InvalidationSet::new());
            };
            self.single_page_cursor_context = target.context;
            self.editor_mode = EditorMode::Select {
                selected_block: Some(target.block_id),
                multi_block_selection: None,
                table_row_selection: None,
            };
            let inv = super::selection_state_invalidations(&previous_mode, &self.editor_mode);
            return CommandResult::success_with_scroll(inv, 0);
        }

        let target = match self.editor_mode.selected_block() {
            Some(current) => self.container_first_normal_block(current),
            None => {
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.first_block_in_view()
            }
        };

        let Some(block_id) = target else {
            return CommandResult::success(InvalidationSet::new());
        };

        if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
            self.stream_cursor_context = crate::core::view_mode::StreamCursorContext::MainContent;
        }
        self.editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        };

        let inv = super::selection_state_invalidations(&previous_mode, &self.editor_mode);
        CommandResult::success(inv)
    }

    pub(in crate::core::commands) fn execute_select_end(&mut self) -> CommandResult {
        if matches!(
            self.view_mode,
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. }
        ) {
            return self.select_property_boundary(false);
        }

        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            return self.select_namespace_tag_boundary(false);
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return self.select_tasks_boundary(false);
        }

        if matches!(self.view_mode, ViewMode::SinglePage(_)) {
            let target = self.single_page_end_target(
                self.editor_mode.selected_block(),
                self.single_page_cursor_context,
            );
            let Some(target) = target else {
                return CommandResult::success(InvalidationSet::new());
            };
            self.single_page_cursor_context = target.context;
            return self.select_target_block(Some(target.block_id));
        }

        let target = match self.editor_mode.selected_block() {
            Some(current) => self.container_end_target(current),
            None => {
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.last_block_in_view()
            }
        };

        self.select_target_block(target)
    }

    pub(in crate::core::commands) fn execute_select_page_up(&mut self) -> CommandResult {
        self.execute_select_page_jump(true)
    }

    pub(in crate::core::commands) fn execute_select_page_down(&mut self) -> CommandResult {
        self.execute_select_page_jump(false)
    }

    fn execute_select_page_jump(&mut self, upward: bool) -> CommandResult {
        if matches!(
            self.view_mode,
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. }
        ) {
            return self.select_property_page_jump(upward);
        }

        if matches!(
            self.view_mode,
            ViewMode::NamespaceTarget { .. } | ViewMode::TagTarget { .. }
        ) {
            return self.select_namespace_tag_page_jump(upward);
        }

        if matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return self.select_tasks_page_jump(upward);
        }

        let Some(mut current) = self.editor_mode.selected_block() else {
            let target = if upward {
                if matches!(self.view_mode, ViewMode::SinglePage(_)) {
                    self.single_page_cursor_context = SinglePageCursorContext::MainContent;
                }
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.first_block_in_view()
            } else {
                if matches!(self.view_mode, ViewMode::SinglePage(_)) {
                    self.single_page_cursor_context = SinglePageCursorContext::MainContent;
                }
                if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
                    self.stream_cursor_context =
                        crate::core::view_mode::StreamCursorContext::MainContent;
                }
                self.last_block_in_view()
            };
            return self.select_target_block(target);
        };

        let viewport_rows = self.selection_jump_viewport_rows.max(1);
        let mut consumed_rows = 0usize;
        let mut moved = false;
        let mut current_single_page_context = self.single_page_cursor_context;
        let mut current_stream_context = self.stream_cursor_context.clone();

        while consumed_rows < viewport_rows {
            let next = match &self.view_mode {
                ViewMode::SinglePage(_) => {
                    let target = if upward {
                        self.previous_block_with_virtual_sections(
                            current,
                            current_single_page_context,
                        )
                    } else {
                        self.next_block_with_virtual_sections(current, current_single_page_context)
                    };
                    target.map(|target| {
                        current_single_page_context = target.context;
                        target.block_id
                    })
                }
                ViewMode::JournalStream { .. } => {
                    let target = if upward {
                        self.previous_stream_nav_target_with_virtual_sections(
                            current,
                            &current_stream_context,
                        )
                    } else {
                        self.next_stream_nav_target_with_virtual_sections(
                            current,
                            &current_stream_context,
                        )
                    };
                    target.map(|target| {
                        current_stream_context = target.context;
                        target.block_id
                    })
                }
                ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. }
                | ViewMode::BlockExcerpt { .. } => None,
            };

            let Some(next_block) = next else {
                break;
            };

            current = next_block;
            consumed_rows += self.block_visual_height_for_jump(next_block);
            moved = true;
        }

        if !moved {
            return CommandResult::success(InvalidationSet::new());
        }

        self.single_page_cursor_context = current_single_page_context;
        self.stream_cursor_context = current_stream_context;
        self.select_target_block(Some(current))
    }

    fn select_tasks_boundary(&mut self, first: bool) -> CommandResult {
        let task_blocks: Vec<BlockId> = self
            .collect_tasks_overview_projection()
            .iter()
            .filter_map(|row| row.source_block_id())
            .collect();
        let target = if first {
            task_blocks.first().copied()
        } else {
            task_blocks.last().copied()
        };
        self.select_target_block(target)
    }

    fn select_property_boundary(&mut self, first: bool) -> CommandResult {
        let row_count = self.property_browse_row_count();
        self.property_browse_row_position = if row_count == 0 {
            None
        } else if first {
            Some(0)
        } else {
            Some(row_count - 1)
        };

        if self.property_browse_row_position.is_none() {
            return CommandResult::success(InvalidationSet::new());
        }

        CommandResult::success(InvalidationSet::new())
    }

    fn select_namespace_tag_boundary(&mut self, first: bool) -> CommandResult {
        let row_count = self.namespace_tag_row_count();
        self.namespace_tag_row_position = if row_count == 0 {
            None
        } else if first {
            Some(0)
        } else {
            Some(row_count - 1)
        };
        self.force_unselected_virtual_mode();
        CommandResult::success(InvalidationSet::new())
    }

    fn select_tasks_page_jump(&mut self, upward: bool) -> CommandResult {
        let task_blocks: Vec<BlockId> = self
            .collect_tasks_overview_projection()
            .iter()
            .filter_map(|row| row.source_block_id())
            .collect();

        let target = match self.editor_mode.selected_block() {
            Some(current) => {
                let Some(index) = task_blocks.iter().position(|&id| id == current) else {
                    return CommandResult::success(InvalidationSet::new());
                };
                let step = self.selection_jump_viewport_rows.max(1);
                let target_index = if upward {
                    index.saturating_sub(step)
                } else {
                    (index + step).min(task_blocks.len().saturating_sub(1))
                };
                task_blocks.get(target_index).copied()
            }
            None => {
                if upward {
                    task_blocks.first().copied()
                } else {
                    task_blocks.last().copied()
                }
            }
        };

        self.select_target_block(target)
    }

    fn select_property_page_jump(&mut self, upward: bool) -> CommandResult {
        let row_count = self.property_browse_row_count();
        let Some(current) =
            remap_property_browse_row_position(row_count, self.property_browse_row_position)
        else {
            return CommandResult::success(InvalidationSet::new());
        };

        let step = self.selection_jump_viewport_rows.max(1);
        let next = if upward {
            current.saturating_sub(step)
        } else {
            (current + step).min(row_count.saturating_sub(1))
        };
        self.property_browse_row_position = Some(next);

        CommandResult::success(InvalidationSet::new())
    }

    fn select_namespace_tag_page_jump(&mut self, upward: bool) -> CommandResult {
        let row_count = self.namespace_tag_row_count();
        let Some(current) =
            remap_namespace_tag_row_position(row_count, self.namespace_tag_row_position)
        else {
            return CommandResult::success(InvalidationSet::new());
        };
        let step = self.selection_jump_viewport_rows.max(1);
        self.namespace_tag_row_position = Some(if upward {
            current.saturating_sub(step)
        } else {
            (current + step).min(row_count - 1)
        });
        self.force_unselected_virtual_mode();
        CommandResult::success(InvalidationSet::new())
    }

    fn select_property_row_relative(
        &mut self,
        delta: isize,
        fallback_to_last: bool,
    ) -> CommandResult {
        let row_count = self.property_browse_row_count();
        if row_count == 0 {
            return CommandResult::success(InvalidationSet::new());
        }

        let current = match self.property_browse_row_position {
            Some(position) => position.min(row_count - 1),
            None if fallback_to_last => row_count - 1,
            None => 0,
        };

        let next = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            (current + delta as usize).min(row_count.saturating_sub(1))
        };
        self.property_browse_row_position = Some(next);

        CommandResult::success(InvalidationSet::new())
    }

    fn select_namespace_tag_row_relative(
        &mut self,
        delta: isize,
        fallback_to_last: bool,
    ) -> CommandResult {
        let row_count = self.namespace_tag_row_count();
        if row_count == 0 {
            self.namespace_tag_row_position = None;
            self.force_unselected_virtual_mode();
            return CommandResult::success(InvalidationSet::new());
        }
        let current = match self.namespace_tag_row_position {
            Some(position) => position.min(row_count - 1),
            None if fallback_to_last => row_count - 1,
            None => 0,
        };
        self.namespace_tag_row_position = Some(if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            (current + delta as usize).min(row_count - 1)
        });
        self.force_unselected_virtual_mode();
        CommandResult::success(InvalidationSet::new())
    }

    fn namespace_tag_row_count(&self) -> usize {
        let link_index = self.link_index.borrow();
        collect_namespace_tag_rows(
            &self.view_mode,
            &self.document,
            &link_index,
            self.backlinks_sort_order,
        )
        .len()
    }

    fn force_unselected_virtual_mode(&mut self) {
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.table_row_boundary_exit = None;
    }

    fn select_target_block(&mut self, target: Option<BlockId>) -> CommandResult {
        let Some(block_id) = target else {
            return CommandResult::success(InvalidationSet::new());
        };

        let previous_mode = self.editor_mode.clone();
        self.editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;
        CommandResult::success(super::selection_state_invalidations(
            &previous_mode,
            &self.editor_mode,
        ))
    }

    fn property_browse_row_count(&self) -> usize {
        match &self.view_mode {
            ViewMode::PropertyKeyTarget { property_key } => {
                let link_index = self.link_index.borrow();
                collect_property_key_rows(&link_index, property_key).len()
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let link_index = self.link_index.borrow();
                collect_property_value_rows(
                    &self.document,
                    &link_index,
                    property_key,
                    property_value,
                )
                .len()
            }
            _ => 0,
        }
    }

    fn container_first_normal_block(&self, current: BlockId) -> Option<BlockId> {
        let page_key = self.selection_container_page_key(current)?;
        self.document
            .get_page(&page_key)
            .and_then(|page| self.document.displayed_root_blocks(page).first().copied())
    }

    fn container_end_target(&mut self, current: BlockId) -> Option<BlockId> {
        let page_key = self.selection_container_page_key(current)?;
        let last_normal = self.last_normal_block_for_page(&page_key)?;
        let last_backlink = self.last_backlink_for_page(&page_key);
        let is_in_backlinks = self.selection_is_in_backlinks(&page_key, current);

        if is_in_backlinks {
            if let Some(backlink) = last_backlink {
                self.set_selection_context_for_target(&page_key, true);
                return Some(backlink);
            }
            self.set_selection_context_for_target(&page_key, false);
            return Some(last_normal);
        }

        if current == last_normal
            && let Some(backlink) = last_backlink
        {
            self.set_selection_context_for_target(&page_key, true);
            return Some(backlink);
        }

        self.set_selection_context_for_target(&page_key, false);
        Some(last_normal)
    }

    fn selection_container_page_key(&self, current: BlockId) -> Option<PageKey> {
        match &self.view_mode {
            ViewMode::SinglePage(page_key) => Some(page_key.clone()),
            ViewMode::JournalStream { .. } => match &self.stream_cursor_context {
                crate::core::view_mode::StreamCursorContext::Backlinks { host_page_key } => {
                    Some(host_page_key.clone())
                }
                crate::core::view_mode::StreamCursorContext::MainContent => self
                    .document
                    .find_page_of_block(&current)
                    .map(|page| page.key.clone()),
            },
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => None,
        }
    }

    fn last_normal_block_for_page(&self, page_key: &PageKey) -> Option<BlockId> {
        let page = self.document.get_page(page_key)?;
        let last_root = self.document.displayed_root_blocks(page).last().copied()?;
        self.deepest_last_descendant(last_root)
    }

    fn selection_is_in_backlinks(&self, page_key: &PageKey, block_id: BlockId) -> bool {
        match &self.view_mode {
            ViewMode::SinglePage(current_page) if current_page == page_key => {
                self.single_page_cursor_context
                    == crate::core::view_mode::SinglePageCursorContext::Backlinks
                    && self
                        .backlink_render_order_for_page(page_key)
                        .contains(&block_id)
            }
            ViewMode::JournalStream { .. } => matches!(
                self.stream_cursor_context,
                crate::core::view_mode::StreamCursorContext::Backlinks { ref host_page_key }
                    if host_page_key == page_key
            ),
            _ => false,
        }
    }

    fn set_selection_context_for_target(&mut self, page_key: &PageKey, backlinks: bool) {
        if matches!(self.view_mode, ViewMode::SinglePage(_)) {
            self.single_page_cursor_context = if backlinks {
                crate::core::view_mode::SinglePageCursorContext::Backlinks
            } else {
                crate::core::view_mode::SinglePageCursorContext::MainContent
            };
        } else if matches!(self.view_mode, ViewMode::JournalStream { .. }) {
            self.stream_cursor_context = if backlinks {
                crate::core::view_mode::StreamCursorContext::Backlinks {
                    host_page_key: page_key.clone(),
                }
            } else {
                crate::core::view_mode::StreamCursorContext::MainContent
            };
        }
    }

    fn block_visual_height_for_jump(&mut self, block_id: BlockId) -> usize {
        self.wrap_block_for(block_id)
            .map(|wrapped| wrapped.rows.len().max(1))
            .unwrap_or(1)
    }
}
