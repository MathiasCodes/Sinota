// Public API for future features
#![allow(dead_code)]

// Viewport rendering implementation

use super::BlockPrefix;
use super::helpers::{
    apply_parent_focus_connector, calculate_cursor_x_position, calculate_indent_and_bullet,
    calculate_row_base_style, paint_parent_focus_connector, render_cursor_at, write_callout_bar,
    write_row_text, write_segment, write_text_with_spans,
};
use super::highlight_cache::{CachedHighlightLine, SyntaxHighlightCache};
use super::table::TableRowRole;
use super::table::apply_table_layout_to_mapping;
use super::types::{
    ERROR_ROW_TEXT, ParentFocusConnector, ParentFocusConnectorKind, QuoteRowKind, VisualRow,
    VisualRowKind, VisualSpan,
};
use crate::core::cache::RenderTextVariant;
use crate::core::commands::EditorMode;
use crate::core::config::{BorderStyle, VisualConfig};
use crate::core::document::{Block, BlockId, Document, ListOwner};
use crate::core::format::{
    FormatCache, ResolvedBlockRef, build_display_mapping_with_options,
    resolve_block_refs_in_text_with_visibility, without_numbering_line,
};
use crate::core::index::LinkIndex;
#[cfg(feature = "perf")]
use crate::core::perf::{RenderFormatTimer, RenderWrapTimer};
use crate::core::query_block::{execute_query_for_block_with_schemes, format_query_result};
use crate::core::syntax::SyntaxHighlighter;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext};
use crate::render::viewport::Viewport;
use crate::render::wrap::{RenderError, RenderMode, WrapCache, WrappedBlock};
use crate::ui::page_search::PageSearchState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

mod block_rendering;
mod block_rows;
mod callout;
mod cockpit_children;
mod cockpit_compact;
pub(crate) use cockpit_compact::wrap_detail_with_spans;
mod cockpit_table;
mod cockpit_text;
mod cursor_projection;
mod hidden_line;
mod line_meta;
mod neighborhood;
mod numbering;
mod page_rows;
mod selection_state;
mod span_helpers;
mod stream_rows;
mod table_overlay;
mod task_status;
mod widget_scroll;

#[cfg(test)]
pub(crate) use cockpit_table::{CockpitLayout, CockpitTableLayout};
// NOTE: LineMeta is used by span_helpers, page_rows, block_rendering, stream_rows via line_meta module
use table_overlay::{
    table_background_spans, table_border_spans, table_header_content_spans, table_row_overlay_style,
};

/// Viewport renderer that displays blocks around the cursor focus
pub struct ViewportRenderer<'a> {
    document: &'a Document,
    editor_mode: &'a EditorMode,
    wrap_cache: &'a mut WrapCache,
    format_cache: &'a mut FormatCache,
    highlight_cache: &'a mut SyntaxHighlightCache,
    viewport: &'a mut Viewport,
    wrap_width: usize,
    config: &'a VisualConfig,
    borrowed_syntax_highlighter: Option<&'a SyntaxHighlighter>,
    owned_syntax_highlighter: Option<SyntaxHighlighter>,
    link_index: &'a LinkIndex,
    page_search: Option<&'a PageSearchState>,
    page_search_matches_by_block:
        HashMap<BlockId, Vec<&'a crate::ui::page_search::PageSearchMatch>>,
    stream_cursor_context: StreamCursorContext,
    single_page_cursor_context: SinglePageCursorContext,
    inline_images_active: bool,
    inline_image_workspace_dir: Option<PathBuf>,
    inline_image_cell_size: Option<(u16, u16)>,
    /// Visible viewport area in cells (width, height). Bounds the
    /// natural-size cap for inline images per spec §4.9.
    inline_image_viewport_size: Option<(u16, u16)>,
    /// Shared dimension cache that avoids reading image file headers
    /// every frame. Entries are populated on first access and reused
    /// across frames until the workspace changes.
    inline_image_dimension_cache:
        Option<&'a mut crate::ui::inline_images::InlineImageDimensionCache>,
    parent_focus_connector_focus: Option<BlockId>,
    parent_focus_connector_links: Vec<ParentFocusConnectorLinkState>,
    selected_table_body_line_starts: Option<(BlockId, std::collections::HashSet<usize>)>,
    /// Depth offset for indentation normalisation in BlockExcerpt view (spec §5.2).
    /// The root block's absolute depth is subtracted from all rendered depths so the
    /// excerpt root appears at visual depth 0. Always 0 outside of excerpt rendering.
    depth_offset: usize,
    mermaid_cache: Option<&'a mut super::mermaid::MermaidRenderCache>,
    /// Presentation of the block text currently being rendered. Every
    /// block-keyed cache lookup includes it, so cockpit-only text never mixes
    /// with ordinary rendering. Always `Source` outside cockpit task rows.
    text_variant: RenderTextVariant,
    /// Set while rendering a cockpit child block: its first row is kept even
    /// when it holds only an image embed shown as text.
    keep_first_row: bool,
    /// Set while rendering a cockpit child block: callout markers show as
    /// stored text without bar, symbol or label (§3.4B.4).
    plain_callouts: bool,
    /// Lists examined in this render pass; `None` for unnumbered ones.
    numbered_lists: RefCell<HashMap<ListOwner, Option<numbering::ListPositions>>>,
    now: chrono::DateTime<chrono::Utc>,
    #[cfg(test)]
    test_locale: Option<&'static str>,
}

