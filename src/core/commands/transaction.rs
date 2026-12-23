// Transaction and undo/redo system
//
// This module contains the delta-based undo/redo system that reduces memory usage
// by 80-90% compared to full document snapshots.
//
// Key types:
// - TransactionDelta: Minimal information needed to undo a command
// - BlockStructureOp: Operations for undoing block splits/merges
// - Transaction: Atomic unit of work that can be undone/redone

use super::types::{Command, EditorMode};
use crate::core::document::{Block, BlockId, PageKey};
use crate::core::text::TextBuffer;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext};
use std::collections::HashSet;

/// Delta representing the inverse operation needed to undo a command
///
/// Instead of storing full document snapshots, we store only the minimal
/// information needed to reverse a command. This reduces memory usage by 80-90%.
#[derive(Debug, Clone)]
pub enum TransactionDelta {
    /// Text editing operation (InsertText, DeleteBackward, DeleteForward, etc.)
    TextEdit {
        block_id: BlockId,
        /// Text content before the edit
        old_text: TextBuffer,
        /// Byte offset before the edit
        old_offset: usize,
    },
    /// Task status transition including the pre-edit fold state.
    TaskStatusEdit {
        block_id: BlockId,
        old_text: TextBuffer,
        old_collapsed: bool,
    },

    /// Block structure operation (SplitBlock, MergeWithPrevious)
    BlockStructure {
        /// Type of structural change
        operation: BlockStructureOp,
    },

    /// Tree operation (Indent, Outdent)
    TreeOperation {
        block_id: BlockId,
        /// Parent before the operation
        old_parent: Option<BlockId>,
        /// Index in old parent's children (if had parent)
        old_index_in_parent: Option<usize>,
        /// Index in page root blocks (if was root)
        old_index_in_roots: Option<usize>,
        /// Page key (needed for root block operations)
        page_key: PageKey,
    },

    /// Tree operation affecting multiple blocks (multi-block indent/outdent)
    TreeOperationMulti { entries: Vec<TreeOperationEntry> },

    /// Reorder a contiguous sibling group within the same container.
    ReorderGroup {
        block_ids: Vec<BlockId>,
        parent: Option<BlockId>,
        page_key: PageKey,
        old_index: usize,
    },

    /// Deleted blocks (subtree or multi-block delete) to restore on undo.
    DeleteBlocks { blocks: Vec<DeletedBlockEntry> },

    /// SplitBlock special case: Enter on an empty property block exits the
    /// property area by deleting that block and optionally creating a content block.
    SplitBlockPropertyExit {
        page_key: PageKey,
        deleted_property: DeletedBlockEntry,
        target_content_block_id: BlockId,
        created_content_block: Option<DeletedBlockEntry>,
    },

    /// Excerpt root clear: clears the root block's text and deletes its children,
    /// but keeps the root block itself alive (spec §10.2).
    ///
    /// Self-inverting via children existence heuristic:
    /// - Children absent → restore mode (undo): restore children + root text
    /// - Children present → clear mode (redo): delete children + clear root text
    ExcerptRootClear {
        root_block_id: BlockId,
        /// Root block text content before the clear operation.
        old_root_text: TextBuffer,
        /// Deleted children and their subtrees (root block excluded).
        children: Vec<DeletedBlockEntry>,
    },

    /// Numbering lines switched on or off (`spec/194-numbered-lists.md` §5).
    ///
    /// Self-inverting: applying it swaps the stored texts in, removes the
    /// frontmatter lines which exist and restores those which do not.
    ListNumbering {
        /// Text of each changed owner block before the command.
        texts: Vec<(BlockId, TextBuffer)>,
        /// Frontmatter lines the command added or removed.
        frontmatter: Vec<DeletedBlockEntry>,
    },

    /// Navigation or mode change (no document mutation, only cursor/mode change)
    CursorOnly,
}

fn remap_page_key(page_key: &mut PageKey, old_key: &PageKey, new_key: &PageKey) {
    if page_key == old_key {
        *page_key = new_key.clone();
    }
}

