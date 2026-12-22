use super::helpers::structure::collect_subtree_ids;
use super::{
    BlockStructureOp, Command, CommandExecutor, DeletedBlockEntry, EditorMode, Transaction,
    TransactionDelta, TreeOperationEntry,
};
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::end_before_numbering_line;
use std::collections::HashSet;

pub(super) fn deleted_block_entries(
    doc: &Document,
    deleted_ids: Vec<BlockId>,
) -> Vec<DeletedBlockEntry> {
    let mut entries = Vec::new();
    for block_id in deleted_ids {
        let Some(block) = doc.get_block(&block_id) else {
            continue;
        };
        let parent = block.parent;
        let index_in_parent = parent.and_then(|parent_id| {
            doc.get_block(&parent_id)
                .and_then(|p| p.children.iter().position(|&id| id == block_id))
        });
        let (page_key, index_in_roots, total_roots_on_page) = if parent.is_none() {
            doc.find_page_of_block(&block_id)
                .and_then(|page| {
                    let idx = page.root_blocks.iter().position(|&id| id == block_id)?;
                    Some((page.key.clone(), idx, page.root_blocks.len()))
                })
                .map(|(pk, idx, total)| (Some(pk), Some(idx), Some(total)))
                .unwrap_or((None, None, None))
        } else {
            (None, None, None)
        };
        entries.push(DeletedBlockEntry {
            block: block.clone(),
            parent,
            index_in_parent,
            page_key,
            index_in_roots,
            total_roots_on_page,
        });
    }
    entries
}

impl CommandExecutor {
    pub(super) fn create_delta_from_command(
        &self,
        command: &Command,
        before_state: &Document,
        before_mode: &EditorMode,
    ) -> TransactionDelta {
        fn has_selected_ancestor(
            before_state: &Document,
            block_id: BlockId,
            selected: &std::collections::HashSet<BlockId>,
        ) -> bool {
            let mut current = before_state.get_block(&block_id).and_then(|b| b.parent);
            while let Some(parent_id) = current {
                if selected.contains(&parent_id) {
                    return true;
                }
                current = before_state.get_block(&parent_id).and_then(|b| b.parent);
            }
            false
        }

        fn tree_operation_delta_for_block(
            before_state: &Document,
            block_id: BlockId,
        ) -> TransactionDelta {
            let block = before_state.get_block(&block_id);
            if block.is_none() {
                return TransactionDelta::CursorOnly;
            }
            let block = block.unwrap();

            let old_parent = block.parent;
            let old_index_in_parent = if let Some(parent_id) = old_parent {
                before_state
                    .get_block(&parent_id)
                    .and_then(|p| p.children.iter().position(|&id| id == block_id))
            } else {
                None
            };

            let (old_index_in_roots, page_key) = if old_parent.is_none() {
                let page = before_state.find_page_of_block(&block_id);
                if let Some(page) = page {
                    let index = page.root_blocks.iter().position(|&id| id == block_id);
                    (index, page.key.clone())
                } else {
                    (None, PageKey::from_name("unknown"))
                }
            } else {
                let page = before_state.find_page_of_block(&block_id);
                let page_key = page
                    .map(|p| p.key.clone())
                    .unwrap_or_else(|| PageKey::from_name("unknown"));
                (None, page_key)
            };

            TransactionDelta::TreeOperation {
                block_id,
                old_parent,
                old_index_in_parent,
                old_index_in_roots,
                page_key,
            }
        }

        fn tree_operation_multi_delta_for_line_stable_outdent(
            before_state: &Document,
            block_id: BlockId,
        ) -> TransactionDelta {
            let Some(block) = before_state.get_block(&block_id) else {
                return TransactionDelta::CursorOnly;
            };
            let Some(parent_id) = block.parent else {
                return TransactionDelta::CursorOnly;
            };
            let Some(parent) = before_state.get_block(&parent_id) else {
                return TransactionDelta::CursorOnly;
            };
            let Some(block_index) = parent.children.iter().position(|&id| id == block_id) else {
                return TransactionDelta::CursorOnly;
            };

            let mut affected_ids: Vec<BlockId> = Vec::new();
            affected_ids.push(block_id);
            for &child_id in &block.children {
                if !affected_ids.contains(&child_id) {
                    affected_ids.push(child_id);
                }
            }
            for &sibling_id in parent.children.iter().skip(block_index + 1) {
                if !affected_ids.contains(&sibling_id) {
                    affected_ids.push(sibling_id);
                }
            }

            let mut entries = Vec::new();
            for affected_id in affected_ids {
                let Some(affected_block) = before_state.get_block(&affected_id) else {
                    continue;
                };
                let old_parent = affected_block.parent;
                let old_index_in_parent = old_parent.and_then(|pid| {
                    before_state
                        .get_block(&pid)
                        .and_then(|p| p.children.iter().position(|&id| id == affected_id))
                });

                let (old_index_in_roots, page_key) = if old_parent.is_none() {
                    let page = before_state.find_page_of_block(&affected_id);
                    if let Some(page) = page {
                        let index = page.root_blocks.iter().position(|&id| id == affected_id);
                        (index, page.key.clone())
                    } else {
                        (None, PageKey::from_name("unknown"))
                    }
                } else {
                    let page = before_state.find_page_of_block(&affected_id);
                    let page_key = page
                        .map(|p| p.key.clone())
                        .unwrap_or_else(|| PageKey::from_name("unknown"));
                    (None, page_key)
                };

                entries.push(TreeOperationEntry {
                    block_id: affected_id,
                    old_parent,
                    old_index_in_parent,
                    old_index_in_roots,
                    page_key,
                });
            }

            TransactionDelta::TreeOperationMulti { entries }
        }

        fn reorder_group_delta_for_selection(
            before_state: &Document,
            before_mode: &EditorMode,
        ) -> TransactionDelta {
            let EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } = before_mode
            else {
                return TransactionDelta::CursorOnly;
            };

            let selected_roots = if let Some(selection) = multi_block_selection {
                let selected_set: std::collections::HashSet<BlockId> =
                    selection.selected_block_ids.iter().copied().collect();
                selection
                    .selected_block_ids
                    .iter()
                    .copied()
                    .filter(|block_id| {
                        !has_selected_ancestor(before_state, *block_id, &selected_set)
                    })
                    .collect::<Vec<_>>()
            } else if let Some(block_id) = selected_block {
                vec![*block_id]
            } else {
                Vec::new()
            };

            let Some(first_id) = selected_roots.first().copied() else {
                return TransactionDelta::CursorOnly;
            };
            let Some(first_block) = before_state.get_block(&first_id) else {
                return TransactionDelta::CursorOnly;
            };
            let Some(page_key) = before_state
                .find_page_of_block(&first_id)
                .map(|p| p.key.clone())
            else {
                return TransactionDelta::CursorOnly;
            };

            let (parent, siblings) = if let Some(parent_id) = first_block.parent {
                if !selected_roots.iter().all(|block_id| {
                    before_state
                        .get_block(block_id)
                        .is_some_and(|block| block.parent == Some(parent_id))
                }) {
                    return TransactionDelta::CursorOnly;
                }
                let Some(parent) = before_state.get_block(&parent_id) else {
                    return TransactionDelta::CursorOnly;
                };
                (Some(parent_id), parent.children.clone())
            } else {
                if !selected_roots.iter().all(|block_id| {
                    before_state
                        .get_block(block_id)
                        .is_some_and(|block| block.parent.is_none())
                        && before_state
                            .find_page_of_block(block_id)
                            .is_some_and(|page| page.key == page_key)
                }) {
                    return TransactionDelta::CursorOnly;
                }
                let Some(page) = before_state.get_page(&page_key) else {
                    return TransactionDelta::CursorOnly;
                };
                (None, page.root_blocks.clone())
            };

            let indices: Vec<usize> = selected_roots
                .iter()
                .map(|block_id| siblings.iter().position(|id| id == block_id))
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default();
            if indices.is_empty()
                || !indices
                    .windows(2)
                    .all(|window| matches!(window, [left, right] if *right == *left + 1))
            {
                return TransactionDelta::CursorOnly;
            }

            TransactionDelta::ReorderGroup {
                block_ids: selected_roots,
                parent,
                page_key,
                old_index: indices[0],
            }
        }

