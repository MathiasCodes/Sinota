//! Stream visual row building for journal stream mode.
//!
//! This module contains the `build_stream_visual_rows` method and its helpers,
//! extracted from viewport.rs to reduce file size.

use crate::core::commands::EditorMode;
use crate::core::view_mode::StreamCursorContext;
use crate::render::wrap::RenderMode;
use crate::ui::renderer::helpers::{calculate_indent_and_bullet, terminal_safe_display_width};
use crate::ui::renderer::types::{
    EMPTY_ROW_TEXT, QuoteRowKind, StreamVisualRow, VisualRow, VisualRowKind, VisualSpan,
};
use ratatui::style::Style;
use std::borrow::Cow;

use super::ViewportRenderer;
use super::block_rows::{
    BlockRowPath, BlockRowSource, CodeFooterGap, CodeHeaderSelection, RowCursorProbe,
};

impl<'a> ViewportRenderer<'a> {
    /// Build stream visual rows from stream blocks.
    /// Returns (rows, cursor_position, had_error) where cursor is only on content rows.
    pub fn build_stream_visual_rows(
        &mut self,
        stream_blocks: &[crate::core::view_mode::StreamBlock],
    ) -> (Vec<StreamVisualRow>, Option<(usize, usize)>, bool) {
        use crate::core::view_mode::StreamBlock;

        self.reset_parent_focus_connector_state();

        let mut rows = Vec::new();
        let mut cursor_pos: Option<(usize, usize)> = None;
        let mut had_error = false;

        // Track if previous stream block was a date header (for heading spacing suppression)
        let mut prev_was_date_header = false;

        // Track current date for backlinks
        let mut current_date: Option<chrono::NaiveDate> = None;

        for stream_block in stream_blocks {
            match stream_block {
                StreamBlock::DateHeader(date) => {
                    // Before rendering new date header, add backlinks for previous day
                    if let Some(prev_date) = current_date
                        && let Some(backlinks_rows) = self.build_backlinks_for_stream_day(prev_date)
                    {
                        let start_idx = rows.len();
                        rows.extend(backlinks_rows);
                        let host_page_key = crate::core::document::PageKey::from_name(
                            &crate::core::journal::format_journal_filename(prev_date),
                        );
                        self.map_stream_cursor_in_rows(
                            &rows,
                            start_idx,
                            &StreamCursorContext::Backlinks { host_page_key },
                            &mut cursor_pos,
                        );
                    }

                    // Update current date
                    current_date = Some(*date);

                    rows.extend(StreamVisualRow::date_header(
                        *date,
                        &self.config.date_header,
                        self.wrap_width,
                    ));
                    prev_was_date_header = true;
                }
                StreamBlock::ContentBlock { block_id, .. } => {
                    let block_id = *block_id;
                    let block = if let Some(b) = self.document.get_block(&block_id) {
                        b
                    } else {
                        continue;
                    };
                    let revision = block.revision;
                    let wrapped = match self.get_or_wrap_block(block_id) {
                        Ok(w) => w,
                        Err(err) => {
                            had_error = true;
                            let selected = self.is_in_selected_subtree(block_id);
                            rows.push(StreamVisualRow::content(
                                self.handle_wrap_error(err, block_id, selected),
                            ));
                            prev_was_date_header = false;
                            continue;
                        }
                    };
                    let depth = self.calculate_depth(block_id);
                    let display_text = self.get_block_display_text(block);
                    let is_select_mode = matches!(self.editor_mode, EditorMode::Select { .. });
                    let is_display_mode =
                        wrapped.render_mode == RenderMode::NonFocusedDisplay || is_select_mode;
                    let render_source_text = if is_display_mode {
                        self.get_non_focused_display_text(block_id, block.revision, &display_text)
                    } else {
                        display_text.clone()
                    };
                    let parsed = self
                        .format_cache
                        .get_or_parse(
                            block_id,
                            block.revision,
                            &render_source_text,
                            &self.config.link_schemes,
                        )
                        .clone();
                    let heading_level = parsed.heading.as_ref().map(|h| h.level);

                    // Suppress heading spacing if this is the first block after a date header
                    let suppress_heading_spacing = prev_was_date_header;
                    prev_was_date_header = false;

                    // Add heading spacing above
                    self.add_stream_heading_spacing_above(
                        &mut rows,
                        block_id,
                        block,
                        &wrapped,
                        heading_level,
                        depth,
                        suppress_heading_spacing,
                    );

                    if parsed.horizontal_rule && is_display_mode {
                        rows.push(StreamVisualRow::content(self.build_horizontal_rule_row(
                            block_id,
                            depth,
                            self.is_in_selected_subtree(block_id),
                            block.collapsed,
                        )));
                        continue;
                    }

                    // Build content rows
                    let block_rows_start = rows.len();
                    self.build_stream_content_rows(
                        &mut rows,
                        &mut cursor_pos,
                        block_id,
                        block,
                        revision,
                        &wrapped,
                        &parsed,
                        heading_level,
                        depth,
                        &render_source_text,
                        is_display_mode,
                    );
                    if is_display_mode {
                        let prior_anchor = cursor_pos
                            .and_then(|(index, _)| rows.get(index))
                            .and_then(|row| match row {
                                StreamVisualRow::Content(row) if row.block_id == block_id => {
                                    Some((row.line_index, row.table_row_role, row.selected))
                                }
                                _ => None,
                            });
                        had_error |= self.replace_stream_mermaid_rows(
                            &mut rows,
                            block_rows_start,
                            &wrapped,
                            &render_source_text,
                            block_id,
                            depth,
                            block.collapsed,
                        );
                        // Derive the cursor from this post-splice occurrence.
                        // Never use a row index captured before replacement:
                        // the splice may have removed many rows. Only the
                        // main-content occurrence may anchor here; a
                        // Backlinks cursor must stay on its Backlinks row.
                        if self.stream_context_matches(&StreamCursorContext::MainContent)
                            && matches!(self.editor_mode, EditorMode::Select { selected_block: Some(id), .. } if *id == block_id)
                        {
                            let occurrence_end = rows[block_rows_start..]
                                .iter()
                                .position(|row| {
                                    !matches!(row,
                                    StreamVisualRow::Content(row) if row.block_id == block_id)
                                })
                                .map_or(rows.len(), |offset| block_rows_start + offset);
                            let occurrence = &rows[block_rows_start..occurrence_end];
                            let previous_anchor = prior_anchor.and_then(|(line, role, selected)| {
                                occurrence.iter().position(|candidate| matches!(candidate,
                                    StreamVisualRow::Content(row) if row.block_id == block_id
                                        && row.line_index == line
                                        && row.table_row_role == role
                                        && row.selected == selected
                                        && row.kind != crate::ui::renderer::VisualRowKind::MermaidDiagram))
                            });
                            let has_table_row_navigation = matches!(
                                self.editor_mode,
                                EditorMode::Select {
                                    table_row_selection: Some(_),
                                    ..
                                }
                            );
                            let selected_table_row = has_table_row_navigation
                                .then(|| {
                                    occurrence.iter().position(|row| {
                                        matches!(row,
                                        StreamVisualRow::Content(row)
                                            if row.selected && row.table_row_role.is_some())
                                    })
                                })
                                .flatten();
                            let diagram_row = occurrence.iter().position(|row| matches!(row,
                                StreamVisualRow::Content(row)
                                    if row.kind == crate::ui::renderer::VisualRowKind::MermaidDiagram));
                            // A block whose first line is a hidden code fence has
                            // no line-0 row; anchor it on its first text row.
                            let first_text_row = occurrence.iter().position(|row| matches!(row,
                                StreamVisualRow::Content(row)
                                    if row.line_index != usize::MAX
                                        && row.kind != crate::ui::renderer::VisualRowKind::MermaidDiagram));
                            if let Some(offset) = selected_table_row
                                .or(previous_anchor)
                                .or(diagram_row)
                                .or(first_text_row)
                            {
                                cursor_pos = Some((block_rows_start + offset, 0));
                            }
                        }
                    }
                }
            }
        }

        // Add backlinks for the last day
        if let Some(last_date) = current_date
            && let Some(backlinks_rows) = self.build_backlinks_for_stream_day(last_date)
        {
            let start_idx = rows.len();
            rows.extend(backlinks_rows);
            let host_page_key = crate::core::document::PageKey::from_name(
                &crate::core::journal::format_journal_filename(last_date),
            );
            self.map_stream_cursor_in_rows(
                &rows,
                start_idx,
                &StreamCursorContext::Backlinks { host_page_key },
                &mut cursor_pos,
            );
        }

        (rows, cursor_pos, had_error)
    }

