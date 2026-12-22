// Tasks Overview command implementations
//
// Responsibilities:
// - Open virtual Tasks Overview view
// - Open selected task source from overview
// - Remap overview selection after source-task mutations

use super::executor::CommandExecutor;
use super::types::{CommandResult, EditorMode, InvalidationSet};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::end_before_numbering_line;
use crate::core::view_mode::{TasksOverviewProjectionRow, ViewMode, parse_journal_date};

impl CommandExecutor {
    pub(crate) fn selected_tasks_overview_source(&self) -> Option<(PageKey, BlockId)> {
        if !matches!(self.view_mode, ViewMode::TasksOverview { .. }) {
            return None;
        }
        let EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } = self.editor_mode
        else {
            return None;
        };
        let projected = self.collect_tasks_overview_projection();
        if !projected.iter().any(|row| {
            matches!(row, TasksOverviewProjectionRow::Task { source_block_id, .. } if *source_block_id == block_id)
        }) {
            return None;
        }
        let page_key = self.document.find_page_of_block(&block_id)?.key.clone();
        Some((page_key, block_id))
    }

    pub(super) fn execute_open_tasks_overview(&mut self) -> CommandResult {
        if !self.tasks_config.enabled {
            return CommandResult::failure();
        }

        self.push_to_navigation_history();

        let rows = self.collect_tasks_overview_projection();
        let selected_block = rows.iter().find_map(|row| match row {
            crate::core::view_mode::TasksOverviewProjectionRow::Task {
                source_block_id, ..
            } => Some(*source_block_id),
            _ => None,
        });

        self.view_mode = ViewMode::tasks_overview(self.tasks_config.page_title.clone());
        self.editor_mode = EditorMode::Select {
            selected_block,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(super) fn execute_open_task_source_from_selection(&mut self) -> CommandResult {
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
                return self.open_selected_property_value_target(
                    property_key.to_string(),
                    property_value.to_string(),
                );
            }
            if let Some(page_key) = identity.source_page_key() {
                return self.open_selected_property_source_page(page_key.clone());
            }
        }

        let (source_page_key, source_block_id) = match &self.view_mode {
            ViewMode::TasksOverview { .. } => match self.selected_tasks_overview_source() {
                Some(source) => source,
                None => return CommandResult::failure(),
            },
            ViewMode::PropertyKeyTarget { .. } | ViewMode::PropertyValueTarget { .. } => {
                return CommandResult::failure();
            }
            _ => return CommandResult::failure(),
        };

        let end_offset = match self.document.get_block(&source_block_id) {
            Some(block) => end_before_numbering_line(&block.text_content()),
            None => return CommandResult::failure(),
        };

        self.push_to_navigation_history();

        // Journal-source tasks should open in JournalStream mode (not SinglePage).
        if source_page_key.is_journal()
            && let Some(date) = parse_journal_date(source_page_key.as_str())
        {
            let jump_result = self.execute_jump_to_journal_date(date);
            if !jump_result.success {
                return jump_result;
            }
            self.expand_collapsed_ancestors_for_block(source_block_id);
            self.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(source_block_id, end_offset),
                char_selection: None,
            };
            self.leave_hidden_frontmatter();

            let mut invalidations = jump_result.invalidations;
            invalidations.add_viewport();
            return CommandResult::success(invalidations);
        }

        self.view_mode = ViewMode::single_page(source_page_key);
        self.expand_collapsed_ancestors_for_block(source_block_id);
        self.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(source_block_id, end_offset),
            char_selection: None,
        };
        self.property_browse_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(super) fn open_selected_property_value_target(
        &mut self,
        property_key: String,
        property_value: String,
    ) -> CommandResult {
        let new_view_mode =
            ViewMode::property_value_target(property_key.clone(), property_value.clone());
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = Some(0);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(super) fn open_selected_property_source_page(
        &mut self,
        page_key: PageKey,
    ) -> CommandResult {
        let new_view_mode = ViewMode::single_page(page_key);
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }
        self.view_mode = new_view_mode;
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.property_browse_row_position = None;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();
        CommandResult::success(invalidations)
    }

    pub(super) fn remap_tasks_overview_selection_after_rebuild(
        &mut self,
        previous_selected: Option<BlockId>,
        previous_rows: &[TasksOverviewProjectionRow],
    ) {
        let ViewMode::TasksOverview { .. } = &self.view_mode else {
            return;
        };

        let next_rows = self.collect_tasks_overview_projection();
        let previous_ids: Vec<_> = previous_rows
            .iter()
            .filter_map(TasksOverviewProjectionRow::source_block_id)
            .collect();
        let next_ids: Vec<_> = next_rows
            .iter()
            .filter_map(TasksOverviewProjectionRow::source_block_id)
            .collect();
        let remapped = previous_selected
            .filter(|id| next_ids.contains(id))
            .or_else(|| {
                let index = previous_ids
                    .iter()
                    .position(|id| Some(*id) == previous_selected)?;
                next_ids
                    .get(index.min(next_ids.len().saturating_sub(1)))
                    .copied()
            })
            .or_else(|| next_ids.first().copied());

        self.editor_mode = EditorMode::Select {
            selected_block: remapped,
            multi_block_selection: None,
            table_row_selection: None,
        };
    }

    pub(super) fn remap_tasks_overview_selection_after_projection_option_change(
        &mut self,
        previous_selected: Option<BlockId>,
        previous_rows: &[TasksOverviewProjectionRow],
    ) {
        let ViewMode::TasksOverview { .. } = &self.view_mode else {
            return;
        };
        let next_ids: Vec<_> = self
            .collect_tasks_overview_projection()
            .iter()
            .filter_map(TasksOverviewProjectionRow::source_block_id)
            .collect();
        let previous_ids: Vec<_> = previous_rows
            .iter()
            .filter_map(TasksOverviewProjectionRow::source_block_id)
            .collect();
        let remapped = previous_selected
            .filter(|id| next_ids.contains(id))
            .or_else(|| {
                let previous_index = previous_ids
                    .iter()
                    .position(|id| Some(*id) == previous_selected)?;
                next_ids
                    .get(previous_index.min(next_ids.len().saturating_sub(1)))
                    .copied()
            });
        self.editor_mode = EditorMode::Select {
            selected_block: remapped,
            multi_block_selection: None,
            table_row_selection: None,
        };
    }
}
