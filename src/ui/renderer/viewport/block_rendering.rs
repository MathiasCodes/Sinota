//! Block rendering helpers for viewport.
//!
//! This module contains `render_block_with_children` and `render_single_block` methods,
//! extracted from viewport.rs to reduce file size.

use crate::core::commands::EditorMode;
use crate::core::config::BorderStyle;
use crate::core::document::BlockId;
use crate::render::wrap::RenderMode;
use crate::ui::renderer::BlockPrefix;
use crate::ui::renderer::table::analyze_table_segments;
use crate::ui::renderer::types::{QuoteRowKind, VisualRow, VisualRowKind};
use std::borrow::Cow;
use unicode_width::UnicodeWidthStr;

use super::ViewportRenderer;
use super::block_rows::{BlockRowPath, BlockRowSource, CodeFooterGap, CodeHeaderSelection};
use super::hidden_line::HiddenLine;

impl<'a> ViewportRenderer<'a> {
    /// Render a block and all its children recursively.
    /// Returns a Vec of VisualRow for the block and its descendants.
    pub(super) fn render_block_with_children(&mut self, block_id: &BlockId) -> Vec<VisualRow> {
        let mut rows = Vec::new();

        // Get the block
        let block = match self.document.get_block(block_id) {
            Some(b) => b,
            None => return rows, // Block not found
        };

        // Render this block
        let block_rows = self.render_single_block(block_id);
        rows.extend(block_rows);

        if block.collapsed {
            return rows;
        }

        // Recursively render all children
        for child_id in &block.children {
            let child_rows = self.render_block_with_children(child_id);
            rows.extend(child_rows);
        }

        rows
    }

    /// Render a single block (without children).
    /// Returns a Vec of VisualRow for this block only.
    ///
    /// This renders blocks for backlinks with the same code block formatting
    /// as the main rendering pipeline (borders, syntax highlighting, etc.).
    pub(super) fn render_single_block(&mut self, block_id: &BlockId) -> Vec<VisualRow> {
        let mut rows = Vec::new();

        // Get the block
        let block = match self.document.get_block(block_id) {
            Some(b) => b,
            None => return rows,
        };

        // Check if this block is selected
        let selected = self.is_in_selected_subtree(*block_id);

        // Wrap the block
        let wrapped = match self.get_or_wrap_block(*block_id) {
            Ok(w) => w,
            Err(err) => {
                // On error, return an error placeholder row
                rows.push(self.handle_wrap_error(err, *block_id, selected));
                return rows;
            }
        };

        // Calculate tree depth
        let depth = self.calculate_depth(*block_id);
        let revision = block.revision;
        let is_select_mode = matches!(self.editor_mode, EditorMode::Select { .. });
        let is_display_mode =
            wrapped.render_mode == RenderMode::NonFocusedDisplay || is_select_mode;

        // Get display text (includes "key:: " prefix for property blocks)
        let display_text = self.get_block_display_text(block);
        let render_source_text = if is_display_mode {
            self.get_non_focused_display_text(*block_id, block.revision, &display_text)
        } else {
            display_text.clone()
        };

        // Parse formatting (needed for build_row_spans)
        let parsed = self.parse_row_source(block, &render_source_text, is_display_mode);

        if parsed.horizontal_rule && is_display_mode {
            let prefix = self.block_prefix(block);
            rows.push(self.build_horizontal_rule_row(*block_id, depth, selected, prefix));
            return rows;
        }

        let layout = self.block_row_layout(block, &wrapped, &render_source_text, is_display_mode);

        // Create VisualRow for each wrapped line; the code-footer gap is
        // scoped to this block.
        let prefix = self.block_prefix(block);
        self.build_block_rows(
            &mut rows,
            &BlockRowSource {
                wrapped: &wrapped,
                block_id: *block_id,
                depth,
                prefix: prefix.clone(),
                revision,
                render_source_text: &render_source_text,
                parsed: &parsed,
                is_display_mode,
                layout: &layout,
            },
            BlockRowPath {
                code_header_selection: CodeHeaderSelection::PerRow,
                footer_gap: &mut CodeFooterGap::default(),
                cursor_probes: None,
            },
        );

        if is_display_mode {
            self.replace_mermaid_snippet_rows(
                &mut rows,
                0,
                &wrapped,
                &layout.line_meta,
                layout.display_to_raw,
                &render_source_text,
                &layout.resolved_refs,
                *block_id,
                depth,
                &prefix,
                selected,
            );
        }

        rows
    }