    /// Apply the shared Mermaid row replacement to this particular stream
    /// occurrence. Keeping the occurrence slice local preserves stream row
    /// metadata (date headers, backlinks context, and row ordering).
    #[allow(clippy::too_many_arguments)]
    fn replace_stream_mermaid_rows(
        &mut self,
        rows: &mut Vec<StreamVisualRow>,
        start: usize,
        wrapped: &crate::render::wrap::WrappedBlock,
        source_text: &str,
        block_id: crate::core::document::BlockId,
        depth: usize,
        collapsed: bool,
    ) -> bool {
        let mut occurrence_rows: Vec<VisualRow> = rows[start..]
            .iter()
            .filter_map(|row| match row {
                StreamVisualRow::Content(row) => Some(row.clone()),
                _ => None,
            })
            .collect();
        let (coordinate_text, resolved_refs) =
            crate::core::format::resolve_block_refs_in_text_with_visibility(
                source_text,
                |id| self.document.resolve_block_text(id),
                &self.config.links.markers,
            );
        let line_meta = super::page_rows::project_source_line_meta(
            source_text,
            &coordinate_text,
            &resolved_refs,
        );
        let display_to_raw = wrapped
            .display_mapping
            .as_ref()
            .map(|mapping| &mapping.display_to_raw);
        let selected = self.is_in_selected_subtree(block_id);
        let had_error = self.replace_mermaid_snippet_rows(
            &mut occurrence_rows,
            0,
            wrapped,
            &line_meta,
            display_to_raw,
            source_text,
            &resolved_refs,
            block_id,
            depth,
            collapsed,
            selected,
        );
        rows.splice(
            start..,
            occurrence_rows.into_iter().map(StreamVisualRow::content),
        );
        had_error
    }