        fn should_outdent_on_empty_enter(
            before_state: &Document,
            block_id: BlockId,
            byte_offset: usize,
        ) -> bool {
            let block = match before_state.get_block(&block_id) {
                Some(b) => b,
                None => return false,
            };
            if block.is_property_block() {
                return false;
            }
            // Same emptiness rule as `execute_split_block`: a trailing
            // numbering line behind the cursor does not count.
            let text = block.text_content();
            let end = end_before_numbering_line(&text);
            let body = if byte_offset <= end {
                &text[..end]
            } else {
                &text[..]
            };
            if !body.trim().is_empty() {
                return false;
            }
            let parent_id = match block.parent {
                Some(id) => id,
                None => return false,
            };
            let parent = match before_state.get_block(&parent_id) {
                Some(p) => p,
                None => return false,
            };
            parent.parent.is_some() || before_state.find_page_of_block(&parent_id).is_some()
        }

        match command {
            // Cockpit folds mutate the source block from a read-only virtual
            // view, so they must be restorable; ordinary pages keep their
            // existing (selection-only) history behaviour.
            Command::ToggleBlockCollapse | Command::CollapseBlock | Command::ExpandBlock
                if matches!(
                    self.view_mode,
                    crate::core::view_mode::ViewMode::TasksOverview { .. }
                ) =>
            {
                let EditorMode::Select {
                    selected_block: Some(block_id),
                    ..
                } = before_mode
                else {
                    return TransactionDelta::CursorOnly;
                };
                let Some(block) = before_state.get_block(block_id) else {
                    return TransactionDelta::CursorOnly;
                };
                TransactionDelta::TaskStatusEdit {
                    block_id: *block_id,
                    old_text: block.text.clone(),
                    old_collapsed: block.collapsed,
                }
            }
            Command::CycleTaskStatus => {
                let block_id = match before_mode {
                    EditorMode::Edit { cursor, .. } => cursor.block_id,
                    EditorMode::Select {
                        selected_block: Some(block_id),
                        ..
                    } => *block_id,
                    _ => return TransactionDelta::CursorOnly,
                };
                let Some(block) = before_state.get_block(&block_id) else {
                    return TransactionDelta::CursorOnly;
                };
                TransactionDelta::TaskStatusEdit {
                    block_id,
                    old_text: block.text.clone(),
                    old_collapsed: block.collapsed,
                }
            }
            Command::FinishTaskTracking => {
                let block_id = match before_mode {
                    EditorMode::Edit { cursor, .. } => cursor.block_id,
                    EditorMode::Select {
                        selected_block: Some(id),
                        ..
                    } => *id,
                    _ => return TransactionDelta::CursorOnly,
                };
                let Some(block) = before_state.get_block(&block_id) else {
                    return TransactionDelta::CursorOnly;
                };
                TransactionDelta::TaskStatusEdit {
                    block_id,
                    old_text: block.text.clone(),
                    old_collapsed: block.collapsed,
                }
            }
            Command::StartTaskTracking | Command::PauseTaskTracking => {
                let block_id = self
                    .selected_tasks_overview_source()
                    .map(|(_, block_id)| block_id)
                    .or(match before_mode {
                        EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
                        EditorMode::Select {
                            selected_block: Some(block_id),
                            ..
                        } => Some(*block_id),
                        _ => None,
                    });
                let Some(block_id) = block_id else {
                    return TransactionDelta::CursorOnly;
                };
                TransactionDelta::TextEdit {
                    block_id,
                    old_text: before_state
                        .get_block(&block_id)
                        .map(|b| b.text.clone())
                        .unwrap_or_default(),
                    old_offset: 0,
                }
            }
            Command::SetTaskDue { source_block, .. }
            | Command::SetTaskPriority { source_block, .. } => TransactionDelta::TextEdit {
                block_id: *source_block,
                old_text: before_state
                    .get_block(source_block)
                    .map(|b| b.text.clone())
                    .unwrap_or_default(),
                old_offset: 0,
            },
            Command::InsertText { .. }
            | Command::InsertPageLink { .. }
            | Command::InsertTagAutocomplete { .. }
            | Command::InsertPropertyAutocomplete { .. }
            | Command::InsertContentBlockKeyAutocomplete { .. }
            | Command::DeleteWordBackward
            | Command::DeleteWordForward
            | Command::PasteFromClipboard
            | Command::ConfirmTableEdit { .. }
            | Command::ReplaceSelection { .. }
            | Command::DeleteSelection
            | Command::CutSelection => match before_mode {
                EditorMode::Edit { cursor, .. } => {
                    let block_id = cursor.block_id;
                    let old_text = before_state
                        .get_block(&block_id)
                        .map(|b| b.text.clone())
                        .unwrap_or_default();
                    let old_offset = cursor.byte_offset;

                    TransactionDelta::TextEdit {
                        block_id,
                        old_text,
                        old_offset,
                    }
                }
                EditorMode::Select {
                    selected_block: Some(block_id),
                    ..
                } => {
                    let old_text = before_state
                        .get_block(block_id)
                        .map(|b| b.text.clone())
                        .unwrap_or_default();
                    TransactionDelta::TextEdit {
                        block_id: *block_id,
                        old_text,
                        old_offset: 0,
                    }
                }
                _ => TransactionDelta::CursorOnly,
            },
            Command::DeleteBackward => {
                if let EditorMode::Edit { cursor, .. } = before_mode {
                    let block_id = cursor.block_id;
                    let byte_offset = cursor.byte_offset;

                    if byte_offset == 0 {
                        let prev_sibling = before_state
                            .get_block(&block_id)
                            .and_then(|b| b.parent)
                            .and_then(|parent_id| {
                                before_state.get_block(&parent_id).and_then(|parent| {
                                    let pos =
                                        parent.children.iter().position(|&id| id == block_id)?;
                                    if pos > 0 {
                                        Some(parent.children[pos - 1])
                                    } else {
                                        None
                                    }
                                })
                            })
                            .or_else(|| {
                                before_state.find_page_of_block(&block_id).and_then(|page| {
                                    let pos =
                                        page.root_blocks.iter().position(|&id| id == block_id)?;
                                    if pos > 0 {
                                        Some(page.root_blocks[pos - 1])
                                    } else {
                                        None
                                    }
                                })
                            });

                        if let Some(prev_id) = prev_sibling {
                            let deleted_block = before_state.get_block(&block_id).unwrap();
                            let merged_block = before_state.get_block(&prev_id).unwrap();

                            let page_key = before_state
                                .find_page_of_block(&block_id)
                                .map(|p| p.key.clone())
                                .unwrap_or_else(|| PageKey::from_name("unknown"));

                            let deleted_index_in_parent =
                                deleted_block.parent.and_then(|parent_id| {
                                    before_state.get_block(&parent_id).and_then(|parent| {
                                        parent.children.iter().position(|&id| id == block_id)
                                    })
                                });

                            TransactionDelta::BlockStructure {
                                operation: BlockStructureOp::UndoMerge {
                                    merged_block_id: prev_id,
                                    deleted_block_id: block_id,
                                    deleted_text: deleted_block.text_content(),
                                    merged_text_before: merged_block.text_content(),
                                    merged_text_after: format!(
                                        "{}{}",
                                        merged_block.text_content(),
                                        deleted_block.text_content()
                                    ),
                                    merged_offset_before: merged_block.text.len_bytes(),
                                    page_key,
                                    deleted_parent: deleted_block.parent,
                                    deleted_index_in_parent,
                                    moved_child_ids: deleted_block.children.clone(),
                                },
                            }
                        } else {
                            TransactionDelta::CursorOnly
                        }
                    } else {
                        let old_text = before_state
                            .get_block(&block_id)
                            .map(|b| b.text.clone())
                            .unwrap_or_default();

                        TransactionDelta::TextEdit {
                            block_id,
                            old_text,
                            old_offset: byte_offset,
                        }
                    }
                } else {
                    TransactionDelta::CursorOnly
                }
            }
            Command::DeleteForward => {
                if let EditorMode::Edit { cursor, .. } = before_mode {
                    let block_id = cursor.block_id;
                    let byte_offset = cursor.byte_offset;

                    let text_len = before_state
                        .get_block(&block_id)
                        .map(|b| b.text.len_bytes())
                        .unwrap_or(0);

                    if byte_offset >= text_len {
                        let next_sibling = before_state
                            .get_block(&block_id)
                            .and_then(|b| b.parent)
                            .and_then(|parent_id| {
                                before_state.get_block(&parent_id).and_then(|parent| {
                                    let pos =
                                        parent.children.iter().position(|&id| id == block_id)?;
                                    if pos + 1 < parent.children.len() {
                                        Some(parent.children[pos + 1])
                                    } else {
                                        None
                                    }
                                })
                            })
                            .or_else(|| {
                                before_state.find_page_of_block(&block_id).and_then(|page| {
                                    let pos =
                                        page.root_blocks.iter().position(|&id| id == block_id)?;
                                    if pos + 1 < page.root_blocks.len() {
                                        Some(page.root_blocks[pos + 1])
                                    } else {
                                        None
                                    }
                                })
                            });

                        if let Some(next_id) = next_sibling {
                            let deleted_block = before_state.get_block(&next_id).unwrap();
                            let merged_block = before_state.get_block(&block_id).unwrap();

                            let page_key = before_state
                                .find_page_of_block(&next_id)
                                .map(|p| p.key.clone())
                                .unwrap_or_else(|| PageKey::from_name("unknown"));

                            let deleted_index_in_parent =
                                deleted_block.parent.and_then(|parent_id| {
                                    before_state.get_block(&parent_id).and_then(|parent| {
                                        parent.children.iter().position(|&id| id == next_id)
                                    })
                                });

                            TransactionDelta::BlockStructure {
                                operation: BlockStructureOp::UndoMerge {
                                    merged_block_id: block_id,
                                    deleted_block_id: next_id,
                                    deleted_text: deleted_block.text_content(),
                                    merged_text_before: merged_block.text_content(),
                                    merged_text_after: format!(
                                        "{}{}",
                                        merged_block.text_content(),
                                        deleted_block.text_content()
                                    ),
                                    merged_offset_before: merged_block.text.len_bytes(),
                                    page_key,
                                    deleted_parent: deleted_block.parent,
                                    deleted_index_in_parent,
                                    moved_child_ids: deleted_block.children.clone(),
                                },
                            }
                        } else {
                            TransactionDelta::CursorOnly
                        }
                    } else {
                        let old_text = before_state
                            .get_block(&block_id)
                            .map(|b| b.text.clone())
                            .unwrap_or_default();

                        TransactionDelta::TextEdit {
                            block_id,
                            old_text,
                            old_offset: byte_offset,
                        }
                    }
                } else {
                    TransactionDelta::CursorOnly
                }
            }
            Command::SplitBlock => {
                if let EditorMode::Edit { cursor, .. } = before_mode {
                    let block_id = cursor.block_id;
                    if should_outdent_on_empty_enter(before_state, block_id, cursor.byte_offset) {
                        return tree_operation_multi_delta_for_line_stable_outdent(
                            before_state,
                            block_id,
                        );
                    }
                    let old_text = before_state
                        .get_block(&block_id)
                        .map(|b| b.text.clone())
                        .unwrap_or_default();
                    let split_offset = cursor.byte_offset;
                    let created_block_id = self
                        .document
                        .blocks()
                        .find(|block| before_state.get_block(&block.id).is_none())
                        .map(|block| block.id);
                    let split_text_in_original = self
                        .document
                        .get_block(&block_id)
                        .map(|b| b.text.clone())
                        .unwrap_or_default();

                    if self.document.get_block(&block_id).is_none() {
                        let before_block = match before_state.get_block(&block_id) {
                            Some(block) => block,
                            None => return TransactionDelta::CursorOnly,
                        };
                        let page = match before_state.find_page_of_block(&block_id) {
                            Some(page) => page,
                            None => return TransactionDelta::CursorOnly,
                        };
                        let index_in_roots = page.root_blocks.iter().position(|&id| id == block_id);
                        let deleted_property = DeletedBlockEntry {
                            block: before_block.clone(),
                            parent: before_block.parent,
                            index_in_parent: None,
                            page_key: Some(page.key.clone()),
                            index_in_roots,
                            total_roots_on_page: Some(page.root_blocks.len()),
                        };

                        let target_content_block_id = self
                            .editor_mode
                            .cursor()
                            .map(|c| c.block_id)
                            .unwrap_or(block_id);
                        let created_content_block =
                            if before_state.get_block(&target_content_block_id).is_none() {
                                self.document
                                    .get_block(&target_content_block_id)
                                    .map(|block| {
                                        let page_key = self
                                            .document
                                            .find_page_of_block(&target_content_block_id)
                                            .map(|p| p.key.clone());
                                        let index_in_roots = page_key.as_ref().and_then(|pk| {
                                            self.document.get_page(pk).and_then(|p| {
                                                p.root_blocks
                                                    .iter()
                                                    .position(|&id| id == target_content_block_id)
                                            })
                                        });
                                        DeletedBlockEntry {
                                            block: block.clone(),
                                            parent: block.parent,
                                            index_in_parent: None,
                                            page_key,
                                            index_in_roots,
                                            total_roots_on_page: None,
                                        }
                                    })
                            } else {
                                None
                            };

                        return TransactionDelta::SplitBlockPropertyExit {
                            page_key: page.key.clone(),
                            deleted_property,
                            target_content_block_id,
                            created_content_block,
                        };
                    }

                    if created_block_id.is_none()
                        && old_text.to_string() != split_text_in_original.to_string()
                    {
                        return TransactionDelta::TextEdit {
                            block_id,
                            old_text,
                            old_offset: split_offset,
                        };
                    }

                    let (
                        created_block_text,
                        created_parent,
                        created_index_in_parent,
                        created_page_key,
                        created_index_in_roots,
                    ) = if let Some(created_id) = created_block_id {
                        let created_block = self.document.get_block(&created_id);
                        let parent = created_block.and_then(|block| block.parent);
                        let index_in_parent = parent.and_then(|parent_id| {
                            self.document
                                .get_block(&parent_id)
                                .and_then(|p| p.children.iter().position(|&id| id == created_id))
                        });
                        let page = self.document.find_page_of_block(&created_id);
                        let page_key = page.map(|p| p.key.clone());
                        let index_in_roots = page
                            .and_then(|p| p.root_blocks.iter().position(|&id| id == created_id));
                        (
                            created_block.map(|b| b.text.clone()),
                            parent,
                            index_in_parent,
                            page_key,
                            index_in_roots,
                        )
                    } else {
                        (None, None, None, None, None)
                    };

                    TransactionDelta::BlockStructure {
                        operation: BlockStructureOp::UndoSplit {
                            original_block_id: block_id,
                            original_text: old_text,
                            split_offset,
                            created_block_id,
                            split_text_in_original,
                            created_block_text,
                            created_parent,
                            created_index_in_parent,
                            created_page_key,
                            created_index_in_roots,
                        },
                    }
                } else {
                    TransactionDelta::CursorOnly
                }
            }
            Command::MergeWithPrevious => {
                if let EditorMode::Edit { cursor, .. } = before_mode {
                    let block_id = cursor.block_id;

                    let prev_sibling = before_state
                        .get_block(&block_id)
                        .and_then(|b| b.parent)
                        .and_then(|parent_id| {
                            before_state.get_block(&parent_id).and_then(|parent| {
                                let pos = parent.children.iter().position(|&id| id == block_id)?;
                                if pos > 0 {
                                    Some(parent.children[pos - 1])
                                } else {
                                    None
                                }
                            })
                        })
                        .or_else(|| {
                            before_state.find_page_of_block(&block_id).and_then(|page| {
                                let pos = page.root_blocks.iter().position(|&id| id == block_id)?;
                                if pos > 0 {
                                    Some(page.root_blocks[pos - 1])
                                } else {
                                    None
                                }
                            })
                        });

                    if let Some(prev_id) = prev_sibling {
                        let deleted_block = before_state.get_block(&block_id).unwrap();
                        let merged_block = before_state.get_block(&prev_id).unwrap();
                        let deleted_text = deleted_block.text_content();
                        let merged_text_before = merged_block.text_content();
                        let deleted_value = deleted_text
                            .split_once("::")
                            .map(|(_, value)| value.trim_start())
                            .unwrap_or(&deleted_text);
                        let merged_value_empty = merged_text_before
                            .split_once("::")
                            .map(|(_, value)| value.trim().is_empty())
                            .unwrap_or(merged_text_before.trim().is_empty());
                        let merged_text_after = if merged_value_empty {
                            format!("{merged_text_before}{deleted_value}")
                        } else {
                            format!("{merged_text_before}, {deleted_value}")
                        };

                        let page_key = before_state
                            .find_page_of_block(&block_id)
                            .map(|p| p.key.clone())
                            .unwrap_or_else(|| PageKey::from_name("unknown"));

                        let deleted_index_in_parent = deleted_block.parent.and_then(|parent_id| {
                            before_state.get_block(&parent_id).and_then(|parent| {
                                parent.children.iter().position(|&id| id == block_id)
                            })
                        });

                        TransactionDelta::BlockStructure {
                            operation: BlockStructureOp::UndoMerge {
                                merged_block_id: prev_id,
                                deleted_block_id: block_id,
                                deleted_text,
                                merged_text_before,
                                merged_text_after,
                                merged_offset_before: merged_block.text.len_bytes(),
                                page_key,
                                deleted_parent: deleted_block.parent,
                                deleted_index_in_parent,
                                moved_child_ids: deleted_block.children.clone(),
                            },
                        }
                    } else {
                        TransactionDelta::CursorOnly
                    }
                } else {
                    TransactionDelta::CursorOnly
                }
            }
            Command::Indent | Command::Outdent => {
                let block_id = match before_mode {
                    EditorMode::Edit { cursor, .. } => cursor.block_id,
                    EditorMode::Select { selected_block, .. } => {
                        selected_block.unwrap_or_else(BlockId::new)
                    }
                    EditorMode::Visual { .. } => {
                        return TransactionDelta::CursorOnly;
                    }
                };
                if matches!(command, Command::Outdent) {
                    tree_operation_multi_delta_for_line_stable_outdent(before_state, block_id)
                } else {
                    tree_operation_delta_for_block(before_state, block_id)
                }
            }
            Command::MoveSelectionUp | Command::MoveSelectionDown => match before_mode {
                EditorMode::Select {
                    selected_block: Some(block_id),
                    multi_block_selection: None,
                    ..
                } => tree_operation_delta_for_block(before_state, *block_id),
                _ => reorder_group_delta_for_selection(before_state, before_mode),
            },
            Command::IndentMultiBlockSelection | Command::OutdentMultiBlockSelection => {
                let EditorMode::Select {
                    multi_block_selection: Some(selection),
                    ..
                } = before_mode
                else {
                    return TransactionDelta::CursorOnly;
                };

                let selected_set: std::collections::HashSet<BlockId> =
                    selection.selected_block_ids.iter().copied().collect();
                let selected_roots = selection
                    .selected_block_ids
                    .iter()
                    .copied()
                    .filter(|block_id| {
                        !has_selected_ancestor(before_state, *block_id, &selected_set)
                    })
                    .collect::<Vec<_>>();
                let mut entries = Vec::new();

                for block_id in &selected_roots {
                    let block = match before_state.get_block(block_id) {
                        Some(b) => b,
                        None => continue,
                    };

                    let old_parent = block.parent;
                    let old_index_in_parent = if let Some(parent_id) = old_parent {
                        before_state
                            .get_block(&parent_id)
                            .and_then(|p| p.children.iter().position(|&id| id == *block_id))
                    } else {
                        None
                    };

                    let (old_index_in_roots, page_key) = if old_parent.is_none() {
                        let page = before_state.find_page_of_block(block_id);
                        if let Some(page) = page {
                            let index = page.root_blocks.iter().position(|&id| id == *block_id);
                            (index, page.key.clone())
                        } else {
                            (None, PageKey::from_name("unknown"))
                        }
                    } else {
                        let page = before_state.find_page_of_block(block_id);
                        let page_key = page
                            .map(|p| p.key.clone())
                            .unwrap_or_else(|| PageKey::from_name("unknown"));
                        (None, page_key)
                    };

                    entries.push(TreeOperationEntry {
                        block_id: *block_id,
                        old_parent,
                        old_index_in_parent,
                        old_index_in_roots,
                        page_key,
                    });
                }

                if entries.is_empty() {
                    TransactionDelta::CursorOnly
                } else {
                    TransactionDelta::TreeOperationMulti { entries }
                }
            }
            Command::DeleteSelectionSubtree => {
                let Some(selected) = before_mode.selected_block() else {
                    return TransactionDelta::CursorOnly;
                };

                let mut deleted_ids = Vec::new();
                collect_subtree_ids(before_state, selected, &mut deleted_ids);
                let entries = deleted_block_entries(before_state, deleted_ids);
                if entries.is_empty() {
                    TransactionDelta::CursorOnly
                } else {
                    TransactionDelta::DeleteBlocks { blocks: entries }
                }
            }
            Command::DeleteMultiBlockSelection => {
                let EditorMode::Select {
                    multi_block_selection: Some(selection),
                    ..
                } = before_mode
                else {
                    return TransactionDelta::CursorOnly;
                };

                let mut deleted_ids = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for block_id in &selection.selected_block_ids {
                    let mut subtree = Vec::new();
                    collect_subtree_ids(before_state, *block_id, &mut subtree);
                    for id in subtree {
                        if seen.insert(id) {
                            deleted_ids.push(id);
                        }
                    }
                }
                let entries = deleted_block_entries(before_state, deleted_ids);
                if entries.is_empty() {
                    TransactionDelta::CursorOnly
                } else {
                    TransactionDelta::DeleteBlocks { blocks: entries }
                }
            }
            Command::CutBlockSelection => {
                if let EditorMode::Select {
                    multi_block_selection: Some(selection),
                    ..
                } = before_mode
                {
                    let mut deleted_ids = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for block_id in &selection.selected_block_ids {
                        let mut subtree = Vec::new();
                        collect_subtree_ids(before_state, *block_id, &mut subtree);
                        for id in subtree {
                            if seen.insert(id) {
                                deleted_ids.push(id);
                            }
                        }
                    }
                    let entries = deleted_block_entries(before_state, deleted_ids);
                    if entries.is_empty() {
                        TransactionDelta::CursorOnly
                    } else {
                        TransactionDelta::DeleteBlocks { blocks: entries }
                    }
                } else {
                    let Some(selected) = before_mode.selected_block() else {
                        return TransactionDelta::CursorOnly;
                    };

                    let mut deleted_ids = Vec::new();
                    collect_subtree_ids(before_state, selected, &mut deleted_ids);
                    let entries = deleted_block_entries(before_state, deleted_ids);
                    if entries.is_empty() {
                        TransactionDelta::CursorOnly
                    } else {
                        TransactionDelta::DeleteBlocks { blocks: entries }
                    }
                }
            }
            Command::PasteBlocksFromClipboard | Command::ApplyTemplate { .. } => {
                self.block_set_diff_delta(before_state)
            }
            _ => TransactionDelta::CursorOnly,
        }
    }

    /// Delta for commands that insert and/or remove whole blocks: the diff
    /// between the block sets of `before_state` and the current document.
    pub(super) fn block_set_diff_delta(&self, before_state: &Document) -> TransactionDelta {
        let mut inserted_ids = Vec::new();
        for block in self.document.blocks() {
            if before_state.get_block(&block.id).is_none() {
                inserted_ids.push(block.id);
            }
        }

        let mut removed_ids = Vec::new();
        for block in before_state.blocks() {
            if self.document.get_block(&block.id).is_none() {
                removed_ids.push(block.id);
            }
        }

        let mut entries = deleted_block_entries(before_state, removed_ids);
        entries.extend(deleted_block_entries(&self.document, inserted_ids));

        if entries.is_empty() {
            TransactionDelta::CursorOnly
        } else {
            TransactionDelta::DeleteBlocks { blocks: entries }
        }
    }

    pub(super) fn record_transaction(
        &mut self,
        command: Command,
        before_state: Document,
        before_mode: EditorMode,
    ) {
        if Self::is_non_undoable_command(&command) {
            return;
        }

        let delta = self.create_delta_from_command(&command, &before_state, &before_mode);
        self.record_transaction_with_delta(command, delta, before_mode);
    }

    pub(super) fn record_transaction_with_delta(
        &mut self,
        command: Command,
        delta: TransactionDelta,
        before_mode: EditorMode,
    ) {
        self.record_transaction_with_delta_and_barrier(command, delta, before_mode, false);
    }

    /// Like `record_transaction_with_delta`; with `coalescing_barrier` the
    /// transaction stays a separate undo step (`spec/190` §4).
    pub(super) fn record_transaction_with_delta_and_barrier(
        &mut self,
        command: Command,
        delta: TransactionDelta,
        before_mode: EditorMode,
        coalescing_barrier: bool,
    ) {
        if Self::is_non_undoable_command(&command) {
            return;
        }

        let touched_pages = self.collect_touched_pages(&delta, &before_mode);
        let mut transaction = Transaction::new(
            command,
            delta,
            before_mode,
            self.stream_cursor_context.clone(),
            self.single_page_cursor_context,
        );
        transaction.touched_pages = touched_pages;
        transaction.coalescing_barrier = coalescing_barrier;

        let should_coalesce = if let Some(last_transaction) = self.undo_stack.last() {
            last_transaction.can_coalesce_with(&transaction, self.coalesce_window_ms)
        } else {
            false
        };

        if should_coalesce && let Some(previous_transaction) = self.undo_stack.pop() {
            // Preserve oldest pre-state for Undo, while keeping the newest
            // transaction delta/timestamp for Redo and continued coalescing.
            transaction.before_mode = previous_transaction.before_mode;
            transaction.before_stream_cursor_context =
                previous_transaction.before_stream_cursor_context;
            transaction.before_single_page_cursor_context =
                previous_transaction.before_single_page_cursor_context;
            transaction.delta = previous_transaction.delta;
            transaction
                .touched_pages
                .extend(previous_transaction.touched_pages);
        }

        self.undo_stack.push(transaction);

        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_undo_push();

        self.redo_stack.clear();

        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_redo_clear();
    }

    fn collect_touched_pages(
        &self,
        delta: &TransactionDelta,
        before_mode: &EditorMode,
    ) -> HashSet<PageKey> {
        let mut touched = HashSet::new();

        let page_key_for_block = |block_id: BlockId| -> Option<PageKey> {
            self.document
                .find_page_of_block(&block_id)
                .map(|page| page.key.clone())
        };

        match delta {
            TransactionDelta::TextEdit { block_id, .. }
            | TransactionDelta::TaskStatusEdit { block_id, .. } => {
                if let Some(page_key) = page_key_for_block(*block_id) {
                    touched.insert(page_key);
                }
            }
            TransactionDelta::BlockStructure { operation } => match operation {
                BlockStructureOp::UndoSplit {
                    original_block_id, ..
                } => {
                    if let Some(page_key) = page_key_for_block(*original_block_id) {
                        touched.insert(page_key);
                    }
                }
                BlockStructureOp::UndoMerge { page_key, .. } => {
                    touched.insert(page_key.clone());
                }
            },
            TransactionDelta::TreeOperation { page_key, .. } => {
                touched.insert(page_key.clone());
            }
            TransactionDelta::TreeOperationMulti { entries } => {
                for entry in entries {
                    touched.insert(entry.page_key.clone());
                }
            }
            TransactionDelta::ReorderGroup { page_key, .. } => {
                touched.insert(page_key.clone());
            }
            TransactionDelta::DeleteBlocks { blocks } => {
                let deleted_ids: HashSet<BlockId> =
                    blocks.iter().map(|entry| entry.block.id).collect();

                for entry in blocks {
                    if let Some(page_key) = &entry.page_key {
                        touched.insert(page_key.clone());
                        continue;
                    }

                    if let Some(parent_id) = entry.parent {
                        if !deleted_ids.contains(&parent_id)
                            && let Some(page_key) = page_key_for_block(parent_id)
                        {
                            touched.insert(page_key);
                        }
                    } else if let Some(page_key) = page_key_for_block(entry.block.id) {
                        touched.insert(page_key);
                    }
                }
            }
            TransactionDelta::SplitBlockPropertyExit { page_key, .. } => {
                touched.insert(page_key.clone());
            }
            TransactionDelta::ExcerptRootClear {
                root_block_id,
                children,
                ..
            } => {
                if let Some(page_key) = page_key_for_block(*root_block_id) {
                    touched.insert(page_key);
                }
                for entry in children {
                    if let Some(page_key) = &entry.page_key {
                        touched.insert(page_key.clone());
                    }
                }
            }
            TransactionDelta::ListNumbering { texts, frontmatter } => {
                // Only pages of changed owners: with several selected blocks
                // the selected one may sit on an unchanged page.
                touched.extend(
                    texts
                        .iter()
                        .filter_map(|(block_id, _)| page_key_for_block(*block_id)),
                );
                touched.extend(
                    frontmatter
                        .iter()
                        .filter_map(|entry| entry.page_key.clone()),
                );
                return touched;
            }
            TransactionDelta::CursorOnly => {}
        }

        let active_block = match before_mode {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select { selected_block, .. } => *selected_block,
            EditorMode::Visual { anchor, .. } => Some(anchor.block_id),
        };

        if let Some(block_id) = active_block
            && let Some(page_key) = page_key_for_block(block_id)
        {
            touched.insert(page_key);
        }

        touched
    }

    pub(super) fn is_non_undoable_command(command: &Command) -> bool {
        matches!(
            command,
            Command::ConfirmRenamePage { .. }
                | Command::ConfirmDeletePage
                | Command::ConfirmMovePageToWorkspace { .. }
        ) || Self::is_non_undoable_link_command(command)
    }

    pub(super) fn is_non_undoable_link_command(command: &Command) -> bool {
        matches!(
            command,
            Command::OpenActionableTarget
                | Command::OpenActionableTargetInReferencePane
                | Command::FollowLink
                | Command::FollowLinkInReferencePane
                | Command::OpenFirstLink
                | Command::OpenLinkAtIndex { .. }
        )
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_stack_len(&self) -> usize {
        self.undo_stack.len()
    }

    #[cfg(test)]
    pub fn last_undo_command(&self) -> Option<&Command> {
        self.undo_stack
            .last()
            .map(|transaction| &transaction.command)
    }

    pub fn redo_stack_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn clear_history_for_page(&mut self, page_key: &PageKey) {
        let document = &self.document;

        let get_active_block = |mode: &EditorMode| -> Option<BlockId> {
            match mode {
                EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
                EditorMode::Select { selected_block, .. } => *selected_block,
                EditorMode::Visual { anchor, .. } => Some(anchor.block_id),
            }
        };

        let block_in_page = |block_id: BlockId| -> bool {
            document
                .find_page_of_block(&block_id)
                .map(|page| &page.key == page_key)
                .unwrap_or(false)
        };

        let transaction_touches_page = |transaction: &Transaction| {
            if transaction.touched_pages.contains(page_key) {
                return true;
            }

            let active_block_matches = get_active_block(&transaction.before_mode)
                .map(block_in_page)
                .unwrap_or(false);

            match &transaction.delta {
                TransactionDelta::TextEdit { block_id, .. }
                | TransactionDelta::TaskStatusEdit { block_id, .. } => {
                    block_in_page(*block_id) || active_block_matches
                }
                TransactionDelta::BlockStructure { operation } => match operation {
                    BlockStructureOp::UndoSplit {
                        original_block_id, ..
                    } => block_in_page(*original_block_id) || active_block_matches,
                    BlockStructureOp::UndoMerge {
                        page_key: tx_page, ..
                    } => tx_page == page_key,
                },
                TransactionDelta::TreeOperation {
                    page_key: tx_page, ..
                } => tx_page == page_key,
                TransactionDelta::TreeOperationMulti { entries } => {
                    entries.iter().any(|entry| &entry.page_key == page_key)
                }
                TransactionDelta::ReorderGroup {
                    page_key: tx_page, ..
                } => tx_page == page_key,
                TransactionDelta::DeleteBlocks { blocks } => {
                    if blocks
                        .iter()
                        .any(|entry| entry.page_key.as_ref() == Some(page_key))
                    {
                        return true;
                    }

                    let deleted_ids: HashSet<BlockId> =
                        blocks.iter().map(|entry| entry.block.id).collect();

                    for entry in blocks {
                        if let Some(parent_id) = entry.parent {
                            if deleted_ids.contains(&parent_id) {
                                continue;
                            }
                            if block_in_page(parent_id) {
                                return true;
                            }
                        } else if block_in_page(entry.block.id) {
                            return true;
                        }
                    }

                    active_block_matches
                }
                TransactionDelta::SplitBlockPropertyExit {
                    page_key: tx_page, ..
                } => tx_page == page_key || active_block_matches,
                TransactionDelta::ExcerptRootClear {
                    root_block_id,
                    children,
                    ..
                } => {
                    if block_in_page(*root_block_id) {
                        return true;
                    }
                    children
                        .iter()
                        .any(|entry| entry.page_key.as_ref() == Some(page_key))
                        || active_block_matches
                }
                TransactionDelta::ListNumbering { texts, frontmatter } => {
                    texts.iter().any(|(block_id, _)| block_in_page(*block_id))
                        || frontmatter
                            .iter()
                            .any(|entry| entry.page_key.as_ref() == Some(page_key))
                        || active_block_matches
                }
                TransactionDelta::CursorOnly => active_block_matches,
            }
        };

        self.undo_stack
            .retain(|transaction| !transaction_touches_page(transaction));
        self.redo_stack
            .retain(|transaction| !transaction_touches_page(transaction));
    }
}
