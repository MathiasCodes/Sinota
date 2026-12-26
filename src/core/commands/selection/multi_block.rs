use crate::core::commands::helpers::structure::{
    IndentTargetStatus, indent_block_under_previous_sibling, indent_target_status,
    outdent_block_one_level,
};
use crate::core::commands::types::MultiBlockSelection;
use crate::core::commands::{Command, CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::document::BlockId;
use crate::core::view_mode::ViewMode;

use super::table_rows::TableRowNavDirection;

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_move_selection_up(&mut self) -> CommandResult {
        self.move_selected_blocks(Direction::Up)
    }

    pub(in crate::core::commands) fn execute_move_selection_down(&mut self) -> CommandResult {
        self.move_selected_blocks(Direction::Down)
    }

    /// Extend multi-block selection upward (Shift+↑ in Select mode).
    pub(in crate::core::commands) fn execute_extend_block_selection_up(&mut self) -> CommandResult {
        if let Some(result) = self.try_extend_table_row_selection(TableRowNavDirection::Up) {
            return result;
        }
        self.extend_multi_block_selection(Direction::Up)
    }

    /// Extend multi-block selection downward (Shift+↓ in Select mode).
    pub(in crate::core::commands) fn execute_extend_block_selection_down(
        &mut self,
    ) -> CommandResult {
        if let Some(result) = self.try_extend_table_row_selection(TableRowNavDirection::Down) {
            return result;
        }
        self.extend_multi_block_selection(Direction::Down)
    }

    /// Delete all blocks in multi-block selection (Delete/Backspace in Select mode).
    pub(in crate::core::commands) fn execute_delete_multi_block_selection(
        &mut self,
    ) -> CommandResult {
        let EditorMode::Select {
            multi_block_selection: Some(selection),
            ..
        } = &self.editor_mode
        else {
            return CommandResult::success(InvalidationSet::new());
        };

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let view_order = self.blocks_in_view_order();
        let index_map: std::collections::HashMap<BlockId, usize> = view_order
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let mut min_idx: Option<usize> = None;
        let mut max_idx: Option<usize> = None;
        for id in &selection.selected_block_ids {
            if let Some(&idx) = index_map.get(id) {
                min_idx = Some(min_idx.map_or(idx, |current| current.min(idx)));
                max_idx = Some(max_idx.map_or(idx, |current| current.max(idx)));
            }
        }

        let mut to_delete = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for &block_id in &selection.selected_block_ids {
            let mut subtree = Vec::new();
            self.collect_subtree(block_id, &mut subtree);
            for id in subtree {
                if seen.insert(id) {
                    to_delete.push(id);
                }
            }
        }
        let affected_pages = self.affected_pages_for_blocks(&selection.selected_block_ids);

        let mut fallback = None;
        if let (Some(min_idx), Some(max_idx)) = (min_idx, max_idx) {
            if max_idx + 1 < view_order.len() {
                for id in view_order.iter().skip(max_idx + 1) {
                    if !seen.contains(id) {
                        fallback = Some(*id);
                        break;
                    }
                }
            }
            if fallback.is_none() {
                for id in view_order[..min_idx].iter().rev() {
                    if !seen.contains(id) {
                        fallback = Some(*id);
                        break;
                    }
                }
            }
        }

        for bid in to_delete.iter().rev() {
            self.remove_block_from_document(*bid);
        }

        let recreated_blocks = self.ensure_pages_have_root_blocks(&affected_pages);

        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        for bid in to_delete {
            inv.add_block(bid);
        }
        for block_id in recreated_blocks {
            inv.add_block(block_id);
        }

        if fallback.is_none() {
            fallback = self.first_block_in_view();
        }
        self.editor_mode = EditorMode::Select {
            selected_block: fallback,
            multi_block_selection: None,
            table_row_selection: None,
        };

        self.record_transaction(
            Command::DeleteMultiBlockSelection,
            before_state,
            before_mode,
        );
        CommandResult::success(inv)
    }

    fn extend_multi_block_selection(&mut self, direction: Direction) -> CommandResult {
        let previous_mode = self.editor_mode.clone();
        let EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } = &self.editor_mode
        else {
            return CommandResult::failure();
        };

        let Some(current_selected) = *selected_block else {
            return CommandResult::success(InvalidationSet::new());
        };

        let (anchor, selected_roots) = match multi_block_selection {
            Some(selection) => (
                selection.anchor_block_id,
                self.selected_root_blocks(selection),
            ),
            None => (current_selected, vec![current_selected]),
        };

        if selected_roots.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        let Some(siblings) = self.selection_sibling_container(&selected_roots) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let Some(indices) = self.selected_indices_in_siblings(&siblings, &selected_roots) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let Some(anchor_idx) = siblings.iter().position(|id| id == &anchor) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let mut min_idx = *indices.iter().min().expect("indices not empty");
        let mut max_idx = *indices.iter().max().expect("indices not empty");

        // The range never grows onto the hidden frontmatter of a journal page.
        let floor = siblings
            .iter()
            .take_while(|id| self.document.is_hidden_frontmatter(id))
            .count();

        // Expand or shrink the contiguous sibling range around the anchor, depending on
        // the current bounds and the arrow direction.
        match direction {
            Direction::Up => {
                if min_idx < anchor_idx {
                    if min_idx <= floor {
                        return CommandResult::success(InvalidationSet::new());
                    }
                    min_idx -= 1;
                } else if max_idx > anchor_idx {
                    max_idx = max_idx.saturating_sub(1);
                } else {
                    if min_idx <= floor {
                        return CommandResult::success(InvalidationSet::new());
                    }
                    min_idx -= 1;
                }
            }
            Direction::Down => {
                if max_idx > anchor_idx {
                    if max_idx + 1 >= siblings.len() {
                        return CommandResult::success(InvalidationSet::new());
                    }
                    max_idx += 1;
                } else if min_idx < anchor_idx {
                    min_idx = (min_idx + 1).min(max_idx);
                } else {
                    if max_idx + 1 >= siblings.len() {
                        return CommandResult::success(InvalidationSet::new());
                    }
                    max_idx += 1;
                }
            }
        }

        let selected_range = siblings[min_idx..=max_idx].to_vec();

        // The range never grows onto a block which the view does not show.
        if selected_range
            .iter()
            .any(|id| !selected_roots.contains(id) && !self.view_shows_block(*id))
        {
            return CommandResult::success(InvalidationSet::new());
        }

        if let EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } = &mut self.editor_mode
        {
            *selected_block = Some(anchor);
            *multi_block_selection = Some(MultiBlockSelection {
                anchor_block_id: anchor,
                selected_block_ids: selected_range,
            });
            *table_row_selection = None;
        }

        CommandResult::success(super::selection_state_invalidations(
            &previous_mode,
            &self.editor_mode,
        ))
    }

    fn move_selected_blocks(&mut self, direction: Direction) -> CommandResult {
        let (ViewMode::SinglePage(_) | ViewMode::JournalStream { .. }) = &self.view_mode else {
            return CommandResult::success(InvalidationSet::new());
        };

        let EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } = &self.editor_mode
        else {
            return CommandResult::success(InvalidationSet::new());
        };

        let selected_roots = if let Some(selection) = multi_block_selection {
            self.selected_root_blocks(selection)
        } else if let Some(block_id) = selected_block {
            vec![*block_id]
        } else {
            Vec::new()
        };

        if selected_roots.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if multi_block_selection.is_none() && selected_roots.len() == 1 {
            let before_state = self.document.clone();
            let before_mode = self.editor_mode.clone();

            if !self.move_single_selected_block(selected_roots[0], direction) {
                return CommandResult::success(InvalidationSet::new());
            }

            self.record_transaction(
                match direction {
                    Direction::Up => Command::MoveSelectionUp,
                    Direction::Down => Command::MoveSelectionDown,
                },
                before_state,
                before_mode,
            );

            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            return CommandResult::success(inv);
        }

        let Some(siblings) = self.selection_sibling_container(&selected_roots) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let Some(indices) = self.selected_indices_in_siblings(&siblings, &selected_roots) else {
            return CommandResult::success(InvalidationSet::new());
        };

        let first_index = indices[0];
        let last_index = *indices.last().expect("indices not empty");
        let target_index = match direction {
            Direction::Up => {
                if first_index == 0 {
                    return CommandResult::success(InvalidationSet::new());
                }
                let target = first_index - 1;
                if self
                    .document
                    .get_block(&siblings[target])
                    .is_some_and(|block| block.is_property_block())
                {
                    return CommandResult::success(InvalidationSet::new());
                }
                target
            }
            Direction::Down => {
                if last_index + 1 >= siblings.len() {
                    return CommandResult::success(InvalidationSet::new());
                }
                first_index + 1
            }
        };

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        if !self.reorder_selected_roots(&selected_roots, target_index) {
            return CommandResult::success(InvalidationSet::new());
        }

        self.record_transaction(
            match direction {
                Direction::Up => Command::MoveSelectionUp,
                Direction::Down => Command::MoveSelectionDown,
            },
            before_state,
            before_mode,
        );

        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    fn move_single_selected_block(&mut self, block_id: BlockId, direction: Direction) -> bool {
        let Some(block) = self.document.get_block(&block_id).cloned() else {
            return false;
        };

        match direction {
            Direction::Down => {
                if let Some(next_sibling) = self.find_next_sibling(block_id) {
                    if self
                        .document
                        .get_block(&next_sibling)
                        .is_some_and(|candidate| candidate.is_property_block())
                    {
                        return false;
                    }
                    return self
                        .reorder_selected_roots(&[block_id], self.sibling_index(next_sibling));
                }

                let Some(parent_id) = block.parent else {
                    return false;
                };
                let Some(next_parent_sibling) = self.find_next_sibling(parent_id) else {
                    return false;
                };
                if self
                    .document
                    .get_block(&next_parent_sibling)
                    .is_some_and(|candidate| candidate.is_property_block())
                {
                    return false;
                }

                self.move_block_to_parent(block_id, Some(next_parent_sibling), 0)
            }
            Direction::Up => {
                if let Some(prev_sibling) = self.find_previous_sibling(block_id) {
                    if self
                        .document
                        .get_block(&prev_sibling)
                        .is_some_and(|candidate| candidate.is_property_block())
                    {
                        return false;
                    }
                    return self
                        .reorder_selected_roots(&[block_id], self.sibling_index(prev_sibling));
                }

                let Some(parent_id) = block.parent else {
                    return false;
                };
                let Some(prev_parent_sibling) = self.find_previous_sibling(parent_id) else {
                    return false;
                };
                if self
                    .document
                    .get_block(&prev_parent_sibling)
                    .is_some_and(|candidate| candidate.is_property_block())
                {
                    return false;
                }
                let insert_index = self
                    .document
                    .get_block(&prev_parent_sibling)
                    .map(|candidate| candidate.children.len())
                    .unwrap_or(0);

                self.move_block_to_parent(block_id, Some(prev_parent_sibling), insert_index)
            }
        }
    }

    pub(in crate::core::commands) fn blocks_in_view_order(&self) -> Vec<BlockId> {
        use std::collections::HashSet;

        let mut blocks = Vec::new();
        let mut seen = HashSet::new();
        let mut current = self.first_block_in_view();

        while let Some(block_id) = current {
            if !seen.insert(block_id) {
                break;
            }
            blocks.push(block_id);
            current = match &self.view_mode {
                ViewMode::SinglePage(_)
                | ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. }
                | ViewMode::BlockExcerpt { .. } => self.next_block_in_page(block_id),
                ViewMode::JournalStream { .. } => self.next_block_in_stream(block_id),
            };
        }

        blocks
    }
    pub(in crate::core::commands) fn execute_indent_multi_block_selection(
        &mut self,
    ) -> CommandResult {
        self.apply_multi_block_indent(true)
    }

    /// Outdent all selected blocks in multi-block selection (Shift+Tab in Select mode).
    pub(in crate::core::commands) fn execute_outdent_multi_block_selection(
        &mut self,
    ) -> CommandResult {
        self.apply_multi_block_indent(false)
    }

    fn apply_multi_block_indent(&mut self, indent: bool) -> CommandResult {
        let EditorMode::Select {
            multi_block_selection: Some(selection),
            ..
        } = &self.editor_mode
        else {
            return CommandResult::success(InvalidationSet::new());
        };

        let selected_roots = self.selected_root_blocks(selection);
        if selected_roots.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if !selected_roots.iter().all(|&block_id| {
            if indent {
                self.can_indent_block(block_id)
            } else {
                self.can_outdent_block(block_id)
            }
        }) {
            if indent
                && selected_roots.iter().any(|&block_id| {
                    indent_target_status(&self.document, block_id)
                        == IndentTargetStatus::PropertyBlockTarget
                })
            {
                self.set_status_warning(
                    rust_i18n::t!("editing.alert.frontmatter_indent_blocked").to_string(),
                );
            }
            return CommandResult::failure();
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        if indent {
            for &block_id in &selected_roots {
                if !self.indent_block(block_id) {
                    return CommandResult::failure();
                }
            }
        } else {
            for &block_id in selected_roots.iter().rev() {
                if !self.outdent_block(block_id) {
                    return CommandResult::failure();
                }
            }
        }

        self.record_transaction(
            if indent {
                Command::IndentMultiBlockSelection
            } else {
                Command::OutdentMultiBlockSelection
            },
            before_state,
            before_mode,
        );

        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    pub(in crate::core::commands) fn selected_root_blocks(
        &self,
        selection: &MultiBlockSelection,
    ) -> Vec<BlockId> {
        // Apply structural changes only to roots to avoid double-indenting children.
        let selected_set: std::collections::HashSet<BlockId> =
            selection.selected_block_ids.iter().copied().collect();
        selection
            .selected_block_ids
            .iter()
            .copied()
            .filter(|block_id| !self.has_selected_ancestor(*block_id, &selected_set))
            .collect()
    }

    pub(in crate::core::commands) fn has_selected_ancestor(
        &self,
        block_id: BlockId,
        selected: &std::collections::HashSet<BlockId>,
    ) -> bool {
        let mut current = self.document.get_block(&block_id).and_then(|b| b.parent);
        while let Some(parent_id) = current {
            if selected.contains(&parent_id) {
                return true;
            }
            current = self.document.get_block(&parent_id).and_then(|b| b.parent);
        }
        false
    }

    fn can_indent_block(&self, block_id: BlockId) -> bool {
        indent_target_status(&self.document, block_id) == IndentTargetStatus::Valid
    }

    fn can_outdent_block(&self, block_id: BlockId) -> bool {
        self.document
            .get_block(&block_id)
            .and_then(|b| b.parent)
            .is_some()
    }

    fn selection_sibling_container(&self, selected_roots: &[BlockId]) -> Option<Vec<BlockId>> {
        let first_block = self.document.get_block(selected_roots.first()?)?;
        if let Some(parent_id) = first_block.parent {
            if !selected_roots.iter().all(|block_id| {
                self.document
                    .get_block(block_id)
                    .is_some_and(|block| block.parent == Some(parent_id))
            }) {
                return None;
            }
            return self
                .document
                .get_block(&parent_id)
                .map(|parent| parent.children.clone());
        }

        let page_key = self
            .document
            .find_page_of_block(selected_roots.first()?)?
            .key
            .clone();
        if !selected_roots.iter().all(|block_id| {
            self.document
                .get_block(block_id)
                .is_some_and(|block| block.parent.is_none())
                && self
                    .document
                    .find_page_of_block(block_id)
                    .is_some_and(|page| page.key == page_key)
        }) {
            return None;
        }

        self.document
            .get_page(&page_key)
            .map(|page| page.root_blocks.clone())
    }

    fn selected_indices_in_siblings(
        &self,
        siblings: &[BlockId],
        selected_roots: &[BlockId],
    ) -> Option<Vec<usize>> {
        let indices: Vec<usize> = selected_roots
            .iter()
            .map(|block_id| siblings.iter().position(|id| id == block_id))
            .collect::<Option<Vec<_>>>()?;

        if indices
            .windows(2)
            .all(|window| matches!(window, [left, right] if *right == *left + 1))
        {
            Some(indices)
        } else {
            None
        }
    }

    fn sibling_index(&self, block_id: BlockId) -> usize {
        let block = self
            .document
            .get_block(&block_id)
            .expect("sibling_index requires existing block");
        if let Some(parent_id) = block.parent {
            self.document
                .get_block(&parent_id)
                .and_then(|parent| parent.children.iter().position(|id| id == &block_id))
                .expect("block must exist in parent children")
        } else {
            let page_key = self
                .document
                .find_page_of_block(&block_id)
                .map(|page| page.key.clone())
                .expect("root block must belong to page");
            self.document
                .get_page(&page_key)
                .and_then(|page| page.root_blocks.iter().position(|id| id == &block_id))
                .expect("root block must exist in page roots")
        }
    }

    fn reorder_selected_roots(&mut self, selected_roots: &[BlockId], insert_index: usize) -> bool {
        let selected_set: std::collections::HashSet<BlockId> =
            selected_roots.iter().copied().collect();
        let Some(first_block) = self
            .document
            .get_block(selected_roots.first().expect("non-empty"))
        else {
            return false;
        };

        if let Some(parent_id) = first_block.parent {
            let Some(parent) = self.document.get_block_mut(&parent_id) else {
                return false;
            };
            let retained: Vec<BlockId> = parent
                .children
                .iter()
                .copied()
                .filter(|id| !selected_set.contains(id))
                .collect();
            let index = insert_index.min(retained.len());
            let mut reordered = retained;
            reordered.splice(index..index, selected_roots.iter().copied());
            parent.children = reordered;
            return true;
        }

        let Some(page_key) = self
            .document
            .find_page_of_block(selected_roots.first().expect("non-empty"))
            .map(|page| page.key.clone())
        else {
            return false;
        };
        self.document
            .reorder_root_blocks(&page_key, selected_roots, insert_index)
    }

    fn move_block_to_parent(
        &mut self,
        block_id: BlockId,
        new_parent: Option<BlockId>,
        insert_index: usize,
    ) -> bool {
        let Some(block) = self.document.get_block(&block_id).cloned() else {
            return false;
        };
        let old_page_key = self
            .document
            .find_page_of_block(&block_id)
            .map(|page| page.key.clone());

        if block.parent == new_parent {
            return false;
        }

        if let Some(old_parent_id) = block.parent {
            let Some(parent) = self.document.get_block_mut(&old_parent_id) else {
                return false;
            };
            parent.children.retain(|id| id != &block_id);
        } else {
            let Some(page_key) = self
                .document
                .find_page_of_block(&block_id)
                .map(|page| page.key.clone())
            else {
                return false;
            };
            self.document
                .remove_root_block_from_page(&page_key, &block_id);
        }

        if let Some(new_parent_id) = new_parent {
            let Some(parent) = self.document.get_block_mut(&new_parent_id) else {
                return false;
            };
            let index = insert_index.min(parent.children.len());
            parent.children.insert(index, block_id);
            let Some(block_mut) = self.document.get_block_mut(&block_id) else {
                return false;
            };
            block_mut.parent = Some(new_parent_id);
            true
        } else {
            let Some(page_key) = old_page_key else {
                return false;
            };
            if !self
                .document
                .insert_root_block_at(&page_key, insert_index, block_id)
            {
                return false;
            }
            let Some(block_mut) = self.document.get_block_mut(&block_id) else {
                return false;
            };
            block_mut.parent = None;
            true
        }
    }

    fn indent_block(&mut self, block_id: BlockId) -> bool {
        indent_block_under_previous_sibling(&mut self.document, block_id)
    }

    fn outdent_block(&mut self, block_id: BlockId) -> bool {
        outdent_block_one_level(&mut self.document, block_id)
    }
}