    /// Add heading spacing rows above a stream content block.
    #[allow(clippy::too_many_arguments)]
    fn add_stream_heading_spacing_above(
        &mut self,
        rows: &mut Vec<StreamVisualRow>,
        block_id: crate::core::document::BlockId,
        block: &crate::core::document::Block,
        wrapped: &crate::render::wrap::WrappedBlock,
        heading_level: Option<u8>,
        depth: usize,
        suppress_spacing: bool,
    ) {
        let Some(level) = heading_level else { return };
        if suppress_spacing {
            return;
        }

        let Some(cfg) = self.get_heading_config(level).cloned() else {
            return;
        };

        // Add spacing above
        for _ in 0..cfg.above {
            let parent_focus_connector = self.parent_focus_connector_before_block_start(block_id);
            rows.push(StreamVisualRow::content(VisualRow {
                block_id,
                line_index: usize::MAX,
                text: Cow::Borrowed(EMPTY_ROW_TEXT),
                depth: 0,
                spans: Vec::new(),
                code_block_role: None,
                code_block_language: None,
                code_line_number: None,
                code_total_lines: None,
                table_row_role: None,
                inline_images: Vec::new(),
                kind: VisualRowKind::Spacing,
                selected: self.is_in_selected_subtree(block_id),
                collapsed: block.collapsed,
                parent_focus_connector,
                quote_kind: QuoteRowKind::None,
                task_table: None,
            }));
        }

        // Add separator above if enabled
        if cfg.separator_above.enabled {
            let bullet_prefix = if block.collapsed {
                self.config.collapsed_bullet.as_str()
            } else {
                self.config.standard_bullet.as_str()
            };
            let (_, _, prefix_width) =
                calculate_indent_and_bullet(depth, 1, bullet_prefix, self.config);
            let separator_width = match cfg.separator_above.width {
                crate::core::config::SeparatorWidth::Full => self.wrap_width + prefix_width,
                crate::core::config::SeparatorWidth::Text => {
                    if let Some(first_row) = wrapped.rows.first() {
                        let first_line_text =
                            &wrapped.text[first_row.start_byte..first_row.end_byte];
                        unicode_width::UnicodeWidthStr::width(first_line_text)
                    } else {
                        self.wrap_width
                    }
                }
            };
            let separator_text = cfg.separator_above.char.to_string().repeat(separator_width);
            let mut separator_spans = Vec::new();
            if let Some(color) = &cfg.separator_above.color
                && let Some(fg) = color.to_ratatui_color()
            {
                separator_spans.push(VisualSpan {
                    start: 0,
                    end: separator_text.len(),
                    style: Style::default().fg(fg),
                });
            }
            rows.push(StreamVisualRow::content(VisualRow {
                block_id,
                line_index: match cfg.separator_above.width {
                    crate::core::config::SeparatorWidth::Full => 0,
                    crate::core::config::SeparatorWidth::Text => 1,
                },
                text: Cow::Owned(separator_text),
                depth,
                spans: separator_spans,
                code_block_role: None,
                code_block_language: None,
                code_line_number: None,
                code_total_lines: None,
                table_row_role: None,
                inline_images: Vec::new(),
                kind: VisualRowKind::HeadingSeparator,
                selected: self.is_in_selected_subtree(block_id),
                collapsed: block.collapsed,
                parent_focus_connector: self.parent_focus_connector_before_block_start(block_id),
                quote_kind: QuoteRowKind::None,
                task_table: None,
            }));
        }
    }

