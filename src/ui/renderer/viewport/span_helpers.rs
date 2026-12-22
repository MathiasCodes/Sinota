//! Span building and visual styling helpers for viewport.
//!
//! This module contains helper methods for building visual spans,
//! syntax highlighting, image placeholders, and horizontal rules.

use crate::core::commands::EditorMode;
// crate::core::config::VisualConfig is accessed via self.config
use crate::core::document::{BlockId, PageOrigin};
use crate::core::format::{SpanStyle, without_numbering_line};
use crate::core::persistence::content_root_dir_for_page;
use crate::core::query_block::analyze_query_block;
use crate::render::wrap::{RenderMode, WrappedBlock};
use crate::ui::renderer::BlockPrefix;
use crate::ui::renderer::helpers::{
    clip_spans_to_row, clip_spans_to_row_display, span_style_to_style,
};
use crate::ui::renderer::types::{
    ParentFocusConnector, QuoteRowKind, SELECTION_BG, VisualRow, VisualRowKind, VisualSpan,
};
use ratatui::style::{Color, Style};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

use super::ViewportRenderer;
use super::line_meta::LineMeta;
use crate::core::format::{HeadingInfo, TaskStatusInfo};

impl<'a> ViewportRenderer<'a> {
    /// Build a horizontal rule row.
    pub(super) fn build_horizontal_rule_row(
        &self,
        block_id: BlockId,
        depth: usize,
        selected: bool,
        prefix: BlockPrefix,
    ) -> VisualRow {
        let text = "─".repeat(self.block_text_width(&block_id));
        let spans = self.build_horizontal_rule_spans(text.len());
        VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Owned(text),
            depth,
            spans,
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::HeadingSeparator,
            selected,
            prefix,
            parent_focus_connector: Vec::new(),
            quote_kind: QuoteRowKind::None,
            task_table: None,
        }
    }

    /// Build heading style span for a row if applicable.
    pub(super) fn heading_style_span_for_row(
        &self,
        heading: Option<&HeadingInfo>,
        meta_line: Option<&LineMeta>,
        row_start: usize,
        row_end: usize,
        is_display_mode: bool,
    ) -> Option<VisualSpan> {
        let heading = heading?;
        let meta = meta_line?;

        // Heading text style applies only to the first logical line content.
        if meta.start != 0 || meta.line_no.is_some() || meta.is_fence || row_start >= row_end {
            return None;
        }

        let content_start = if is_display_mode {
            0
        } else {
            heading.content_start
        };
        if row_end <= content_start {
            return None;
        }

        let start = row_start.max(content_start) - row_start;
        let end = row_end - row_start;
        if start >= end {
            return None;
        }

        Some(VisualSpan {
            start,
            end,
            style: span_style_to_style(&SpanStyle::Heading(heading.level), self.config),
        })
    }

    /// Build visual spans for a wrapped row based on render mode.
    pub(super) fn build_row_spans(
        &mut self,
        wrapped: &WrappedBlock,
        row_start: usize,
        row_end: usize,
        task_status: Option<TaskStatusInfo>,
        raw_text_len: usize,
    ) -> Vec<VisualSpan> {
        let mut spans = match wrapped.render_mode {
            RenderMode::FocusedRaw => {
                // Use raw spans from parsed block, clipped to row. Query blocks are
                // editable DSL containers in focused/raw mode, so do not apply
                // ordinary Markdown link/tag styling to the query text itself.
                // Check the raw wrapped text before consulting the format cache: the
                // same block revision can also be cached from non-focused query-result
                // rendering, and those result spans must never style focused query DSL.
                let text = &wrapped.text; // raw text
                if analyze_query_block(&without_numbering_line(text)).is_some() {
                    Vec::new()
                } else {
                    let parsed = self
                        .format_cache
                        .get_or_parse_variant(
                            wrapped.block_id,
                            wrapped.revision,
                            self.text_variant,
                            text,
                            &self.config.link_schemes,
                        )
                        .clone();
                    clip_spans_to_row(&parsed.spans, row_start, row_end, false, self.config)
                        .into_iter()
                        .filter_map(|(s, e, style)| {
                            if style == Style::default() {
                                None
                            } else {
                                Some(VisualSpan {
                                    start: s,
                                    end: e,
                                    style,
                                })
                            }
                        })
                        .collect()
                }
            }
            RenderMode::NonFocusedDisplay => {
                if let Some(mapping) = &wrapped.display_mapping {
                    clip_spans_to_row_display(
                        &mapping.display_spans,
                        row_start,
                        row_end,
                        true,
                        self.config,
                    )
                    .into_iter()
                    .filter_map(|(s, e, style)| {
                        if style == Style::default() {
                            None
                        } else {
                            Some(VisualSpan {
                                start: s,
                                end: e,
                                style,
                            })
                        }
                    })
                    .collect()
                } else {
                    Vec::new()
                }
            }
        };

        if let Some(status) = task_status {
            spans.extend(self.task_status_spans_for_row(
                wrapped,
                row_start,
                row_end,
                status,
                raw_text_len,
            ));
        }

        // Add character selection highlighting if active (Initiative 32, SEL-11)
        self.add_selection_spans(&mut spans, wrapped, row_start, row_end);
        self.add_page_search_spans(&mut spans, wrapped, row_start, row_end);

        spans
    }

    /// Add character selection highlighting spans if active.
    pub(super) fn add_selection_spans(
        &self,
        spans: &mut Vec<VisualSpan>,
        wrapped: &WrappedBlock,
        row_start: usize,
        row_end: usize,
    ) {
        if let EditorMode::Edit {
            cursor,
            char_selection: Some(selection),
        } = self.editor_mode
            && cursor.block_id == wrapped.block_id
        {
            // Calculate selection range (anchor to cursor)
            let sel_start = selection.anchor_offset.min(cursor.byte_offset);
            let sel_end = selection.anchor_offset.max(cursor.byte_offset);

            // Check if this row intersects with the selection
            if sel_start < row_end && sel_end > row_start {
                // Calculate intersection with this row
                let row_sel_start = sel_start.max(row_start);
                let row_sel_end = sel_end.min(row_end);

                // Add selection span with selection background color
                spans.push(VisualSpan {
                    start: row_sel_start - row_start,
                    end: row_sel_end - row_start,
                    style: Style::default().bg(SELECTION_BG),
                });
            }
        }
    }

    pub(super) fn add_page_search_spans(
        &self,
        spans: &mut Vec<VisualSpan>,
        wrapped: &WrappedBlock,
        row_start: usize,
        row_end: usize,
    ) {
        let Some(page_search) = self.page_search else {
            return;
        };
        if !page_search.is_open() || page_search.query().trim().is_empty() {
            return;
        }

        let Some(block_matches) = self.page_search_matches_by_block.get(&wrapped.block_id) else {
            return;
        };

        for page_match in block_matches {
            let (match_start, match_end) = match wrapped.render_mode {
                RenderMode::FocusedRaw => (page_match.start, page_match.end),
                RenderMode::NonFocusedDisplay => {
                    let Some(mapping) = &wrapped.display_mapping else {
                        continue;
                    };
                    let start = *mapping.raw_to_display.get(page_match.start).unwrap_or(&0);
                    let end = *mapping.raw_to_display.get(page_match.end).unwrap_or(&start);
                    (start, end)
                }
            };

            if match_start >= match_end || match_start >= row_end || match_end <= row_start {
                continue;
            }

            let start = match_start.max(row_start) - row_start;
            let end = match_end.min(row_end) - row_start;
            if start >= end {
                continue;
            }

            let is_active = page_search
                .active_match()
                .map(|active| active == *page_match)
                .unwrap_or(false);
            let style = if is_active {
                Style::default().bg(Color::Yellow).fg(Color::Black)
            } else {
                Style::default().bg(Color::DarkGray).fg(Color::White)
            };

            spans.push(VisualSpan { start, end, style });
        }
    }

    /// Build inline image placements for a row.
    pub(super) fn build_row_inline_images(
        &self,
        wrapped: &WrappedBlock,
        row_index: usize,
        row_start: usize,
        row_end: usize,
    ) -> Vec<crate::ui::renderer::types::InlineImagePlacement> {
        if wrapped.render_mode != RenderMode::NonFocusedDisplay {
            #[cfg(feature = "perf")]
            if wrapped.text.contains("![") {
                crate::core::perf::stats().record_inline_image_row_focused_candidate();
            }
            return Vec::new();
        }
        let Some(mapping) = &wrapped.display_mapping else {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_row_mapping_missing();
            return Vec::new();
        };

        let mut out = Vec::new();
        for image in &mapping.display_images {
            // Empty-alt images (`![](path)`) are represented as zero-width anchors.
            // They should still reserve placeholder rows in the row containing the anchor.
            if image.start == image.end {
                let row_contains_anchor = (image.start >= row_start && image.start < row_end)
                    || (row_start == row_end && image.start == row_start);
                if row_contains_anchor {
                    let anchor = image.start.saturating_sub(row_start);
                    out.push(crate::ui::renderer::types::InlineImagePlacement {
                        start: anchor,
                        end: anchor,
                        target: image.target.clone(),
                        group_row_offset: 0,
                        group_total_rows: 0,
                    });
                }
                continue;
            }
            if image.end <= row_start || image.start >= row_end {
                continue;
            }
            // The alt text may span several wrapped rows. Attach its image
            // placement only to the final row so placeholder rows follow the
            // complete visible alias instead of being repeated per fragment.
            // Wrapping may trim whitespace between this row and the next;
            // in that case the alias end belongs to this row's trailing gap.
            if image.end > row_end {
                let next_row_start = wrapped
                    .rows
                    .get(row_index + 1)
                    .map(|row| row.start_byte)
                    .unwrap_or(wrapped.text.len());
                if image.end > next_row_start {
                    continue;
                }
            }
            let start = image.start.max(row_start) - row_start;
            let end = image.end.min(row_end) - row_start;
            if start < end {
                out.push(crate::ui::renderer::types::InlineImagePlacement {
                    start,
                    end,
                    target: image.target.clone(),
                    group_row_offset: 0,
                    group_total_rows: 0,
                });
            }
        }
        #[cfg(feature = "perf")]
        if !out.is_empty() {
            crate::core::perf::stats().record_inline_image_row_source(out.len());
        }
        out
    }

    /// Build image placeholder rows.
    pub(super) fn build_image_placeholder_rows(
        &mut self,
        block_id: BlockId,
        depth: usize,
        prefix: &BlockPrefix,
        placements: &[crate::ui::renderer::types::InlineImagePlacement],
        parent_focus_connector: &[ParentFocusConnector],
    ) -> Vec<VisualRow> {
        if placements.is_empty() {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_placeholder_empty_skip();
            return Vec::new();
        }
        if !self.inline_images_active {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_placeholder_inactive_skip();
            return Vec::new();
        }
        let mut rows = Vec::new();
        for placement in placements {
            let (width, height) = self.inline_image_reserved_size(block_id, &placement.target);
            for placeholder_idx in 0..height {
                let placeholder_line_index =
                    if placement.start == 0 && placement.end == 0 && placeholder_idx == 0 {
                        0
                    } else {
                        usize::MAX
                    };
                rows.push(VisualRow {
                    block_id,
                    line_index: placeholder_line_index,
                    text: Cow::Owned(" ".repeat(width)),
                    depth,
                    spans: Vec::new(),
                    code_block_role: None,
                    code_block_language: None,
                    code_line_number: None,
                    code_total_lines: None,
                    table_row_role: None,
                    inline_images: vec![crate::ui::renderer::types::InlineImagePlacement {
                        start: 0,
                        end: width,
                        target: placement.target.clone(),
                        group_row_offset: placeholder_idx,
                        group_total_rows: height,
                    }],
                    kind: VisualRowKind::ImagePlaceholder,
                    selected: false,
                    prefix: prefix.clone(),
                    parent_focus_connector: parent_focus_connector.to_vec(),
                    quote_kind: QuoteRowKind::None,
                    task_table: None,
                });
            }
        }
        #[cfg(feature = "perf")]
        crate::core::perf::stats()
            .record_inline_image_placeholder_build(rows.len(), placements.len());
        rows
    }

    fn inline_image_reserved_size(&mut self, block_id: BlockId, target: &str) -> (usize, usize) {
        // Width is bounded by the available content width (`wrap_width`).
        // Height is bounded by a configurable fraction of the visible
        // viewport. Both bounds are independent of the image's current
        // y-position (spec §4.9). When the viewport size is unknown
        // (test fixtures), height falls back to `available_w` so tests
        // stay deterministic.
        let available_w = self.block_text_width(&block_id);
        let fraction = self
            .config
            .inline_images
            .effective_max_viewport_height_fraction();
        let available_h = match self.inline_image_viewport_size {
            Some((_, viewport_h)) if viewport_h > 0 => {
                ((viewport_h as f32) * fraction).floor().max(1.0) as usize
            }
            _ => available_w,
        };

        let Some(workspace_dir) = self.inline_image_workspace_dir.as_deref() else {
            return (available_w, available_h);
        };
        let Some((cell_w, cell_h)) = self.inline_image_cell_size else {
            return (available_w, available_h);
        };
        if cell_w == 0 || cell_h == 0 {
            return (available_w, available_h);
        }
        let Some(path) = resolve_image_path(target, block_id, self.document, workspace_dir) else {
            return (available_w, available_h);
        };

        // P0: Use dimension cache to avoid re-reading file headers every frame.
        let (img_w, img_h) = if let Some(cache) = self.inline_image_dimension_cache.as_mut() {
            if let Some(&dims) = cache.get(&path) {
                dims
            } else {
                let Ok(reader) = image::ImageReader::open(&path) else {
                    return (available_w, available_h);
                };
                let Ok(dims) = reader.into_dimensions() else {
                    return (available_w, available_h);
                };
                cache.insert(path, dims);
                dims
            }
        } else {
            // Fallback for tests without a dimension cache.
            let Ok(reader) = image::ImageReader::open(&path) else {
                return (available_w, available_h);
            };
            let Ok(dims) = reader.into_dimensions() else {
                return (available_w, available_h);
            };
            dims
        };
        if img_w == 0 || img_h == 0 {
            return (available_w, available_h);
        }

        // Natural cell-equivalent size (rounded up so we never undercut
        // the image): (ceil(img_w / cell_w), ceil(img_h / cell_h)).
        let natural_w_cells = div_ceil_u32(img_w, cell_w as u32).max(1) as usize;
        let natural_h_cells = div_ceil_u32(img_h, cell_h as u32).max(1) as usize;

        if natural_w_cells <= available_w && natural_h_cells <= available_h {
            return (natural_w_cells, natural_h_cells);
        }

        // Otherwise fit proportionally to the available pixel box.
        let available_w_px = (available_w as u32).saturating_mul(cell_w as u32);
        let available_h_px = (available_h as u32).saturating_mul(cell_h as u32);
        let (fit_w_px, fit_h_px) =
            fit_area_proportionally(img_w, img_h, available_w_px, available_h_px);

        let reserved_width = div_ceil_u32(fit_w_px, cell_w as u32).max(1) as usize;
        let reserved_height = div_ceil_u32(fit_h_px, cell_h as u32).max(1) as usize;
        (
            reserved_width.min(available_w).max(1),
            reserved_height.min(available_h).max(1),
        )
    }

    /// Clip a set of visual spans to a sub-range (start/end in the same coordinate space).
    pub(super) fn clip_visual_spans(
        spans: &[VisualSpan],
        range_start: usize,
        range_end: usize,
    ) -> Vec<VisualSpan> {
        let mut out = Vec::new();
        for span in spans {
            if span.end <= range_start || span.start >= range_end {
                continue;
            }
            let mut clipped = span.clone();
            clipped.start = span.start.max(range_start) - range_start;
            clipped.end = span.end.min(range_end) - range_start;
            out.push(clipped);
        }
        out
    }

    /// Get cached syntax highlight spans for a line or compute and insert them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_or_highlight_line(
        &mut self,
        block_id: BlockId,
        revision: u64,
        line_idx: usize,
        lang: Option<&String>,
        mapping: &crate::core::format::DisplayMapping,
        line_start_raw: usize,
        line_end_raw: usize,
    ) -> Option<super::CachedHighlightLine> {
        let theme = self.syntax_highlighter().theme().to_string();

        // Only highlight when a language is provided and supported
        let lang = match lang {
            Some(l) if self.syntax_highlighter().supports(l) => Some(l.as_str()),
            _ => return None,
        };

        if let Some(cached) = self
            .highlight_cache
            .get_line(block_id, revision, &theme, self.text_variant, line_idx)
            .cloned()
        {
            return Some(cached);
        }

        let display_start = *mapping
            .raw_to_display
            .get(line_start_raw)
            .unwrap_or(&mapping.display_text.len());
        let display_end = *mapping
            .raw_to_display
            .get(line_end_raw.min(mapping.raw_to_display.len().saturating_sub(1)))
            .unwrap_or(&mapping.display_text.len());

        if display_start >= display_end || display_start >= mapping.display_text.len() {
            return None;
        }

        let mut line_text = mapping
            .display_text
            .get(display_start..display_end)
            .unwrap_or_default();
        if line_text.ends_with('\n') {
            line_text = &line_text[..line_text.len().saturating_sub(1)];
        }

        let syntect_spans = self.syntax_highlighter().highlight_line(lang, line_text);
        if syntect_spans.is_empty() {
            return None;
        }

        let mut visual_spans = Vec::new();
        let mut offset = 0usize;
        for (style, text) in syntect_spans {
            let len = text.len();
            if len == 0 {
                continue;
            }
            let end = offset + len;
            visual_spans.push(VisualSpan {
                start: offset,
                end,
                style: crate::ui::renderer::helpers::syntect_style_to_ratatui(&style),
            });
            offset = end;
        }

        let highlighted = super::CachedHighlightLine {
            display_start,
            display_end,
            spans: visual_spans,
        };
        self.highlight_cache.insert_line(
            block_id,
            revision,
            &theme,
            self.text_variant,
            line_idx,
            highlighted.clone(),
        );
        Some(highlighted)
    }
}

