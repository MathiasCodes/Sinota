// Public API for future features
#![allow(dead_code)]

// Commands module
//
// Responsibilities:
// - Define Command enum and execution pipeline
// - Execute commands deterministically against Document
// - Produce new state, CommandResult including invalidation hints
// - Undo/redo transactions
//
// Primary specs:
// - spec/50-command-model.md
// - spec/20-editor-interaction.md

mod actionable_target;
mod block_excerpt;
mod clipboard;
mod config_open;
mod editing;
pub mod executor;
mod git;
mod helpers;
mod insert_template;
mod journal;
mod lifecycle;
mod link_open;
mod mouse;
mod navigation;
mod navigation_history;
mod page_open;
mod pipeline;
mod selection;
mod split_view;
pub(crate) mod structure;
pub(crate) mod table_editor;
mod tasks_overview;
pub mod transaction;
mod transaction_recording;
pub mod types;
mod undo;

#[cfg(test)]
mod tests;

pub mod test_helpers;

pub use executor::CommandExecutor;
#[cfg(target_os = "windows")]
#[allow(unused_imports)]
pub(crate) use link_open::ShellExecuteParams;
#[cfg(target_os = "linux")]
#[allow(unused_imports)]
pub(crate) use link_open::UrlLaunchAttempt;
#[allow(unused_imports)]
pub(crate) use link_open::UrlSchemeKind;
pub use transaction::TreeOperationEntry;
pub use transaction::{BlockStructureOp, DeletedBlockEntry, Transaction, TransactionDelta};
pub use types::{
    Command, CommandResult, ContentBlockKeyAutocompleteState, EditorMode, Invalidation,
    InvalidationSet, PageLinkAutocompleteState, PropertyAutocompleteKind,
    PropertyAutocompleteState, StatusAlert, StatusAlertLevel, TagAutocompleteState,
    TemplateOutcome,
};

#[cfg(test)]
use crate::core::cursor::Cursor;
#[cfg(test)]
use crate::core::document::Document;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::{end_before_numbering_line, text_to_merge_into};
#[cfg(test)]
use crate::core::view_mode::ViewMode;

impl CommandExecutor {
    // Moved to helpers/stream.rs
    // check_stream_extension

    // Moved to helpers/navigation.rs
    // first_block_in_view, last_block_in_view

    // Moved to pipeline.rs
    // execute, handle_resize, execute_dismiss_alerts, sync_link_index_after_mutation,
    // mark_dirty_pages_after_mutation, touched_pages_for_executed_mutation,
    // collect_pages_from_editor_mode

    // Moved to page_open.rs
    // execute_open_page_by_name, execute_open_page_and_jump_to_block

    // Moved to link_open.rs
    // execute_follow_link, execute_open_first_link, execute_open_link_at_index,
    // HTTP/URL launcher helpers

    // Moved to transaction_recording.rs
    // create_delta_from_command, record_transaction, record_transaction_with_delta,
    // collect_touched_pages, can_undo/can_redo, clear_history_for_page

    // ===== Navigation command implementations =====
    // Moved to navigation.rs module

    // ===== Selection command implementations =====
    // Moved to selection.rs module

    // ===== Text editing command implementations =====

    fn can_merge_blocks(&self, first_block_id: BlockId, second_block_id: BlockId) -> bool {
        let first_block = match self.document.get_block(&first_block_id) {
            Some(block) => block,
            None => return false,
        };
        let second_block = match self.document.get_block(&second_block_id) {
            Some(block) => block,
            None => return false,
        };

        first_block.is_property_block() == second_block.is_property_block()
    }

    fn move_children_to_merged_block(
        &mut self,
        merged_block_id: BlockId,
        deleted_block_id: BlockId,
        insert_at: Option<usize>,
    ) -> Option<Vec<BlockId>> {
        let moved_child_ids = self
            .document
            .get_block(&deleted_block_id)
            .map(|b| b.children.clone())?;

        if moved_child_ids.is_empty() {
            return Some(Vec::new());
        }

        {
            let deleted_block = self.document.get_block_mut(&deleted_block_id)?;
            deleted_block.children.clear();
        }

        {
            let merged_block = self.document.get_block_mut(&merged_block_id)?;
            let insertion_index = insert_at
                .unwrap_or(merged_block.children.len())
                .min(merged_block.children.len());
            for (offset, child_id) in moved_child_ids.iter().enumerate() {
                merged_block
                    .children
                    .insert(insertion_index + offset, *child_id);
            }
        }

        for child_id in &moved_child_ids {
            let child = self.document.get_block_mut(child_id)?;
            child.parent = Some(merged_block_id);
        }

        Some(moved_child_ids)
    }

