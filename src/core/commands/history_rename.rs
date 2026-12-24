//! Page rename in recorded Undo and Redo steps (`spec/50-command-model.md`
//! §3.11 and §4.2): page keys, and the links in every block text a step holds.

use std::collections::{HashMap, HashSet};

use super::transaction::{BlockStructureOp, DeletedBlockEntry, TransactionDelta};
use super::{CommandExecutor, EditorMode};
use crate::core::document::{Block, BlockId, PageKey};
use crate::core::page_link_rewrite::{PageLinkRewrite, rewrite_page_link_targets};
use crate::core::text::TextBuffer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryStack {
    Undo,
    Redo,
}

/// What a rename did to one block text held by a step.
struct HeldText {
    block_id: BlockId,
    /// Whether the block has this text when the step restores its editor mode,
    /// so that the cursor in that mode belongs to it.
    belongs_to_restored_mode: bool,
    rewrite: Option<PageLinkRewrite>,
}

type RewriteLinks<'a> = dyn Fn(&str) -> Option<PageLinkRewrite> + 'a;

impl CommandExecutor {
    /// Apply the rename of a page to both history stacks. `rewritten` holds the
    /// blocks whose links were rewritten in the document.
    pub(super) fn rename_page_in_history(
        &mut self,
        old_key: &PageKey,
        new_key: &PageKey,
        new_name: &str,
        rewritten: &HashMap<BlockId, PageLinkRewrite>,
    ) {
        let rewrite_links = |text: &str| rewrite_page_link_targets(text, old_key, new_name);
        let mut changed_blocks: HashSet<BlockId> = rewritten.keys().copied().collect();
        for (stack, transactions) in [
            (HistoryStack::Undo, &mut self.undo_stack),
            (HistoryStack::Redo, &mut self.redo_stack),
        ] {
            // Texts which steps nearer to the document restore. Going from the
            // document into the history, they are the texts of their blocks
            // until an earlier step holds another one.
            let mut restored_texts = HashMap::new();
            for transaction in transactions.iter_mut().rev() {
                transaction.remap_single_page_target(old_key, new_key);
                for held in transaction.delta.rewrite_links(stack, &rewrite_links) {
                    if held.rewrite.is_some() {
                        changed_blocks.insert(held.block_id);
                    }
                    if held.belongs_to_restored_mode {
                        restored_texts.insert(held.block_id, held.rewrite);
                    }
                }
                map_stored_offset(
                    &mut transaction.before_mode,
                    |block_id| match restored_texts.get(&block_id) {
                        Some(rewrite) => rewrite.as_ref(),
                        None => rewritten.get(&block_id),
                    },
                );
            }
        }

        // A selection can belong to a text which another step holds.
        for transaction in self.undo_stack.iter_mut().chain(&mut self.redo_stack) {
            transaction.clear_char_selection_in(&changed_blocks);
        }
    }
}

/// Keep the cursor or the selected table rows of `mode` at their place in a
/// rewritten text. A character selection is left as it is.
pub(super) fn map_stored_offset<'a>(
    mode: &mut EditorMode,
    rewrite_of: impl Fn(BlockId) -> Option<&'a PageLinkRewrite>,
) {
    match mode {
        EditorMode::Edit { cursor, .. } => {
            if let Some(rewrite) = rewrite_of(cursor.block_id) {
                cursor.byte_offset = rewrite.map_offset(cursor.byte_offset);
                cursor.clear_preferred_visual_x();
            }
        }
        EditorMode::Select {
            selected_block: Some(block_id),
            table_row_selection: Some(selection),
            ..
        } => {
            // The offset of a query result row is not a position in the text.
            if !selection.is_query_result_row()
                && let Some(rewrite) = rewrite_of(*block_id)
            {
                selection.table_start_offset = rewrite.map_offset(selection.table_start_offset);
            }
        }
        // No command uses Visual mode.
        EditorMode::Select { .. } | EditorMode::Visual { .. } => {}
    }
}