    /// Build content rows for a stream block.
    #[allow(clippy::too_many_arguments)]
    fn build_stream_content_rows(
        &mut self,
        rows: &mut Vec<StreamVisualRow>,
        cursor_pos: &mut Option<(usize, usize)>,
        block_id: crate::core::document::BlockId,
        block: &crate::core::document::Block,
        revision: u64,
        wrapped: &crate::render::wrap::WrappedBlock,
        parsed: &crate::core::format::ParsedBlock,
        heading_level: Option<u8>,
        depth: usize,
        display_text: &str,
        is_display_mode: bool,
    ) {
        let layout = self.block_row_layout(block, wrapped, display_text, is_display_mode);
        let mut block_rows = Vec::new();
        let mut probes = Vec::new();
        // The code-footer gap is scoped to this block.
        self.build_block_rows(
            &mut block_rows,
            &BlockRowSource {
                wrapped,
                block_id,
                depth,
                collapsed: block.collapsed,
                revision,
                render_source_text: display_text,
                parsed,
                is_display_mode,
                layout: &layout,
            },
            BlockRowPath {
                code_header_selection: CodeHeaderSelection::PerRow,
                footer_gap: &mut CodeFooterGap::default(),
                cursor_probes: Some(&mut probes),
            },
        );

        let base = rows.len();
        for probe in &probes {
            if let Some(col) = self.stream_main_cursor_column(block_id, wrapped, probe) {
                *cursor_pos = Some((base + probe.output_index, col));
            }
        }
        rows.extend(block_rows.into_iter().map(StreamVisualRow::content));

        rows.extend(
            self.derived_duration_rows(block, depth)
                .into_iter()
                .map(StreamVisualRow::content),
        );

        // Add separator and spacing below heading
        self.add_stream_heading_spacing_below(rows, block_id, block, wrapped, heading_level, depth);
    }

