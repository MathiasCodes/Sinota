mod block_mutation;
mod block_navigation;
mod char_selection;
mod mode;
mod multi_block;
pub(in crate::core::commands) mod table_rows;
mod view_visibility;

use std::collections::HashSet;

use crate::core::commands::{EditorMode, InvalidationSet};
use crate::core::document::BlockId;

/// Invalidate only rows whose selection presentation changed.
fn selection_state_invalidations(before: &EditorMode, after: &EditorMode) -> InvalidationSet {
    fn rendered_blocks(mode: &EditorMode) -> Vec<BlockId> {
        match mode {
            EditorMode::Edit { cursor, .. } => vec![cursor.block_id],
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                ..
            } => {
                let mut blocks = Vec::new();
                if let Some(block_id) = selected_block {
                    blocks.push(*block_id);
                }
                if let Some(selection) = multi_block_selection {
                    blocks.extend(selection.selected_block_ids.iter().copied());
                }
                blocks
            }
            EditorMode::Visual { .. } => Vec::new(),
        }
    }

    let mut invalidations = InvalidationSet::new();
    let mut blocks = rendered_blocks(before);
    blocks.extend(rendered_blocks(after));
    let mut seen = HashSet::new();
    for block_id in blocks {
        if seen.insert(block_id) {
            invalidations.add_block(block_id);
        }
    }
    invalidations
}