impl TransactionDelta {
    // No wildcard arm: a new variant has to state which texts it holds.
    fn rewrite_links(
        &mut self,
        stack: HistoryStack,
        rewrite_links: &RewriteLinks,
    ) -> Vec<HeldText> {
        match self {
            TransactionDelta::TextEdit {
                block_id, old_text, ..
            }
            | TransactionDelta::TaskStatusEdit {
                block_id, old_text, ..
            } => vec![rewrite_buffer(*block_id, old_text, true, rewrite_links)],
            TransactionDelta::BlockStructure { operation } => {
                operation.rewrite_links(stack, rewrite_links)
            }
            TransactionDelta::DeleteBlocks { blocks } => rewrite_entries(blocks, rewrite_links),
            TransactionDelta::SplitBlockPropertyExit {
                deleted_property,
                created_content_block,
                ..
            } => rewrite_entries(
                std::iter::once(deleted_property).chain(created_content_block),
                rewrite_links,
            ),
            TransactionDelta::ExcerptRootClear {
                root_block_id,
                old_root_text,
                children,
            } => {
                let mut held = rewrite_entries(children, rewrite_links);
                // The text after the step is empty and needs no rewrite.
                held.push(rewrite_buffer(
                    *root_block_id,
                    old_root_text,
                    stack == HistoryStack::Undo,
                    rewrite_links,
                ));
                held
            }
            TransactionDelta::ListNumbering { texts, frontmatter } => {
                let mut held = rewrite_entries(frontmatter, rewrite_links);
                held.extend(
                    texts.iter_mut().map(|(block_id, text)| {
                        rewrite_buffer(*block_id, text, true, rewrite_links)
                    }),
                );
                held
            }
            TransactionDelta::TreeOperation { .. }
            | TransactionDelta::TreeOperationMulti { .. }
            | TransactionDelta::ReorderGroup { .. }
            | TransactionDelta::CursorOnly => Vec::new(),
        }
    }
}

impl BlockStructureOp {
    // No wildcard arm: a new variant has to state which texts it holds.
    fn rewrite_links(
        &mut self,
        stack: HistoryStack,
        rewrite_links: &RewriteLinks,
    ) -> Vec<HeldText> {
        // Both operations hold the texts before and after the command. Undo
        // leads to the first one and restores the editor mode for it.
        let is_undo = stack == HistoryStack::Undo;
        match self {
            BlockStructureOp::UndoSplit {
                original_block_id,
                original_text,
                created_block,
                split_text_in_original,
                ..
            } => {
                let mut held = vec![
                    rewrite_buffer(*original_block_id, original_text, is_undo, rewrite_links),
                    rewrite_buffer(
                        *original_block_id,
                        split_text_in_original,
                        !is_undo,
                        rewrite_links,
                    ),
                ];
                held.extend(
                    created_block
                        .iter_mut()
                        .map(|block| rewrite_block(block, rewrite_links)),
                );
                held
            }
            BlockStructureOp::UndoMerge {
                merged_block_id,
                deleted_block,
                merged_text_before,
                merged_text_after,
                ..
            } => vec![
                rewrite_string(*merged_block_id, merged_text_before, is_undo, rewrite_links),
                rewrite_string(*merged_block_id, merged_text_after, !is_undo, rewrite_links),
                rewrite_block(deleted_block, rewrite_links),
            ],
        }
    }
}

fn rewrite_entries<'a>(
    entries: impl IntoIterator<Item = &'a mut DeletedBlockEntry>,
    rewrite_links: &RewriteLinks,
) -> Vec<HeldText> {
    entries
        .into_iter()
        .map(|entry| rewrite_block(&mut entry.block, rewrite_links))
        .collect()
}

/// Rewrite a snapshot of a block. A cursor in this block can only belong to the
/// state in which the block exists, which is the one the snapshot shows.
fn rewrite_block(block: &mut Block, rewrite_links: &RewriteLinks) -> HeldText {
    let rewrite = rewrite_links(&block.text_content());
    if let Some(rewrite) = &rewrite {
        // Through the block, so that its revision changes with the text.
        block.delete_text(0, block.text_len_bytes());
        block.insert_text(0, &rewrite.text);
    }
    HeldText {
        block_id: block.id,
        belongs_to_restored_mode: true,
        rewrite,
    }
}

fn rewrite_buffer(
    block_id: BlockId,
    text: &mut TextBuffer,
    belongs_to_restored_mode: bool,
    rewrite_links: &RewriteLinks,
) -> HeldText {
    let rewrite = rewrite_links(&text.to_string());
    if let Some(rewrite) = &rewrite {
        *text = TextBuffer::from_str(&rewrite.text);
    }
    HeldText {
        block_id,
        belongs_to_restored_mode,
        rewrite,
    }
}

fn rewrite_string(
    block_id: BlockId,
    text: &mut String,
    belongs_to_restored_mode: bool,
    rewrite_links: &RewriteLinks,
) -> HeldText {
    let rewrite = rewrite_links(text);
    if let Some(rewrite) = &rewrite {
        text.clone_from(&rewrite.text);
    }
    HeldText {
        block_id,
        belongs_to_restored_mode,
        rewrite,
    }
}
