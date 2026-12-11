// Tests for the Block Excerpt view (Initiative 144)
//
// Covers: open command, navigation boundaries, root-deletion protection,
//         command gating, transient state, acceptance criteria EX-01 through EX-15.

use super::super::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, ViewMode};
use crate::core::view_state::ViewTarget;
use crate::core::workspace_ui_state::RecentTarget;
use std::cell::RefCell;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Test helper
// ---------------------------------------------------------------------------

/// Build an executor with a two-level page:
///
///   page root
///     parent_block  (← excerpt root in most tests)
///       child_a
///       child_b
///         grandchild
///     sibling_block   (← OUTSIDE the excerpt)
///
/// Returns `(executor, page_key, parent_block, child_a, child_b, grandchild, sibling_block)`
fn build_excerpt_executor() -> (
    CommandExecutor,
    PageKey,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
) {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test-page");
    document.get_or_create_page("test-page".to_string());

    let parent_block = document.create_block_with_text("parent");
    let child_a = document.create_block_with_text("child a");
    let child_b = document.create_block_with_text("child b");
    let grandchild = document.create_block_with_text("grandchild");
    let sibling_block = document.create_block_with_text("sibling");

    document.add_root_block_to_page(&page_key, parent_block);
    document.add_root_block_to_page(&page_key, sibling_block);
    // Build the hierarchy by setting parents.
    document.set_parent(&child_a, Some(parent_block));
    document.set_parent(&child_b, Some(parent_block));
    document.set_parent(&grandchild, Some(child_b));

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(parent_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (
        executor,
        page_key,
        parent_block,
        child_a,
        child_b,
        grandchild,
        sibling_block,
    )
}

// ---------------------------------------------------------------------------
// Unit tests: ViewMode helpers
// ---------------------------------------------------------------------------

#[test]
fn view_mode_block_excerpt_constructor_and_predicate() {
    let page_key = PageKey::from_name("p");
    let block_id = crate::core::document::BlockId::new();
    let mode = ViewMode::block_excerpt(page_key.clone(), block_id);
    assert!(
        mode.is_block_excerpt(),
        "is_block_excerpt() should return true"
    );
    assert!(!ViewMode::single_page(page_key).is_block_excerpt());
}

#[test]
fn current_view_target_returns_block_excerpt_variant() {
    let (mut executor, page_key, parent_block, ..) = build_excerpt_executor();
    // Enter Select mode on parent_block, then open excerpt.
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    let target = executor.current_view_target();
    match &target {
        ViewTarget::BlockExcerpt {
            source_page,
            root_block_id,
        } => {
            assert_eq!(source_page, &page_key);
            assert_eq!(root_block_id, &parent_block);
        }
        other => panic!("expected ViewTarget::BlockExcerpt, got {other:?}"),
    }
}

#[test]
fn recent_target_from_view_target_returns_none_for_block_excerpt() {
    let page_key = PageKey::from_name("p");
    let block_id = crate::core::document::BlockId::new();
    let target = ViewTarget::BlockExcerpt {
        source_page: page_key,
        root_block_id: block_id,
    };
    assert!(
        RecentTarget::from_view_target(&target).is_none(),
        "BlockExcerpt must not be persisted as a recent target (spec §4.6)"
    );
}

// ---------------------------------------------------------------------------
// Integration: Opening the excerpt (EX-01, EX-02)
// ---------------------------------------------------------------------------

#[test]
fn open_block_excerpt_from_select_mode_enters_excerpt_view() {
    let (mut executor, _page_key, parent_block, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    let result = executor.execute(Command::OpenBlockExcerpt);

    assert!(
        result.success,
        "OpenBlockExcerpt should succeed from Select mode"
    );
    assert!(
        matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }),
        "view_mode should switch to BlockExcerpt"
    );
    assert!(
        executor.editor_mode().is_select_mode(),
        "expected Select mode after opening excerpt (spec §4.5)"
    );
    assert_eq!(
        executor.editor_mode().selected_block(),
        Some(parent_block),
        "root block should be selected after opening excerpt"
    );
}

#[test]
fn explicit_reference_open_from_block_excerpt_preserves_active_excerpt() {
    let (mut executor, page_key, parent_block, ..) = build_excerpt_executor();
    assert!(executor.execute(Command::EnterSelectionMode).success);
    assert!(executor.execute(Command::OpenBlockExcerpt).success);
    let active_target = executor.current_view_target();

    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );

    assert_eq!(executor.current_view_target(), active_target);
    let reference = executor.pane_state.reference().expect("reference pane");
    assert_eq!(reference.target, active_target);
    assert_eq!(
        reference.state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        }
    );
    assert_eq!(
        reference.target,
        ViewTarget::BlockExcerpt {
            source_page: page_key,
            root_block_id: parent_block,
        }
    );
}