fn div_ceil_u32(value: u32, divisor: u32) -> u32 {
    if divisor == 0 {
        return 0;
    }
    value.div_ceil(divisor)
}

fn fit_area_proportionally(img_w: u32, img_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if img_w == 0 || img_h == 0 || max_w == 0 || max_h == 0 {
        return (1, 1);
    }

    // If width-constrained fit is valid, use it; otherwise use height-constrained fit.
    let width_fit_h = (max_w as u64).saturating_mul(img_h as u64) / (img_w as u64);
    if width_fit_h > 0 && width_fit_h <= max_h as u64 {
        return (max_w.max(1), (width_fit_h as u32).max(1));
    }

    let height_fit_w = (max_h as u64).saturating_mul(img_w as u64) / (img_h as u64);
    ((height_fit_w as u32).max(1), max_h.max(1))
}

fn resolve_image_path(
    target: &str,
    block_id: BlockId,
    document: &crate::core::document::Document,
    workspace_dir: &Path,
) -> Option<PathBuf> {
    if target.contains("://") || target.is_empty() {
        return None;
    }
    let path = Path::new(target);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }

    let page = document.find_page_of_block(&block_id);
    match page {
        Some(page) => match &page.origin {
            PageOrigin::Mounted { relative_path, .. } => {
                let mount_root = content_root_dir_for_page(page, workspace_dir).ok()?;
                let mut candidates = Vec::new();
                if let Some(parent) = relative_path.parent() {
                    candidates.push(mount_root.join(parent).join(path));
                }
                candidates.push(mount_root.join(path));
                candidates.into_iter().find(|p| p.is_file())
            }
            PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
                let candidates = [
                    workspace_dir.join(path),
                    workspace_dir.join("pages").join(path),
                    workspace_dir.join("journals").join(path),
                ];
                candidates.into_iter().find(|p| p.is_file())
            }
        },
        None => {
            let candidates = [
                workspace_dir.join(path),
                workspace_dir.join("pages").join(path),
                workspace_dir.join("journals").join(path),
            ];
            candidates.into_iter().find(|p| p.is_file())
        }
    }
}
