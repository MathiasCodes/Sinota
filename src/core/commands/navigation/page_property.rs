use super::super::executor::CommandExecutor;
use super::super::offset_validity::restore_stored_cursor;
use super::super::types::{CommandResult, InvalidationSet};
use crate::core::view_mode::ViewMode;

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_goto_page_property(&mut self) -> CommandResult {
        // BEV-10: Property focus is not available in excerpt view (spec §3.3).
        // Journal pages display no page properties, also not for a backlink
        // row selected on such a page.
        let no_properties = match &self.view_mode {
            ViewMode::JournalStream { .. } | ViewMode::BlockExcerpt { .. } => true,
            ViewMode::SinglePage(page_key) => page_key.is_journal(),
            _ => false,
        };
        if no_properties {
            return CommandResult::success(InvalidationSet::new())
                .with_shared_document_mutation(false);
        }

        // Get current page from cursor or selected block
        let current_block_id = match &self.editor_mode {
            crate::core::commands::EditorMode::Edit { cursor, .. } => cursor.block_id,
            crate::core::commands::EditorMode::Select {
                selected_block: Some(id),
                ..
            } => *id,
            _ => return CommandResult::failure(),
        };

        // Find the page containing this block
        let page_key = match self.document.find_page_of_block(&current_block_id) {
            Some(p) => p.key.clone(),
            None => return CommandResult::failure(),
        };

        // A block of a journal page has no property area to jump to either.
        if page_key.is_journal() {
            return CommandResult::success(InvalidationSet::new())
                .with_shared_document_mutation(false);
        }

        let is_property_block = self
            .document
            .get_block(&current_block_id)
            .map(|block| block.is_property_block())
            .unwrap_or(false);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();

        if is_property_block {
            if let Some(state) = self.property_return_state.take() {
                let target_block_id = match &state {
                    crate::core::commands::EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
                    crate::core::commands::EditorMode::Select { selected_block, .. } => {
                        *selected_block
                    }
                    _ => None,
                };

                let state_valid = target_block_id
                    .and_then(|id| self.document.find_page_of_block(&id))
                    .map(|page| page.key.clone())
                    == Some(page_key.clone());

                if state_valid {
                    self.editor_mode = state;
                    restore_stored_cursor(&self.document, &mut self.editor_mode);
                    return CommandResult::success(invalidations);
                }
            }

            let first_content_id = self.document.get_page(&page_key).and_then(|page| {
                page.root_blocks.iter().find_map(|id| {
                    self.document.get_block(id).and_then(|block| {
                        if block.is_property_block() {
                            None
                        } else {
                            Some(*id)
                        }
                    })
                })
            });

            let content_id = match first_content_id {
                Some(id) => id,
                None => {
                    let new_block_id = self.document.create_block();
                    self.document
                        .add_root_block_to_page(&page_key, new_block_id);
                    new_block_id
                }
            };

            match &mut self.editor_mode {
                crate::core::commands::EditorMode::Edit {
                    cursor,
                    char_selection,
                    ..
                } => {
                    cursor.block_id = content_id;
                    cursor.byte_offset = 0;
                    cursor.set_preferred_visual_x(0);
                    *char_selection = None;
                }
                crate::core::commands::EditorMode::Select {
                    selected_block,
                    multi_block_selection,
                    ..
                } => {
                    *selected_block = Some(content_id);
                    *multi_block_selection = None;
                }
                _ => return CommandResult::failure(),
            }

            return CommandResult::success(invalidations);
        }

        self.property_return_state = Some(self.editor_mode.clone());

        // REFACTOR-07: Check if page has property blocks
        // Get all property blocks for this page
        let property_blocks = self.document.get_property_blocks(&page_key);

        let first_property_id = if property_blocks.is_empty() {
            // No properties exist - create empty property line at document start
            // PP-19: Create a property block with empty text
            match self.document.add_property_block(&page_key, "") {
                Some(id) => id,
                None => return CommandResult::failure(),
            }
        } else {
            // Page has properties - use first property block
            property_blocks[0].0
        };

        // Update cursor/selection based on current mode
        match &mut self.editor_mode {
            crate::core::commands::EditorMode::Edit {
                cursor,
                char_selection,
                ..
            } => {
                // REFACTOR-07: Move cursor to start of first property block
                cursor.block_id = first_property_id;
                cursor.byte_offset = 0;
                cursor.set_preferred_visual_x(0);
                *char_selection = None;
            }
            crate::core::commands::EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                // REFACTOR-07: Select first property block
                *selected_block = Some(first_property_id);
                *multi_block_selection = None;
            }
            _ => return CommandResult::failure(),
        }

        CommandResult::success(invalidations)
    }
}