#[test]
fn open_block_excerpt_from_edit_mode_uses_cursor_block() {
    let (mut executor, _page_key, parent_block, ..) = build_excerpt_executor();
    // Already in Edit mode at parent_block (cursor is there by default).
    let result = executor.execute(Command::OpenBlockExcerpt);

    assert!(result.success);
    assert!(
        matches!(executor.view_mode, ViewMode::BlockExcerpt { root_block_id, .. } if root_block_id == parent_block)
    );
}

#[test]
fn open_block_excerpt_fails_outside_single_page_view() {
    let (mut executor, ..) = build_excerpt_executor();
    // Simulate excerpt already open (open once first).
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));

    // Trying to open again in BlockExcerpt view should fail (EX-09).
    let result = executor.execute(Command::OpenBlockExcerpt);
    assert!(
        !result.success,
        "OpenBlockExcerpt should be unavailable in BlockExcerpt view (spec §3.3)"
    );
}

// ---------------------------------------------------------------------------
// Integration: JournalStream support (S1, spec §4.2 + §4.3)
// ---------------------------------------------------------------------------

#[test]
fn open_block_excerpt_from_journal_stream_main_content() {
    // Build a journal page with a block and switch to JournalStream mode.
    let mut document = Document::new();
    let page_key = PageKey::from_name("2026_04_27");
    document.get_or_create_page("2026_04_27".to_string());
    let block = document.create_block_with_text("journal entry");
    document.add_root_block_to_page(&page_key, block);

    let today = chrono::NaiveDate::from_ymd_opt(2026, 4, 27).unwrap();
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let mut executor = executor;
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: today,
        loaded_range: DateRange::single(today),
    };

    // Open excerpt from JournalStream (spec §4.2).
    executor.execute(Command::EnterSelectionMode);
    let result = executor.execute(Command::OpenBlockExcerpt);

    assert!(
        result.success,
        "OpenBlockExcerpt should succeed from JournalStream"
    );
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));
    // Source page should be the journal day page (resolved via find_page_of_block).
    if let ViewMode::BlockExcerpt {
        source_page,
        root_block_id,
        ..
    } = &executor.view_mode
    {
        assert_eq!(
            *source_page, page_key,
            "source page must be the journal day page"
        );
        assert_eq!(*root_block_id, block);
    }
    // Must be in Select mode (spec §4.5).
    assert!(executor.editor_mode().is_select_mode());
    assert_eq!(executor.editor_mode().selected_block(), Some(block));
}

#[test]
fn open_block_excerpt_from_journal_stream_backlink_block_resolves_owning_page() {
    // Create two pages: a journal page and a regular page.
    // The regular page has a block. In a real JournalStream, that block would
    // appear as a backlink. We simulate this by placing the cursor on the
    // regular page's block while the view is JournalStream.
    let mut document = Document::new();
    let _journal_key = PageKey::from_name("2026_04_27");
    document.get_or_create_page("2026_04_27".to_string());
    let regular_key = PageKey::from_name("project-plan");
    document.get_or_create_page("project-plan".to_string());
    let backlink_block = document.create_block_with_text("references journal");
    document.add_root_block_to_page(&regular_key, backlink_block);

    let today = chrono::NaiveDate::from_ymd_opt(2026, 4, 27).unwrap();
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(backlink_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: today,
        loaded_range: DateRange::single(today),
    };

    // Open excerpt from the backlink block.
    executor.execute(Command::EnterSelectionMode);
    let result = executor.execute(Command::OpenBlockExcerpt);

    assert!(
        result.success,
        "OpenBlockExcerpt should succeed on a backlink block"
    );
    // Source page must be the OWNING page (project-plan), not the journal day (spec §4.3, EX-14).
    if let ViewMode::BlockExcerpt { source_page, .. } = &executor.view_mode {
        assert_eq!(
            *source_page, regular_key,
            "source page must be the block's owning page, not the journal day"
        );
    } else {
        panic!("expected BlockExcerpt view mode");
    }
}

// ---------------------------------------------------------------------------
// Integration: Navigation boundary enforcement (BEV-7)
// ---------------------------------------------------------------------------

