// Undo/Redo logic
//
// This module contains the undo/redo implementation:
// - apply_delta: Applies a transaction delta to reverse a command
// - execute_undo: Undoes the last command
// - execute_redo: Redoes the last undone command

use crate::core::commands::{
    BlockStructureOp, Command, CommandExecutor, CommandResult, DeletedBlockEntry, Invalidation,
    InvalidationSet, Transaction, TransactionDelta, TreeOperationEntry,
};
use crate::core::document::{Block, BlockId, PageKey};
use crate::core::text::TextBuffer;

impl CommandExecutor {
    /// Inverse delta for undo/redo. Collapse transactions recorded outside the
    /// cockpit stay history-only, whatever view is active now.
    fn inverse_delta_for(
        &self,
        transaction: &Transaction,
        current_mode: &crate::core::commands::EditorMode,
    ) -> TransactionDelta {
        if matches!(
            transaction.command,
            Command::ToggleBlockCollapse | Command::CollapseBlock | Command::ExpandBlock
        ) && matches!(transaction.delta, TransactionDelta::CursorOnly)
        {
            return TransactionDelta::CursorOnly;
        }
        self.create_delta_from_command(&transaction.command, &self.document, current_mode)
    }

    fn snapshot_tree_operation_multi(&self, entries: &[TreeOperationEntry]) -> TransactionDelta {
        let mut snap_entries = Vec::new();

        for entry in entries {
            let Some(block) = self.document.get_block(&entry.block_id) else {
                continue;
            };

            let old_parent = block.parent;
            let old_index_in_parent = old_parent.and_then(|parent_id| {
                self.document
                    .get_block(&parent_id)
                    .and_then(|p| p.children.iter().position(|&id| id == entry.block_id))
            });

            let (old_index_in_roots, page_key) = if old_parent.is_none() {
                let page = self.document.find_page_of_block(&entry.block_id);
                if let Some(page) = page {
                    let index = page.root_blocks.iter().position(|&id| id == entry.block_id);
                    (index, page.key.clone())
                } else {
                    (None, crate::core::document::PageKey::from_name("unknown"))
                }
            } else {
                let page = self.document.find_page_of_block(&entry.block_id);
                let page_key = page
                    .map(|p| p.key.clone())
                    .unwrap_or_else(|| crate::core::document::PageKey::from_name("unknown"));
                (None, page_key)
            };

            snap_entries.push(TreeOperationEntry {
                block_id: entry.block_id,
                old_parent,
                old_index_in_parent,
                old_index_in_roots,
                page_key,
            });
        }

        TransactionDelta::TreeOperationMulti {
            entries: snap_entries,
        }
    }

