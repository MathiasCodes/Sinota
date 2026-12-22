// Wrapping and visual position helpers
//
// This module contains helper methods for wrapping and visual positioning:
// - wrap_block_for
// - visual_pos_for

use crate::core::commands::CommandExecutor;
use crate::core::document::BlockId;
use crate::core::format::number_prefix_width;
use crate::render::wrap::{RenderError, WrappedBlock};

#[cfg(feature = "perf")]
use crate::core::perf::MappingTimer;

impl CommandExecutor {
    /// Get or compute the wrapped representation for a block at the current wrap width.
    ///
    /// REFACTOR2-06: Property blocks now store complete line in block.text,
    /// so no prefix addition is needed.
    pub(in crate::core::commands) fn wrap_block_for(
        &mut self,
        block_id: BlockId,
    ) -> Result<WrappedBlock, RenderError> {
        let block = self.document.get_block(&block_id).ok_or_else(|| {
            crate::render::wrap::RenderError::new(block_id, 0, "block not found for wrap")
        })?;
        let revision = block.revision;

        #[cfg(feature = "perf")]
        let _map_timer = MappingTimer::new();

        let text = block.text.to_string();
        // A numbered item and a callout wrap narrower exactly as the renderer
        // wraps them.
        let inset = self.list_text_inset(block_id)
            + self.callouts.text_inset(&text, self.callout_bar_width);

        if let Some(cached) = self.wrap_cache.get(
            block_id,
            self.wrap_width,
            revision,
            crate::render::wrap::RenderMode::FocusedRaw,
        ) && cached.inset == inset
        {
            return Ok(cached.clone());
        }

        let wrapped = WrappedBlock::from_text_inset(
            block_id,
            revision,
            self.wrap_width,
            inset,
            crate::render::wrap::RenderMode::FocusedRaw,
            &text,
            None,
        )?;
        self.wrap_cache.insert(wrapped.clone());
        Ok(wrapped)
    }

    /// Columns by which the number of `block_id` narrows its text
    /// (`spec/194-numbered-lists.md` §4.2).
    fn list_text_inset(&self, block_id: BlockId) -> usize {
        self.document
            .list_owner_of(&block_id)
            .and_then(|owner| self.document.numbered_list_items(&owner))
            .map_or(0, |items| {
                number_prefix_width(items.len(), self.number_marker_width)
                    .saturating_sub(self.standard_bullet_width)
            })
    }

    /// Compute the visual position (line, x) for a byte offset in a block.
    ///
    /// REFACTOR2-06: Property blocks now store complete line in block.text,
    /// so no offset adjustment is needed.
    pub(in crate::core::commands) fn visual_pos_for(
        &mut self,
        block_id: BlockId,
        byte_offset: usize,
    ) -> Option<(usize, usize)> {
        let wrapped = self.wrap_block_for(block_id).ok()?;
        wrapped.byte_offset_to_visual_pos(byte_offset).ok()
    }
}
