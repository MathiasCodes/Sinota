//! Page visual row building for single-page mode.
//!
//! This module contains the `build_visual_rows`, `build_page_visual_rows`,
//! and `build_tasks_overview_visual_rows` methods, extracted from viewport.rs
//! to reduce file size.

use super::cockpit_table::{COCKPIT_TASK_DEPTH, CockpitLayout};
use crate::core::commands::EditorMode;
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::{
    NamespaceTagRow, PropertyBrowseRow, SinglePageCursorContext, collect_namespace_rows,
    collect_property_key_rows, collect_property_value_rows, collect_tag_rows,
};
use crate::render::wrap::RenderMode;
use crate::ui::renderer::helpers::{calculate_indent_and_bullet, terminal_safe_display_width};
use crate::ui::renderer::types::{
    EMPTY_ROW_TEXT, PageVisualRow, QuoteRowKind, VisualRow, VisualRowKind, VisualSpan,
};
use ratatui::style::{Color, Modifier, Style};
use std::borrow::Cow;

fn closed_mermaid_snippets(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut result = Vec::new();
    let lines: Vec<_> = text.split_inclusive('\n').collect();
    let mut offset = 0usize;
    let mut open: Option<(usize, usize)> = None;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if let Some((start, opening_index)) = open.take() {
                let opening = lines[opening_index].trim_start().trim_end();
                if opening
                    .get(3..)
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("mermaid")
                {
                    let end = offset + line.len();
                    result.push((start..end, text[start..end].to_string()));
                }
            } else {
                open = Some((offset, index));
            }
        }
        offset += line.len();
    }
    result
}

fn advance_resolved_offset(
    source_offset: usize,
    refs: &[crate::core::format::ResolvedBlockRef],
    ref_index: &mut usize,
    removed: &mut usize,
    added: &mut usize,
) -> Option<usize> {
    while let Some(reference) = refs.get(*ref_index)
        && reference.source_end <= source_offset
    {
        *removed = removed.saturating_add(reference.source_end - reference.source_start);
        *added = added.saturating_add(reference.end - reference.start);
        *ref_index += 1;
    }
    if refs.get(*ref_index).is_some_and(|reference| {
        reference.source_start < source_offset && source_offset < reference.source_end
    }) {
        return None;
    }
    Some(
        source_offset
            .saturating_sub(*removed)
            .saturating_add(*added),
    )
}

pub(super) fn project_source_line_meta(
    source: &str,
    resolved: &str,
    refs: &[crate::core::format::ResolvedBlockRef],
) -> Vec<super::line_meta::LineMeta> {
    let source_meta = build_line_meta(source);
    let resolved_meta = build_line_meta(resolved);
    let (mut ref_index, mut removed, mut added) = (0, 0, 0);
    source_meta
        .into_iter()
        .zip(resolved_meta)
        .filter_map(|(mut line, resolved_line)| {
            let mapped_start = advance_resolved_offset(
                line.start,
                refs,
                &mut ref_index,
                &mut removed,
                &mut added,
            )?;
            let mapped_end =
                advance_resolved_offset(line.end, refs, &mut ref_index, &mut removed, &mut added)?;
            line.start = mapped_start;
            line.end = mapped_end;
            line.table_row_role = resolved_line.table_row_role;
            Some(line)
        })
        .collect()
}

use super::ViewportRenderer;
use super::block_rows::{BlockRowPath, BlockRowSource, CodeFooterGap, CodeHeaderSelection};
use super::line_meta::build_line_meta;

impl<'a> ViewportRenderer<'a> {
    pub(super) fn quote_row_kind(
        &self,
        block_id: BlockId,
        display_text: &str,
        is_display_mode: bool,
    ) -> QuoteRowKind {
        if !is_display_mode {
            return QuoteRowKind::None;
        }
        if display_text.starts_with("> ") {
            return QuoteRowKind::Quote;
        }

        if !display_text.starts_with("-- ") {
            return QuoteRowKind::None;
        }

        let Some(block) = self.document.get_block(&block_id) else {
            return QuoteRowKind::None;
        };
        let Some(parent_id) = block.parent else {
            return QuoteRowKind::None;
        };
        let Some(parent) = self.document.get_block(&parent_id) else {
            return QuoteRowKind::None;
        };
        let parent_text = self.get_block_display_text(parent);
        if parent_text.starts_with("> ") {
            QuoteRowKind::Attribution
        } else {
            QuoteRowKind::None
        }
    }