    /// Execute merge when DeleteBackward is pressed at block start
    /// Merges current block into previous sibling block
    fn execute_merge_at_block_start(&mut self) -> CommandResult {
        let current_block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let prev_block_id = match self.previous_block_in_page(current_block_id) {
            Some(id) => id,
            None => return CommandResult::failure(),
        };

        if !self.can_merge_blocks(prev_block_id, current_block_id) {
            return CommandResult::failure();
        }

        let before_mode = self.editor_mode.clone();
        // The merged text goes before a trailing numbering line (§6).
        let (merge_point, incoming) = match (
            self.document.get_block(&prev_block_id),
            self.document.get_block(&current_block_id),
        ) {
            (Some(target), Some(merged)) => {
                let target = target.text_content();
                let merged = merged.text_content();
                (
                    end_before_numbering_line(&target),
                    text_to_merge_into(&target, &merged).to_string(),
                )
            }
            _ => return CommandResult::failure(),
        };
        let delta = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let prev_block = match self.document.get_block(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let mut merged_text_after = prev_block.text_content();
            merged_text_after.insert_str(merge_point, &incoming);
            let deleted_parent = current_block.parent;
            let deleted_index_in_parent = deleted_parent.and_then(|parent_id| {
                self.document.get_block(&parent_id).and_then(|parent| {
                    parent
                        .children
                        .iter()
                        .position(|&id| id == current_block_id)
                })
            });
            let page_key = self
                .document
                .find_page_of_block(&current_block_id)
                .map(|p| p.key.clone())
                .unwrap_or_else(|| PageKey::from_name("unknown"));

            TransactionDelta::BlockStructure {
                operation: BlockStructureOp::UndoMerge {
                    merged_block_id: prev_block_id,
                    deleted_block_id: current_block_id,
                    deleted_text: current_block.text_content(),
                    merged_text_before: prev_block.text_content(),
                    merged_text_after,
                    merged_offset_before: merge_point,
                    page_key,
                    deleted_parent,
                    deleted_index_in_parent,
                    moved_child_ids: current_block.children.clone(),
                },
            }
        };

        {
            let prev_block = match self.document.get_block_mut(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            prev_block.insert_text(merge_point, &incoming);
        }

        if self
            .move_children_to_merged_block(prev_block_id, current_block_id, None)
            .is_none()
        {
            return CommandResult::failure();
        }

        let is_root_block = self
            .document
            .get_block(&current_block_id)
            .map(|b| b.parent.is_none())
            .unwrap_or(false);

        if is_root_block {
            self.document.remove_root_block(&current_block_id);
        }

        self.document.remove_block(&current_block_id);
        self.wrap_cache.invalidate_block(prev_block_id);
        self.wrap_cache.invalidate_block(current_block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = prev_block_id;
        cursor.byte_offset = merge_point;
        cursor.clear_preferred_visual_x();
        self.record_transaction_with_delta(Command::DeleteBackward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(prev_block_id);
        invalidations.add(Invalidation::Viewport);

        CommandResult::success(invalidations)
    }

    /// Execute merge when DeleteForward is pressed at block end
    /// Merges next sibling block into current block
    fn execute_merge_at_block_end(&mut self) -> CommandResult {
        let current_block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let merge_target = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            if let Some(&child_id) = current_block.children.first() {
                if !self.can_merge_blocks(current_block_id, child_id) {
                    return CommandResult::failure();
                }
                Some(child_id)
            } else {
                None
            }
        };

        let next_block_id = if let Some(child_id) = merge_target {
            child_id
        } else {
            let next_sibling_id = match self.find_next_sibling(current_block_id) {
                Some(id) => id,
                None => return CommandResult::failure(),
            };

            if !self.can_merge_blocks(current_block_id, next_sibling_id) {
                return CommandResult::failure();
            }

            next_sibling_id
        };

        let before_mode = self.editor_mode.clone();
        // The merged text goes before a trailing numbering line (§6).
        let (merge_point, incoming) = match (
            self.document.get_block(&current_block_id),
            self.document.get_block(&next_block_id),
        ) {
            (Some(target), Some(merged)) => {
                let target = target.text_content();
                let merged = merged.text_content();
                (
                    end_before_numbering_line(&target),
                    text_to_merge_into(&target, &merged).to_string(),
                )
            }
            _ => return CommandResult::failure(),
        };
        let delta = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let next_block = match self.document.get_block(&next_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let mut merged_text_after = current_block.text_content();
            merged_text_after.insert_str(merge_point, &incoming);
            let deleted_parent = next_block.parent;
            let deleted_index_in_parent = deleted_parent.and_then(|parent_id| {
                self.document
                    .get_block(&parent_id)
                    .and_then(|parent| parent.children.iter().position(|&id| id == next_block_id))
            });
            let page_key = self
                .document
                .find_page_of_block(&next_block_id)
                .map(|p| p.key.clone())
                .unwrap_or_else(|| PageKey::from_name("unknown"));

            TransactionDelta::BlockStructure {
                operation: BlockStructureOp::UndoMerge {
                    merged_block_id: current_block_id,
                    deleted_block_id: next_block_id,
                    deleted_text: next_block.text_content(),
                    merged_text_before: current_block.text_content(),
                    merged_text_after,
                    merged_offset_before: merge_point,
                    page_key,
                    deleted_parent,
                    deleted_index_in_parent,
                    moved_child_ids: next_block.children.clone(),
                },
            }
        };

        {
            let current_block = match self.document.get_block_mut(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            current_block.insert_text(merge_point, &incoming);
        }

        let reparent_insert_at = if merge_target.is_some() {
            Some(0)
        } else {
            None
        };
        if self
            .move_children_to_merged_block(current_block_id, next_block_id, reparent_insert_at)
            .is_none()
        {
            return CommandResult::failure();
        }

        let is_root_block = self
            .document
            .get_block(&next_block_id)
            .map(|b| b.parent.is_none())
            .unwrap_or(false);

        if is_root_block {
            self.document.remove_root_block(&next_block_id);
        }

        self.document.remove_block(&next_block_id);
        self.wrap_cache.invalidate_block(current_block_id);
        self.wrap_cache.invalidate_block(next_block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = current_block_id;
        cursor.byte_offset = merge_point;
        cursor.clear_preferred_visual_x();
        self.record_transaction_with_delta(Command::DeleteForward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(current_block_id);
        invalidations.add(Invalidation::Viewport);

        CommandResult::success(invalidations)
    }
}

// Note: Default impl removed because CommandExecutor now requires a LinkIndex reference

#[cfg(test)]
impl CommandExecutor {
    pub(crate) fn wrap_cache_len(&self) -> usize {
        self.wrap_cache.len()
    }
}