/// The block and the blocks it links to, whose links change with it.
fn linked_block_ids(block: &Block) -> impl Iterator<Item = BlockId> + '_ {
    std::iter::once(block.id)
        .chain(block.parent)
        .chain(block.children.iter().copied())
}

impl TransactionDelta {
    /// Every block which Undo or Redo of this step changes, moves, removes or
    /// restores, used to prune history (`spec/95-persistence.md` §10.2).
    // No wildcard arm: a new variant has to state which blocks it holds.
    pub(super) fn block_ids(&self) -> Vec<BlockId> {
        match self {
            TransactionDelta::TextEdit { block_id, .. }
            | TransactionDelta::TaskStatusEdit { block_id, .. } => vec![*block_id],
            TransactionDelta::BlockStructure { operation } => operation.block_ids(),
            TransactionDelta::TreeOperation {
                block_id,
                old_parent,
                ..
            } => std::iter::once(*block_id).chain(*old_parent).collect(),
            TransactionDelta::TreeOperationMulti { entries } => entries
                .iter()
                .flat_map(|entry| std::iter::once(entry.block_id).chain(entry.old_parent))
                .collect(),
            TransactionDelta::ReorderGroup {
                block_ids, parent, ..
            } => block_ids.iter().copied().chain(*parent).collect(),
            TransactionDelta::DeleteBlocks { blocks } => blocks
                .iter()
                .flat_map(DeletedBlockEntry::block_ids)
                .collect(),
            TransactionDelta::SplitBlockPropertyExit {
                deleted_property,
                created_content_block,
                ..
            } => std::iter::once(deleted_property)
                .chain(created_content_block)
                .flat_map(DeletedBlockEntry::block_ids)
                .collect(),
            TransactionDelta::ExcerptRootClear {
                root_block_id,
                children,
                ..
            } => std::iter::once(*root_block_id)
                .chain(children.iter().flat_map(DeletedBlockEntry::block_ids))
                .collect(),
            TransactionDelta::ListNumbering { texts, frontmatter } => texts
                .iter()
                .map(|(block_id, _)| *block_id)
                .chain(frontmatter.iter().flat_map(DeletedBlockEntry::block_ids))
                .collect(),
            TransactionDelta::CursorOnly => Vec::new(),
        }
    }

    // No wildcard arm: a new variant has to state which page keys it holds.
    fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        match self {
            TransactionDelta::TextEdit { .. }
            | TransactionDelta::TaskStatusEdit { .. }
            | TransactionDelta::CursorOnly => {}
            TransactionDelta::BlockStructure { operation } => {
                operation.remap_single_page_target(old_key, new_key);
            }
            TransactionDelta::TreeOperation { page_key, .. }
            | TransactionDelta::ReorderGroup { page_key, .. } => {
                remap_page_key(page_key, old_key, new_key);
            }
            TransactionDelta::TreeOperationMulti { entries } => {
                for entry in entries {
                    remap_page_key(&mut entry.page_key, old_key, new_key);
                }
            }
            TransactionDelta::DeleteBlocks { blocks: entries }
            | TransactionDelta::ExcerptRootClear {
                children: entries, ..
            }
            | TransactionDelta::ListNumbering {
                frontmatter: entries,
                ..
            } => {
                for entry in entries {
                    entry.remap_single_page_target(old_key, new_key);
                }
            }
            TransactionDelta::SplitBlockPropertyExit {
                page_key,
                deleted_property,
                created_content_block,
                ..
            } => {
                remap_page_key(page_key, old_key, new_key);
                deleted_property.remap_single_page_target(old_key, new_key);
                if let Some(entry) = created_content_block {
                    entry.remap_single_page_target(old_key, new_key);
                }
            }
        }
    }
}

/// Snapshot entry for multi-block tree operations.
#[derive(Debug, Clone)]
pub struct TreeOperationEntry {
    pub block_id: BlockId,
    pub old_parent: Option<BlockId>,
    pub old_index_in_parent: Option<usize>,
    pub old_index_in_roots: Option<usize>,
    pub page_key: PageKey,
}

