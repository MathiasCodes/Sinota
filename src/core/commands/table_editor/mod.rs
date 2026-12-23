mod parsing;
mod replacement;
mod types;

pub(crate) use parsing::parse_table_segment;
pub(crate) use parsing::serialize_table_to_markdown;
pub(crate) use replacement::apply_table_segment_replacement;
pub use types::{ParsedTable, TableAlignment, TableEditorData};

use super::{CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use std::ops::Range;

impl CommandExecutor {
    pub(super) fn execute_open_table_editor(&mut self, available_width: u16) -> CommandResult {
        if !matches!(self.editor_mode, EditorMode::Select { .. }) {
            return CommandResult::failure();
        }

        let Some(block_id) = self.editor_mode.selected_block() else {
            return CommandResult::success(InvalidationSet::new());
        };

        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::success(InvalidationSet::new());
        };
        let block_text = block.text_content();

        let Some(segment) = super::structure::first_markdown_table_segment(&block_text) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let Some(parsed_table) = parse_table_segment(&block_text[segment.start..segment.end])
        else {
            return CommandResult::success(InvalidationSet::new());
        };

        CommandResult::success_with_table_editor_data(
            InvalidationSet::new(),
            TableEditorData {
                block_id,
                table_segment_byte_range: segment.start..segment.end,
                original_block_text: block_text.clone(),
                headers: parsed_table.headers,
                alignments: parsed_table.alignments,
                rows: parsed_table.rows,
                available_width,
            },
        )
    }

    pub(super) fn execute_confirm_table_edit(
        &mut self,
        block_id: crate::core::document::BlockId,
        byte_range: Range<usize>,
        new_table_markdown: String,
    ) -> CommandResult {
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        let block_text = block.text_content().to_string();

        let Some(replaced_text) =
            apply_table_segment_replacement(&block_text, byte_range.clone(), &new_table_markdown)
        else {
            return CommandResult::failure();
        };

        let old_offset = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } if cursor.block_id == block_id => cursor.byte_offset,
            _ => 0,
        };
        let before_mode = self.editor_mode.clone();
        let delta = super::transaction::TransactionDelta::TextEdit {
            block_id,
            old_text: block.text.clone(),
            old_offset,
        };

        {
            let Some(block) = self.document.get_block_mut(&block_id) else {
                return CommandResult::failure();
            };
            block.text = crate::core::text::TextBuffer::from_str(&replaced_text);
            block.increment_revision();
        }
        self.wrap_cache.invalidate_block(block_id);

        self.record_transaction_with_delta(
            super::Command::ConfirmTableEdit {
                block_id,
                byte_range,
                new_table_markdown,
            },
            delta,
            before_mode,
        );

        // The selection offsets belong to the replaced text.
        if self
            .editor_mode
            .cursor()
            .is_some_and(|cursor| cursor.block_id == block_id)
        {
            self.editor_mode.clear_char_selection();
        }

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);
        CommandResult::success(invalidations)
    }
}