#[derive(Debug, Clone, Copy)]
struct ParentFocusConnectorLinkState {
    parent_id: BlockId,
    child_id: BlockId,
    column: usize,
    reached_child: bool,
}

impl<'a> ViewportRenderer<'a> {
    /// Create a new viewport renderer
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        document: &'a Document,
        editor_mode: &'a EditorMode,
        wrap_cache: &'a mut WrapCache,
        format_cache: &'a mut FormatCache,
        highlight_cache: &'a mut SyntaxHighlightCache,
        viewport: &'a mut Viewport,
        wrap_width: usize,
        config: &'a VisualConfig,
        link_index: &'a LinkIndex,
    ) -> Self {
        Self::new_internal(
            document,
            editor_mode,
            wrap_cache,
            format_cache,
            highlight_cache,
            viewport,
            wrap_width,
            config,
            link_index,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_syntax_highlighter(
        document: &'a Document,
        editor_mode: &'a EditorMode,
        wrap_cache: &'a mut WrapCache,
        format_cache: &'a mut FormatCache,
        highlight_cache: &'a mut SyntaxHighlightCache,
        viewport: &'a mut Viewport,
        wrap_width: usize,
        config: &'a VisualConfig,
        link_index: &'a LinkIndex,
        syntax_highlighter: &'a SyntaxHighlighter,
    ) -> Self {
        Self::new_internal(
            document,
            editor_mode,
            wrap_cache,
            format_cache,
            highlight_cache,
            viewport,
            wrap_width,
            config,
            link_index,
            Some(syntax_highlighter),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_internal(
        document: &'a Document,
        editor_mode: &'a EditorMode,
        wrap_cache: &'a mut WrapCache,
        format_cache: &'a mut FormatCache,
        highlight_cache: &'a mut SyntaxHighlightCache,
        viewport: &'a mut Viewport,
        wrap_width: usize,
        config: &'a VisualConfig,
        link_index: &'a LinkIndex,
        syntax_highlighter: Option<&'a SyntaxHighlighter>,
    ) -> Self {
        let selected_table_body_line_starts =
            Self::selected_table_body_line_starts(document, editor_mode, config);

        ViewportRenderer {
            document,
            editor_mode,
            wrap_cache,
            format_cache,
            highlight_cache,
            viewport,
            wrap_width,
            config,
            borrowed_syntax_highlighter: syntax_highlighter,
            owned_syntax_highlighter: syntax_highlighter
                .is_none()
                .then(|| SyntaxHighlighter::new(config.code_block.syntax_theme.clone())),
            link_index,
            page_search: None,
            page_search_matches_by_block: HashMap::new(),
            stream_cursor_context: StreamCursorContext::MainContent,
            single_page_cursor_context: SinglePageCursorContext::MainContent,
            inline_images_active: false,
            inline_image_workspace_dir: None,
            inline_image_cell_size: None,
            inline_image_viewport_size: None,
            inline_image_dimension_cache: None,
            parent_focus_connector_focus: None,
            parent_focus_connector_links: Vec::new(),
            selected_table_body_line_starts,
            depth_offset: 0,
            mermaid_cache: None,
            text_variant: RenderTextVariant::Source,
            keep_first_row: false,
            plain_callouts: false,
            numbered_lists: RefCell::default(),
            now: chrono::Utc::now(),
            #[cfg(test)]
            test_locale: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_clock_for_tests(&mut self, now: chrono::DateTime<chrono::Utc>) {
        self.now = now;
    }

    #[cfg(test)]
    pub(crate) fn set_locale_for_tests(&mut self, locale: &'static str) {
        self.test_locale = Some(locale);
    }

    pub(crate) fn syntax_highlighter(&self) -> &SyntaxHighlighter {
        self.borrowed_syntax_highlighter
            .or(self.owned_syntax_highlighter.as_ref())
            .expect("viewport renderer must have a syntax highlighter")
    }

    pub fn set_stream_cursor_context(&mut self, context: &StreamCursorContext) {
        self.stream_cursor_context = context.clone();
    }

    pub fn set_single_page_cursor_context(&mut self, context: SinglePageCursorContext) {
        self.single_page_cursor_context = context;
    }

    pub fn set_page_search(&mut self, page_search: &'a PageSearchState) {
        self.page_search = Some(page_search);
        self.page_search_matches_by_block.clear();
        for page_match in page_search.matches() {
            self.page_search_matches_by_block
                .entry(page_match.block_id)
                .or_default()
                .push(page_match);
        }
    }

    pub fn set_inline_images_active(&mut self, active: bool) {
        self.inline_images_active = active;
    }

    pub fn set_inline_image_workspace_dir(&mut self, workspace_dir: &Path) {
        self.inline_image_workspace_dir = Some(workspace_dir.to_path_buf());
    }

    pub fn set_inline_image_cell_size(&mut self, cell_size: (u16, u16)) {
        self.inline_image_cell_size = Some(cell_size);
    }

    pub fn set_inline_image_viewport_size(&mut self, viewport_size: (u16, u16)) {
        self.inline_image_viewport_size = Some(viewport_size);
    }

    pub fn set_inline_image_dimension_cache(
        &mut self,
        cache: &'a mut crate::ui::inline_images::InlineImageDimensionCache,
    ) {
        self.inline_image_dimension_cache = Some(cache);
    }

    pub fn set_mermaid_cache(&mut self, cache: &'a mut super::mermaid::MermaidRenderCache) {
        self.mermaid_cache = Some(cache);
    }

    pub(super) fn render_mermaid(
        &mut self,
        text: &str,
        width: usize,
    ) -> super::mermaid::MermaidBlock {
        match self.mermaid_cache.as_deref_mut() {
            Some(cache) => cache.render(text, width),
            None => super::mermaid::render_mermaid_block(text, width),
        }
    }

    /// Get heading configuration for a specific level (1-4).
    /// Returns None if level is out of range.
    fn get_heading_config(&self, level: u8) -> Option<&crate::core::config::HeadingConfig> {
        match level {
            1 => Some(&self.config.heading.h1),
            2 => Some(&self.config.heading.h2),
            3 => Some(&self.config.heading.h3),
            4 => Some(&self.config.heading.h4),
            _ => None,
        }
    }

    fn build_horizontal_rule_spans(&self, width: usize) -> Vec<VisualSpan> {
        if width == 0 {
            return Vec::new();
        }
        if let Some(fg) = self.config.horizontal_rule.color.to_ratatui_color() {
            vec![VisualSpan {
                start: 0,
                end: width,
                style: Style::default().fg(fg),
            }]
        } else {
            Vec::new()
        }
    }

    fn reset_parent_focus_connector_state(&mut self) {
        self.reset_parent_focus_connector_state_bounded(None);
    }

    fn reset_parent_focus_connector_state_bounded(&mut self, stop_at: Option<BlockId>) {
        self.parent_focus_connector_focus = self.editor_mode.cursor().map(|cursor| cursor.block_id);
        self.parent_focus_connector_links.clear();

        let Some(focus_id) = self.parent_focus_connector_focus else {
            return;
        };

        let mut chain = vec![focus_id];
        let mut current = self
            .document
            .get_block(&focus_id)
            .and_then(|block| block.parent);
        while let Some(parent_id) = current {
            chain.push(parent_id);
            if Some(parent_id) == stop_at {
                break;
            }
            current = self
                .document
                .get_block(&parent_id)
                .and_then(|block| block.parent);
        }

        self.parent_focus_connector_links = chain
            .windows(2)
            .map(|pair| ParentFocusConnectorLinkState {
                child_id: pair[0],
                parent_id: pair[1],
                column: self.calculate_depth(pair[1]) * self.config.indent_width,
                reached_child: false,
            })
            .collect();
    }

    fn block_has_ancestor(&self, block_id: BlockId, ancestor_id: BlockId) -> bool {
        self.document
            .walk_parent_chain(block_id, |block, _depth| {
                if block.id == ancestor_id {
                    std::ops::ControlFlow::Break(true)
                } else {
                    std::ops::ControlFlow::Continue(())
                }
            })
            .unwrap_or(false)
    }

    fn parent_focus_connector_for_row(
        &mut self,
        block_id: BlockId,
        line_index: usize,
    ) -> Vec<ParentFocusConnector> {
        if self.parent_focus_connector_focus.is_none() {
            return Vec::new();
        }

        let mut connectors = Vec::new();
        for idx in 0..self.parent_focus_connector_links.len() {
            let link = self.parent_focus_connector_links[idx];
            if link.reached_child {
                continue;
            }

            if block_id == link.child_id {
                if line_index == 0 {
                    connectors.push(ParentFocusConnector {
                        kind: ParentFocusConnectorKind::Corner,
                        column: link.column,
                    });
                    self.parent_focus_connector_links[idx].reached_child = true;
                }
                continue;
            }

            if block_id == link.parent_id {
                if line_index != 0 {
                    connectors.push(ParentFocusConnector {
                        kind: ParentFocusConnectorKind::Vertical,
                        column: link.column,
                    });
                }
                continue;
            }

            if self.block_has_ancestor(block_id, link.parent_id) {
                connectors.push(ParentFocusConnector {
                    kind: ParentFocusConnectorKind::Vertical,
                    column: link.column,
                });
            }
        }

        connectors.sort_by_key(|connector| connector.column);
        connectors
    }

    fn parent_focus_connector_before_block_start(
        &mut self,
        block_id: BlockId,
    ) -> Vec<ParentFocusConnector> {
        let mut connectors = Vec::new();
        for link in &self.parent_focus_connector_links {
            if link.reached_child {
                continue;
            }

            if link.parent_id == block_id {
                continue;
            }

            if link.child_id == block_id || self.block_has_ancestor(block_id, link.parent_id) {
                connectors.push(ParentFocusConnector {
                    kind: ParentFocusConnectorKind::Vertical,
                    column: link.column,
                });
            }
        }

        connectors.sort_by_key(|connector| connector.column);
        connectors
    }

    // NOTE: build_horizontal_rule_row, heading_style_span_for_row, build_row_spans,
    // build_row_inline_images, build_image_placeholder_rows, clip_visual_spans,
    // and get_or_highlight_line have been moved to span_helpers.rs

    /// Handle wrap error by logging and creating an error placeholder row
    ///
    /// # Arguments
    /// * `err` - The render error that occurred
    /// * `block_id` - The block ID (used if err.block_id is not available)
    /// * `selected` - Whether the block is selected
    ///
    /// # Returns
    /// A VisualRow representing the error placeholder
    fn handle_wrap_error(&self, err: RenderError, block_id: BlockId, selected: bool) -> VisualRow {
        crate::core::logging::log_render_error(err.block_id, err.revision, &err.reason);
        VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Borrowed(ERROR_ROW_TEXT),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::ErrorPlaceholder,
            selected,
            prefix: BlockPrefix::for_block(false, self.config),
            parent_focus_connector: Vec::new(),
            quote_kind: QuoteRowKind::None,
            task_table: None,
        }
    }

    // NOTE: build_page_visual_rows, build_tasks_overview_visual_rows,
    // build_backlinks_section, group_backlinks_by_page, and build_visual_rows
    // have been moved to page_rows.rs

    // NOTE: render_block_with_children and render_single_block
    // have been moved to block_rendering.rs

    // NOTE: build_stream_visual_rows and build_backlinks_for_stream_day
    // have been moved to stream_rows.rs

    /// Get the display text for a block.
    ///
    /// REFACTOR2-07: Property blocks now store complete line in block.text,
    /// so we just return the text directly for all block types. Cockpit task
    /// rows use their presentation-only Task column source text instead.
    fn get_block_display_text(&self, block: &Block) -> String {
        match self.text_variant {
            RenderTextVariant::Source => block.text.to_string(),
            RenderTextVariant::TaskCockpit | RenderTextVariant::TaskCockpitCompact => {
                cockpit_text::cockpit_task_source_text(&block.text.to_string(), self.now)
            }
        }
    }

    /// Text a non-focused block shows, without its numbering line: the result
    /// of a query block, otherwise the block text.
    fn get_non_focused_display_text(
        &self,
        block_id: BlockId,
        revision: u64,
        raw_text: &str,
    ) -> String {
        let raw_text = &*without_numbering_line(raw_text);
        let parsed = crate::core::format::parse_block_format(
            block_id,
            revision,
            raw_text,
            &self.config.link_schemes,
        );
        if let Some(query_block) = parsed.query_block.as_ref() {
            match &query_block.analysis {
                Ok(ast) => {
                    let result = execute_query_for_block_with_schemes(
                        self.document,
                        block_id,
                        revision,
                        ast,
                        &self.config.link_schemes,
                    );
                    format_query_result(
                        &result,
                        ast.view,
                        rust_i18n::t!("query_blocks.empty").as_ref(),
                    )
                }
                Err(err) => {
                    rust_i18n::t!("query_blocks.error", message = err.message.as_str()).to_string()
                }
            }
        } else {
            raw_text.to_string()
        }
    }

    fn query_cache_freshness_stamp(
        &self,
        block_id: BlockId,
        revision: u64,
        raw_text: &str,
        render_mode: RenderMode,
    ) -> u64 {
        if render_mode != RenderMode::NonFocusedDisplay || !self.looks_like_query_block(raw_text) {
            return 0;
        }

        let parsed = crate::core::format::parse_block_format(
            block_id,
            revision,
            &without_numbering_line(raw_text),
            &self.config.link_schemes,
        );
        if parsed.query_block.is_none() {
            return 0;
        }

        self.document.workspace_generation()
    }

    fn looks_like_query_block(&self, raw_text: &str) -> bool {
        raw_text.trim_start().starts_with("{{query")
    }

    /// Line count of the first code snippet in `text`, which sizes the
    /// line-number gutter; `None` if `text` has no code line.
    fn code_snippet_total_lines(text: &str) -> Option<usize> {
        use super::code_block::analyze_code_snippets;

        analyze_code_snippets(text)
            .content_lines
            .first()
            .map(|line| line.total_lines)
    }

    /// Columns taken by the decorations (borders, line numbers) of a
    /// non-focused code block with a snippet of `total_lines` lines.
    fn code_decoration_width(&self, total_lines: Option<usize>) -> usize {
        let Some(total) = total_lines else {
            return 0; // Not a code block
        };

        let mut width = 0;

        // Borders (left + right): "│ " + " │" = 4 chars total
        if !matches!(self.config.code_block.border_style, BorderStyle::None) {
            width += 4;
        }

        // Line numbers: "{num} │ " where num width depends on total lines
        if self.config.code_block.show_line_numbers && total > 0 {
            width += total.to_string().len() + 3; // number + " │ "
        }

        width
    }

    /// See [`WrappedBlock::resolved_text_hash`].
    fn resolved_text_hash(text: &str, refs: &[ResolvedBlockRef]) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        for reference in refs {
            (reference.start, reference.end).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Get wrapped block from cache or compute it, using focus-aware render mode
    fn get_or_wrap_block(&mut self, block_id: BlockId) -> Result<WrappedBlock, RenderError> {
        let block = match self.document.get_block(&block_id) {
            Some(b) => b,
            None => return Err(RenderError::new(block_id, 0, "block not found")),
        };

        let revision = block.revision;
        let render_mode = match self.editor_mode {
            // Cockpit task rows are a read-only presentation and never raw.
            _ if self.text_variant.is_task_cockpit() => RenderMode::NonFocusedDisplay,
            EditorMode::Edit { cursor, .. } if block_id == cursor.block_id => {
                RenderMode::FocusedRaw
            }
            _ => RenderMode::NonFocusedDisplay,
        };

        // Get display text (includes "key:: " prefix for property blocks)
        let text = self.get_block_display_text(block);
        let query_freshness =
            self.query_cache_freshness_stamp(block_id, revision, &text, render_mode);
        let freshness = if self.text_variant.is_task_cockpit() {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            query_freshness.hash(&mut hasher);
            text.hash(&mut hasher);
            hasher.finish()
        } else if self.plain_callouts {
            // Cockpit children show callout markers as stored text; keep
            // their wrapped rows apart from the ordinary callout rendering.
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            query_freshness.hash(&mut hasher);
            "plain_callouts".hash(&mut hasher);
            hasher.finish()
        } else {
            query_freshness
        };

        // A numbered item and a callout wrap narrower. The inset of an item
        // changes with its list while its revision stays the same.
        let list_inset = self.list_text_inset(&block_id);
        let inset = list_inset + self.callout_text_inset(&text);

        if let Some(cached) = self.wrap_cache.get_with_freshness(
            block_id,
            self.wrap_width,
            revision,
            render_mode,
            freshness,
            self.text_variant,
        ) && cached.inset == inset + self.code_decoration_width(cached.code_total_lines)
            && cached.resolved_text_hash.is_none_or(|hash| {
                let shown = self.get_non_focused_display_text(block_id, revision, &text);
                let (resolved, refs) = resolve_block_refs_in_text_with_visibility(
                    &shown,
                    |id| self.document.resolve_block_text(id),
                    &self.config.links.markers,
                );
                Self::resolved_text_hash(&resolved, &refs) == hash
            })
        {
            return Ok(cached.clone());
        }
        let wrapped = if render_mode == RenderMode::FocusedRaw {
            #[cfg(feature = "perf")]
            let _wrap_timer = RenderWrapTimer::new();
            // A focused callout keeps its frame or bar and wraps narrower.
            WrappedBlock::from_text_inset(
                block_id,
                revision,
                self.wrap_width,
                inset,
                render_mode,
                &text,
                None,
            )
        } else {
            #[cfg(feature = "perf")]
            let _format_timer = RenderFormatTimer::new();
            let non_focused_text = self.get_non_focused_display_text(block_id, revision, &text);

            // For non-focused blocks: resolve block references first
            // This transforms ((block-id)) to the referenced block's text
            let (resolved_text, mut resolved_refs) = resolve_block_refs_in_text_with_visibility(
                &non_focused_text,
                |id| self.document.resolve_block_text(id),
                &self.config.links.markers,
            );

            let resolved_text_hash = text
                .contains("((")
                .then(|| Self::resolved_text_hash(&resolved_text, &resolved_refs));

            // A callout renders snippets, tables and inline images as plain
            // text lines.
            let callout = self.callout_of(&text);

            // Parse the resolved text (not cached, as block refs may change)
            let mut parsed = crate::core::format::parse_block_format(
                block_id,
                revision,
                &resolved_text,
                &self.config.link_schemes,
            );
            if callout.is_some() {
                callout::drop_code_snippet_spans(&mut parsed, &resolved_text);
            }

            // Build display mapping from resolved text (LINK-9: include resolved refs for styling)
            let mapping = build_display_mapping_with_options(
                &resolved_text,
                &parsed,
                Some(&resolved_refs),
                &self.config.link_schemes,
                &self.config.video_embed_symbol,
                &self.config.links.markers,
            );
            let mut mapping = if callout.is_some() {
                mapping
            } else {
                apply_table_layout_to_mapping(
                    &resolved_text,
                    &mapping,
                    &self.config.table,
                    self.wrap_width.saturating_sub(list_inset),
                )
            };
            if let Some(info) = callout {
                self.apply_callout_display(&mut mapping, info);
            }
            if self.text_variant == RenderTextVariant::TaskCockpit
                && let Some(task_status) = parsed.task_status
            {
                // The Status column shows the keyword; the Task column omits it.
                // The compact layout has no Status column and keeps it.
                cockpit_text::strip_display_prefix(&mut mapping, task_status.content_start);
            }
            if let Some(hidden) = self.hidden_line(block) {
                // The mapping counts with the hidden line from here on.
                let refs = hidden.restore_in_refs(&resolved_refs);
                let hidden = hidden.resolved(&resolved_refs);
                mapping.insert_hidden_raw(hidden.start, hidden.len, hidden.line_follows);
                resolved_refs = refs;
            }
            let display_text = mapping.display_text.clone();

            // Decorations of code blocks (borders, line numbers) reduce the
            // width available for text. Like every inset they are not part of
            // the cache width, so lookups with the viewport width find the
            // entry.
            let code_total_lines = if callout.is_some() {
                None
            } else {
                Self::code_snippet_total_lines(&resolved_text)
            };
            #[cfg(feature = "perf")]
            let _wrap_timer = RenderWrapTimer::new();
            WrappedBlock::from_text_inset(
                block_id,
                revision,
                self.wrap_width,
                inset + self.code_decoration_width(code_total_lines),
                render_mode,
                &display_text,
                Some(mapping),
            )
            .map(|wrapped| WrappedBlock {
                code_total_lines,
                resolved_text_hash,
                resolved_refs,
                ..wrapped
            })
        }?;
        self.wrap_cache
            .insert_with_freshness(wrapped.clone(), freshness, self.text_variant);
        Ok(wrapped)
    }

    /// Calculate tree depth (distance from root)
    ///
    /// Includes circular reference detection to prevent infinite loops.
    /// If a circular reference is detected, logs an error and returns the depth
    /// at the point of detection.
    fn calculate_depth(&self, block_id: BlockId) -> usize {
        use std::ops::ControlFlow;

        // Walk parent chain and count depth
        // If we reach the end without finding a root, depth will be the final value
        let mut final_depth = 0;
        self.document.walk_parent_chain(block_id, |_block, depth| {
            final_depth = depth;
            ControlFlow::<()>::Continue(())
        });
        // Apply depth offset for BlockExcerpt indentation normalisation (spec §5.2).
        // Outside of excerpt rendering, depth_offset is always 0 so this is a no-op.
        final_depth.saturating_sub(self.depth_offset)
    }

    // NOTE: build_row_spans, build_row_inline_images, build_image_placeholder_rows,
    // clip_visual_spans, and get_or_highlight_line have been moved to span_helpers.rs
}

/// Widget for rendering the viewport
pub struct ViewportWidget<'a> {
    /// Visual rows to render
    pub(crate) rows: Vec<VisualRow>,
    /// Cursor position (row_index, column) if visible
    pub(crate) cursor_pos: Option<(usize, usize)>,
    /// Whether to render the cursor (false in Select/Visual modes)
    pub(crate) show_cursor: bool,
    /// First visible row (for scrolling)
    pub(crate) scroll_offset: usize,
    /// Visual configuration
    pub(crate) config: &'a VisualConfig,
}

impl<'a> ViewportWidget<'a> {
    /// Create a new viewport widget
    pub fn new(
        rows: Vec<VisualRow>,
        cursor_pos: Option<(usize, usize)>,
        show_cursor: bool,
        config: &'a VisualConfig,
        scroll_offset: usize,
    ) -> Self {
        ViewportWidget {
            rows,
            cursor_pos,
            show_cursor,
            scroll_offset,
            config,
        }
    }
}

impl<'a> Widget for ViewportWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let height = area.height as usize;
        let width = area.width as usize;

        // NOTE: scroll_to_cursor() is called in main.rs before render()
        // Do NOT call it here, as it would override manual scrolling (e.g., mouse wheel)

        // Render visible rows
        for (screen_row, visual_row) in self
            .rows
            .iter()
            .skip(self.scroll_offset)
            .take(height)
            .enumerate()
        {
            let y = area.y + screen_row as u16;
            let mut row_base_style = calculate_row_base_style(
                visual_row.selected,
                visual_row.code_block_role,
                self.config,
            );
            if !visual_row.selected {
                let table_overlay = table_row_overlay_style(visual_row, self.config);
                if table_overlay != Style::default() {
                    row_base_style = row_base_style.patch(table_overlay);
                }
            }

            match visual_row.kind {
                VisualRowKind::Spacing => {
                    paint_parent_focus_connector(
                        buf,
                        area.x,
                        y,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                        row_base_style,
                    );
                    continue;
                }
                VisualRowKind::ImagePlaceholder => {
                    let bullet_prefix = visual_row.prefix.text();
                    let (indent, prefix, prefix_width) = calculate_indent_and_bullet(
                        visual_row.depth,
                        visual_row.line_index,
                        bullet_prefix,
                        self.config,
                    );
                    let mut indent = indent;
                    let mut prefix = prefix;
                    apply_parent_focus_connector(
                        &mut indent,
                        &mut prefix,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                    );
                    let mut x = area.x;
                    x = write_segment(buf, x, y, width, &indent, row_base_style);
                    x = write_segment(buf, x, y, width, prefix.as_str(), row_base_style);
                    paint_parent_focus_connector(
                        buf,
                        area.x,
                        y,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                        row_base_style,
                    );
                    write_segment(
                        buf,
                        x,
                        y,
                        width.saturating_sub(prefix_width),
                        &visual_row.text,
                        row_base_style,
                    );
                }
                VisualRowKind::ErrorPlaceholder => {
                    let msg_style = Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD);
                    write_segment(buf, area.x, y, width, &visual_row.text, msg_style);
                }
                VisualRowKind::HeadingSeparator => {
                    let bullet_prefix = visual_row.prefix.text();
                    let (indent, prefix, prefix_width) = calculate_indent_and_bullet(
                        visual_row.depth,
                        visual_row.separator_prefix_line(),
                        bullet_prefix,
                        self.config,
                    );
                    let mut indent = indent;
                    let mut prefix = prefix;
                    apply_parent_focus_connector(
                        &mut indent,
                        &mut prefix,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                    );

                    let mut x = area.x;
                    x = write_segment(buf, x, y, width, &indent, row_base_style);
                    x = write_segment(buf, x, y, width, prefix.as_str(), row_base_style);
                    paint_parent_focus_connector(
                        buf,
                        area.x,
                        y,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                        row_base_style,
                    );

                    let mut spans = visual_row.spans.clone();
                    spans.extend(table_header_content_spans(visual_row, self.config));
                    spans.extend(table_background_spans(visual_row, self.config));
                    spans.extend(table_border_spans(visual_row, self.config));
                    write_text_with_spans(
                        buf,
                        x,
                        y,
                        width.saturating_sub(prefix_width),
                        &visual_row.text,
                        &spans,
                        row_base_style,
                    );
                }
                VisualRowKind::DerivedDuration => {
                    let indent = " ".repeat(
                        visual_row.depth * self.config.indent_width + visual_row.prefix.width(),
                    );
                    let x = write_segment(buf, area.x, y, width, &indent, row_base_style);
                    write_text_with_spans(
                        buf,
                        x,
                        y,
                        width.saturating_sub(indent.len()),
                        &visual_row.text,
                        &visual_row.spans,
                        row_base_style,
                    );
                }
                VisualRowKind::Content | VisualRowKind::MermaidDiagram => {
                    let bullet_prefix = visual_row.prefix.text();

                    // Calculate indentation and bullet prefix
                    let (indent, prefix, prefix_width) = calculate_indent_and_bullet(
                        visual_row.depth,
                        visual_row.line_index,
                        bullet_prefix,
                        self.config,
                    );
                    let mut indent = indent;
                    let mut prefix = prefix;
                    apply_parent_focus_connector(
                        &mut indent,
                        &mut prefix,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                    );

                    // Render indent + prefix with default style, then the bar
                    // of a bar-style callout.
                    let mut x = area.x;
                    x = write_segment(buf, x, y, width, &indent, row_base_style);
                    x = write_segment(buf, x, y, width, prefix.as_str(), row_base_style);
                    let (bar_x, bar_width) = write_callout_bar(
                        buf,
                        x,
                        y,
                        width,
                        visual_row,
                        self.config,
                        row_base_style,
                    );
                    x = bar_x;
                    let prefix_width = prefix_width + bar_width;
                    paint_parent_focus_connector(
                        buf,
                        area.x,
                        y,
                        &visual_row.parent_focus_connector,
                        visual_row.depth,
                        self.config,
                        row_base_style,
                    );

                    // Render body with spans
                    let mut spans = visual_row.spans.clone();
                    spans.extend(table_header_content_spans(visual_row, self.config));
                    spans.extend(table_background_spans(visual_row, self.config));
                    spans.extend(table_border_spans(visual_row, self.config));
                    write_row_text(
                        buf,
                        x,
                        y,
                        width.saturating_sub(prefix_width),
                        &visual_row.text,
                        &spans,
                        visual_row,
                        row_base_style,
                        self.config,
                    );
                }
            }
        }

        // Render cursor if visible and show_cursor is true
        if self.show_cursor
            && let Some((cursor_row, cursor_col)) = self.cursor_pos
            && cursor_row >= self.scroll_offset
            && cursor_row < self.scroll_offset + height
        {
            let screen_row = cursor_row - self.scroll_offset;
            let y = area.y + screen_row as u16;

            // Calculate cursor x position using helper
            if let Some(row) = self.rows.get(cursor_row)
                && let Some(cursor_x) = calculate_cursor_x_position(cursor_col, row, self.config)
            {
                let cursor_x = cursor_x.min(width.saturating_sub(1));

                // Render cursor using helper
                if (area.x as usize + cursor_x) < (area.x as usize + width) {
                    let x = area.x + cursor_x as u16;
                    render_cursor_at(buf, x, y, self.config);
                }
            }
        }
    }
}
