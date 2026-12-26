//! A Block Excerpt follows its root block to another page
//! (`spec/96-file-reload.md` §3.3).

use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{PaneId, ViewTarget};

/// The cursor of the shown excerpt before its pages were replaced.
pub(crate) struct ExcerptCursor {
    pub(crate) root: BlockId,
    pub(crate) block: Option<BlockId>,
    /// Block which matches the content of `block`.
    pub(crate) mapped: Option<BlockId>,
    pub(crate) was_edit: bool,
    pub(crate) was_visual: bool,
}

fn page_of(document: &Document, block_id: BlockId) -> Option<PageKey> {
    document
        .find_page_of_block(&block_id)
        .map(|page| page.key.clone())
}

fn is_under(document: &Document, mut block_id: BlockId, root: BlockId) -> bool {
    while block_id != root {
        match document.get_block(&block_id).and_then(|block| block.parent) {
            Some(parent) => block_id = parent,
            None => return false,
        }
    }
    true
}

/// Give the excerpts of both panes the page their root block is on now, and
/// put the cursor of the shown one on its block, or on the root if the block
/// has left it. Call this after all pages of an event are loaded.
pub(crate) fn settle_excerpts(executor: &mut CommandExecutor, shown: Option<ExcerptCursor>) {
    let inactive = match executor.pane_state.active_pane() {
        PaneId::Primary => PaneId::Reference,
        PaneId::Reference => PaneId::Primary,
    };
    if let Some(mut pane) = executor.pane_state.pane(inactive).cloned()
        && let ViewTarget::BlockExcerpt {
            source_page,
            root_block_id,
        } = &mut pane.target
        && let Some(page) = page_of(&executor.document, *root_block_id)
        && *source_page != page
    {
        // An inactive pane holds no cursor, so only its page changes.
        *source_page = page;
        executor.pane_state.set_pane(inactive, pane);
    }

    // Without its root the excerpt is closed at the end of the tick.
    let root_page = match &executor.view_mode {
        ViewMode::BlockExcerpt { root_block_id, .. } => page_of(&executor.document, *root_block_id),
        _ => None,
    };
    let (
        Some(page),
        ViewMode::BlockExcerpt {
            source_page,
            root_block_id,
        },
    ) = (root_page, &mut executor.view_mode)
    else {
        return;
    };
    let root = *root_block_id;
    let moved = *source_page != page;
    *source_page = page;

    let Some((shown, previous)) =
        shown.and_then(|shown| shown.block.map(|previous| (shown, previous)))
    else {
        // The cursor is lost if the source page was replaced before the root's
        // new page was loaded.
        let focused = match executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select { selected_block, .. } => selected_block,
            EditorMode::Visual { anchor, .. } => Some(anchor.block_id),
        };
        if moved && !focused.is_some_and(|id| is_under(&executor.document, id, root)) {
            executor.set_editor_mode(EditorMode::Select {
                selected_block: Some(root),
                multi_block_selection: None,
                table_row_selection: None,
            });
        }
        return;
    };
    let under = |id: &BlockId| is_under(&executor.document, *id, shown.root);
    if shown.was_visual && under(&previous) {
        return;
    }
    let target = [Some(previous), shown.mapped]
        .into_iter()
        .flatten()
        .find(under)
        .unwrap_or(shown.root);
    executor.set_editor_mode(if shown.was_edit {
        EditorMode::Edit {
            cursor: Cursor::new(target, 0),
            char_selection: None,
        }
    } else {
        EditorMode::Select {
            selected_block: Some(target),
            multi_block_selection: None,
            table_row_selection: None,
        }
    });
    executor.leave_hidden_frontmatter();
    executor.ensure_visible_selection();
}