    /// Cursor column when the main-content cursor sits on the probed row.
    fn stream_main_cursor_column(
        &self,
        block_id: crate::core::document::BlockId,
        wrapped: &crate::render::wrap::WrappedBlock,
        probe: &RowCursorProbe,
    ) -> Option<usize> {
        if !self.stream_context_matches(&StreamCursorContext::MainContent) {
            return None;
        }
        match self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                let cursor_byte = cursor.byte_offset;
                (cursor.block_id == block_id
                    && cursor_byte >= probe.start_byte
                    && cursor_byte <= probe.end_byte)
                    .then(|| {
                        terminal_safe_display_width(&wrapped.text[probe.start_byte..cursor_byte])
                    })
            }
            EditorMode::Select { selected_block, .. } => (selected_block.is_some()
                && self.is_select_mode_cursor_row(
                    block_id,
                    probe.line_index,
                    probe.line_start,
                    probe.table_row_role,
                ))
            .then_some(0),
            EditorMode::Visual { .. } => None,
        }
    }

    /// Add heading spacing below a stream content block.
    fn add_stream_heading_spacing_below(
        &mut self,
        rows: &mut Vec<StreamVisualRow>,
        block_id: crate::core::document::BlockId,
        block: &crate::core::document::Block,
        wrapped: &crate::render::wrap::WrappedBlock,
        heading_level: Option<u8>,
        depth: usize,
    ) {
        let Some(level) = heading_level else { return };
        let Some(cfg) = self.get_heading_config(level).cloned() else {
            return;
        };

        // Add separator below
        if cfg.separator_below.enabled {
            let bullet_prefix = if block.collapsed {
                self.config.collapsed_bullet.as_str()
            } else {
                self.config.standard_bullet.as_str()
            };
            let (_, _, prefix_width) =
                calculate_indent_and_bullet(depth, 1, bullet_prefix, self.config);
            let separator_width = match cfg.separator_below.width {
                crate::core::config::SeparatorWidth::Full => self.wrap_width + prefix_width,
                crate::core::config::SeparatorWidth::Text => {
                    if let Some(first_row) = wrapped.rows.first() {
                        let first_line_text =
                            &wrapped.text[first_row.start_byte..first_row.end_byte];
                        unicode_width::UnicodeWidthStr::width(first_line_text)
                    } else {
                        self.wrap_width
                    }
                }
            };
            let separator_text = cfg.separator_below.char.to_string().repeat(separator_width);
            let mut separator_spans = Vec::new();
            if let Some(color) = &cfg.separator_below.color
                && let Some(fg) = color.to_ratatui_color()
            {
                separator_spans.push(VisualSpan {
                    start: 0,
                    end: separator_text.len(),
                    style: Style::default().fg(fg),
                });
            }
            rows.push(StreamVisualRow::content(VisualRow {
                block_id,
                line_index: match cfg.separator_below.width {
                    crate::core::config::SeparatorWidth::Full => 0,
                    crate::core::config::SeparatorWidth::Text => 1,
                },
                text: Cow::Owned(separator_text),
                depth,
                spans: separator_spans,
                code_block_role: None,
                code_block_language: None,
                code_line_number: None,
                code_total_lines: None,
                table_row_role: None,
                inline_images: Vec::new(),
                kind: VisualRowKind::HeadingSeparator,
                selected: self.is_in_selected_subtree(block_id),
                collapsed: block.collapsed,
                parent_focus_connector: self.parent_focus_connector_for_row(block_id, usize::MAX),
                quote_kind: QuoteRowKind::None,
                task_table: None,
            }));
        }

        // Add spacing below
        for _ in 0..cfg.below {
            let parent_focus_connector = self.parent_focus_connector_for_row(block_id, usize::MAX);
            rows.push(StreamVisualRow::content(VisualRow {
                block_id,
                line_index: usize::MAX,
                text: Cow::Borrowed(EMPTY_ROW_TEXT),
                depth: 0,
                spans: Vec::new(),
                code_block_role: None,
                code_block_language: None,
                code_line_number: None,
                code_total_lines: None,
                table_row_role: None,
                inline_images: Vec::new(),
                kind: VisualRowKind::Spacing,
                selected: self.is_in_selected_subtree(block_id),
                collapsed: block.collapsed,
                parent_focus_connector,
                quote_kind: QuoteRowKind::None,
                task_table: None,
            }));
        }
    }

    /// Build backlinks section for a stream day.
    pub(super) fn build_backlinks_for_stream_day(
        &mut self,
        date: chrono::NaiveDate,
    ) -> Option<Vec<StreamVisualRow>> {
        // Convert date to PageKey
        let page_name = crate::core::journal::format_journal_filename(date);
        let page_key = crate::core::document::PageKey::from_name(&page_name);

        // Query backlinks for this day
        let backlink_ids = self.link_index.get_page_backlinks(&page_key);

        if backlink_ids.is_empty() {
            return None;
        }

        // Group backlinks by source page
        let grouped_backlinks = self.group_backlinks_by_page(&backlink_ids);

        let mut rows = Vec::new();

        // Add spacing before backlinks section
        rows.push(StreamVisualRow::BacklinksSpacing);

        // Add section header
        rows.push(StreamVisualRow::BacklinksHeader {
            text: "Backlinks".to_string(),
            style: ratatui::style::Style::default()
                .fg(ratatui::style::Color::DarkGray)
                .add_modifier(ratatui::style::Modifier::ITALIC),
            is_section_header: true,
        });

        // Render each group
        for (source_page_key, block_ids) in grouped_backlinks {
            let source_page_name = self
                .document
                .get_page(&source_page_key)
                .map(|p| p.display_name.clone())
                .unwrap_or_else(|| source_page_key.as_str().to_string());

            rows.push(StreamVisualRow::BacklinksHeader {
                text: source_page_name,
                style: ratatui::style::Style::default()
                    .fg(ratatui::style::Color::Gray)
                    .add_modifier(ratatui::style::Modifier::ITALIC),
                is_section_header: false,
            });

            for block_id in block_ids {
                let saved_page_search = self.page_search;
                self.page_search = None;
                let block_rows = self.render_block_with_children(&block_id);
                self.page_search = saved_page_search;
                for visual_row in block_rows {
                    rows.push(StreamVisualRow::content(visual_row));
                }
            }
        }

        Some(rows)
    }
}