    /// Build page visual rows with optional page header.
    /// Returns (rows, cursor_position, had_error).
    /// Cursor position is (row_index, col) within the returned rows.
    ///
    /// # Arguments
    /// * `page_key` - Optional page key to render. If None, uses the page of the focused block.
    ///   This is needed for backlinks navigation where the cursor may be on a block
    ///   from another page, but we want to render the current page from view_mode.
    pub fn build_page_visual_rows(
        &mut self,
        page_key: Option<&PageKey>,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        use crate::core::view_mode::is_journal_page;

        self.reset_parent_focus_connector_state();

        let mut rows = Vec::new();
        let mut cursor_pos: Option<(usize, usize)> = None;

        // Get the current page
        let page = if let Some(key) = page_key {
            // Use the provided page key (from view_mode)
            match self.document.get_page(key) {
                Some(p) => p,
                None => return (rows, cursor_pos, false),
            }
        } else {
            // Fallback: determine page from focused block (old behavior)
            let focus_id = match self.viewport.focused_block() {
                Some(id) => id,
                None => return (rows, cursor_pos, false),
            };

            match self.document.find_page_of_block(&focus_id) {
                Some(p) => p,
                None => return (rows, cursor_pos, false),
            }
        };
        if self.single_page_cursor_context == SinglePageCursorContext::MainContent
            && let Some(selected) = self.editor_mode.selected_block()
            && self
                .document
                .find_page_of_block(&selected)
                .is_some_and(|source| source.key != page.key)
            && self
                .link_index
                .get_page_backlinks(&page.key)
                .contains(&selected)
        {
            // Preserve legacy direct-render construction for cross-page backlink
            // selections; same-page duplicates still require explicit context.
            self.single_page_cursor_context = SinglePageCursorContext::Backlinks;
        }

        // Add page header if enabled.
        // JournalStream renders stream date headers separately; this SinglePage
        // path still uses the page display name for isolated journal pages.
        if self.config.page_header.enabled {
            let header_rows = PageVisualRow::page_header(
                page.display_name.clone(),
                &self.config.page_header,
                self.wrap_width,
            );
            rows.extend(header_rows);
        }

        // REFACTOR-07: Build all rows (property blocks + content blocks)
        // Property blocks are now part of root_blocks, so build_visual_rows handles them
        let (mut all_rows, had_error) = self.build_visual_rows(page_key);
        if self.single_page_cursor_context == SinglePageCursorContext::Backlinks {
            for row in &mut all_rows {
                row.selected = false;
            }
        }

        // REFACTOR-07: Separate property rows from content rows
        // For journal pages, skip property blocks
        let is_journal = is_journal_page(page.key.as_str());
        let mut property_rows_vec = Vec::new();
        let mut content_rows = Vec::new();

        for row in all_rows {
            // Check if this is a property block
            if let Some(block) = self.document.get_block(&row.block_id)
                && block.is_property_block()
            {
                if !is_journal {
                    // Keep property blocks for non-journal pages
                    property_rows_vec.push(row);
                }
                // Skip property blocks for journal pages
                continue;
            }
            // This is a content block
            content_rows.push(row);
        }

        // REFACTOR-07: Add property rows with special styling and calculate cursor position
        let active_property_block_id = match self.editor_mode {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select { selected_block, .. } => *selected_block,
            EditorMode::Visual { .. } => None,
        };

        while !content_rows.is_empty()
            && property_rows_vec.last().is_some_and(|row| {
                row.text.trim().is_empty() && Some(row.block_id) != active_property_block_id
            })
        {
            property_rows_vec.pop();
        }

        let has_properties = !property_rows_vec.is_empty();
        for prop_row in property_rows_vec {
            let row_idx = rows.len();

            // Check if cursor is on this property row
            match self.editor_mode {
                EditorMode::Edit { cursor, .. }
                    if cursor.block_id == prop_row.block_id
                        && self.document.get_block(&prop_row.block_id).is_some() =>
                {
                    // Find cursor position within this block's rows
                    let wrapped = match self.get_or_wrap_block(prop_row.block_id) {
                        Ok(w) => w,
                        Err(_) => {
                            rows.push(PageVisualRow::Content(prop_row));
                            continue;
                        }
                    };

                    let cursor_byte = cursor.byte_offset;
                    // Check if cursor is on this specific visual row
                    if prop_row.line_index < wrapped.rows.len() {
                        let row = &wrapped.rows[prop_row.line_index];
                        if cursor_byte >= row.start_byte && cursor_byte <= row.end_byte {
                            let text_before = &wrapped.text[row.start_byte..cursor_byte];
                            let col = terminal_safe_display_width(text_before);
                            cursor_pos = Some((row_idx, col));
                        }
                    }
                }
                EditorMode::Select {
                    selected_block: Some(selected),
                    ..
                } if *selected == prop_row.block_id && prop_row.line_index == 0 => {
                    cursor_pos = Some((row_idx, 0));
                }
                _ => {}
            }

            rows.push(PageVisualRow::Content(prop_row));
        }

        // REFACTOR-07: Add separator between properties and content if both exist
        if has_properties && !content_rows.is_empty() {
            rows.push(PageVisualRow::PropertySeparator {
                text: "─".repeat(self.wrap_width),
                style: Style::default().fg(Color::DarkGray),
            });
        }

        // Continue with content rows processing...
        self.process_content_rows_for_page(&mut rows, content_rows, &mut cursor_pos);

        // Add backlinks section if there are any backlinks
        if let Some(backlinks_rows) = self.build_backlinks_section(&page.key) {
            let backlinks_start_idx = rows.len();
            rows.extend(backlinks_rows);
            self.process_backlinks_cursor(&rows, backlinks_start_idx, &mut cursor_pos);
        }

        (rows, cursor_pos, had_error)
    }

    /// Process content rows and add them to page rows with cursor position calculation.
    fn process_content_rows_for_page(
        &mut self,
        rows: &mut Vec<PageVisualRow>,
        content_rows: Vec<VisualRow>,
        cursor_pos: &mut Option<(usize, usize)>,
    ) {
        let project_cursor =
            self.single_page_cursor_context == SinglePageCursorContext::MainContent;
        let diagram_cursor_fallback = match self.editor_mode {
            EditorMode::Select {
                selected_block: Some(selected_block),
                ..
            } => {
                let mut first_diagram = None;
                let mut first_row = None;
                let mut has_ordinary_anchor = false;
                for (index, candidate) in content_rows.iter().enumerate() {
                    if candidate.block_id != *selected_block {
                        continue;
                    }
                    if candidate.line_index != usize::MAX {
                        first_row.get_or_insert(index);
                    }
                    if candidate.kind == VisualRowKind::MermaidDiagram {
                        first_diagram.get_or_insert(index);
                    } else if (candidate.selected && candidate.table_row_role.is_some())
                        || self.is_select_mode_cursor_row(
                            candidate.block_id,
                            candidate.line_index,
                            None,
                            candidate.table_row_role,
                        )
                    {
                        has_ordinary_anchor = true;
                        break;
                    }
                }
                // A block whose first line is a hidden code fence has no
                // line-0 row; anchor it on its first text row instead.
                if has_ordinary_anchor {
                    None
                } else {
                    first_diagram.or(first_row)
                }
            }
            _ => None,
        };
        for (content_index, content_row) in content_rows.into_iter().enumerate() {
            let row_idx = rows.len();

            // Check if cursor is on this content row
            match self.editor_mode {
                EditorMode::Edit { cursor, .. } => {
                    if cursor_pos.is_none()
                        && content_row.kind != VisualRowKind::MermaidDiagram
                        && project_cursor
                        && cursor.block_id == content_row.block_id
                    {
                        // Find cursor position within this block's rows
                        if self.document.get_block(&content_row.block_id).is_some() {
                            let wrapped = match self.get_or_wrap_block(content_row.block_id) {
                                Ok(w) => w,
                                Err(_) => {
                                    rows.push(PageVisualRow::Content(content_row));
                                    continue;
                                }
                            };

                            let cursor_byte = cursor.byte_offset;
                            // Check if cursor is on this specific visual row
                            if content_row.line_index < wrapped.rows.len() {
                                let row = &wrapped.rows[content_row.line_index];
                                if cursor_byte >= row.start_byte && cursor_byte <= row.end_byte {
                                    let text_before = &wrapped.text[row.start_byte..cursor_byte];
                                    let col = terminal_safe_display_width(text_before);
                                    *cursor_pos = Some((row_idx, col));
                                }
                            }
                        }
                    }
                }
                EditorMode::Select { selected_block, .. } => {
                    if project_cursor
                        && cursor_pos.is_none()
                        && diagram_cursor_fallback == Some(content_index)
                        && selected_block.is_some()
                    {
                        *cursor_pos = Some((row_idx, 0));
                    }
                    if project_cursor
                        && cursor_pos.is_none()
                        && content_row.kind != VisualRowKind::MermaidDiagram
                        && selected_block.is_some()
                        && ((content_row.selected && content_row.table_row_role.is_some())
                            || self.is_select_mode_cursor_row(
                                content_row.block_id,
                                content_row.line_index,
                                None,
                                content_row.table_row_role,
                            ))
                    {
                        *cursor_pos = Some((row_idx, 0));
                    }
                }
                EditorMode::Visual { .. } => {
                    // Visual mode not yet implemented
                }
            }

            rows.push(PageVisualRow::Content(content_row));
        }
    }