    /// Apply a delta to undo/redo a command
    ///
    /// This reverses the effect of a command by applying the stored delta.
    pub(super) fn apply_delta(&mut self, delta: &TransactionDelta, command: &Command) {
        match delta {
            TransactionDelta::TextEdit {
                block_id,
                old_text,
                old_offset: _,
            } => {
                // Restore the old text content by replacing the entire TextBuffer
                if let Some(block) = self.document.get_block_mut(block_id) {
                    block.text = old_text.clone();
                    block.increment_revision();
                }
                // Cursor offset will be restored from before_mode
            }
            TransactionDelta::TaskStatusEdit {
                block_id,
                old_text,
                old_collapsed,
            } => {
                if let Some(block) = self.document.get_block_mut(block_id) {
                    block.text = old_text.clone();
                    block.collapsed = *old_collapsed;
                    block.increment_revision();
                }
            }

            TransactionDelta::BlockStructure { operation } => {
                match operation {
                    BlockStructureOp::UndoSplit {
                        original_block_id,
                        original_text,
                        split_offset: _,
                        created_block_id,
                        split_text_in_original,
                        created_block_text,
                        created_parent,
                        created_index_in_parent,
                        created_page_key,
                        created_index_in_roots,
                    } => {
                        let created_exists = created_block_id.and_then(|created_id| {
                            self.document.get_block(&created_id).map(|_| created_id)
                        });

                        if let Some(created_id) = created_exists {
                            let is_root = self
                                .document
                                .get_block(&created_id)
                                .map(|b| b.parent.is_none())
                                .unwrap_or(false);

                            if is_root {
                                let page_keys: Vec<_> =
                                    self.document.pages().map(|p| p.key.clone()).collect();
                                for page_key in page_keys {
                                    self.document
                                        .remove_root_block_from_page(&page_key, &created_id);
                                }
                            }

                            self.document.remove_block(&created_id);

                            if let Some(block) = self.document.get_block_mut(original_block_id) {
                                block.text = original_text.clone();
                                block.increment_revision();
                            }
                        } else {
                            if let Some(block) = self.document.get_block_mut(original_block_id) {
                                block.text = split_text_in_original.clone();
                                block.increment_revision();
                            }

                            if let (Some(created_id), Some(created_text)) =
                                (created_block_id, created_block_text)
                            {
                                let mut created = Block::with_id_and_text(*created_id, "");
                                created.text = created_text.clone();
                                self.document.insert_block_with_id(created);

                                if let Some(parent_id) = created_parent {
                                    if let Some(parent) = self.document.get_block_mut(parent_id) {
                                        let index = created_index_in_parent
                                            .unwrap_or(parent.children.len())
                                            .min(parent.children.len());
                                        parent.children.insert(index, *created_id);
                                    }
                                    if let Some(created_block) =
                                        self.document.get_block_mut(created_id)
                                    {
                                        created_block.parent = Some(*parent_id);
                                    }
                                } else if let Some(page_key) = created_page_key {
                                    let inserted = if let Some(index) = created_index_in_roots {
                                        self.document.insert_root_block_at(
                                            page_key,
                                            *index,
                                            *created_id,
                                        )
                                    } else {
                                        false
                                    };
                                    if !inserted {
                                        self.document.add_root_block_to_page(page_key, *created_id);
                                    }
                                }
                            }
                        }
                    }
                    BlockStructureOp::UndoMerge {
                        merged_block_id,
                        deleted_block,
                        merged_text_before,
                        merged_text_after,
                        merged_offset_before: _,
                        page_key,
                        deleted_index_in_parent,
                    } => {
                        let deleted_block_id = &deleted_block.id;

                        // Bidirectional merge delta:
                        // - If deleted block exists: re-apply merge (redo path)
                        // - If deleted block does not exist: undo merge
                        let deleted_exists = self.document.get_block(deleted_block_id).is_some();

                        if deleted_exists {
                            if let Some(block) = self.document.get_block_mut(merged_block_id) {
                                block.text = TextBuffer::from_str(merged_text_after);
                                block.increment_revision();
                            }

                            // Only Delete puts a merged child's children at its
                            // former position; the other merges append them.
                            let reparent_insert_at = if *command == Command::DeleteForward
                                && deleted_block.parent == Some(*merged_block_id)
                            {
                                *deleted_index_in_parent
                            } else {
                                None
                            };
                            if self
                                .move_children_to_merged_block(
                                    *merged_block_id,
                                    *deleted_block_id,
                                    reparent_insert_at,
                                )
                                .is_none()
                            {
                                return;
                            }

                            let is_root = self
                                .document
                                .get_block(deleted_block_id)
                                .map(|b| b.parent.is_none())
                                .unwrap_or(false);
                            if is_root {
                                self.document.remove_root_block(deleted_block_id);
                            }
                            self.document.remove_block(deleted_block_id);
                            return;
                        }

                        // Restore merged block's text
                        if let Some(block) = self.document.get_block_mut(merged_block_id) {
                            block.text = TextBuffer::from_str(merged_text_before);
                            block.increment_revision();
                        }

                        // Restore the deleted block, including its links to its
                        // parent and children
                        self.document.insert_block_with_id(deleted_block.clone());

                        // Restore the links to it
                        if let Some(parent_id) = &deleted_block.parent {
                            // Block had a parent - restore as child
                            if let Some(parent) = self.document.get_block_mut(parent_id) {
                                if let Some(index) = deleted_index_in_parent {
                                    // Insert at specific position
                                    if *index <= parent.children.len() {
                                        parent.children.insert(*index, *deleted_block_id);
                                    } else {
                                        parent.children.push(*deleted_block_id);
                                    }
                                } else {
                                    parent.children.push(*deleted_block_id);
                                }
                            }
                        } else {
                            // Block was a root block - restore to page
                            // Find the position after merged_block, or after the
                            // root block it is a descendant of.
                            let mut merged_root = *merged_block_id;
                            while let Some(parent) = self
                                .document
                                .get_block(&merged_root)
                                .and_then(|block| block.parent)
                            {
                                merged_root = parent;
                            }
                            let merged_index = self.document.get_page(page_key).and_then(|page| {
                                page.root_blocks.iter().position(|&id| id == merged_root)
                            });

                            if let Some(index) = merged_index {
                                // Insert after that root block
                                self.document.insert_root_block_at(
                                    page_key,
                                    index + 1,
                                    *deleted_block_id,
                                );
                            } else {
                                // Fallback - add at end
                                self.document
                                    .add_root_block_to_page(page_key, *deleted_block_id);
                            }
                        }

                        if !deleted_block.children.is_empty() {
                            let moved_set: std::collections::HashSet<BlockId> =
                                deleted_block.children.iter().copied().collect();

                            if let Some(merged_block) = self.document.get_block_mut(merged_block_id)
                            {
                                merged_block
                                    .children
                                    .retain(|child_id| !moved_set.contains(child_id));
                            }

                            for child_id in &deleted_block.children {
                                if let Some(child_block) = self.document.get_block_mut(child_id) {
                                    child_block.parent = Some(*deleted_block_id);
                                }
                            }
                        }
                    }
                }
            }

            TransactionDelta::TreeOperation {
                block_id,
                old_parent,
                old_index_in_parent,
                old_index_in_roots,
                page_key,
            } => {
                // To undo a tree operation (Indent/Outdent), we need to:
                // 1. Remove the block from its current parent
                // 2. Restore it to its old parent at the old position

                // Remove from current parent
                let current_parent = self.document.get_block(block_id).and_then(|b| b.parent);

                if let Some(parent_id) = current_parent {
                    if let Some(parent) = self.document.get_block_mut(&parent_id) {
                        parent.children.retain(|&id| id != *block_id);
                    }
                } else {
                    // Block is currently a root block - remove from page
                    self.document
                        .remove_root_block_from_page(page_key, block_id);
                }

                // Restore to old parent
                if let Some(old_parent_id) = old_parent {
                    // Restore as child of old parent
                    if let Some(parent) = self.document.get_block_mut(old_parent_id) {
                        if let Some(index) = old_index_in_parent {
                            // Insert at specific position
                            if *index <= parent.children.len() {
                                parent.children.insert(*index, *block_id);
                            } else {
                                parent.children.push(*block_id);
                            }
                        } else {
                            parent.children.push(*block_id);
                        }
                    }

                    // Update block's parent
                    if let Some(block) = self.document.get_block_mut(block_id) {
                        block.parent = Some(*old_parent_id);
                    }
                } else {
                    // Restore as root block
                    if let Some(index) = old_index_in_roots {
                        self.document
                            .insert_root_block_at(page_key, *index, *block_id);
                    } else {
                        self.document.add_root_block_to_page(page_key, *block_id);
                    }

                    // Update block's parent to None
                    if let Some(block) = self.document.get_block_mut(block_id) {
                        block.parent = None;
                    }
                }
            }

            TransactionDelta::TreeOperationMulti { entries } => {
                for entry in entries.iter().rev() {
                    // Remove from current parent/root
                    let current_parent = self
                        .document
                        .get_block(&entry.block_id)
                        .and_then(|b| b.parent);

                    if let Some(parent_id) = current_parent {
                        if let Some(parent) = self.document.get_block_mut(&parent_id) {
                            parent.children.retain(|&id| id != entry.block_id);
                        }
                    } else {
                        self.document
                            .remove_root_block_from_page(&entry.page_key, &entry.block_id);
                    }

                    // Restore to old parent/root
                    if let Some(old_parent_id) = entry.old_parent {
                        if let Some(parent) = self.document.get_block_mut(&old_parent_id) {
                            if let Some(index) = entry.old_index_in_parent {
                                if index <= parent.children.len() {
                                    parent.children.insert(index, entry.block_id);
                                } else {
                                    parent.children.push(entry.block_id);
                                }
                            } else {
                                parent.children.push(entry.block_id);
                            }
                        }

                        if let Some(block) = self.document.get_block_mut(&entry.block_id) {
                            block.parent = Some(old_parent_id);
                        }
                    } else {
                        if let Some(index) = entry.old_index_in_roots {
                            self.document.insert_root_block_at(
                                &entry.page_key,
                                index,
                                entry.block_id,
                            );
                        } else {
                            self.document
                                .add_root_block_to_page(&entry.page_key, entry.block_id);
                        }

                        if let Some(block) = self.document.get_block_mut(&entry.block_id) {
                            block.parent = None;
                        }
                    }
                }
            }

            TransactionDelta::ReorderGroup {
                block_ids,
                parent,
                page_key,
                old_index,
            } => {
                let selected_set: std::collections::HashSet<BlockId> =
                    block_ids.iter().copied().collect();

                if let Some(parent_id) = parent {
                    let Some(parent_block) = self.document.get_block_mut(parent_id) else {
                        return;
                    };
                    let retained: Vec<BlockId> = parent_block
                        .children
                        .iter()
                        .copied()
                        .filter(|id| !selected_set.contains(id))
                        .collect();
                    let index = (*old_index).min(retained.len());
                    let mut reordered = retained;
                    reordered.splice(index..index, block_ids.iter().copied());
                    parent_block.children = reordered;
                } else {
                    self.document
                        .reorder_root_blocks(page_key, block_ids, *old_index);
                }
            }

            TransactionDelta::DeleteBlocks { blocks } => {
                use std::collections::HashSet;

                let to_delete: Vec<&DeletedBlockEntry> = blocks
                    .iter()
                    .filter(|entry| self.document.get_block(&entry.block.id).is_some())
                    .collect();
                let to_restore: Vec<&DeletedBlockEntry> = blocks
                    .iter()
                    .filter(|entry| self.document.get_block(&entry.block.id).is_none())
                    .collect();

                if !to_delete.is_empty() {
                    let mut affected_pages = std::collections::HashSet::new();
                    for entry in &to_delete {
                        if entry.parent.is_none()
                            && let Some(page_key) = &entry.page_key
                        {
                            affected_pages.insert(page_key.clone());
                            self.document
                                .remove_root_block_from_page(page_key, &entry.block.id);
                        }
                        self.document.remove_block(&entry.block.id);
                    }

                    if !affected_pages.is_empty()
                        && !matches!(command, Command::ApplyTemplate { .. })
                    {
                        let affected_pages: Vec<_> = affected_pages.into_iter().collect();
                        let _ = self.ensure_pages_have_root_blocks(&affected_pages);
                    }
                }

                if !to_restore.is_empty() {
                    let restoring_ids: HashSet<BlockId> =
                        to_restore.iter().map(|entry| entry.block.id).collect();

                    for entry in &to_restore {
                        let _ = self.document.insert_block_with_id(entry.block.clone());
                    }

                    let mut root_entries: Vec<&DeletedBlockEntry> = to_restore
                        .iter()
                        .copied()
                        .filter(|entry| entry.parent.is_none() && entry.page_key.is_some())
                        .collect();
                    root_entries.sort_by_key(|entry| entry.index_in_roots.unwrap_or(usize::MAX));

                    let mut root_page_stats: std::collections::HashMap<
                        PageKey,
                        (usize, Option<usize>),
                    > = std::collections::HashMap::new();
                    for entry in &root_entries {
                        if let Some(page_key) = entry.page_key.as_ref() {
                            let stats = root_page_stats
                                .entry(page_key.clone())
                                .or_insert((0usize, entry.total_roots_on_page));
                            stats.0 += 1;
                            if stats.1.is_none() {
                                stats.1 = entry.total_roots_on_page;
                            }
                        }
                    }

                    for (page_key, (deleted_root_count, total_roots_before_delete)) in
                        root_page_stats
                    {
                        let Some(total_roots_before_delete) = total_roots_before_delete else {
                            continue;
                        };
                        // Hidden frontmatter stays when all content is deleted.
                        let hidden = self
                            .document
                            .get_page(&page_key)
                            .map_or(0, |page| self.document.hidden_root_count(page));
                        if deleted_root_count + hidden != total_roots_before_delete {
                            continue;
                        }

                        let placeholder_root = self.document.get_page(&page_key).and_then(|page| {
                            let &[root_id] = self.document.displayed_root_blocks(page) else {
                                return None;
                            };
                            if restoring_ids.contains(&root_id) {
                                return None;
                            }
                            let root = self.document.get_block(&root_id)?;
                            if root.parent.is_none()
                                && root.children.is_empty()
                                && root.text.to_string().is_empty()
                            {
                                Some(root_id)
                            } else {
                                None
                            }
                        });

                        if let Some(root_id) = placeholder_root {
                            self.document
                                .remove_root_block_from_page(&page_key, &root_id);
                            self.document.remove_block(&root_id);
                        }
                    }

                    for entry in root_entries {
                        let page_key = entry.page_key.as_ref().expect("root entries need page key");
                        let already_present = self
                            .document
                            .get_page(page_key)
                            .map(|page| page.root_blocks.iter().any(|id| id == &entry.block.id))
                            .unwrap_or(false);

                        if !already_present {
                            let inserted = if let Some(index) = entry.index_in_roots {
                                self.document
                                    .insert_root_block_at(page_key, index, entry.block.id)
                            } else {
                                false
                            };

                            if !inserted {
                                let _ = self
                                    .document
                                    .add_root_block_to_page(page_key, entry.block.id);
                            }
                        }

                        if let Some(block) = self.document.get_block_mut(&entry.block.id) {
                            block.parent = None;
                        }
                    }

                    let mut parent_groups: std::collections::HashMap<
                        BlockId,
                        Vec<&DeletedBlockEntry>,
                    > = std::collections::HashMap::new();
                    for entry in &to_restore {
                        if let Some(parent_id) = entry.parent {
                            if restoring_ids.contains(&parent_id) {
                                continue;
                            }
                            parent_groups.entry(parent_id).or_default().push(entry);
                        }
                    }

                    for (parent_id, mut entries) in parent_groups {
                        entries.sort_by_key(|entry| entry.index_in_parent.unwrap_or(usize::MAX));
                        if let Some(parent) = self.document.get_block_mut(&parent_id) {
                            for entry in &entries {
                                let already_present =
                                    parent.children.iter().any(|id| id == &entry.block.id);
                                if !already_present {
                                    let index =
                                        entry.index_in_parent.unwrap_or(parent.children.len());
                                    if index <= parent.children.len() {
                                        parent.children.insert(index, entry.block.id);
                                    } else {
                                        parent.children.push(entry.block.id);
                                    }
                                }
                            }
                        }
                        for entry in entries {
                            if let Some(block) = self.document.get_block_mut(&entry.block.id) {
                                block.parent = Some(parent_id);
                            }
                        }
                    }
                }
            }

            TransactionDelta::SplitBlockPropertyExit {
                page_key,
                deleted_property,
                created_content_block,
                ..
            } => {
                let property_exists = self
                    .document
                    .get_block(&deleted_property.block.id)
                    .is_some();

                if property_exists {
                    self.document
                        .remove_root_block_from_page(page_key, &deleted_property.block.id);
                    self.document.remove_block(&deleted_property.block.id);

                    if let Some(created) = created_content_block
                        && self.document.get_block(&created.block.id).is_none()
                    {
                        let _ = self.document.insert_block_with_id(created.block.clone());
                        if created.parent.is_none()
                            && let Some(pk) = &created.page_key
                        {
                            let inserted = if let Some(index) = created.index_in_roots {
                                self.document
                                    .insert_root_block_at(pk, index, created.block.id)
                            } else {
                                false
                            };
                            if !inserted {
                                self.document.add_root_block_to_page(pk, created.block.id);
                            }
                        }
                    }
                } else {
                    if let Some(created) = created_content_block
                        && self.document.get_block(&created.block.id).is_some()
                    {
                        if created.parent.is_none()
                            && let Some(pk) = &created.page_key
                        {
                            self.document
                                .remove_root_block_from_page(pk, &created.block.id);
                        }
                        self.document.remove_block(&created.block.id);
                    }

                    let _ = self
                        .document
                        .insert_block_with_id(deleted_property.block.clone());
                    if deleted_property.parent.is_none()
                        && let Some(pk) = &deleted_property.page_key
                    {
                        let inserted = if let Some(index) = deleted_property.index_in_roots {
                            self.document
                                .insert_root_block_at(pk, index, deleted_property.block.id)
                        } else {
                            false
                        };
                        if !inserted {
                            self.document
                                .add_root_block_to_page(pk, deleted_property.block.id);
                        }
                    }
                }
            }

            TransactionDelta::ExcerptRootClear {
                root_block_id,
                old_root_text,
                children,
            } => {
                use std::collections::HashSet;

                let deleted_ids: HashSet<BlockId> =
                    children.iter().map(|entry| entry.block.id).collect();

                // Direction heuristic: check if the first child exists.
                // Children absent → restore mode (undo); present → clear mode (redo).
                let first_child_exists = children
                    .first()
                    .map(|entry| self.document.get_block(&entry.block.id).is_some())
                    .unwrap_or(false);

                if first_child_exists {
                    // CLEAR mode (redo): delete all children and clear root text.
                    for entry in children {
                        if entry.parent.is_none()
                            && let Some(page_key) = &entry.page_key
                        {
                            self.document
                                .remove_root_block_from_page(page_key, &entry.block.id);
                        }
                        self.document.remove_block(&entry.block.id);
                    }
                    // Clear root text
                    if let Some(block) = self.document.get_block_mut(root_block_id) {
                        let len = block.text.len_bytes();
                        if len > 0 {
                            block.text.delete(0, len);
                        }
                        block.revision += 1;
                    }
                } else {
                    // RESTORE mode (undo): restore children and root text.
                    // 1. Restore root text
                    if let Some(block) = self.document.get_block_mut(root_block_id) {
                        let len = block.text.len_bytes();
                        if len > 0 {
                            block.text.delete(0, len);
                        }
                        block.text.insert(0, &old_root_text.to_string());
                        block.revision += 1;
                    }

                    // 2. Restore children (same logic as DeleteBlocks restore branch)
                    for entry in children {
                        let _ = self.document.insert_block_with_id(entry.block.clone());
                    }

                    // Restore root block entries
                    let mut root_entries: Vec<&DeletedBlockEntry> = children
                        .iter()
                        .filter(|entry| entry.parent.is_none() && entry.page_key.is_some())
                        .collect();
                    root_entries.sort_by_key(|entry| entry.index_in_roots.unwrap_or(usize::MAX));

                    for entry in root_entries {
                        let page_key = entry.page_key.as_ref().expect("root entries need page key");
                        let already_present = self
                            .document
                            .get_page(page_key)
                            .map(|page| page.root_blocks.iter().any(|id| id == &entry.block.id))
                            .unwrap_or(false);

                        if !already_present {
                            let inserted = if let Some(index) = entry.index_in_roots {
                                self.document
                                    .insert_root_block_at(page_key, index, entry.block.id)
                            } else {
                                false
                            };

                            if !inserted {
                                let _ = self
                                    .document
                                    .add_root_block_to_page(page_key, entry.block.id);
                            }
                        }

                        if let Some(block) = self.document.get_block_mut(&entry.block.id) {
                            block.parent = None;
                        }
                    }

                    // Restore parent-child relationships for non-root entries
                    let mut parent_groups: std::collections::HashMap<
                        BlockId,
                        Vec<&DeletedBlockEntry>,
                    > = std::collections::HashMap::new();
                    for entry in children.iter() {
                        if let Some(parent_id) = entry.parent {
                            if deleted_ids.contains(&parent_id) {
                                continue;
                            }
                            parent_groups.entry(parent_id).or_default().push(entry);
                        }
                    }

                    for (parent_id, mut entries) in parent_groups {
                        entries.sort_by_key(|entry| entry.index_in_parent.unwrap_or(usize::MAX));
                        if let Some(parent) = self.document.get_block_mut(&parent_id) {
                            for entry in &entries {
                                let already_present =
                                    parent.children.iter().any(|id| id == &entry.block.id);
                                if !already_present {
                                    let index =
                                        entry.index_in_parent.unwrap_or(parent.children.len());
                                    if index <= parent.children.len() {
                                        parent.children.insert(index, entry.block.id);
                                    } else {
                                        parent.children.push(entry.block.id);
                                    }
                                }
                            }
                        }
                        for entry in entries {
                            if let Some(block) = self.document.get_block_mut(&entry.block.id) {
                                block.parent = Some(parent_id);
                            }
                        }
                    }
                }
            }

            TransactionDelta::ListNumbering { texts, frontmatter } => {
                self.apply_list_numbering_delta(texts, frontmatter);
            }

            TransactionDelta::CursorOnly => {
                // No document changes, only cursor/mode changes
                // These are handled by restoring before_mode
            }
        }
    }