#[test]
fn move_up_from_root_is_no_op_in_excerpt_view() {
    let (mut executor, _page_key, _parent_block, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    // Enter Edit mode on root block so we can test MoveUp.
    executor.execute(Command::EnterEditFromSelection);

    let before = executor.editor_mode().cursor().map(|c| c.block_id);
    executor.execute(Command::MoveUp);
    let after = executor.editor_mode().cursor().map(|c| c.block_id);
    assert_eq!(
        before, after,
        "MoveUp from root block should not escape excerpt (spec §7.1)"
    );
}

#[test]
fn navigate_down_stays_within_excerpt_subtree() {
    let (mut executor, _page_key, _parent_block, child_a, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    // Enter Edit mode and move down from root.
    executor.execute(Command::EnterEditFromSelection);

    executor.execute(Command::MoveDown);
    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit")
    };
    assert_eq!(
        cursor.block_id, child_a,
        "MoveDown should go to child_a within excerpt"
    );
}

// ---------------------------------------------------------------------------
// Integration: SplitBlock boundary enforcement (BEV-13, EX-16)
// ---------------------------------------------------------------------------

fn build_excerpt_root_without_children() -> (
    CommandExecutor,
    PageKey,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
) {
    let mut document = Document::new();
    let page_key = PageKey::from_name("split-page");
    document.get_or_create_page("split-page".to_string());

    let root = document.create_block_with_text("root block");
    let outside_sibling = document.create_block_with_text("outside sibling");
    document.add_root_block_to_page(&page_key, root);
    document.add_root_block_to_page(&page_key, outside_sibling);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(root, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, page_key, root, outside_sibling)
}

#[test]
fn split_block_at_excerpt_root_end_creates_child_not_root_sibling() {
    let (mut executor, page_key, root, outside_sibling) = build_excerpt_root_without_children();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(root, "root block".len()),
        char_selection: None,
    };

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let root_block = executor.document.get_block(&root).unwrap();
    assert_eq!(
        root_block.children.len(),
        1,
        "Enter at excerpt root end should create a child"
    );
    let new_child = root_block.children[0];
    let child = executor.document.get_block(&new_child).unwrap();
    assert_eq!(child.parent, Some(root));

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks,
        vec![root, outside_sibling],
        "SplitBlock must not add a sibling root while in excerpt mode"
    );

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit mode");
    };
    assert_eq!(cursor.block_id, new_child);
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn split_block_at_excerpt_root_start_is_no_op() {
    let (mut executor, page_key, root, outside_sibling) = build_excerpt_root_without_children();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(root, 0),
        char_selection: None,
    };
    let before_block_count = executor.document.blocks().count();

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    assert_eq!(executor.document.blocks().count(), before_block_count);
    let root_block = executor.document.get_block(&root).unwrap();
    assert_eq!(root_block.text.to_string(), "root block");
    assert!(root_block.children.is_empty());
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![root, outside_sibling]);
}

#[test]
fn split_block_in_excerpt_root_middle_is_no_op() {
    let (mut executor, page_key, root, outside_sibling) = build_excerpt_root_without_children();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(root, 4),
        char_selection: None,
    };
    let before_block_count = executor.document.blocks().count();

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    assert_eq!(executor.document.blocks().count(), before_block_count);
    let root_block = executor.document.get_block(&root).unwrap();
    assert_eq!(root_block.text.to_string(), "root block");
    assert!(root_block.children.is_empty());
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![root, outside_sibling]);
}

#[test]
fn split_block_on_empty_direct_excerpt_child_does_not_outdent_outside_root() {
    let (mut executor, page_key, root, outside_sibling) = build_excerpt_root_without_children();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(root, "root block".len()),
        char_selection: None,
    };
    assert!(executor.execute(Command::SplitBlock).success);

    let child = executor.document.get_block(&root).unwrap().children[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(child, 0),
        char_selection: None,
    };

    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    let child_block = executor.document.get_block(&child).unwrap();
    assert_eq!(
        child_block.parent,
        Some(root),
        "empty direct child must stay inside the excerpt root"
    );
    let root_block = executor.document.get_block(&root).unwrap();
    assert_eq!(root_block.children, vec![child]);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(
        page.root_blocks,
        vec![root, outside_sibling],
        "empty child Enter must not create or move to a root sibling"
    );
}

// ---------------------------------------------------------------------------
// Integration: Root block deletion protection (BEV-9, spec §10.2)
// ---------------------------------------------------------------------------

