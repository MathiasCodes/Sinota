//! Callout block rendering support (`spec/60-content-formatting.md` §3.4B).
//!
//! A callout block shows a coloured bar between bullet and text. Non-focused, its
//! marker (`WARNING: `) is replaced by inserted display text (symbol and
//! label). Fenced snippets, tables and inline images inside the block render
//! as plain text lines.

use super::ViewportRenderer;
use super::line_meta::LineMeta;
use crate::core::cache::RenderTextVariant;
use crate::core::config::{CALLOUT_FRAME_INSET, callout_bar_width};
use crate::core::format::{CalloutInfo, CalloutKind, DisplayMapping, ParsedBlock, detect_callout};
use crate::ui::callout_label::callout_label;
use crate::ui::renderer::code_block::analyze_code_snippets;
use crate::ui::renderer::types::VisualSpan;
use ratatui::style::{Modifier, Style};

impl<'a> ViewportRenderer<'a> {
    /// Callout marker of a block's stored `text`, when callout rendering
    /// applies. Cockpit presentations and cockpit child subtrees show stored
    /// text unchanged (§3.4B.4).
    pub(super) fn callout_of(&self, text: &str) -> Option<CalloutInfo> {
        if self.text_variant != RenderTextVariant::Source || self.plain_callouts {
            return None;
        }
        detect_callout(text)
    }

    /// Whether callouts of `kind` render inside a frame (§3.4B.3).
    pub(super) fn callout_is_framed(&self, kind: CalloutKind) -> bool {
        self.config.callouts.is_framed(kind)
    }

    /// Columns the frame or bar of a callout takes from the wrap width of a
    /// block with stored `text`; `0` for other blocks.
    pub(super) fn callout_text_inset(&self, text: &str) -> usize {
        match self.callout_of(text) {
            Some(info) if self.callout_is_framed(info.kind) => CALLOUT_FRAME_INSET,
            Some(_) => callout_bar_width(&self.config.standard_bullet),
            None => 0,
        }
    }

    /// Header label of a framed callout: symbol, one space and label. An
    /// empty symbol omits the symbol and its space.
    pub(super) fn callout_header_label(&self, kind: CalloutKind) -> String {
        let label = callout_label(&self.config.callouts, kind, &self.callout_locale());
        let symbol = &self.config.callouts.get(kind).symbol;
        if symbol.is_empty() {
            label
        } else {
            format!("{symbol} {label}")
        }
    }

    /// Locale of the default callout labels.
    fn callout_locale(&self) -> String {
        #[cfg(test)]
        if let Some(locale) = self.test_locale {
            return locale.to_string();
        }
        rust_i18n::locale().to_string()
    }

    /// Inserted display text that replaces the marker: symbol, one space,
    /// label, `:` and one space. An empty symbol omits symbol and its space.
    pub(super) fn callout_display_prefix(&self, kind: CalloutKind) -> String {
        let label = callout_label(&self.config.callouts, kind, &self.callout_locale());
        let symbol = &self.config.callouts.get(kind).symbol;
        if symbol.is_empty() {
            format!("{label}: ")
        } else {
            format!("{symbol} {label}: ")
        }
    }

    /// Replace the marker of a non-focused callout in `mapping` by the
    /// inserted display text, and drop inline images (rendered as text). A
    /// framed callout carries symbol and label in its header row, so the
    /// marker is only hidden.
    pub(super) fn apply_callout_display(&self, mapping: &mut DisplayMapping, info: CalloutInfo) {
        mapping.display_images.clear();
        let prefix = if self.callout_is_framed(info.kind) {
            String::new()
        } else {
            self.callout_display_prefix(info.kind)
        };
        mapping.replace_raw_prefix(info.content_start, &prefix);
    }

    /// Style span over the inserted symbol and label that lie in the display
    /// range `row_start..row_end` of a wrapped row.
    pub(super) fn callout_prefix_span(
        &self,
        kind: CalloutKind,
        prefix_end: usize,
        row_start: usize,
        row_end: usize,
    ) -> Option<VisualSpan> {
        let end = prefix_end.min(row_end);
        if row_start >= end {
            return None;
        }
        Some(VisualSpan {
            start: 0,
            end: end - row_start,
            style: Style::default()
                .fg(self.config.callouts.get(kind).color)
                .add_modifier(Modifier::BOLD),
        })
    }
}

/// Drop inline spans that touch a fenced snippet (fence and content lines), so
/// the snippet lines of a callout keep their text unchanged.
pub(super) fn drop_code_snippet_spans(parsed: &mut ParsedBlock, text: &str) {
    let analysis = analyze_code_snippets(text);
    let ranges: Vec<_> = analysis
        .fence_ranges
        .iter()
        .cloned()
        .chain(
            analysis
                .content_lines
                .iter()
                .map(|line| line.byte_range.clone()),
        )
        .collect();
    parsed.spans.retain(|span| {
        !ranges
            .iter()
            .any(|range| span.start_byte < range.end && span.end_byte > range.start)
    });
}

/// Drop table metadata, and when `display_mode` also fence and code-line
/// metadata: callout blocks show those lines as plain text.
pub(super) fn plain_line_meta(line_meta: &mut [LineMeta], display_mode: bool) {
    for meta in line_meta {
        meta.table_row_role = None;
        if display_mode {
            meta.lang = None;
            meta.line_no = None;
            meta.total = None;
            meta.is_fence = false;
        }
    }
}
