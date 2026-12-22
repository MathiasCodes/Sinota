//! Child subtrees of task cockpit rows (`spec/180-task-cockpit.md` §3.5).
//!
//! Below its text every cockpit task shows the descendants of its source
//! block, depth-first in document order, through the ordinary block renderer.
//! The subtree is presentation-only: its rows carry the child blocks'
//! identities for text mapping, but are flagged as child rows of their task
//! (`TaskTableColumns::child_of`), have blank table cells, and are never
//! selectable. A collapsed block shows no descendants.

use crate::core::document::BlockId;
use crate::ui::renderer::helpers::calculate_indent_and_bullet;
use crate::ui::renderer::types::{TaskTableColumns, VisualRow};

use super::ViewportRenderer;
use super::cockpit_table::COCKPIT_TASK_DEPTH;

/// Painted prefix of a block in the Task column: indentation and bullet on
/// its first row, blanks of the same width on its continuation rows.
pub(super) struct CockpitPrefix {
    pub(super) first: String,
    pub(super) continuation: String,
    pub(super) width: usize,
}

impl<'a> ViewportRenderer<'a> {
    /// Prefix of `block_id` at `relative_depth` levels inside the Task column:
    /// the configured bullet for its collapse state, as on ordinary pages.
    pub(super) fn cockpit_column_prefix(
        &self,
        block_id: &BlockId,
        relative_depth: usize,
    ) -> CockpitPrefix {
        let collapsed = self
            .document
            .get_block(block_id)
            .is_some_and(|block| block.collapsed);
        let bullet = if collapsed {
            self.config.collapsed_bullet.as_str()
        } else {
            self.config.standard_bullet.as_str()
        };
        let (indent, bullet, width) =
            calculate_indent_and_bullet(relative_depth, 0, bullet, self.config);
        CockpitPrefix {
            first: format!("{indent}{bullet}"),
            continuation: " ".repeat(width),
            width,
        }
    }

    /// Rows of the child subtree of `task`, below its text. `blank` supplies
    /// the empty cells and the Task column width of the row layout.
    pub(super) fn cockpit_child_rows(
        &mut self,
        task: &BlockId,
        blank: &TaskTableColumns,
    ) -> Vec<VisualRow> {
        let mut rows = Vec::new();
        let Some(block) = self.document.get_block(task) else {
            return rows;
        };
        if block.collapsed {
            return rows;
        }
        let children = block.children.clone();
        for child in &children {
            self.push_cockpit_subtree_rows(child, 1, task, blank, &mut rows);
        }
        rows
    }

    fn push_cockpit_subtree_rows(
        &mut self,
        block_id: &BlockId,
        relative_depth: usize,
        task: &BlockId,
        blank: &TaskTableColumns,
        rows: &mut Vec<VisualRow>,
    ) {
        let Some(block) = self.document.get_block(block_id) else {
            return;
        };
        let collapsed = block.collapsed;
        let children = block.children.clone();
        let prefix = self.cockpit_column_prefix(block_id, relative_depth);

        // The ordinary renderer sees the block at depth zero; its wrap width
        // already excludes the painted prefix.
        let wrap_width = self.wrap_width;
        let depth_offset = self.depth_offset;
        self.depth_offset = 0;
        let raw_depth = self.calculate_depth(*block_id);
        self.depth_offset = raw_depth;
        self.wrap_width = blank.task_width.saturating_sub(prefix.width).max(1);
        self.keep_first_row = true;
        self.plain_callouts = true;
        let block_rows = self.render_single_block(block_id);
        self.plain_callouts = false;
        self.keep_first_row = false;
        self.wrap_width = wrap_width;
        self.depth_offset = depth_offset;

        for (index, mut row) in block_rows.into_iter().enumerate() {
            let mut columns = blank.clone();
            columns.prefix = if index == 0 {
                prefix.first.clone()
            } else {
                prefix.continuation.clone()
            };
            columns.child_of = Some(*task);
            row.depth = COCKPIT_TASK_DEPTH;
            row.selected = false;
            row.task_table = Some(Box::new(columns));
            rows.push(row);
        }

        if !collapsed {
            for child in &children {
                self.push_cockpit_subtree_rows(child, relative_depth + 1, task, blank, rows);
            }
        }
    }
}
