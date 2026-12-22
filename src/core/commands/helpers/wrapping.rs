// Wrapping and visual position helpers
//
// This module contains helper methods for wrapping and visual positioning:
// - wrap_block_for
// - visual_pos_for

use crate::core::commands::CommandExecutor;
use crate::core::document::BlockId;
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

        if let Some(cached) = self.wrap_cache.get(
            block_id,
            self.wrap_width,
            revision,
            crate::render::wrap::RenderMode::FocusedRaw,
        ) {
            return Ok(cached.clone());
        }

        let text = block.text.to_string();
        // A callout keeps its frame or bar while focused, so its text wraps
        // narrower exactly as the renderer wraps it.
        let inset = self.callouts.text_inset(&text, self.callout_bar_width);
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
