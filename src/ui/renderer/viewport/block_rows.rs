//! Shared per-block row builder.
//!
//! Turns the wrapped rows of one block into `VisualRow`s. Single Page
//! (`build_visual_rows`), Stream (`build_stream_content_rows`), and the
//! per-block renderer used by backlinks and overviews (`render_single_block`)
//! all use this builder, so display-to-raw offset mapping, `line_meta`
//! traversal, code-block header/footer rows and the blank-row skip after the
//! footer, active table frames, quote kinds, inline images, parent focus
//! connectors, selection, and span building exist once.
//!
//! Path-specific behaviour is passed in explicitly through [`BlockRowPath`].

use crate::core::document::{Block, BlockId};
use crate::core::format::{CalloutInfo, CalloutKind, ParsedBlock, ResolvedBlockRef};
use crate::render::wrap::{RenderMode, WrappedBlock, WrappedRow};
use crate::ui::renderer::table::TableRowRole;
use crate::ui::renderer::types::{
    EMPTY_ROW_TEXT, QuoteRowKind, VisualRow, VisualRowKind, VisualSpan,
};
use crate::ui::renderer::{BlockPrefix, CodeBlockRole};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::ViewportRenderer;
use super::block_rendering::{
    ActiveTableFrameRowKind, ActiveTableFrameSegment, active_table_frame_row,
    normalize_active_table_delimiter_row_text, table_frame_width,
};
use super::line_meta::{LineMeta, build_line_meta};

/// Per-block inputs of the row builder.
pub(super) struct BlockRowSource<'b> {
    pub(super) wrapped: &'b WrappedBlock,
    pub(super) block_id: BlockId,
    pub(super) depth: usize,
    pub(super) prefix: BlockPrefix,
    pub(super) revision: u64,
    /// Source text the rows are rendered from (non-focused display text in
    /// display mode, the raw display text otherwise).
    pub(super) render_source_text: &'b str,
    pub(super) parsed: &'b ParsedBlock,
    pub(super) is_display_mode: bool,
    pub(super) layout: &'b BlockRowLayout<'b>,
}

/// Line metadata and offset mapping derived from a block's source text.
pub(super) struct BlockRowLayout<'w> {
    pub(super) line_meta: Vec<LineMeta>,
    pub(super) display_to_raw: Option<&'w Vec<usize>>,
    pub(super) resolved_refs: Vec<ResolvedBlockRef>,
    pub(super) active_table_frame: Option<ActiveTableFrameSegment>,
    /// Callout marker of the block when callout rendering applies.
    pub(super) callout: Option<CalloutInfo>,
}

/// How the code-block header row decides its selection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeHeaderSelection {
    /// Use the block-level selection flag (Single Page).
    Block(bool),
    /// Use per-row selection like the content rows (Stream, backlinks).
    PerRow,
}

/// Pending skip of the empty wrapped row that follows a code-block footer.
///
/// The owner decides its scope: Single Page keeps one instance across all
/// blocks of the page, the other paths start a fresh one per block.
#[derive(Debug, Default)]
pub(super) struct CodeFooterGap {
    pending: bool,
    owner: Option<BlockId>,
}

/// A wrapped row that reached row emission, for callers that project a
/// cursor onto the emitted rows (Stream).
#[derive(Debug, Clone, Copy)]
pub(super) struct RowCursorProbe {
    /// Index in the output vector at the point the content row is emitted.
    pub(super) output_index: usize,
    pub(super) line_index: usize,
    pub(super) start_byte: usize,
    pub(super) end_byte: usize,
    pub(super) line_start: Option<usize>,
    pub(super) table_row_role: Option<TableRowRole>,
}

/// Path-specific behaviour of the row builder.
pub(super) struct BlockRowPath<'p> {
    pub(super) code_header_selection: CodeHeaderSelection,
    pub(super) footer_gap: &'p mut CodeFooterGap,
    pub(super) cursor_probes: Option<&'p mut Vec<RowCursorProbe>>,
}

