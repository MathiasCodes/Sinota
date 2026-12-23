//! Clicks on rows that show resolved block references
//! (`spec/20-editor-interaction.md` §10.3).

use unicode_width::UnicodeWidthStr;

use super::{RenderResult, WrappedBlock};

impl WrappedBlock {
    /// Offset in the stored text of the character at column `x` of
    /// `visual_line`. The display mapping counts in the text with block
    /// references resolved; a position on the displayed text of a reference
    /// becomes the start of the reference.
    pub fn click_byte_offset(&self, visual_line: usize, x: usize) -> RenderResult<usize> {
        let mut offset = self.visual_pos_to_byte_offset(visual_line, x)?;

        // Right of a row whose reference does not continue on the next one:
        // wrapping dropped whitespace at the end of the resolved text.
        let row = &self.rows[visual_line];
        let shown = self
            .display_mapping
            .as_ref()
            .map_or(self.text.as_str(), |m| m.display_text.as_str());
        if x >= UnicodeWidthStr::width(&shown[row.start_byte..row.end_byte])
            && let Some(next) = self.rows.get(visual_line + 1)
            && let Some(reference) = self
                .resolved_refs
                .iter()
                .find(|r| r.start < offset && offset < r.end)
            && self.visual_pos_to_byte_offset(visual_line + 1, 0)? >= reference.end
            && next.start_byte > row.end_byte
        {
            offset = reference.end;
        }

        let mut stored = offset;
        for reference in &self.resolved_refs {
            if offset < reference.start {
                break;
            }
            if offset < reference.end {
                return Ok(reference.source_start);
            }
            stored = reference.source_end + (offset - reference.end);
        }
        Ok(stored)
    }
}
