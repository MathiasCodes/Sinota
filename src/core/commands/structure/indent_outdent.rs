use crate::core::commands::helpers::structure::{
    IndentTargetStatus, indent_block_under_previous_sibling, indent_target_status,
};

use super::super::executor::CommandExecutor;
use super::super::types::{Command, CommandResult, Invalidation, InvalidationSet};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_indent(&mut self) -> CommandResult {
        use super::super::types::EditorMode;

        let block_id = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            EditorMode::Select { selected_block, .. } => {
                match selected_block {
                    Some(id) => *id,
                    None => return CommandResult::failure(), // No selection
                }
            }
            EditorMode::Visual { .. } => return CommandResult::failure(), // Not supported yet
        };

        match indent_target_status(&self.document, block_id) {
            IndentTargetStatus::MissingPreviousSibling => return CommandResult::failure(),
            IndentTargetStatus::PropertyBlockTarget => {
                self.set_status_warning(
                    rust_i18n::t!("editing.alert.frontmatter_indent_blocked").to_string(),
                );
                return CommandResult::failure();
            }
            IndentTargetStatus::Valid => {}
        }

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        if !indent_block_under_previous_sibling(&mut self.document, block_id) {
            return CommandResult::failure();
        }

        // Cursor stays in the same block (already synced)

        // Record transaction
        self.record_transaction(Command::Indent, before_state, before_mode);

        // Invalidate viewport (structure changed)
        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_outdent(&mut self) -> CommandResult {
        use super::super::types::EditorMode;
        use crate::core::view_mode::ViewMode;

        let block_id = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            EditorMode::Select { selected_block, .. } => {
                match selected_block {
                    Some(id) => *id,
                    None => return CommandResult::failure(), // No selection
                }
            }
            EditorMode::Visual { .. } => return CommandResult::failure(), // Not supported yet
        };

        // BEV-10: In BlockExcerpt view, prevent outdenting a block whose parent
        // is the excerpt root — doing so would move the block outside the excerpt
        // boundary (spec §10.1). Also prevent outdenting the root block itself,
        // which would move it in the source page hierarchy.
        if let ViewMode::BlockExcerpt { root_block_id, .. } = &self.view_mode {
            if block_id == *root_block_id {
                return CommandResult::success(InvalidationSet::new()); // No-op.
            }
            let parent_is_root = self
                .document
                .get_block(&block_id)
                .and_then(|b| b.parent)
                .map(|parent_id| parent_id == *root_block_id)
                .unwrap_or(false);
            if parent_is_root {
                return CommandResult::success(InvalidationSet::new()); // No-op.
            }
        }

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let result = self.outdent_block_internal(block_id);
        if !result.success {
            return result;
        }

        // Cursor stays in the same block (already synced)

        // Record transaction
        self.record_transaction(Command::Outdent, before_state, before_mode);

        result
    }
}