#[test]
fn delete_selection_subtree_on_root_clears_content_keeps_block() {
    let (mut executor, _page_key, parent_block, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    // Select the root block and delete it.
    executor.execute(Command::EnterSelectionMode);
    let result = executor.execute(Command::DeleteSelectionSubtree);

    assert!(result.success);
    // The root block must still exist.
    let block = executor.document.get_block(&parent_block);
    assert!(
        block.is_some(),
        "root block must still exist after self-deletion (spec §10.2)"
    );
    // Children should be gone.
    let block = block.unwrap();
    assert!(
        block.children.is_empty(),
        "root block children should be cleared"
    );
    // Text should be empty.
    assert_eq!(
        block.text.len_bytes(),
        0,
        "root block text should be cleared"
    );
    // Still in BlockExcerpt view.
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));
}

// ---------------------------------------------------------------------------
// Integration: Undo after excerpt-root self-deletion (B1 fix)
// ---------------------------------------------------------------------------

#[test]
fn undo_after_excerpt_root_self_deletion_restores_text_and_children() {
    let (mut executor, _page_key, parent_block, child_a, child_b, grandchild, ..) =
        build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    // Self-delete the root block (clears text + deletes children).
    executor.execute(Command::EnterSelectionMode);
    let result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(result.success);

    // Verify children are gone and text is cleared.
    let block = executor.document.get_block(&parent_block).unwrap();
    assert!(block.children.is_empty());
    assert_eq!(block.text.len_bytes(), 0);

    // Undo: root block must still exist, text and children must be restored.
    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let block = executor
        .document
        .get_block(&parent_block)
        .expect("root block must survive undo");
    assert_eq!(
        block.text.to_string(),
        "parent",
        "root text must be restored after undo"
    );
    assert!(
        block.children.contains(&child_a),
        "child_a must be restored"
    );
    assert!(
        block.children.contains(&child_b),
        "child_b must be restored"
    );
    // Grandchild should be restored under child_b.
    let cb = executor.document.get_block(&child_b).unwrap();
    assert!(
        cb.children.contains(&grandchild),
        "grandchild must be restored under child_b"
    );
}

#[test]
fn redo_after_undo_of_excerpt_root_self_deletion_clears_again() {
    let (mut executor, _page_key, parent_block, child_a, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    // Self-delete, then undo.
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::DeleteSelectionSubtree);
    executor.execute(Command::Undo);

    // Verify children are restored.
    let block = executor.document.get_block(&parent_block).unwrap();
    assert!(block.children.contains(&child_a));
    assert_eq!(block.text.to_string(), "parent");

    // Redo: children gone again, text cleared.
    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);

    let block = executor
        .document
        .get_block(&parent_block)
        .expect("root block must survive redo");
    assert!(
        block.children.is_empty(),
        "children must be deleted on redo"
    );
    assert_eq!(
        block.text.len_bytes(),
        0,
        "root text must be cleared on redo"
    );
}

// ---------------------------------------------------------------------------
// Integration: Command gating (BEV-10)
// ---------------------------------------------------------------------------

#[test]
fn outdent_on_root_child_escaping_root_is_no_op() {
    let (mut executor, _page_key, parent_block, child_a, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    // Enter Edit mode, then move cursor to child_a (direct child of root).
    executor.execute(Command::EnterEditFromSelection);
    executor.execute(Command::MoveDown);

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!()
    };
    assert_eq!(cursor.block_id, child_a);

    // Outdenting child_a would make it a sibling of parent_block — should be no-op.
    executor.execute(Command::Outdent);
    // Verify child_a is still a child of parent_block.
    let child = executor.document.get_block(&child_a).unwrap();
    assert_eq!(
        child.parent,
        Some(parent_block),
        "child_a must remain under root (BEV-10)"
    );
}

#[test]
fn outdent_on_root_block_itself_is_no_op() {
    let (mut executor, _page_key, parent_block, ..) = build_excerpt_executor();

    // The parent_block is nested in the source page (it has a parent = None since it's
    // a root block in the page, but let's nest it to make the test meaningful).
    // Create a wrapper block and make parent_block a child of it.
    let wrapper = executor.document.create_block_with_text("wrapper");
    let page_key = PageKey::from_name("test-page");
    executor.document.add_root_block_to_page(&page_key, wrapper);
    // Move parent_block under wrapper
    if let Some(page) = executor.document.get_page_mut(&page_key) {
        page.root_blocks.retain(|id| id != &parent_block);
    }
    executor.document.set_parent(&parent_block, Some(wrapper));

    // Enter excerpt on parent_block
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(parent_block, 0),
        char_selection: None,
    };
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    // Outdenting root block would move it out of wrapper — should be no-op.
    executor.execute(Command::Outdent);
    let block = executor.document.get_block(&parent_block).unwrap();
    assert_eq!(
        block.parent,
        Some(wrapper),
        "excerpt root must not be outdented (B2 fix)"
    );
}

