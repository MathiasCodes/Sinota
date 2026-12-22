use super::{TableRowRole, ViewportRenderer};
use crate::core::commands::EditorMode;
use crate::core::commands::structure::selected_markdown_table_body_line_starts;
use crate::core::config::VisualConfig;
use crate::core::document::BlockId;
use crate::core::format::without_numbering_line;
use crate::core::query_block::{
    QueryView, analyze_query_block, execute_query_for_block_with_schemes, format_query_result,
    query_result_list_row_line_starts,
};

impl<'a> ViewportRenderer<'a> {
    pub(super) fn selected_table_body_line_starts(
        document: &crate::core::document::Document,
        editor_mode: &EditorMode,
        config: &VisualConfig,
    ) -> Option<(BlockId, std::collections::HashSet<usize>)> {
        match editor_mode {
            EditorMode::Select {
                selected_block: Some(block_id),
                table_row_selection: Some(selection),
                ..
            } if selection.is_query_result_row() => {
                document.get_block(block_id).and_then(|block| {
                    let text = block.text_content();
                    let query_block = analyze_query_block(&without_numbering_line(&text))?;
                    let ast = query_block.analysis.ok()?;
                    let table = execute_query_for_block_with_schemes(
                        document,
                        *block_id,
                        block.revision,
                        &ast,
                        &config.link_schemes,
                    );
                    let remapped = if selection.source_page_key.is_some() {
                        table
                            .rows
                            .iter()
                            .enumerate()
                            .find(|(_, row)| {
                                selection.matches_query_result_source(
                                    &row.source_page_key,
                                    row.source_block_id,
                                )
                            })
                            .map(|(row_index, row)| {
                                crate::core::commands::types::TableRowSelection::query_result_row_for_source(
                                    row_index,
                                    row.source_page_key.clone(),
                                    row.source_block_id,
                                )
                            })
                    } else {
                        None
                    }
                    .or_else(|| {
                        (!table.rows.is_empty()).then(|| {
                            let row_index = selection.active_row_index().min(table.rows.len() - 1);
                            crate::core::commands::types::TableRowSelection::query_result_row_for_source(
                                row_index,
                                table.rows[row_index].source_page_key.clone(),
                                table.rows[row_index].source_block_id,
                            )
                        })
                    })?;
                    match ast.view {
                        QueryView::Table => {
                            let display_text = format_query_result(
                                &table,
                                ast.view,
                                rust_i18n::t!("query_blocks.empty").as_ref(),
                            );
                            selected_markdown_table_body_line_starts(&display_text, &remapped)
                        }
                        QueryView::List => {
                            let line_starts = query_result_list_row_line_starts(&table);
                            let mut selected = std::collections::HashSet::new();
                            for row_index in remapped.selected_row_range() {
                                selected.insert(*line_starts.get(row_index)?);
                            }
                            Some(selected)
                        }
                    }
                    .map(|line_starts| (*block_id, line_starts))
                })
            }
            EditorMode::Select {
                selected_block: Some(block_id),
                table_row_selection: Some(selection),
                ..
            } => document.get_block(block_id).and_then(|block| {
                selected_markdown_table_body_line_starts(&block.text_content(), selection)
                    .map(|line_starts| (*block_id, line_starts))
            }),
            _ => None,
        }
    }

    /// Check whether a block is selected in Select mode (single or multi-block).
    ///
    /// Includes circular reference detection to prevent infinite loops.
    pub(super) fn is_in_selected_subtree(&self, block_id: BlockId) -> bool {
        match self.editor_mode {
            EditorMode::Select {
                table_row_selection: Some(_),
                ..
            } => false,
            EditorMode::Select {
                multi_block_selection: Some(selection),
                ..
            } => {
                let selected_set: std::collections::HashSet<BlockId> =
                    selection.selected_block_ids.iter().copied().collect();
                if selected_set.contains(&block_id) {
                    return true;
                }

                let mut current = self.document.get_block(&block_id).and_then(|b| b.parent);
                while let Some(parent_id) = current {
                    if selected_set.contains(&parent_id) {
                        return true;
                    }
                    current = self.document.get_block(&parent_id).and_then(|b| b.parent);
                }
                false
            }
            EditorMode::Select { selected_block, .. } => {
                use std::ops::ControlFlow;

                let Some(selected) = *selected_block else {
                    return false;
                };
                if block_id == selected {
                    return true;
                }

                self.document
                    .walk_parent_chain(block_id, |block, _depth| {
                        if block.parent == Some(selected) {
                            ControlFlow::Break(true)
                        } else {
                            ControlFlow::Continue(())
                        }
                    })
                    .unwrap_or(false)
            }
            _ => false,
        }
    }

    pub(super) fn is_selected_table_body_row(
        &self,
        block_id: BlockId,
        line_start: Option<usize>,
        table_row_role: Option<TableRowRole>,
    ) -> Option<bool> {
        let EditorMode::Select {
            selected_block: Some(selected_block),
            table_row_selection: Some(selection),
            ..
        } = self.editor_mode
        else {
            return None;
        };

        if *selected_block != block_id {
            return Some(false);
        }

        let Some(line_start) = line_start else {
            return Some(false);
        };

        let Some((cached_block_id, line_starts)) = &self.selected_table_body_line_starts else {
            return Some(false);
        };
        if *cached_block_id != block_id
            || (!selection.is_query_result_row() && selection.table_start_offset > line_start)
        {
            return Some(false);
        }

        if selection.is_query_result_row() {
            return Some(line_starts.contains(&line_start));
        }

        if table_row_role != Some(TableRowRole::Body) {
            return Some(false);
        }

        Some(line_starts.contains(&line_start))
    }

    pub(super) fn is_visual_row_selected(
        &self,
        block_id: BlockId,
        line_start: Option<usize>,
        table_row_role: Option<TableRowRole>,
    ) -> bool {
        self.is_selected_table_body_row(block_id, line_start, table_row_role)
            .unwrap_or_else(|| self.is_in_selected_subtree(block_id))
    }

    pub(super) fn is_select_mode_cursor_row(
        &self,
        block_id: BlockId,
        line_index: usize,
        line_start: Option<usize>,
        table_row_role: Option<TableRowRole>,
    ) -> bool {
        match self.editor_mode {
            EditorMode::Select { selected_block, .. } => {
                let Some(selected) = selected_block else {
                    return false;
                };
                if *selected != block_id {
                    return false;
                }

                self.is_selected_table_body_row(block_id, line_start, table_row_role)
                    .unwrap_or(line_index == 0)
            }
            _ => false,
        }
    }
}
