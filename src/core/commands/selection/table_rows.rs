use crate::core::commands::structure::{
    first_markdown_table_segment, looks_like_markdown_table_candidate,
};
use crate::core::commands::types::TableRowSelection;
use crate::core::commands::{CommandExecutor, CommandResult, EditorMode};
use crate::core::document::{BlockId, PageKey};
use crate::core::format::without_numbering_line;
use crate::core::query_block::{
    QueryResultTable, analyze_query_block, execute_query_for_block_with_schemes,
};
use crate::core::view_mode::ViewMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core::commands) enum TableRowNavDirection {
    Up,
    Down,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn try_enter_or_step_table_row_selection(
        &mut self,
        direction: TableRowNavDirection,
    ) -> Option<CommandResult> {
        let previous_mode = self.editor_mode.clone();
        if let Some(result) = self.try_enter_or_step_query_result_row_selection(direction) {
            return Some(result);
        }

        if !matches!(
            self.view_mode,
            ViewMode::SinglePage(_)
                | ViewMode::JournalStream { .. }
                | ViewMode::BlockExcerpt { .. }
        ) {
            return None;
        }

        let EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection,
            table_row_selection,
        } = &self.editor_mode
        else {
            return None;
        };

        if multi_block_selection.is_some() {
            return None;
        }

        let block = self.document.get_block(block_id)?;
        let block_text = block.text_content();
        if !looks_like_markdown_table_candidate(&block_text) {
            return None;
        }
        let segment = first_markdown_table_segment(&block_text)?;
        if segment.body_rows.is_empty() {
            return None;
        }

        if self.table_row_boundary_exit == Some((*block_id, direction)) {
            self.table_row_boundary_exit = None;
            return None;
        }

        let active_selection = table_row_selection
            .clone()
            .filter(|selection| selection.table_start_offset == segment.start);

        if let Some(selection) = active_selection {
            let next_row = match direction {
                TableRowNavDirection::Up => selection.active_row_index().checked_sub(1),
                TableRowNavDirection::Down => {
                    let candidate = selection.active_row_index() + 1;
                    (candidate < segment.body_rows.len()).then_some(candidate)
                }
            };

            if let Some(next_row) = next_row {
                self.table_row_boundary_exit = None;
                self.editor_mode.set_table_row_selection(TableRowSelection {
                    table_start_offset: segment.start,
                    anchor_row_index: next_row,
                    head_row_index: next_row,
                    source_page_key: None,
                    source_block_id: None,
                });
            } else {
                self.table_row_boundary_exit = Some((*block_id, direction));
                self.editor_mode.clear_table_row_selection();
            }

            return Some(CommandResult::success(
                super::selection_state_invalidations(&previous_mode, &self.editor_mode),
            ));
        }

        let entry_row = match direction {
            TableRowNavDirection::Up => segment.body_rows.len().saturating_sub(1),
            TableRowNavDirection::Down => 0,
        };
        self.table_row_boundary_exit = None;
        self.editor_mode.set_table_row_selection(TableRowSelection {
            table_start_offset: segment.start,
            anchor_row_index: entry_row,
            head_row_index: entry_row,
            source_page_key: None,
            source_block_id: None,
        });
        Some(CommandResult::success(
            super::selection_state_invalidations(&previous_mode, &self.editor_mode),
        ))
    }

    fn try_enter_or_step_query_result_row_selection(
        &mut self,
        direction: TableRowNavDirection,
    ) -> Option<CommandResult> {
        let previous_mode = self.editor_mode.clone();
        if !matches!(
            self.view_mode,
            ViewMode::SinglePage(_)
                | ViewMode::JournalStream { .. }
                | ViewMode::BlockExcerpt { .. }
        ) {
            return None;
        }

        let EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection,
            table_row_selection,
        } = &self.editor_mode
        else {
            return None;
        };
        if multi_block_selection.is_some() {
            return None;
        }

        let table = self.query_result_table_for_block(*block_id)?;
        if table.rows.is_empty() {
            return None;
        }

        if self.table_row_boundary_exit == Some((*block_id, direction)) {
            self.table_row_boundary_exit = None;
            return None;
        }

        let previous_query_selection = table_row_selection
            .clone()
            .filter(TableRowSelection::is_query_result_row);
        let active_selection = previous_query_selection
            .as_ref()
            .and_then(|selection| remap_query_result_row_selection(selection, &table));

        if let (Some(previous), Some(remapped)) = (&previous_query_selection, &active_selection)
            && previous != remapped
        {
            self.table_row_boundary_exit = None;
            self.editor_mode.set_table_row_selection(remapped.clone());
            return Some(CommandResult::success(
                super::selection_state_invalidations(&previous_mode, &self.editor_mode),
            ));
        }

        let next_row = if let Some(selection) = active_selection {
            match direction {
                TableRowNavDirection::Up => selection.active_row_index().checked_sub(1),
                TableRowNavDirection::Down => {
                    let candidate = selection.active_row_index() + 1;
                    (candidate < table.rows.len()).then_some(candidate)
                }
            }
        } else {
            Some(match direction {
                TableRowNavDirection::Up => table.rows.len().saturating_sub(1),
                TableRowNavDirection::Down => 0,
            })
        };

        if let Some(row_index) = next_row {
            self.table_row_boundary_exit = None;
            let row = &table.rows[row_index];
            self.editor_mode.set_table_row_selection(
                TableRowSelection::query_result_row_for_source(
                    row_index,
                    row.source_page_key.clone(),
                    row.source_block_id,
                ),
            );
        } else {
            self.table_row_boundary_exit = Some((*block_id, direction));
            self.editor_mode.clear_table_row_selection();
        }

        Some(CommandResult::success(
            super::selection_state_invalidations(&previous_mode, &self.editor_mode),
        ))
    }

    pub(in crate::core::commands) fn query_result_table_for_block(
        &self,
        block_id: BlockId,
    ) -> Option<QueryResultTable> {
        let block = self.document.get_block(&block_id)?;
        let query_block = analyze_query_block(&without_numbering_line(&block.text_content()))?;
        let ast = query_block.analysis.ok()?;
        Some(execute_query_for_block_with_schemes(
            &self.document,
            block_id,
            block.revision,
            &ast,
            self.link_schemes.as_ref(),
        ))
    }

    pub(in crate::core::commands) fn remap_query_result_row_selection(
        &self,
        block_id: BlockId,
        selection: &TableRowSelection,
    ) -> Option<TableRowSelection> {
        if !selection.is_query_result_row() {
            return None;
        }
        let table = self.query_result_table_for_block(block_id)?;
        remap_query_result_row_selection(selection, &table)
    }

    pub(in crate::core::commands) fn selected_query_result_source(
        &self,
    ) -> Option<(PageKey, Option<BlockId>)> {
        let EditorMode::Select {
            selected_block: Some(block_id),
            table_row_selection: Some(selection),
            ..
        } = &self.editor_mode
        else {
            return None;
        };
        let selection = self.remap_query_result_row_selection(*block_id, selection)?;
        selection
            .source_page_key
            .map(|source_page_key| (source_page_key, selection.source_block_id))
    }

    pub(in crate::core::commands) fn has_selected_query_result_row_selection(&self) -> bool {
        matches!(
            &self.editor_mode,
            EditorMode::Select {
                table_row_selection: Some(selection),
                ..
            } if selection.is_query_result_row()
        )
    }

    pub(in crate::core::commands) fn try_extend_table_row_selection(
        &mut self,
        direction: TableRowNavDirection,
    ) -> Option<CommandResult> {
        let previous_mode = self.editor_mode.clone();
        let EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection,
            table_row_selection,
        } = &self.editor_mode
        else {
            return None;
        };

        if multi_block_selection.is_some() {
            return None;
        }

        let selection = table_row_selection.clone()?;
        let block = self.document.get_block(block_id)?;
        let block_text = block.text_content();
        if !looks_like_markdown_table_candidate(&block_text) {
            return None;
        }
        let segment = first_markdown_table_segment(&block_text)?;
        if segment.start != selection.table_start_offset || segment.body_rows.is_empty() {
            return None;
        }

        let next_head = match direction {
            TableRowNavDirection::Up => selection.head_row_index.saturating_sub(1),
            TableRowNavDirection::Down => {
                (selection.head_row_index + 1).min(segment.body_rows.len().saturating_sub(1))
            }
        };

        self.table_row_boundary_exit = None;
        self.editor_mode.set_table_row_selection(TableRowSelection {
            table_start_offset: selection.table_start_offset,
            anchor_row_index: selection.anchor_row_index,
            head_row_index: next_head,
            source_page_key: None,
            source_block_id: None,
        });

        Some(CommandResult::success(
            super::selection_state_invalidations(&previous_mode, &self.editor_mode),
        ))
    }
}

pub(in crate::core::commands) fn remap_query_result_row_selection(
    previous: &TableRowSelection,
    table: &QueryResultTable,
) -> Option<TableRowSelection> {
    if table.rows.is_empty() {
        return None;
    }

    if previous.source_page_key.is_some()
        && let Some((row_index, row)) = table.rows.iter().enumerate().find(|(_, row)| {
            previous.matches_query_result_source(&row.source_page_key, row.source_block_id)
        })
    {
        return Some(TableRowSelection::query_result_row_for_source(
            row_index,
            row.source_page_key.clone(),
            row.source_block_id,
        ));
    }

    let row_index = previous.active_row_index().min(table.rows.len() - 1);
    Some(TableRowSelection::query_result_row_for_source(
        row_index,
        table.rows[row_index].source_page_key.clone(),
        table.rows[row_index].source_block_id,
    ))
}