/// Snapshot entry for deleted blocks.
#[derive(Debug, Clone)]
pub struct DeletedBlockEntry {
    pub block: crate::core::document::Block,
    pub parent: Option<BlockId>,
    pub index_in_parent: Option<usize>,
    pub page_key: Option<PageKey>,
    pub index_in_roots: Option<usize>,
    /// Number of roots that existed on the owning page before deletion
    /// (set only for root entries).
    pub total_roots_on_page: Option<usize>,
}

impl DeletedBlockEntry {
    fn block_ids(&self) -> impl Iterator<Item = BlockId> + '_ {
        linked_block_ids(&self.block).chain(self.parent)
    }

    fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        if let Some(page_key) = &mut self.page_key {
            remap_page_key(page_key, old_key, new_key);
        }
    }
}

/// Block structure operations for undo
#[derive(Debug, Clone)]
pub enum BlockStructureOp {
    /// Undo a SplitBlock: merge the two blocks back together
    UndoSplit {
        /// The original block that was split
        original_block_id: BlockId,
        /// Text that was in the original block before split
        original_text: TextBuffer,
        /// Byte offset where the split occurred (for cursor restoration)
        split_offset: usize,
        /// Block created by the split operation, when a structural split happened,
        /// as it was before the last Undo (or immediately after the split), so
        /// that Redo also restores its ID kind, block type and collapsed state.
        /// Explicitly recorded to avoid undo heuristics based on sibling traversal.
        created_block: Option<Block>,
        /// Text of original block immediately after split (forward redo data).
        split_text_in_original: TextBuffer,
        /// Parent of created block immediately after split.
        created_parent: Option<BlockId>,
        /// Index of created block in parent children immediately after split.
        created_index_in_parent: Option<usize>,
        /// Page key for created block when created as root.
        created_page_key: Option<PageKey>,
        /// Index in page roots for created block when created as root.
        created_index_in_roots: Option<usize>,
    },

    /// Undo a MergeWithPrevious: split the merged block back
    UndoMerge {
        /// The block that absorbed the previous block
        merged_block_id: BlockId,
        /// The block removed by the merge as it was before, so that Undo also
        /// restores its ID kind, block type and collapsed state. Its children
        /// moved to the merged block; their order is preserved here.
        deleted_block: Block,
        /// Text that was in the merged block before merge
        merged_text_before: String,
        /// Text that the merged block contains after merge.
        /// Used so redo can deterministically re-apply merge semantics.
        merged_text_after: String,
        /// Cursor offset in merged block before merge
        merged_offset_before: usize,
        /// Page where the blocks exist
        page_key: PageKey,
        /// Index in parent's children (if had parent)
        deleted_index_in_parent: Option<usize>,
    },
}

impl BlockStructureOp {
    // No wildcard arm: a new variant has to state which blocks it holds.
    fn block_ids(&self) -> Vec<BlockId> {
        match self {
            BlockStructureOp::UndoSplit {
                original_block_id,
                created_block,
                created_parent,
                ..
            } => std::iter::once(*original_block_id)
                .chain(*created_parent)
                .chain(created_block.iter().flat_map(linked_block_ids))
                .collect(),
            BlockStructureOp::UndoMerge {
                merged_block_id,
                deleted_block,
                ..
            } => std::iter::once(*merged_block_id)
                .chain(linked_block_ids(deleted_block))
                .collect(),
        }
    }

    // No wildcard arm: a new variant has to state which page keys it holds.
    fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        match self {
            BlockStructureOp::UndoSplit {
                created_page_key, ..
            } => {
                if let Some(page_key) = created_page_key {
                    remap_page_key(page_key, old_key, new_key);
                }
            }
            BlockStructureOp::UndoMerge { page_key, .. } => {
                remap_page_key(page_key, old_key, new_key);
            }
        }
    }
}

/// Transaction for undo/redo
///
/// Captures the minimal state changes from a command execution to enable undo/redo.
/// Each transaction represents an atomic unit of work that can be undone or redone.
///
/// Uses delta-based storage instead of full document clones to reduce memory usage by 80-90%.
#[derive(Debug, Clone)]
pub struct Transaction {
    /// The command that was executed
    pub command: Command,

    /// Delta representing the inverse operation needed to undo this command
    pub delta: TransactionDelta,

    /// Snapshot of editor mode before the command (tri-state mode)
    pub before_mode: EditorMode,