    /// Undo the last command
    pub(super) fn execute_undo(&mut self) -> CommandResult {
        if let Some(transaction) = self.undo_stack.pop() {
            // For PasteBlocksFromClipboard, we need to create the redo delta AFTER applying the undo delta
            // because the redo delta should contain the blocks that were deleted during undo
            let needs_post_undo_delta = matches!(
                transaction.command,
                Command::PasteBlocksFromClipboard
                    | Command::ApplyTemplate { .. }
                    | Command::MergeWithPrevious
                    | Command::DeleteSelectionSubtree
                    | Command::DeleteMultiBlockSelection
                    | Command::CutBlockSelection
            ) || matches!(
                (&transaction.command, &transaction.delta),
                (
                    Command::PasteFromClipboard,
                    TransactionDelta::DeleteBlocks { .. }
                )
            ) || matches!(
                transaction.delta,
                TransactionDelta::BlockStructure {
                    operation: BlockStructureOp::UndoMerge { .. }
                        | BlockStructureOp::UndoSplit { .. }
                } | TransactionDelta::ExcerptRootClear { .. }
                    | TransactionDelta::SplitBlockPropertyExit { .. }
            );

            let current_mode = self.editor_mode.clone();
            let redo_delta = if needs_post_undo_delta {
                // Will be created after apply_delta
                TransactionDelta::CursorOnly // Placeholder
            } else if let TransactionDelta::TaskStatusEdit { block_id, .. } = &transaction.delta {
                self.document
                    .get_block(block_id)
                    .map(|block| TransactionDelta::TaskStatusEdit {
                        block_id: *block_id,
                        old_text: block.text.clone(),
                        old_collapsed: block.collapsed,
                    })
                    .unwrap_or(TransactionDelta::CursorOnly)
            } else if let TransactionDelta::ListNumbering { texts, frontmatter } =
                &transaction.delta
            {
                self.inverse_list_numbering_delta(texts, frontmatter)
            } else if matches!(
                (&transaction.command, &transaction.delta),
                (
                    Command::StartTaskTracking | Command::PauseTaskTracking | Command::SplitBlock,
                    TransactionDelta::TextEdit { .. }
                )
            ) {
                self.text_snapshot_inverse(&transaction.delta)
            } else if let TransactionDelta::TreeOperationMulti { entries } = &transaction.delta {
                // For line-stable outdent/tree-multi ops we need a direct snapshot of
                // the post-command structure (current state) for deterministic redo.
                self.snapshot_tree_operation_multi(entries)
            } else {
                // Create inverse delta for redo (normal case)
                self.inverse_delta_for(&transaction, &current_mode)
            };

            // Apply the delta to undo the command
            self.apply_delta(&transaction.delta, &transaction.command);

            // For PasteBlocksFromClipboard, create the redo delta now (after undo)
            let redo_delta = if needs_post_undo_delta {
                // The redo delta should restore the blocks that were just deleted
                // We can reuse the undo delta's blocks
                transaction.delta.clone()
            } else {
                redo_delta
            };

            let mut redo_transaction = Transaction::new(
                transaction.command.clone(),
                redo_delta,
                current_mode,
                self.stream_cursor_context.clone(),
                self.single_page_cursor_context,
            );
            redo_transaction.touched_pages = transaction.touched_pages.clone();
            redo_transaction.coalescing_barrier = transaction.coalescing_barrier;
            self.redo_stack.push(redo_transaction);

            // Restore editor mode (which contains cursor for Edit mode)
            self.editor_mode = transaction.before_mode;
            self.stream_cursor_context = transaction.before_stream_cursor_context;
            self.single_page_cursor_context = transaction.before_single_page_cursor_context;
            self.leave_hidden_frontmatter();

            // Clear caches
            self.wrap_cache.clear();

            // Invalidate everything since we don't know what changed
            let mut invalidations = InvalidationSet::new();
            invalidations.add(Invalidation::Viewport);

            CommandResult::success(invalidations)
        } else {
            // Nothing to undo
            CommandResult::failure()
        }
    }