    /// Process cursor position for backlink rows.
    fn process_backlinks_cursor(
        &mut self,
        rows: &[PageVisualRow],
        backlinks_start_idx: usize,
        cursor_pos: &mut Option<(usize, usize)>,
    ) {
        // Calculate cursor position for backlink rows if cursor is not on main content
        if cursor_pos.is_some() {
            return;
        }
        if self.single_page_cursor_context != SinglePageCursorContext::Backlinks {
            return;
        }

        match self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                // Iterate through the backlinks rows
                for (offset, row) in rows[backlinks_start_idx..].iter().enumerate() {
                    if let PageVisualRow::Content(content_row) = row
                        && content_row.kind != VisualRowKind::MermaidDiagram
                        && cursor.block_id == content_row.block_id
                    {
                        // Find cursor position within this block's rows
                        if self.document.get_block(&content_row.block_id).is_some() {
                            let wrapped = match self.get_or_wrap_block(content_row.block_id) {
                                Ok(w) => w,
                                Err(_) => continue,
                            };

                            let cursor_byte = cursor.byte_offset;
                            // Check if cursor is on this specific visual row
                            if content_row.line_index < wrapped.rows.len() {
                                let row = &wrapped.rows[content_row.line_index];
                                if cursor_byte >= row.start_byte && cursor_byte <= row.end_byte {
                                    let text_before = &wrapped.text[row.start_byte..cursor_byte];
                                    let col = terminal_safe_display_width(text_before);
                                    let row_idx = backlinks_start_idx + offset;
                                    *cursor_pos = Some((row_idx, col));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            EditorMode::Select { selected_block, .. } => {
                if let Some(selected) = selected_block {
                    let mut ordinary_cursor_row = None;
                    for (offset, row) in rows[backlinks_start_idx..].iter().enumerate() {
                        if let PageVisualRow::Content(content_row) = row
                            && content_row.kind != VisualRowKind::MermaidDiagram
                            && *selected == content_row.block_id
                            && ((content_row.selected && content_row.table_row_role.is_some())
                                || self.is_select_mode_cursor_row(
                                    content_row.block_id,
                                    content_row.line_index,
                                    None,
                                    content_row.table_row_role,
                                ))
                        {
                            let row_idx = backlinks_start_idx + offset;
                            ordinary_cursor_row = Some(row_idx);
                            break;
                        }
                    }
                    let selected_row = |diagram_only: bool| {
                        rows[backlinks_start_idx..]
                            .iter()
                            .position(|row| {
                                matches!(row, PageVisualRow::Content(content_row)
                                if content_row.block_id == *selected
                                    && if diagram_only {
                                        content_row.kind == VisualRowKind::MermaidDiagram
                                    } else {
                                        content_row.line_index != usize::MAX
                                    })
                            })
                            .map(|offset| backlinks_start_idx + offset)
                    };
                    // A block whose first line is a hidden code fence has no
                    // line-0 row; anchor it on its first text row instead.
                    if let Some(row_idx) = ordinary_cursor_row
                        .or_else(|| selected_row(true))
                        .or_else(|| selected_row(false))
                    {
                        *cursor_pos = Some((row_idx, 0));
                    }
                }
            }
            EditorMode::Visual { .. } => {
                // Visual mode not yet implemented
            }
        }
    }

    /// Build visual rows for a Block Excerpt view.
    ///
    /// Spec §5 (Initiative 144):
    /// - §5.1 Only the root block and its descendants are collected.
    /// - §5.2 Indentation is normalised: root appears at visual depth 0.
    /// - §5.3 Page properties are excluded (the root block belongs to a real page;
    ///   property blocks that are not under the root are never in the subtree).
    /// - §5.4 No backlinks virtual section.
    ///
    /// Returns (rows, cursor_position, had_error).
    pub fn build_block_excerpt_visual_rows(
        &mut self,
        source_page: &PageKey,
        root_block_id: crate::core::document::BlockId,
        page_header_title: &str,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        self.reset_parent_focus_connector_state();

        let mut rows = Vec::new();
        let mut cursor_pos: Option<(usize, usize)> = None;

        // Page header (title provided by the caller; BEV-6 supplies "Name — Excerpt").
        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                page_header_title.to_string(),
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        // §5.2 Compute the root block's absolute depth for normalisation.
        // depth_offset is 0 here, so calculate_depth returns the raw absolute depth.
        let root_depth = self.calculate_depth(root_block_id);

        // Collect the root block's subtree in DFS order.
        let mut excerpt_blocks: Vec<crate::core::document::BlockId> = Vec::new();
        self.collect_dfs(root_block_id, &mut excerpt_blocks);

        // Pre-populate the neighborhood cache so that build_visual_rows uses only
        // the excerpt subtree (not the full page) when collect_neighborhood is called.
        self.viewport.invalidate_cache();
        self.viewport
            .cache_neighborhood(source_page, excerpt_blocks);

        // Activate depth normalisation: subtract root_depth from every calculate_depth call.
        self.depth_offset = root_depth;
        self.reset_parent_focus_connector_state_bounded(Some(root_block_id));

        // Build visual rows using the pre-populated excerpt neighborhood.
        let (content_rows, had_error) = self.build_visual_rows(Some(source_page));

        // Restore depth_offset after rendering.
        self.depth_offset = 0;

        // Wrap content rows into PageVisualRows and compute cursor position.
        // Property blocks and backlinks are excluded by spec (§5.3, §5.4).
        self.process_content_rows_for_page(&mut rows, content_rows, &mut cursor_pos);

        (rows, cursor_pos, had_error)
    }

    /// Build visual rows for the virtual Tasks Overview page.
    /// Returns (rows, cursor_position, had_error).
    pub fn build_tasks_overview_visual_rows(
        &mut self,
        page_title: &str,
        projection_rows: &[crate::core::view_mode::TasksOverviewProjectionRow],
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        use crate::core::view_mode::{TasksOverviewDateGroup, TasksOverviewProjectionRow};

        let mut rows = Vec::new();
        let mut cursor_pos: Option<(usize, usize)> = None;
        let mut had_error = false;

        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                page_title.to_string(),
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        // Spec 180 §3.4: one column header above the first group; none in an
        // empty cockpit or in the compact layout of narrow viewports.
        let layout = self.cockpit_layout(projection_rows);
        if let CockpitLayout::Table(table) = &layout
            && projection_rows
                .iter()
                .any(|row| matches!(row, TasksOverviewProjectionRow::Task { .. }))
        {
            rows.push(self.cockpit_column_header_row(table));
        }

        let selected_block = self.editor_mode.selected_block();
        let mut has_projection_row = false;
        for projection_row in projection_rows {
            match projection_row {
                TasksOverviewProjectionRow::GroupHeader(group) => {
                    if has_projection_row {
                        rows.push(PageVisualRow::BacklinksSpacing);
                    }
                    has_projection_row = true;
                    let key = match group {
                        TasksOverviewDateGroup::Overdue => "tasks_overview.group.overdue",
                        TasksOverviewDateGroup::Today => "tasks_overview.group.today",
                        TasksOverviewDateGroup::Upcoming => "tasks_overview.group.upcoming",
                        TasksOverviewDateGroup::NoDate => "tasks_overview.group.no_date",
                        TasksOverviewDateGroup::Completed => "tasks_overview.group.completed",
                    };
                    rows.push(PageVisualRow::BacklinksHeader {
                        text: rust_i18n::t!(key).to_string(),
                        style: Style::default().add_modifier(Modifier::BOLD),
                        is_section_header: true,
                    });
                }
                TasksOverviewProjectionRow::SourcePageHeader { source_page_key } => {
                    if has_projection_row {
                        rows.push(PageVisualRow::BacklinksSpacing);
                    }
                    has_projection_row = true;
                    let source_page_name = self.cockpit_source_label(source_page_key);
                    rows.push(PageVisualRow::BacklinksHeader {
                        text: source_page_name,
                        style: Style::default()
                            .fg(Color::Gray)
                            .add_modifier(Modifier::ITALIC),
                        is_section_header: false,
                    });
                }
                TasksOverviewProjectionRow::Task {
                    source_page_key,
                    source_block_id,
                    status,
                    metadata,
                } => {
                    let (block_rows, detail_rows, child_rows) = match &layout {
                        CockpitLayout::Table(table) => (
                            self.cockpit_table_task_rows(
                                table,
                                *status,
                                metadata,
                                source_page_key,
                                source_block_id,
                            ),
                            Vec::new(),
                            Vec::new(),
                        ),
                        CockpitLayout::Compact => self.cockpit_compact_task_rows(
                            source_block_id,
                            metadata,
                            source_page_key,
                        ),
                    };
                    // The row order is: task rows (table layout: followed by the
                    // child subtree), detail rows, child subtree (compact layout).
                    for mut visual_row in block_rows {
                        // Cockpit indentation is presentation-only and deliberately
                        // independent of the source block's tree depth.
                        visual_row.depth = COCKPIT_TASK_DEPTH;
                        let row_idx = rows.len();
                        // Child rows are never selectable, even when a nested
                        // task's own block appears in a subtree.
                        if cursor_pos.is_none()
                            && selected_block == Some(*source_block_id)
                            && visual_row.block_id == *source_block_id
                            && visual_row.line_index == 0
                            && !visual_row.is_cockpit_child_row()
                        {
                            cursor_pos = Some((row_idx, 0));
                        }
                        if matches!(visual_row.kind, VisualRowKind::ErrorPlaceholder) {
                            had_error = true;
                        }
                        rows.push(PageVisualRow::Content(visual_row));
                    }
                    rows.extend(detail_rows);
                    for mut visual_row in child_rows {
                        visual_row.depth = COCKPIT_TASK_DEPTH;
                        if matches!(visual_row.kind, VisualRowKind::ErrorPlaceholder) {
                            had_error = true;
                        }
                        rows.push(PageVisualRow::Content(visual_row));
                    }
                }
            }
        }
        (rows, cursor_pos, had_error)
    }

    /// Build visual rows for a virtual namespace target.
    ///
    /// Descendant concrete pages are listed as page-link-like rows.
    pub fn build_namespace_overview_visual_rows(
        &mut self,
        namespace_key: &PageKey,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        self.build_namespace_overview_visual_rows_with_selection(namespace_key, None)
    }

    pub fn build_namespace_overview_visual_rows_with_selection(
        &mut self,
        namespace_key: &PageKey,
        selected_position: Option<usize>,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        let mut rows = Vec::new();
        let mut cursor_pos = None;
        let page_title = namespace_key.as_str().to_string();

        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                page_title,
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        let namespace_rows = collect_namespace_rows(self.document, self.link_index, namespace_key);
        if namespace_rows.is_empty() {
            rows.push(PageVisualRow::BacklinksHeader {
                text: "(No pages in namespace)".to_string(),
                style: Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
                is_section_header: false,
            });
            return (rows, None, false);
        }

        rows.push(PageVisualRow::BacklinksHeader {
            text: "Descendant Pages".to_string(),
            style: Style::default().add_modifier(Modifier::BOLD),
            is_section_header: true,
        });
        rows.push(PageVisualRow::BacklinksSpacing);

        for (position, row) in namespace_rows.into_iter().enumerate() {
            let NamespaceTagRow::NamespacePage { display_name, .. } = row else {
                continue;
            };
            let row_idx = rows.len();
            if selected_position == Some(position) {
                cursor_pos = Some((row_idx, 0));
            }
            rows.push(PageVisualRow::BacklinksHeader {
                text: format!("[[{display_name}]]"),
                style: Style::default()
                    .fg(Color::Blue)
                    .add_modifier(Modifier::UNDERLINED),
                is_section_header: false,
            });
        }

        (rows, cursor_pos, false)
    }

    /// Build visual rows for a virtual tag target.
    ///
    /// Matching source blocks are grouped by source page.
    pub fn build_tag_overview_visual_rows(
        &mut self,
        tag_key: &str,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        self.build_tag_overview_visual_rows_with_selection(tag_key, None)
    }

    pub fn build_tag_overview_visual_rows_with_selection(
        &mut self,
        tag_key: &str,
        selected_position: Option<usize>,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        let mut rows = Vec::new();
        let mut cursor_pos = None;
        let mut had_error = false;
        let page_title = format!("tag:{tag_key}");

        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                page_title,
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        let tag_rows = collect_tag_rows(
            self.document,
            self.link_index,
            tag_key,
            self.config.backlinks.sort_order,
        );
        if tag_rows.is_empty() {
            rows.push(PageVisualRow::BacklinksHeader {
                text: "(No blocks for tag)".to_string(),
                style: Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
                is_section_header: false,
            });
            return (rows, None, false);
        }

        rows.push(PageVisualRow::BacklinksHeader {
            text: "Tagged Blocks".to_string(),
            style: Style::default().add_modifier(Modifier::BOLD),
            is_section_header: true,
        });
        rows.push(PageVisualRow::BacklinksSpacing);

        let mut previous_source_page = None;
        for (position, row) in tag_rows.into_iter().enumerate() {
            let NamespaceTagRow::TagSource {
                source_page_key,
                source_block_id,
            } = row
            else {
                continue;
            };
            if previous_source_page.as_ref() != Some(&source_page_key) {
                if previous_source_page.is_some() {
                    rows.push(PageVisualRow::BacklinksSpacing);
                }
                push_source_page_header(&mut rows, &source_page_key, self.document);
                previous_source_page = Some(source_page_key);
            }
            let block_rows = self.render_single_block(&source_block_id);
            for (line_index, mut visual_row) in block_rows.into_iter().enumerate() {
                if matches!(visual_row.kind, VisualRowKind::ErrorPlaceholder) {
                    had_error = true;
                }
                if selected_position == Some(position) {
                    visual_row.selected = true;
                    if line_index == 0 {
                        cursor_pos = Some((rows.len(), 0));
                    }
                }
                rows.push(PageVisualRow::Content(visual_row));
            }
        }
        rows.push(PageVisualRow::BacklinksSpacing);

        (rows, cursor_pos, had_error)
    }

    /// Build visual rows for a virtual property-key target.
    pub fn build_property_key_overview_visual_rows(
        &mut self,
        property_key: &str,
        selected_position: Option<usize>,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        let mut rows = Vec::new();
        let mut cursor_pos = None;
        let title = format!("property:{property_key}");

        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                title,
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        let property_rows = collect_property_key_rows(self.link_index, property_key);
        if property_rows.is_empty() {
            rows.push(PageVisualRow::BacklinksHeader {
                text: "(No values for property)".to_string(),
                style: Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
                is_section_header: false,
            });
            return (rows, None, false);
        }

        rows.push(PageVisualRow::BacklinksHeader {
            text: "Known Values".to_string(),
            style: Style::default().add_modifier(Modifier::BOLD),
            is_section_header: true,
        });
        rows.push(PageVisualRow::BacklinksSpacing);

        for (position, row) in property_rows.into_iter().enumerate() {
            let PropertyBrowseRow::ValueGroup {
                display_value,
                page_count,
                ..
            } = row
            else {
                continue;
            };

            let page_suffix = if page_count == 1 { "page" } else { "pages" };
            let row_idx = rows.len();
            if selected_position == Some(position) {
                cursor_pos = Some((row_idx, 0));
            }
            rows.push(PageVisualRow::BacklinksHeader {
                text: format!("{display_value} ({page_count} {page_suffix})"),
                style: Style::default().fg(Color::Blue),
                is_section_header: false,
            });
        }

        (rows, cursor_pos, false)
    }

    /// Build visual rows for a virtual property value target.
    pub fn build_property_value_overview_visual_rows(
        &mut self,
        property_key: &str,
        property_value: &str,
        selected_position: Option<usize>,
    ) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
        let mut rows = Vec::new();
        let mut cursor_pos = None;
        let title = format!("property:{property_key}/{property_value}");

        if self.config.page_header.enabled {
            rows.extend(PageVisualRow::page_header(
                title,
                &self.config.page_header,
                self.wrap_width,
            ));
        }

        let property_rows = collect_property_value_rows(
            self.document,
            self.link_index,
            property_key,
            property_value,
        );
        if property_rows.is_empty() {
            rows.push(PageVisualRow::BacklinksHeader {
                text: "(No pages for property value)".to_string(),
                style: Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
                is_section_header: false,
            });
            return (rows, None, false);
        }

        rows.push(PageVisualRow::BacklinksHeader {
            text: "Matching Pages".to_string(),
            style: Style::default().add_modifier(Modifier::BOLD),
            is_section_header: true,
        });
        rows.push(PageVisualRow::BacklinksSpacing);

        for (position, row) in property_rows.into_iter().enumerate() {
            let PropertyBrowseRow::SourcePage { display_name, .. } = row else {
                continue;
            };
            let row_idx = rows.len();
            if selected_position == Some(position) {
                cursor_pos = Some((row_idx, 0));
            }
            rows.push(PageVisualRow::BacklinksHeader {
                text: format!("[[{display_name}]]"),
                style: Style::default()
                    .fg(Color::Blue)
                    .add_modifier(Modifier::UNDERLINED),
                is_section_header: false,
            });
        }

        (rows, cursor_pos, false)
    }

    /// Build backlinks section for a page.
    /// Returns None if there are no backlinks (section is omitted entirely).
    pub(super) fn build_backlinks_section(
        &mut self,
        page_key: &PageKey,
    ) -> Option<Vec<PageVisualRow>> {
        // Get backlinks for this page
        let backlink_block_ids = self.link_index.get_page_backlinks(page_key);

        if backlink_block_ids.is_empty() {
            return None; // No backlinks → omit section entirely
        }

        let mut rows = Vec::new();

        // Section Header: "Backlinks" (bold)
        rows.push(PageVisualRow::BacklinksSpacing);
        rows.push(PageVisualRow::BacklinksHeader {
            text: "Backlinks".to_string(),
            style: Style::default().add_modifier(Modifier::BOLD),
            is_section_header: true,
        });
        rows.push(PageVisualRow::BacklinksSpacing);

        // Group backlinks by source page (alphabetically sorted)
        let grouped = self.group_backlinks_by_page(&backlink_block_ids);

        for (source_page_key, block_ids) in grouped {
            // Source Page Header (italic)
            let source_page_name = self
                .document
                .get_page(&source_page_key)
                .map(|p| p.display_name.clone())
                .unwrap_or_else(|| source_page_key.as_str().to_string());

            rows.push(PageVisualRow::BacklinksHeader {
                text: source_page_name,
                style: Style::default().add_modifier(Modifier::ITALIC),
                is_section_header: false,
            });

            // Render each backlink block + all children (recursive)
            for block_id in block_ids {
                let mut block_rows = self.render_block_with_children(&block_id);
                if self.single_page_cursor_context != SinglePageCursorContext::Backlinks {
                    for row in &mut block_rows {
                        row.selected = false;
                    }
                }
                rows.extend(block_rows.into_iter().map(PageVisualRow::Content));
            }

            // Spacing between groups
            rows.push(PageVisualRow::BacklinksSpacing);
        }

        Some(rows)
    }

    /// Group backlinks by source page and sort according to config.
    /// Returns a Vec of (PageKey, Vec<BlockId>) tuples in render order.
    pub(super) fn group_backlinks_by_page(
        &self,
        block_ids: &[BlockId],
    ) -> Vec<(PageKey, Vec<BlockId>)> {
        crate::core::backlinks::group_backlinks_by_page(
            self.document,
            self.config.backlinks.sort_order,
            block_ids,
        )
    }

    /// Build visual rows from the neighborhood blocks
    ///
    /// # Arguments
    /// * `page_key` - Optional page key to collect blocks from. If None, uses the page of the focused block.
    pub fn build_visual_rows(&mut self, page_key: Option<&PageKey>) -> (Vec<VisualRow>, bool) {
        let neighborhood = self.collect_neighborhood(page_key);
        let mut rows = Vec::new();
        let mut had_error = false;
        // The code-footer gap carries across block boundaries on a page.
        let mut footer_gap = CodeFooterGap::default();

        // Track first non-property content block for heading spacing suppression.
        // Leading page-property blocks are page chrome and should not count as
        // prior content when deciding whether the first heading sits at the top
        // of the content area.
        let first_content_block_id = neighborhood.iter().copied().find(|block_id| {
            self.document
                .get_block(block_id)
                .is_some_and(|block| !block.is_property_block())
        });

        for block_id in neighborhood.into_iter() {
            // Skip blocks that don't exist
            let block = if let Some(b) = self.document.get_block(&block_id) {
                b
            } else {
                continue;
            };
            let revision = block.revision;
            let selected = self.single_page_cursor_context == SinglePageCursorContext::MainContent
                && self.is_in_selected_subtree(block_id);
            // Get or compute wrapped block
            let wrapped = match self.get_or_wrap_block(block_id) {
                Ok(w) => w,
                Err(err) => {
                    had_error = true;
                    rows.push(self.handle_wrap_error(err, block_id, selected));
                    continue;
                }
            };

            // Calculate tree depth
            let depth = self.calculate_depth(block_id);
            // Get display text (includes "key:: " prefix for property blocks)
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

            // Spacing above heading
            // Suppress spacing if this is the first block of the page
            if let Some(level) = heading_level
                && let Some(cfg) = self.get_heading_config(level).cloned()
            {
                let is_first_content_block = first_content_block_id == Some(block_id);
                let spacing_above = if is_first_content_block { 0 } else { cfg.above };

                for _ in 0..spacing_above {
                    let parent_focus_connector =
                        self.parent_focus_connector_before_block_start(block_id);
                    rows.push(VisualRow {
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
                        selected: self.is_visual_row_selected(block_id, None, None),
                        collapsed: block.collapsed,
                        parent_focus_connector,
                        quote_kind: QuoteRowKind::None,
                        task_table: None,
                    });
                }

                // Add separator above if enabled (suppress for first block)
                if cfg.separator_above.enabled && !is_first_content_block {
                    self.add_heading_separator_above(
                        &mut rows,
                        Self::heading_separator_meta(block_id, depth, selected, block.collapsed),
                        &cfg,
                        &wrapped,
                    );
                }
            }

            if parsed.horizontal_rule && is_display_mode {
                rows.push(self.build_horizontal_rule_row(
                    block_id,
                    depth,
                    selected,
                    block.collapsed,
                ));
                continue;
            }

            let layout =
                self.block_row_layout(block, &wrapped, &render_source_text, is_display_mode);

            // Add each visual row
            let block_rows_start = rows.len();
            self.build_block_rows(
                &mut rows,
                &BlockRowSource {
                    wrapped: &wrapped,
                    block_id,
                    depth,
                    collapsed: block.collapsed,
                    revision,
                    render_source_text: &render_source_text,
                    parsed: &parsed,
                    is_display_mode,
                    layout: &layout,
                },
                BlockRowPath {
                    code_header_selection: CodeHeaderSelection::Block(selected),
                    footer_gap: &mut footer_gap,
                    cursor_probes: None,
                },
            );
            rows.extend(self.derived_duration_rows(block, depth));
            if is_display_mode {
                had_error |= self.replace_mermaid_snippet_rows(
                    &mut rows,
                    block_rows_start,
                    &wrapped,
                    &layout.line_meta,
                    layout.display_to_raw,
                    &render_source_text,
                    &layout.resolved_refs,
                    block_id,
                    depth,
                    block.collapsed,
                    selected,
                );
            }

            // Separator below heading
            if let Some(level) = heading_level
                && let Some(cfg) = self.get_heading_config(level).cloned()
                && cfg.separator_below.enabled
            {
                self.add_heading_separator_below(
                    &mut rows,
                    Self::heading_separator_meta(block_id, depth, selected, block.collapsed),
                    &cfg,
                    &wrapped,
                );
            }

            // Spacing below heading
            if let Some(level) = heading_level
                && let Some(cfg) = self.get_heading_config(level).cloned()
            {
                for _ in 0..cfg.below {
                    let parent_focus_connector =
                        self.parent_focus_connector_for_row(block_id, usize::MAX);
                    rows.push(VisualRow {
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
                        selected,
                        collapsed: block.collapsed,
                        parent_focus_connector,
                        quote_kind: QuoteRowKind::None,
                        task_table: None,
                    });
                }
            }
        }

        (rows, had_error)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn replace_mermaid_snippet_rows(
        &mut self,
        rows: &mut Vec<VisualRow>,
        block_rows_start: usize,
        wrapped: &crate::render::wrap::WrappedBlock,
        line_meta: &[super::line_meta::LineMeta],
        display_to_raw: Option<&Vec<usize>>,
        render_source_text: &str,
        resolved_refs: &[crate::core::format::ResolvedBlockRef],
        block_id: BlockId,
        depth: usize,
        collapsed: bool,
        selected: bool,
    ) -> bool {
        // A callout shows Mermaid sources as plain text lines.
        if self.document.get_block(&block_id).is_some_and(|block| {
            self.callout_of(&self.get_block_display_text(block))
                .is_some()
        }) {
            return false;
        }
        let mut had_error = false;
        let snippets = closed_mermaid_snippets(render_source_text);
        let (mut ref_index, mut removed, mut added) = (0, 0, 0);
        let mut line_index = 0;
        let mut matches: Vec<_> = snippets
            .iter()
            .map(|(source_range, _)| {
                let start = advance_resolved_offset(
                    source_range.start,
                    resolved_refs,
                    &mut ref_index,
                    &mut removed,
                    &mut added,
                )?;
                let end = advance_resolved_offset(
                    source_range.end,
                    resolved_refs,
                    &mut ref_index,
                    &mut removed,
                    &mut added,
                )?;
                while line_index < line_meta.len() && line_meta[line_index].start < start {
                    line_index += 1;
                }
                let source_line = line_meta[line_index..]
                    .iter()
                    .take_while(|meta| meta.start < end)
                    .find(|meta| {
                        meta.line_no == Some(1)
                            && meta
                                .lang
                                .as_deref()
                                .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
                    });
                Some((start..end, source_line))
            })
            .collect();
        for ((_, source), matched) in snippets.into_iter().zip(matches.drain(..)).rev() {
            // Stored source fences are authoritative; their boundaries are
            // projected into resolved coordinates for locating visual rows.
            let Some((_coordinate_range, Some(source_line))) = matched else {
                if let Some((coordinate_range, None)) = matched {
                    let next_wrapped = wrapped.rows.iter().enumerate().find_map(|(index, row)| {
                        let offset = display_to_raw
                            .and_then(|map| map.get(row.start_byte).copied())
                            .unwrap_or(row.start_byte);
                        (offset >= coordinate_range.end).then_some(index)
                    });
                    let insertion = next_wrapped
                        .and_then(|line| {
                            rows[block_rows_start..]
                                .iter()
                                .position(|row| row.line_index >= line)
                        })
                        .map(|index| block_rows_start + index)
                        .unwrap_or(rows.len());
                    had_error = true;
                    rows.insert(
                        insertion,
                        VisualRow {
                            block_id,
                            line_index: next_wrapped.unwrap_or(0),
                            text: Cow::Owned("⚠ Empty Mermaid snippet".to_string()),
                            depth,
                            spans: Vec::new(),
                            code_block_role: None,
                            code_block_language: None,
                            code_line_number: None,
                            code_total_lines: None,
                            table_row_role: None,
                            inline_images: Vec::new(),
                            kind: VisualRowKind::ErrorPlaceholder,
                            selected,
                            collapsed,
                            parent_focus_connector: Vec::new(),
                            quote_kind: QuoteRowKind::None,
                            task_table: None,
                        },
                    );
                }
                continue;
            };
            let Some(wrapped_index) = wrapped.rows.iter().enumerate().find_map(|(index, row)| {
                let row_offset = display_to_raw
                    .and_then(|map| map.get(row.start_byte).copied())
                    .unwrap_or(row.start_byte);
                (row_offset >= source_line.start && row_offset < source_line.end).then_some(index)
            }) else {
                continue;
            };
            let Some(content_row) = rows[block_rows_start..]
                .iter()
                .position(|row| {
                    row.line_index == wrapped_index
                        && row.code_block_role == Some(crate::ui::renderer::CodeBlockRole::Content)
                        && row
                            .code_block_language
                            .as_deref()
                            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
                })
                .map(|index| block_rows_start + index)
            else {
                continue;
            };
            let start = rows[block_rows_start..content_row]
                .iter()
                .rposition(|row| {
                    row.code_block_role == Some(crate::ui::renderer::CodeBlockRole::Header)
                        && row
                            .code_block_language
                            .as_deref()
                            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
                })
                .map(|index| block_rows_start + index)
                .unwrap_or(content_row);
            let end = rows[start..]
                .iter()
                .position(|row| {
                    row.code_block_role == Some(crate::ui::renderer::CodeBlockRole::Footer)
                        && row
                            .code_block_language
                            .as_deref()
                            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
                })
                .map(|index| start + index + 1)
                .unwrap_or(start + 1);
            let bullet = if collapsed {
                self.config.collapsed_bullet.as_str()
            } else {
                self.config.standard_bullet.as_str()
            };
            let continues_block = rows[block_rows_start..start]
                .iter()
                .any(|row| row.kind == VisualRowKind::Content);
            let (_, _, prefix_width) = calculate_indent_and_bullet(
                depth,
                usize::from(continues_block),
                bullet,
                self.config,
            );
            let width = self.wrap_width.saturating_sub(prefix_width).max(1);
            let rendered = self.render_mermaid(&source, width);
            if let Some(error) = rendered.errors.first() {
                had_error = true;
                rows.insert(
                    start,
                    VisualRow {
                        block_id,
                        line_index: 0,
                        text: Cow::Owned(format!("⚠ Mermaid render error: {}", error.message)),
                        depth,
                        spans: Vec::new(),
                        code_block_role: None,
                        code_block_language: None,
                        code_line_number: None,
                        code_total_lines: None,
                        table_row_role: None,
                        inline_images: Vec::new(),
                        kind: VisualRowKind::ErrorPlaceholder,
                        selected,
                        collapsed,
                        parent_focus_connector: Vec::new(),
                        quote_kind: QuoteRowKind::None,
                        task_table: None,
                    },
                );
            } else {
                let derived: Vec<VisualRow> = rendered
                    .text
                    .split_terminator('\n')
                    .map(|line| VisualRow {
                        block_id,
                        line_index: wrapped_index,
                        text: Cow::Owned(line.to_string()),
                        depth,
                        spans: Vec::new(),
                        code_block_role: None,
                        code_block_language: None,
                        code_line_number: None,
                        code_total_lines: None,
                        table_row_role: None,
                        inline_images: Vec::new(),
                        kind: VisualRowKind::MermaidDiagram,
                        selected,
                        collapsed,
                        parent_focus_connector: Vec::new(),
                        quote_kind: QuoteRowKind::None,
                        task_table: None,
                    })
                    .collect();
                rows.splice(start..end, derived);
            }
        }
        had_error
    }

    /// Add heading separator above the block.
    fn add_heading_separator_above(
        &mut self,
        rows: &mut Vec<VisualRow>,
        meta: HeadingSeparatorMeta,
        cfg: &crate::core::config::HeadingConfig,
        wrapped: &crate::render::wrap::WrappedBlock,
    ) {
        let bullet_prefix = if meta.collapsed {
            self.config.collapsed_bullet.as_str()
        } else {
            self.config.standard_bullet.as_str()
        };
        let (_, _, prefix_width) =
            calculate_indent_and_bullet(meta.depth, 1, bullet_prefix, self.config);
        let separator_width = match cfg.separator_above.width {
            crate::core::config::SeparatorWidth::Full => self.wrap_width + prefix_width,
            crate::core::config::SeparatorWidth::Text => {
                // Calculate heading text width (first wrapped line, excluding markers)
                if let Some(first_row) = wrapped.rows.first() {
                    let first_line_text = &wrapped.text[first_row.start_byte..first_row.end_byte];
                    unicode_width::UnicodeWidthStr::width(first_line_text)
                } else {
                    self.wrap_width
                }
            }
        };
        let separator_text = cfg.separator_above.char.to_string().repeat(separator_width);

        // Build separator style with color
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

        rows.push(VisualRow {
            block_id: meta.block_id,
            line_index: match cfg.separator_above.width {
                crate::core::config::SeparatorWidth::Full => 0,
                crate::core::config::SeparatorWidth::Text => 1,
            },
            text: Cow::Owned(separator_text),
            depth: meta.depth,
            spans: separator_spans,
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::HeadingSeparator,
            selected: meta.selected,
            collapsed: meta.collapsed,
            parent_focus_connector: self.parent_focus_connector_before_block_start(meta.block_id),
            quote_kind: QuoteRowKind::None,
            task_table: None,
        });
    }

    /// Add heading separator below the block.
    fn add_heading_separator_below(
        &mut self,
        rows: &mut Vec<VisualRow>,
        meta: HeadingSeparatorMeta,
        cfg: &crate::core::config::HeadingConfig,
        wrapped: &crate::render::wrap::WrappedBlock,
    ) {
        let bullet_prefix = if meta.collapsed {
            self.config.collapsed_bullet.as_str()
        } else {
            self.config.standard_bullet.as_str()
        };
        let (_, _, prefix_width) =
            calculate_indent_and_bullet(meta.depth, 1, bullet_prefix, self.config);
        let separator_width = match cfg.separator_below.width {
            crate::core::config::SeparatorWidth::Full => self.wrap_width + prefix_width,
            crate::core::config::SeparatorWidth::Text => {
                if let Some(first_row) = wrapped.rows.first() {
                    let first_line_text = &wrapped.text[first_row.start_byte..first_row.end_byte];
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

        rows.push(VisualRow {
            block_id: meta.block_id,
            line_index: match cfg.separator_below.width {
                crate::core::config::SeparatorWidth::Full => 0,
                crate::core::config::SeparatorWidth::Text => 1,
            },
            text: Cow::Owned(separator_text),
            depth: meta.depth,
            spans: separator_spans,
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::HeadingSeparator,
            selected: meta.selected,
            collapsed: meta.collapsed,
            parent_focus_connector: self.parent_focus_connector_for_row(meta.block_id, usize::MAX),
            quote_kind: QuoteRowKind::None,
            task_table: None,
        });
    }

    fn heading_separator_meta(
        block_id: crate::core::document::BlockId,
        depth: usize,
        selected: bool,
        collapsed: bool,
    ) -> HeadingSeparatorMeta {
        HeadingSeparatorMeta {
            block_id,
            depth,
            selected,
            collapsed,
        }
    }
}

#[derive(Clone, Copy)]
struct HeadingSeparatorMeta {
    block_id: crate::core::document::BlockId,
    depth: usize,
    selected: bool,
    collapsed: bool,
}

fn push_source_page_header(
    rows: &mut Vec<PageVisualRow>,
    source_page_key: &PageKey,
    document: &crate::core::document::Document,
) {
    let source_page_name = document
        .get_page(source_page_key)
        .map(|p| p.display_name.clone())
        .unwrap_or_else(|| source_page_key.as_str().to_string());

    rows.push(PageVisualRow::BacklinksHeader {
        text: source_page_name,
        style: Style::default().add_modifier(Modifier::ITALIC),
        is_section_header: false,
    });
}
