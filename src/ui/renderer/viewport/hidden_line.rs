//! The numbering line that non-focused blocks do not show
//! (`spec/194-numbered-lists.md` §4.3).
//!
//! Block kinds are recognised, and lines are analysed, in the text without the
//! line. Display mappings and line metadata are then moved back to the offsets
//! of the full text, which selection, search and clicks use.

use std::ops::Range;

use crate::core::document::Block;
use crate::core::format::{
    ParsedBlock, ResolvedBlockRef, numbering_line_range, parse_block_format,
};
use crate::core::query_block::analyze_query_block;

use super::ViewportRenderer;
use super::line_meta::LineMeta;

/// The bytes left out of a block's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct HiddenLine {
    /// Offset in the text without the line, equal to the offset in the full
    /// text.
    pub(super) start: usize,
    pub(super) len: usize,
    /// The bytes end with a line break, so a line follows, possibly an empty
    /// one. Otherwise they end the text.
    pub(super) line_follows: bool,
}

impl HiddenLine {
    fn from_range(text: &str, range: Range<usize>) -> Self {
        HiddenLine {
            start: range.start,
            len: range.end - range.start,
            line_follows: text[..range.end].ends_with('\n'),
        }
    }

    /// The same position after block references before it were resolved.
    pub(super) fn resolved(self, refs: &[ResolvedBlockRef]) -> Self {
        let start = refs
            .iter()
            .take_while(|reference| reference.source_end <= self.start)
            .fold(self.start, |start, reference| {
                start + (reference.end - reference.start)
                    - (reference.source_end - reference.source_start)
            });
        HiddenLine { start, ..self }
    }

    /// `refs`, resolved in the text without the line, with their offsets in
    /// the full text, stored and resolved.
    pub(super) fn restore_in_refs(self, refs: &[ResolvedBlockRef]) -> Vec<ResolvedBlockRef> {
        refs.iter()
            .cloned()
            .map(|mut reference| {
                if reference.source_start >= self.start {
                    reference.source_start += self.len;
                    reference.source_end += self.len;
                    reference.start += self.len;
                    reference.end += self.len;
                }
                reference
            })
            .collect()
    }

    /// Offset in the full text of the line starting at `offset` of the text
    /// without the hidden line.
    pub(super) fn line_start(self, offset: usize) -> usize {
        if offset >= self.start {
            offset + self.len
        } else {
            offset
        }
    }

    /// Like [`Self::line_start`] for the exclusive end of a line.
    pub(super) fn line_end(self, offset: usize) -> usize {
        if offset > self.start {
            offset + self.len
        } else {
            offset
        }
    }

    pub(super) fn shift_line_meta(self, line_meta: &mut [LineMeta]) {
        for meta in line_meta {
            meta.start = self.line_start(meta.start);
            meta.end = self.line_end(meta.end);
        }
    }
}

impl<'a> ViewportRenderer<'a> {
    /// The line left out when `block` is displayed. A query block shows its
    /// result instead of its text, so there are no offsets to correct.
    pub(super) fn hidden_line(&self, block: &Block) -> Option<HiddenLine> {
        let text = self.get_block_display_text(block);
        let range = numbering_line_range(&text)?;
        let rest = [&text[..range.start], &text[range.end..]].concat();
        analyze_query_block(&rest)
            .is_none()
            .then(|| HiddenLine::from_range(&text, range))
    }

    /// Format of the text the rows of `block` are built from. The format cache
    /// knows a block by its revision only, so text without the hidden line must
    /// not be shared with the raw text of the edited block.
    pub(super) fn parse_row_source(
        &mut self,
        block: &Block,
        render_source_text: &str,
        is_display_mode: bool,
    ) -> ParsedBlock {
        if is_display_mode && self.hidden_line(block).is_some() {
            return parse_block_format(
                block.id,
                block.revision,
                render_source_text,
                &self.config.link_schemes,
            );
        }
        self.format_cache
            .get_or_parse_variant(
                block.id,
                block.revision,
                self.text_variant,
                render_source_text,
                &self.config.link_schemes,
            )
            .clone()
    }
}