    /// Redo the last undone command
    pub(super) fn execute_redo(&mut self) -> CommandResult {
        if let Some(mut transaction) = self.redo_stack.pop() {
            // The next Undo must restore the block as it is now, including
            // changes without an undo step such as a promoted ID.
            if let TransactionDelta::BlockStructure {
                operation: BlockStructureOp::UndoMerge { deleted_block, .. },
            } = &mut transaction.delta
                && let Some(current) = self.document.get_block(&deleted_block.id)
            {
                *deleted_block = current.clone();
            }

            // For PasteBlocksFromClipboard, we need to create the undo delta AFTER applying the redo delta
            // because the undo delta should contain the blocks that were inserted during redo
            let needs_post_redo_delta = matches!(
                transaction.command,
                Command::PasteBlocksFromClipboard
                    | Command::ApplyTemplate { .. }
                    | Command::MergeWithPrevious
                    | Command::DeleteSelectionSubtree
                    | Command::DeleteMultiBlockSelection
                    | Command::CutBlockSelection
            ) || matches!(
                (&transaction.command, &transaction.delta),
                (
                    Command::PasteFromClipboard,
                    TransactionDelta::DeleteBlocks { .. }
                )
            ) || matches!(
                transaction.delta,
                TransactionDelta::BlockStructure {
                    operation: BlockStructureOp::UndoMerge { .. }
                        | BlockStructureOp::UndoSplit { .. }
                } | TransactionDelta::ExcerptRootClear { .. }
                    | TransactionDelta::SplitBlockPropertyExit { .. }
            );

            let current_mode = self.editor_mode.clone();
            let undo_delta = if needs_post_redo_delta {
                // Will be created after apply_delta
                TransactionDelta::CursorOnly // Placeholder
            } else if let TransactionDelta::TaskStatusEdit { block_id, .. } = &transaction.delta {
                self.document
                    .get_block(block_id)
                    .map(|block| TransactionDelta::TaskStatusEdit {
                        block_id: *block_id,
                        old_text: block.text.clone(),
                        old_collapsed: block.collapsed,
                    })
                    .unwrap_or(TransactionDelta::CursorOnly)
            } else if let TransactionDelta::ListNumbering { texts, frontmatter } =
                &transaction.delta
            {
                self.inverse_list_numbering_delta(texts, frontmatter)
            } else if matches!(
                (&transaction.command, &transaction.delta),
                (
                    Command::StartTaskTracking | Command::PauseTaskTracking | Command::SplitBlock,
                    TransactionDelta::TextEdit { .. }
                )
            ) {
                self.text_snapshot_inverse(&transaction.delta)
            } else {
                // Create inverse delta for undo (normal case)
                self.inverse_delta_for(&transaction, &current_mode)
            };
            self.apply_delta(&transaction.delta, &transaction.command);

            // For PasteBlocksFromClipboard, create the undo delta now (after redo)
            let undo_delta = if needs_post_redo_delta {
                // The undo delta should delete the blocks that were just restored
                // We can reuse the redo delta's blocks
                transaction.delta.clone()
            } else {
                undo_delta
            };

            let mut undo_transaction = Transaction::new(
                transaction.command.clone(),
                undo_delta,
                current_mode,
                self.stream_cursor_context.clone(),
                self.single_page_cursor_context,
            );
            undo_transaction.touched_pages = transaction.touched_pages.clone();
            undo_transaction.coalescing_barrier = transaction.coalescing_barrier;
            self.undo_stack.push(undo_transaction);

            // Restore editor mode (which contains cursor for Edit mode)
            self.editor_mode = transaction.before_mode;
            self.stream_cursor_context = transaction.before_stream_cursor_context;
            self.single_page_cursor_context = transaction.before_single_page_cursor_context;
            self.leave_hidden_frontmatter();

            // Clear caches
            self.wrap_cache.clear();

            // Invalidate everything since we don't know what changed
            let mut invalidations = InvalidationSet::new();
            invalidations.add(Invalidation::Viewport);

            CommandResult::success(invalidations)
        } else {
            // Nothing to redo
            CommandResult::failure()
        }
    }

    /// The inverse of a text edit whose command cannot rebuild it from the
    /// current state: the block's text as it is now.
    fn text_snapshot_inverse(&self, delta: &TransactionDelta) -> TransactionDelta {
        let TransactionDelta::TextEdit { block_id, .. } = delta else {
            return TransactionDelta::CursorOnly;
        };
        self.document
            .get_block(block_id)
            .map(|block| TransactionDelta::TextEdit {
                block_id: *block_id,
                old_text: block.text.clone(),
                old_offset: 0,
            })
            .unwrap_or(TransactionDelta::CursorOnly)
    }
}