/// Raw source offset of a wrapped row, mapped through `display_to_raw`.
fn raw_offset(row: &WrappedRow, display_to_raw: Option<&Vec<usize>>) -> usize {
    match display_to_raw {
        Some(map) => map[row.start_byte.min(map.len().saturating_sub(1))],
        None => row.start_byte,
    }
}

fn wrap_derived_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut used = 0;
        let mut end = 0;
        let mut whitespace_end = None;
        for (index, grapheme) in rest.grapheme_indices(true) {
            let next = UnicodeWidthStr::width(grapheme);
            if used + next > width {
                break;
            }
            used += next;
            end = index + grapheme.len();
            if grapheme.chars().all(char::is_whitespace) {
                whitespace_end = Some(end);
            }
        }
        if end == rest.len() {
            lines.push(rest.to_string());
            break;
        }
        let split = whitespace_end
            .filter(|split| *split > 0)
            .unwrap_or_else(|| end.max(rest.graphemes(true).next().map_or(0, str::len)));
        lines.push(rest[..split].trim_end().to_string());
        rest = rest[split..].trim_start();
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

impl<'a> ViewportRenderer<'a> {
    /// Prefix carried by every visual row of `block`.
    pub(super) fn block_prefix(&self, block: &Block) -> BlockPrefix {
        BlockPrefix::for_block(block.collapsed, self.config)
    }

    /// [`Self::block_prefix`] for a block known by its id.
    pub(super) fn block_prefix_of(&self, block_id: &BlockId) -> BlockPrefix {
        self.document.get_block(block_id).map_or_else(
            || BlockPrefix::for_block(false, self.config),
            |block| self.block_prefix(block),
        )
    }

    pub(super) fn derived_duration_rows(&mut self, block: &Block, depth: usize) -> Vec<VisualRow> {
        use crate::core::format::TimeTrackingState;
        let tracking =
            self.format_cache
                .get_or_parse_time_tracking(block.id, block.revision, || block.text.to_string());
        let state = tracking.evaluate(self.now);
        let (text, color) = match state {
            TimeTrackingState::Absent => return Vec::new(),
            TimeTrackingState::Invalid(_) => (
                #[cfg(test)]
                {
                    self.test_locale.map_or_else(
                        || rust_i18n::t!("time_tracking.check_entries").to_string(),
                        |locale| {
                            rust_i18n::t!("time_tracking.check_entries", locale = locale)
                                .to_string()
                        },
                    )
                },
                #[cfg(not(test))]
                rust_i18n::t!("time_tracking.check_entries").to_string(),
                None,
            ),
            valid @ TimeTrackingState::Valid { .. } => {
                let Some(duration) = valid.rounded_duration() else {
                    return Vec::new();
                };
                let amount = if duration.hours == 0 {
                    format!("{}m", duration.minutes)
                } else if duration.minutes == 0 {
                    format!("{}h", duration.hours)
                } else {
                    format!("{}h {}m", duration.hours, duration.minutes)
                };
                let marker = match valid {
                    TimeTrackingState::Valid { open: true, .. } => "> ",
                    TimeTrackingState::Valid { paused: true, .. } => "|| ",
                    _ => "",
                };
                let label = rust_i18n::t!("time_tracking.duration").to_string();
                let color = match valid {
                    TimeTrackingState::Valid { open: true, .. } => {
                        Some(self.config.time_tracking.running_color)
                    }
                    TimeTrackingState::Valid { paused: true, .. } => {
                        Some(self.config.time_tracking.paused_color)
                    }
                    _ => None,
                };
                (format!("{label}: {marker}{amount}"), color)
            }
        };
        let prefix = self.block_prefix(block);
        let available = self
            .wrap_width
            .saturating_sub(depth * self.config.indent_width + prefix.width())
            .max(1);
        wrap_derived_text(&text, available)
            .into_iter()
            .map(|line| VisualRow {
                block_id: block.id,
                line_index: usize::MAX,
                text: Cow::Owned(line.clone()),
                depth,
                spans: color.map_or_else(Vec::new, |color| {
                    vec![VisualSpan {
                        start: 0,
                        end: line.len(),
                        style: ratatui::style::Style::default().fg(color),
                    }]
                }),
                code_block_role: None,
                code_block_language: None,
                code_line_number: None,
                code_total_lines: None,
                table_row_role: None,
                inline_images: Vec::new(),
                kind: VisualRowKind::DerivedDuration,
                selected: false,
                prefix: prefix.clone(),
                parent_focus_connector: Vec::new(),
                quote_kind: QuoteRowKind::None,
                task_table: None,
            })
            .collect()
    }