#[test]
fn goto_page_property_is_no_op_in_excerpt_view() {
    let (mut executor, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);

    let result = executor.execute(Command::GoToPageProperty);
    // Should succeed silently (no-op).
    assert!(
        result.success,
        "GoToPageProperty should be a silent no-op in excerpt view (BEV-10)"
    );
    // Must still be in BlockExcerpt view.
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));
}

// ---------------------------------------------------------------------------
// Integration: Navigate back returns to source (EX-08)
// ---------------------------------------------------------------------------

#[test]
fn navigate_back_returns_to_source_single_page() {
    let (mut executor, page_key, ..) = build_excerpt_executor();
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));

    executor.execute(Command::NavigateBack);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(page_key),
        "NavigateBack should restore SinglePage source view (EX-08)"
    );
}

// ---------------------------------------------------------------------------
// Integration: Excerpt view remains open after self-deletion (spec §10.2)
// ---------------------------------------------------------------------------

#[test]
fn excerpt_view_remains_open_and_focused_after_self_deletion() {
    let (mut executor, _page_key, parent_block, ..) = build_excerpt_executor();

    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::DeleteSelectionSubtree);

    // Must still be in BlockExcerpt view (not navigated away).
    assert!(
        matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }),
        "excerpt view must stay open after self-deletion (spec §10.2)"
    );
    // Cursor must be on the (now empty) root block in Edit mode.
    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected Edit mode after self-deletion");
    };
    assert_eq!(
        cursor.block_id, parent_block,
        "cursor must be on root block"
    );
}

// ---------------------------------------------------------------------------
// Integration: External deletion of excerpt root (BEV-9, spec §10.2)
// ---------------------------------------------------------------------------

#[test]
fn check_excerpt_root_validity_closes_excerpt_when_root_deleted() {
    let (mut executor, page_key, parent_block, ..) = build_excerpt_executor();

    // Open excerpt on parent_block.
    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));

    // Simulate external deletion: remove the root block from the document directly.
    executor.document.remove_block(&parent_block);

    // check_excerpt_root_validity should detect the missing root and close the excerpt.
    let closed = executor.check_excerpt_root_validity();
    assert!(closed, "should detect missing root and close excerpt");

    // Excerpt should have navigated back to SinglePage (via navigation history).
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(page_key),
        "should navigate back to source page after root deletion"
    );

    // Warning alert should be set.
    let alert = executor.status_alert().expect("warning should be set");
    assert_eq!(
        alert.level,
        crate::core::commands::StatusAlertLevel::Warning
    );
    assert!(!alert.message.is_empty());
}

#[test]
fn check_excerpt_root_validity_is_noop_when_root_exists() {
    let (mut executor, _page_key, _parent_block, ..) = build_excerpt_executor();

    executor.execute(Command::EnterSelectionMode);
    executor.execute(Command::OpenBlockExcerpt);
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));

    // Root still exists — should be a no-op.
    let closed = executor.check_excerpt_root_validity();
    assert!(!closed, "should not close when root exists");
    assert!(matches!(executor.view_mode, ViewMode::BlockExcerpt { .. }));
    assert!(executor.status_alert().is_none());
}

#[test]
fn check_excerpt_root_validity_falls_back_to_source_page_without_history() {
    // Build a minimal executor without navigation history.
    let mut document = Document::new();
    let page_key = PageKey::from_name("test-page");
    document.get_or_create_page("test-page".to_string());
    let block_a = document.create_block_with_text("block a");
    document.add_root_block_to_page(&page_key, block_a);
    let block_b = document.create_block_with_text("block b");
    document.add_root_block_to_page(&page_key, block_b);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_a, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Directly set BlockExcerpt view without pushing navigation history.
    executor.view_mode = ViewMode::block_excerpt(page_key.clone(), block_a);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: None,
        table_row_selection: None,
    };

    // Delete the root block externally.
    executor.document.remove_block(&block_a);

    let closed = executor.check_excerpt_root_validity();
    assert!(closed);

    // No history → falls back to source page.
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(page_key),
        "should fall back to source page when no history"
    );
    assert!(executor.status_alert().is_some());
}