    /// Snapshot of journal-stream cursor context before the command.
    pub before_stream_cursor_context: StreamCursorContext,

    /// Snapshot of SinglePage occurrence context before the command.
    pub before_single_page_cursor_context: SinglePageCursorContext,

    /// Pages touched by this transaction at creation time.
    ///
    /// This is used to prune history safely after external reloads even when
    /// block IDs have changed and direct block lookups are no longer possible.
    pub touched_pages: HashSet<PageKey>,

    /// Timestamp when transaction was created (for coalescing)
    pub timestamp: std::time::Instant,

    /// When set, the transaction never coalesces with a neighbour, neither
    /// as the earlier nor as the later one. Used for the two undo steps of a
    /// typographic quote replacement (`spec/190-typographic-quotes.md` §4).
    pub coalescing_barrier: bool,
}

impl Transaction {
    /// Create a new transaction with a delta
    pub fn new(
        command: Command,
        delta: TransactionDelta,
        before_mode: EditorMode,
        before_stream_cursor_context: StreamCursorContext,
        before_single_page_cursor_context: SinglePageCursorContext,
    ) -> Self {
        Transaction {
            command,
            delta,
            before_mode,
            before_stream_cursor_context,
            before_single_page_cursor_context,
            touched_pages: HashSet::new(),
            timestamp: std::time::Instant::now(),
            coalescing_barrier: false,
        }
    }

    /// Replace `old_key` with `new_key` wherever Undo or Redo reads a page
    /// key. Keys inside `command` are not read and stay as they are.
    pub(crate) fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        if old_key == new_key {
            return;
        }

        self.delta.remap_single_page_target(old_key, new_key);
        if let EditorMode::Select {
            table_row_selection: Some(selection),
            ..
        } = &mut self.before_mode
            && let Some(page_key) = &mut selection.source_page_key
        {
            remap_page_key(page_key, old_key, new_key);
        }
        match &mut self.before_stream_cursor_context {
            StreamCursorContext::MainContent => {}
            StreamCursorContext::Backlinks { host_page_key } => {
                remap_page_key(host_page_key, old_key, new_key);
            }
        }
        if self.touched_pages.remove(old_key) {
            self.touched_pages.insert(new_key.clone());
        }
    }

    /// Drop the character selection Undo or Redo would restore in one of
    /// `blocks`, whose text changed without an undo step.
    pub(crate) fn clear_char_selection_in(&mut self, blocks: &HashSet<BlockId>) {
        if self
            .before_mode
            .cursor()
            .is_some_and(|cursor| blocks.contains(&cursor.block_id))
        {
            self.before_mode.clear_char_selection();
        }
    }

    /// Check if this transaction can be coalesced with another
    ///
    /// Coalescing rules (from spec):
    /// - Sequential InsertText MAY be coalesced (time window + same block)
    /// - Structural commands MUST NOT be coalesced
    /// - A transaction with `coalescing_barrier` is never coalesced
    pub fn can_coalesce_with(&self, other: &Transaction, time_window_ms: u64) -> bool {
        if self.coalescing_barrier || other.coalescing_barrier {
            return false;
        }

        // Check if both are InsertText commands
        let both_insert_text = matches!(self.command, Command::InsertText { .. })
            && matches!(other.command, Command::InsertText { .. });

        if !both_insert_text {
            return false;
        }

        // Check if they're in the same block (both must be in Edit mode)
        let self_block_id = match &self.before_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            _ => return false, // Can't coalesce if not in Edit mode
        };
        let other_block_id = match &other.before_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            _ => return false,
        };

        if self_block_id != other_block_id {
            return false;
        }

        // After Undo or Redo the cursor can be in another block than the text
        // the earlier step changes, or that step has no text to change.
        let text_target = |delta: &TransactionDelta| match delta {
            TransactionDelta::TextEdit { block_id, .. } => Some(*block_id),
            _ => None,
        };
        if text_target(&self.delta) != text_target(&other.delta) {
            return false;
        }

        // Check time window
        let elapsed = other.timestamp.duration_since(self.timestamp);
        elapsed.as_millis() <= time_window_ms as u128
    }
}