    /// Derive line metadata, the display-to-raw mapping, resolved block
    /// references, and the active table frame for one block.
    pub(super) fn block_row_layout<'w>(
        &self,
        block: &Block,
        wrapped: &'w WrappedBlock,
        render_source_text: &str,
        is_display_mode: bool,
    ) -> BlockRowLayout<'w> {
        let callout = self.callout_of(&self.get_block_display_text(block));
        let (mut line_meta, display_to_raw, resolved_refs) = if is_display_mode {
            let (resolved_text, resolved_refs) =
                crate::core::format::resolve_block_refs_in_text_with_visibility(
                    render_source_text,
                    |id| self.document.resolve_block_text(id),
                    &self.config.links.markers,
                );
            let display_to_raw = wrapped.display_mapping.as_ref().map(|m| &m.display_to_raw);
            (
                super::page_rows::project_source_line_meta(
                    render_source_text,
                    &resolved_text,
                    &resolved_refs,
                ),
                display_to_raw,
                resolved_refs,
            )
        } else {
            (build_line_meta(render_source_text), None, Vec::new())
        };
        // A callout shows tables as plain text lines in both focus modes, and
        // fences and code lines as plain text lines when displayed. Raw rows
        // keep their code metadata only to stay free of inline styling.
        if callout.is_some() {
            super::callout::plain_line_meta(&mut line_meta, is_display_mode);
        }
        let is_query_block = block.text_content().trim_start().starts_with("{{query");
        let active_table_frame = if !is_query_block && callout.is_none() {
            self.active_table_frame_segment(&block.id, render_source_text, is_display_mode)
        } else {
            None
        };
        BlockRowLayout {
            line_meta,
            display_to_raw,
            resolved_refs,
            active_table_frame,
            callout,
        }
    }

    /// Append the visual rows of one block's wrapped rows to `rows`.
    pub(super) fn build_block_rows(
        &mut self,
        rows: &mut Vec<VisualRow>,
        src: &BlockRowSource<'_>,
        mut path: BlockRowPath<'_>,
    ) {
        let wrapped = src.wrapped;
        let block_id = src.block_id;
        let depth = src.depth;
        let prefix = &src.prefix;
        let is_display_mode = src.is_display_mode;
        let line_meta = src.layout.line_meta.as_slice();
        let display_to_raw = src.layout.display_to_raw;
        let active_table_frame = src.layout.active_table_frame;
        let mut meta_idx = 0usize;
        let framed_callout = src
            .layout
            .callout
            .map(|info| info.kind)
            .filter(|kind| self.callout_is_framed(*kind));

        for (line_index, row) in wrapped.rows.iter().enumerate() {
            let row_raw_offset = raw_offset(row, display_to_raw);
            while meta_idx < line_meta.len() && row_raw_offset >= line_meta[meta_idx].end {
                meta_idx += 1;
            }
            let meta_line: Option<&LineMeta> = if meta_idx < line_meta.len()
                && row_raw_offset >= line_meta[meta_idx].start
                && row_raw_offset < line_meta[meta_idx].end
            {
                Some(&line_meta[meta_idx])
            } else {
                None
            };

            // Skip the empty row after a code footer to avoid an extra blank line.
            if path.footer_gap.pending
                && path.footer_gap.owner == Some(block_id)
                && is_display_mode
                && meta_line.is_none()
                && row.start_byte == row.end_byte
            {
                path.footer_gap.pending = false;
                continue;
            }
            path.footer_gap.pending = false;

            path.footer_gap.owner = None;

            // A framed callout opens with a synthetic header row in both
            // focus modes (§3.4B.3).
            if line_index == 0
                && let Some(kind) = framed_callout
            {
                let selected = self.is_visual_row_selected(block_id, None, None);
                rows.push(self.callout_frame_row(src, kind, CodeBlockRole::Header, selected));
            }

            // Adjacent row offsets detect the first/last visual row of a
            // logical source line that wraps into several rendered rows.
            let previous_row_raw_offset = line_index
                .checked_sub(1)
                .and_then(|index| wrapped.rows.get(index))
                .map_or(usize::MAX, |previous| raw_offset(previous, display_to_raw));
            let next_row_raw_offset = wrapped
                .rows
                .get(line_index + 1)
                .map_or(usize::MAX, |next| raw_offset(next, display_to_raw));
            let is_last_visual_for_meta = meta_line.is_some_and(|meta| {
                !(next_row_raw_offset >= meta.start && next_row_raw_offset < meta.end)
            });
            let is_first_visual_for_meta = meta_line.is_some_and(|meta| {
                !(previous_row_raw_offset >= meta.start && previous_row_raw_offset < meta.end)
            });

            // Header row at the start of a code snippet (display/select modes only).
            if is_display_mode
                && let Some(meta) = meta_line
                && meta.line_no == Some(1)
                && row_raw_offset == meta.start
            {
                let selected = match path.code_header_selection {
                    CodeHeaderSelection::Block(selected) => selected,
                    CodeHeaderSelection::PerRow => {
                        self.is_visual_row_selected(block_id, Some(meta.start), meta.table_row_role)
                    }
                };
                rows.push(self.code_border_row(src, meta, CodeBlockRole::Header, selected));
            }

            // Fence lines are replaced by the header and footer rows.
            if is_display_mode && meta_line.is_some_and(|meta| meta.is_fence) {
                continue;
            }

            let mut row_text = wrapped.text[row.start_byte..row.end_byte].to_string();
            let quote_kind = match src.layout.callout {
                Some(info) => QuoteRowKind::Callout(info.kind),
                None => self.quote_row_kind(block_id, src.render_source_text, is_display_mode),
            };
            let active_frame_row_kind = active_table_frame.and_then(|frame| {
                meta_line.and_then(|meta| frame.row_kind(meta.start, meta.table_row_role))
            });
            if matches!(active_frame_row_kind, Some(ActiveTableFrameRowKind::Top))
                && is_first_visual_for_meta
            {
                rows.push(active_table_frame_row(
                    block_id,
                    depth,
                    prefix.clone(),
                    ActiveTableFrameRowKind::Top,
                    table_frame_width(&row_text),
                    self.config.table.border_style,
                    self.parent_focus_connector_for_row(block_id, usize::MAX),
                ));
            }

            if let Some(probes) = path.cursor_probes.as_deref_mut() {
                probes.push(RowCursorProbe {
                    output_index: rows.len(),
                    line_index,
                    start_byte: row.start_byte,
                    end_byte: row.end_byte,
                    line_start: meta_line.map(|meta| meta.start),
                    table_row_role: meta_line.and_then(|meta| meta.table_row_role),
                });
            }

            let mut spans = self.build_block_row_spans(src, row, meta_line, meta_idx);
            if let Some(heading_span) = self.heading_style_span_for_row(
                src.parsed.heading.as_ref(),
                meta_line,
                row.start_byte,
                row.end_byte,
                is_display_mode,
            ) {
                spans.push(heading_span);
            }
            if let Some(info) = src.layout.callout
                && wrapped.render_mode == RenderMode::NonFocusedDisplay
                && let Some(mapping) = &wrapped.display_mapping
            {
                // Symbol and label are inserted display text before the content.
                let prefix_end = mapping
                    .raw_to_display
                    .get(info.content_start)
                    .copied()
                    .unwrap_or(0);
                spans.extend(self.callout_prefix_span(
                    info.kind,
                    prefix_end,
                    row.start_byte,
                    row.end_byte,
                ));
            }

            let (code_block_role, code_block_language, code_line_number, code_total_lines) =
                match meta_line {
                    Some(meta) if is_display_mode && meta.line_no.is_some() => (
                        Some(CodeBlockRole::Content),
                        meta.lang.clone(),
                        if row_raw_offset == meta.start {
                            meta.line_no
                        } else {
                            None
                        },
                        meta.total,
                    ),
                    _ if framed_callout.is_some() => {
                        (Some(CodeBlockRole::Content), None, None, None)
                    }
                    _ => (None, None, None, None),
                };

            let row_inline_images =
                self.build_row_inline_images(wrapped, line_index, row.start_byte, row.end_byte);
            // An image-only row gives way to its placeholder rows. The cockpit
            // shows images as text only and reserves no blank image rows (spec
            // 180 §3.1), but keeps a task's first row even when its Task text is
            // empty, so the task keeps its table cells.
            let keeps_cockpit_first_row =
                line_index == 0 && (self.text_variant.is_task_cockpit() || self.keep_first_row);
            let suppress_empty_content_row = is_display_mode
                && row_text.is_empty()
                && !row_inline_images.is_empty()
                && !keeps_cockpit_first_row;
            if !suppress_empty_content_row {
                if matches!(
                    active_frame_row_kind,
                    Some(ActiveTableFrameRowKind::Delimiter)
                ) {
                    normalize_active_table_delimiter_row_text(
                        &mut row_text,
                        self.config.table.border_style,
                    );
                }
                // A framed callout's header is its first row; its content rows
                // are continuation rows for the parent-focus connector.
                let connector_line = if framed_callout.is_some() {
                    line_index + 1
                } else {
                    line_index
                };
                let parent_focus_connector =
                    self.parent_focus_connector_for_row(block_id, connector_line);
                rows.push(VisualRow {
                    block_id,
                    line_index,
                    text: Cow::Owned(row_text.clone()),
                    depth,
                    spans,
                    code_block_role,
                    code_block_language,
                    code_line_number,
                    code_total_lines,
                    table_row_role: meta_line.and_then(|m| m.table_row_role),
                    inline_images: Vec::new(),
                    kind: VisualRowKind::Content,
                    selected: self.is_visual_row_selected(
                        block_id,
                        meta_line.map(|meta| meta.start),
                        meta_line.and_then(|meta| meta.table_row_role),
                    ),
                    prefix: prefix.clone(),
                    parent_focus_connector,
                    quote_kind,
                    task_table: None,
                });
            }
            let image_parent_focus_connector =
                self.parent_focus_connector_for_row(block_id, usize::MAX);
            rows.extend(self.build_image_placeholder_rows(
                block_id,
                depth,
                prefix,
                &row_inline_images,
                &image_parent_focus_connector,
            ));

            // The footer row closes a framed callout.
            if line_index + 1 == wrapped.rows.len()
                && let Some(kind) = framed_callout
            {
                let selected = self.is_visual_row_selected(block_id, None, None);
                rows.push(self.callout_frame_row(src, kind, CodeBlockRole::Footer, selected));
            }

            // Footer row at the end of a code snippet.
            if is_display_mode
                && let Some(meta) = meta_line
                && meta.line_no.is_some()
                && meta.line_no == meta.total
                && is_last_visual_for_meta
            {
                let selected =
                    self.is_visual_row_selected(block_id, Some(meta.start), meta.table_row_role);
                rows.push(self.code_border_row(src, meta, CodeBlockRole::Footer, selected));
                path.footer_gap.pending = true;
                path.footer_gap.owner = Some(block_id);
            }

            if matches!(active_frame_row_kind, Some(ActiveTableFrameRowKind::Bottom))
                && is_last_visual_for_meta
            {
                rows.push(active_table_frame_row(
                    block_id,
                    depth,
                    prefix.clone(),
                    ActiveTableFrameRowKind::Bottom,
                    table_frame_width(&row_text),
                    self.config.table.border_style,
                    self.parent_focus_connector_for_row(block_id, usize::MAX),
                ));
            }
        }
    }

    /// Code-block header or footer row.
    fn code_border_row(
        &mut self,
        src: &BlockRowSource<'_>,
        meta: &LineMeta,
        role: CodeBlockRole,
        selected: bool,
    ) -> VisualRow {
        VisualRow {
            block_id: src.block_id,
            line_index: usize::MAX,
            text: Cow::Borrowed(EMPTY_ROW_TEXT),
            depth: src.depth,
            spans: Vec::new(),
            code_block_role: Some(role),
            code_block_language: meta.lang.clone(),
            code_line_number: None,
            code_total_lines: meta.total,
            table_row_role: meta.table_row_role,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected,
            prefix: src.prefix.clone(),
            parent_focus_connector: self.parent_focus_connector_for_row(src.block_id, usize::MAX),
            quote_kind: QuoteRowKind::None,
            task_table: None,
        }
    }

    /// Header or footer row of a framed callout. The header carries symbol
    /// and label of the callout in `code_block_language`.
    fn callout_frame_row(
        &mut self,
        src: &BlockRowSource<'_>,
        kind: CalloutKind,
        role: CodeBlockRole,
        selected: bool,
    ) -> VisualRow {
        let label = (role == CodeBlockRole::Header).then(|| self.callout_header_label(kind));
        VisualRow {
            block_id: src.block_id,
            line_index: usize::MAX,
            text: Cow::Borrowed(EMPTY_ROW_TEXT),
            depth: src.depth,
            spans: Vec::new(),
            code_block_role: Some(role),
            code_block_language: label,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected,
            prefix: src.prefix.clone(),
            // The header is the block's first row (line 0); the footer is a
            // continuation row.
            parent_focus_connector: self.parent_focus_connector_for_row(
                src.block_id,
                if role == CodeBlockRole::Header {
                    0
                } else {
                    usize::MAX
                },
            ),
            quote_kind: QuoteRowKind::Callout(kind),
            task_table: None,
        }
    }

    /// Build spans for one row based on render mode and code block state.
    fn build_block_row_spans(
        &mut self,
        src: &BlockRowSource<'_>,
        row: &WrappedRow,
        meta_line: Option<&LineMeta>,
        meta_idx: usize,
    ) -> Vec<VisualSpan> {
        let wrapped = src.wrapped;
        let is_code_line = meta_line.is_some_and(|meta| meta.line_no.is_some());

        if src.is_display_mode {
            if let Some(meta) = meta_line
                && is_code_line
            {
                // Code block line in display mode: use syntax highlighting.
                let mut code_spans = Vec::new();
                if let Some(mapping) = &wrapped.display_mapping
                    && let Some(highlighted) = self.get_or_highlight_line(
                        wrapped.block_id,
                        src.revision,
                        meta_idx,
                        meta.lang.as_ref(),
                        mapping,
                        meta.start,
                        meta.end,
                    )
                {
                    let row_rel_start = row.start_byte.saturating_sub(highlighted.display_start);
                    let row_rel_end = row
                        .end_byte
                        .min(highlighted.display_end)
                        .saturating_sub(highlighted.display_start);
                    code_spans.extend(Self::clip_visual_spans(
                        &highlighted.spans,
                        row_rel_start,
                        row_rel_end,
                    ));
                }
                self.add_selection_spans(&mut code_spans, wrapped, row.start_byte, row.end_byte);
                return code_spans;
            }
        } else if is_code_line || meta_line.is_some_and(|meta| meta.is_fence) {
            // Code block line or fence in raw mode: keep text plain, but still show selection.
            let mut spans = Vec::new();
            self.add_selection_spans(&mut spans, wrapped, row.start_byte, row.end_byte);
            return spans;
        }

        self.build_row_spans(
            wrapped,
            row.start_byte,
            row.end_byte,
            src.parsed.task_status,
            src.render_source_text.len(),
        )
    }
}