    pub(super) fn active_table_frame_segment(
        &self,
        block_id: &BlockId,
        render_source_text: &str,
        hidden: Option<HiddenLine>,
        is_display_mode: bool,
    ) -> Option<ActiveTableFrameSegment> {
        if !is_display_mode
            || !self.config.table.enabled
            || !self.config.table.outer_border
            || matches!(self.config.table.border_style, BorderStyle::None)
        {
            return None;
        }

        let table_analysis = analyze_table_segments(render_source_text);
        let active_row_selection = match self.editor_mode {
            EditorMode::Select {
                selected_block: Some(selected_block),
                table_row_selection: Some(selection),
                ..
            } if selected_block == block_id => Some(selection),
            _ => None,
        };
        // Selection offsets count the hidden line.
        let full = |offset: usize| hidden.map_or(offset, |hidden| hidden.line_start(offset));
        let segment = active_row_selection
            .and_then(|selection| {
                table_analysis
                    .segments
                    .iter()
                    .find(|segment| full(segment.byte_range.start) == selection.table_start_offset)
            })
            .or_else(|| table_analysis.segments.first())?;
        let last_body_start = segment.body_rows.last()?.byte_range.start;

        Some(ActiveTableFrameSegment {
            header_start: full(segment.header.byte_range.start),
            delimiter_start: full(segment.delimiter.byte_range.start),
            last_body_start: full(last_body_start),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ActiveTableFrameSegment {
    header_start: usize,
    delimiter_start: usize,
    last_body_start: usize,
}

impl ActiveTableFrameSegment {
    pub(super) fn row_kind(
        self,
        line_start: usize,
        role: Option<crate::ui::renderer::table::TableRowRole>,
    ) -> Option<ActiveTableFrameRowKind> {
        if line_start == self.header_start {
            return Some(ActiveTableFrameRowKind::Top);
        }
        if line_start == self.delimiter_start {
            return Some(ActiveTableFrameRowKind::Delimiter);
        }
        if line_start == self.last_body_start
            && role == Some(crate::ui::renderer::table::TableRowRole::Body)
        {
            return Some(ActiveTableFrameRowKind::Bottom);
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActiveTableFrameRowKind {
    Top,
    Delimiter,
    Bottom,
}

pub(super) fn table_frame_width(text: &str) -> usize {
    UnicodeWidthStr::width(text).max(2)
}

pub(super) fn active_table_frame_row(
    block_id: BlockId,
    depth: usize,
    prefix: BlockPrefix,
    kind: ActiveTableFrameRowKind,
    width: usize,
    style: BorderStyle,
    parent_focus_connector: Vec<crate::ui::renderer::types::ParentFocusConnector>,
) -> VisualRow {
    let chars = active_table_frame_chars(style);
    let (left, right) = match kind {
        ActiveTableFrameRowKind::Top => (chars.top_left, chars.top_right),
        ActiveTableFrameRowKind::Bottom => (chars.bottom_left, chars.bottom_right),
        ActiveTableFrameRowKind::Delimiter => unreachable!("delimiter is an existing table row"),
    };
    let mut text = String::new();
    text.push(left);
    text.extend(std::iter::repeat_n(
        chars.horizontal,
        width.saturating_sub(2),
    ));
    text.push(right);

    VisualRow {
        block_id,
        line_index: usize::MAX,
        text: Cow::Owned(text),
        depth,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: Some(crate::ui::renderer::table::TableRowRole::Border),
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix,
        parent_focus_connector,
        quote_kind: QuoteRowKind::None,
        task_table: None,
    }
}

pub(super) fn normalize_active_table_delimiter_row_text(text: &mut String, style: BorderStyle) {
    let chars = active_table_frame_chars(style);
    replace_first_and_last_chars(text, chars.left_join, chars.right_join);
}

fn replace_first_and_last_chars(text: &mut String, first: char, last: char) {
    let char_count = text.chars().count();
    if char_count == 0 {
        return;
    }
    if char_count == 1 {
        *text = first.to_string();
        return;
    }

    let first_end = text.chars().next().map(char::len_utf8).unwrap_or(0);
    let last_start = text.char_indices().last().map(|(idx, _)| idx).unwrap_or(0);
    text.replace_range(last_start.., &last.to_string());
    text.replace_range(..first_end, &first.to_string());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveTableFrameChars {
    top_left: char,
    top_right: char,
    bottom_left: char,
    bottom_right: char,
    left_join: char,
    right_join: char,
    horizontal: char,
}

fn active_table_frame_chars(style: BorderStyle) -> ActiveTableFrameChars {
    match style {
        BorderStyle::Double => ActiveTableFrameChars {
            top_left: '╔',
            top_right: '╗',
            bottom_left: '╚',
            bottom_right: '╝',
            left_join: '╠',
            right_join: '╣',
            horizontal: '═',
        },
        BorderStyle::Single => ActiveTableFrameChars {
            top_left: '┌',
            top_right: '┐',
            bottom_left: '└',
            bottom_right: '┘',
            left_join: '├',
            right_join: '┤',
            horizontal: '─',
        },
        BorderStyle::Rounded => ActiveTableFrameChars {
            top_left: '╭',
            top_right: '╮',
            bottom_left: '╰',
            bottom_right: '╯',
            left_join: '├',
            right_join: '┤',
            horizontal: '─',
        },
        BorderStyle::None => ActiveTableFrameChars {
            top_left: ' ',
            top_right: ' ',
            bottom_left: ' ',
            bottom_right: ' ',
            left_join: ' ',
            right_join: ' ',
            horizontal: ' ',
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    fn render_active_table_texts(
        text: &str,
        width: usize,
        configure: impl FnOnce(&mut crate::core::config::VisualConfig),
    ) -> Vec<String> {
        use crate::core::commands::EditorMode;
        use crate::core::commands::types::TableRowSelection;
        use crate::core::config::VisualConfig;
        use crate::core::document::Document;
        use crate::core::format::FormatCache;
        use crate::core::index::LinkIndex;
        use crate::render::viewport::Viewport;
        use crate::render::wrap::WrapCache;
        use crate::ui::renderer::highlight_cache::SyntaxHighlightCache;

        let mut doc = Document::new();
        let block_id = doc.create_block_with_text(text);
        let editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: Some(TableRowSelection {
                table_start_offset: 0,
                anchor_row_index: 0,
                head_row_index: 0,
                source_page_key: None,
                source_block_id: None,
            }),
        };
        let mut wrap_cache = WrapCache::new();
        let mut format_cache = FormatCache::new();
        let mut highlight_cache = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let mut config = VisualConfig::test_default();
        configure(&mut config);
        let link_index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &doc,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            width,
            &config,
            &link_index,
        );

        renderer
            .render_single_block(&block_id)
            .into_iter()
            .map(|row| row.text.into_owned())
            .collect()
    }

    #[test]
    fn active_table_frame_rows_use_rounded_top_and_bottom_edges() {
        let block_id = BlockId::new();

        let top = active_table_frame_row(
            block_id,
            0,
            BlockPrefix::for_block(false, &Default::default()),
            ActiveTableFrameRowKind::Top,
            8,
            BorderStyle::Rounded,
            Vec::new(),
        );
        let bottom = active_table_frame_row(
            block_id,
            0,
            BlockPrefix::for_block(false, &Default::default()),
            ActiveTableFrameRowKind::Bottom,
            8,
            BorderStyle::Rounded,
            Vec::new(),
        );

        assert_eq!(top.text.as_ref(), "╭──────╮");
        assert_eq!(bottom.text.as_ref(), "╰──────╯");
        assert_eq!(
            top.table_row_role,
            Some(crate::ui::renderer::table::TableRowRole::Border)
        );
        assert_eq!(
            bottom.table_row_role,
            Some(crate::ui::renderer::table::TableRowRole::Border)
        );
    }

    #[test]
    fn active_table_delimiter_uses_side_joins_not_rounded_corners() {
        let mut row = "╭────┼────╮".to_string();

        normalize_active_table_delimiter_row_text(&mut row, BorderStyle::Rounded);

        assert_eq!(row, "├────┼────┤");
    }

    #[test]
    fn active_table_row_navigation_inserts_continuous_rounded_outer_frame() {
        let table_text = render_active_table_texts("| A | B |\n|---|---|\n| 1 | 2 |\n", 80, |_| {});

        assert!(
            table_text
                .iter()
                .any(|text| text.starts_with('╭') && text.ends_with('╮')),
            "active table frame should include a rounded top edge: {table_text:?}"
        );
        assert!(
            table_text
                .iter()
                .any(|text| text.starts_with('╰') && text.ends_with('╯')),
            "active table frame should include a rounded bottom edge: {table_text:?}"
        );
        assert!(
            table_text
                .iter()
                .any(|text| text.starts_with('├') && text.ends_with('┤')),
            "active table delimiter should join continuous outer sides: {table_text:?}"
        );
    }

    #[test]
    fn active_table_frame_rows_are_not_duplicated_for_wrapped_table_rows() {
        use crate::core::config::TableOverflowMode;

        let table_text = render_active_table_texts(
            "| Header words wrap | B |\n|---|---|\n| body | short |\n| last body words wrap | z |\n",
            20,
            |config| {
                config.table.overflow_mode = TableOverflowMode::Wrap;
            },
        );

        let top_count = table_text
            .iter()
            .filter(|text| text.starts_with('╭') && text.ends_with('╮'))
            .count();
        let bottom_count = table_text
            .iter()
            .filter(|text| text.starts_with('╰') && text.ends_with('╯'))
            .count();
        let rendered_table_row_count = table_text
            .iter()
            .filter(|text| text.starts_with('│') || text.starts_with('├'))
            .count();

        assert!(
            rendered_table_row_count > 4,
            "fixture should wrap header/body cells into extra visual table rows: {table_text:?}"
        );
        assert_eq!(
            top_count, 1,
            "expected exactly one top frame: {table_text:?}"
        );
        assert_eq!(
            bottom_count, 1,
            "expected exactly one bottom frame: {table_text:?}"
        );
    }

    #[test]
    fn active_table_frame_width_uses_display_cell_width_for_wide_unicode() {
        let table_text =
            render_active_table_texts("| 😀 | A |\n|---|---|\n| 😀 | C |\n", 80, |_| {});

        let top = table_text
            .iter()
            .find(|text| text.starts_with('╭') && text.ends_with('╮'))
            .expect("active table frame should include top edge");
        let body = table_text
            .iter()
            .find(|text| text.starts_with('│') && text.contains('😀'))
            .expect("rendered table should include wide Unicode row");
        let bottom = table_text
            .iter()
            .find(|text| text.starts_with('╰') && text.ends_with('╯'))
            .expect("active table frame should include bottom edge");

        assert_eq!(
            UnicodeWidthStr::width(top.as_str()),
            UnicodeWidthStr::width(body.as_str())
        );
        assert_eq!(
            UnicodeWidthStr::width(bottom.as_str()),
            UnicodeWidthStr::width(body.as_str())
        );
    }
}
