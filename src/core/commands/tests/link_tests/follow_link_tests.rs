// Link navigation command tests (LINK-5, LINK-6, LINK-7)

use super::*;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::cursor::Cursor;
use crate::core::document::{Document, Page, PageKey, PageOrigin};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn test_follow_link_page_link() {
    // LINK-5: Follow page link navigates to page
    let mut document = Document::new();

    // Create source page with a page link
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Target Page]] for details");

    // Create executor with cursor inside link (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    let target_key = PageKey::from_name("Target Page");
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    // Target page should exist
    assert!(executor.document.get_page(&target_key).is_some());

    // Missing-page materialization opens the new page unselected.
    let target_page = executor.document.get_page(&target_key).unwrap();
    assert!(!target_page.root_blocks.is_empty());
    assert!(matches!(
        executor.editor_mode,
        crate::core::commands::EditorMode::Select {
            selected_block: None,
            ..
        }
    ));

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn follow_link_in_reference_pane_keeps_active_page_and_history_for_page_and_block_links() {
    let mut document = Document::new();
    let source_key = PageKey::from_name("Source");
    let target_key = PageKey::from_name("Target");
    let block_target_key = PageKey::from_name("Block Target");
    document.get_or_create_page("Source".to_string());
    document.get_or_create_page("Target".to_string());
    document.get_or_create_page("Block Target".to_string());
    let source_block = document.create_block();
    let block_target = document.create_block();
    document.add_root_block_to_page(&source_key, source_block);
    document.add_root_block_to_page(&block_target_key, block_target);
    document
        .get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, &format!("[[Target]] (({}))", block_target));

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source_block, 3),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key.clone());
    let active_history = executor.navigation_history.clone();

    assert!(executor.execute(Command::FollowLinkInReferencePane).success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(source_key.clone())
    );
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        crate::core::view_state::ViewTarget::SinglePage(target_key)
    );

    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: Cursor::new(source_block, 14),
        char_selection: None,
    });
    assert!(executor.execute(Command::FollowLinkInReferencePane).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_key));
    assert_eq!(executor.navigation_history, active_history);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::SinglePage(block_target_key)
    );
    assert!(reference.navigation_history.can_go_back());
}

#[test]
fn test_follow_link_creates_missing_page_in_same_mount_as_source_page() {
    let mut document = Document::new();

    let source_page = Page::new_mounted(
        "Logseq".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("notes/Logseq.md"),
    );
    let source_key = source_page.key.clone();
    document.insert_page(source_page);

    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "See [[Obsidian]]");

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);

    let target_key = PageKey::from_name("Obsidian");
    let target_page = executor
        .document
        .get_page(&target_key)
        .expect("target page should be created");
    assert!(matches!(
        &target_page.origin,
        PageOrigin::Mounted {
            mount_alias,
            relative_path
        } if mount_alias == "kb" && relative_path == std::path::Path::new("Obsidian.md")
    ));
}

#[test]
fn test_follow_link_from_mounted_page_opens_existing_local_target_without_recreating() {
    let mut document = Document::new();

    let source_page = Page::new_mounted(
        "Logseq".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("notes/Logseq.md"),
    );
    let source_key = source_page.key.clone();
    document.insert_page(source_page);

    document.get_or_create_page("Obsidian".to_string());
    let target_key = PageKey::from_name("Obsidian");
    let target_origin_before = document
        .get_page(&target_key)
        .expect("local target should exist")
        .origin
        .clone();

    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "See [[Obsidian]]");

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);

    let target_page = executor
        .document
        .get_page(&target_key)
        .expect("target page should still exist");
    assert!(matches!(target_origin_before, PageOrigin::LocalNormal));
    assert!(matches!(target_page.origin, PageOrigin::LocalNormal));
}

#[test]
fn test_follow_link_from_mounted_page_opens_existing_mounted_target_without_recreating() {
    let mut document = Document::new();

    let source_page = Page::new_mounted(
        "Logseq".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("notes/Logseq.md"),
    );
    let source_key = source_page.key.clone();
    document.insert_page(source_page);

    let existing_target = Page::new_mounted(
        "Obsidian".to_string(),
        "team".to_string(),
        std::path::PathBuf::from("wiki/Obsidian.md"),
    );
    let target_key = existing_target.key.clone();
    document.insert_page(existing_target);

    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "See [[Obsidian]]");

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);

    let target_page = executor
        .document
        .get_page(&target_key)
        .expect("target page should still exist");
    assert!(matches!(
        &target_page.origin,
        PageOrigin::Mounted { mount_alias, .. } if mount_alias == "team"
    ));
}

#[test]
fn test_follow_link_page_link_in_table_cell() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    let table_text = "| Name | Link |\n| --- | --- |\n| Core | [[Target Page]] |";
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, table_text);

    let cursor_offset = table_text
        .find("Target Page")
        .expect("table cell link exists")
        + 2;
    let cursor = Cursor::new(block_id, cursor_offset);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);

    let target_key = PageKey::from_name("Target Page");
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn test_follow_link_no_link_under_cursor() {
    // LINK-5: No link under cursor does nothing
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text without link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "This is plain text");

    // Cursor at offset 5 (not in any link)
    let cursor = Cursor::new(block_id, 5);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed but do nothing
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Cursor should not move
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 5);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_link_fails_in_select_mode() {
    // LINK-5: ordinary Select mode remains unavailable.
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    assert!(!result.success);
}

fn selected_backlink_executor() -> (CommandExecutor, PageKey, PageKey) {
    let mut document = Document::new();

    let target_page_key = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("target");
    document.add_root_block_to_page(&target_page_key, target_block);

    let link_target_page_key = PageKey::from_name("Linked");
    document.get_or_create_page("Linked".to_string());
    let linked_block = document.create_block_with_text("linked");
    document.add_root_block_to_page(&link_target_page_key, linked_block);

    let source_page_key = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source_block = document.create_block_with_text("[[Linked]] then [[Target]]");
    document.add_root_block_to_page(&source_page_key, source_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    let host_date = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: crate::core::view_mode::DateRange::new(host_date, host_date),
    };
    executor.set_stream_cursor_context(crate::core::view_mode::StreamCursorContext::Backlinks {
        host_page_key: target_page_key.clone(),
    });
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert_eq!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&PageKey::from_name("Target")),
        vec![source_block]
    );

    (executor, link_target_page_key, target_page_key)
}

#[test]
fn pck18c_follow_link_is_unavailable_on_selected_backlink_row() {
    let (mut executor, _, _) = selected_backlink_executor();
    let target_before = executor.current_view_target();
    let mode_before = executor.editor_mode();

    assert!(!executor.execute(Command::FollowLink).success);
    assert_eq!(executor.current_view_target(), target_before);
    assert_eq!(executor.editor_mode(), mode_before);
}

#[test]
fn pck18c_open_first_link_and_open_link_at_index_still_work_on_selected_backlink_row() {
    let (mut executor, linked_page_key, _) = selected_backlink_executor();
    assert!(executor.execute(Command::OpenFirstLink).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(linked_page_key));

    let (mut executor, _, target_page_key) = selected_backlink_executor();
    assert!(
        executor
            .execute(Command::OpenLinkAtIndex { index: 1 })
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));
}

#[test]
fn pck10_legacy_select_follow_link_in_reference_pane_remains_unavailable() {
    let page_key = PageKey::from_name("Target");
    let mut document = Document::new();
    document.get_or_create_page("Target".to_string());
    let block = document.create_block_with_text("[[Missing]]");
    document.add_root_block_to_page(&page_key, block);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.sync_active_pane_from_runtime();
    let target_before = executor.current_view_target();
    let mode_before = executor.editor_mode();
    let panes_before = executor.pane_state.clone();
    let history_before = executor.navigation_history.clone();

    let result = executor.execute(Command::FollowLinkInReferencePane);

    assert!(!result.success);
    assert_eq!(executor.current_view_target(), target_before);
    assert_eq!(executor.editor_mode(), mode_before);
    assert_eq!(executor.pane_state, panes_before);
    assert_eq!(executor.navigation_history, history_before);
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Missing"))
            .is_none()
    );
}

#[test]
fn pck10_legacy_selected_backlink_source_reference_route_remains_separate() {
    let target_key = PageKey::from_name("Target");
    let mut document = Document::new();
    document.get_or_create_page("Target".to_string());
    let target = document.create_block_with_text("target");
    document.add_root_block_to_page(&target_key, target);
    let source_key = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source = document.create_block_with_text("[[Target]]");
    document.add_root_block_to_page(&source_key, source);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(target_key);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let active_before = executor.current_view_target();

    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );

    assert_eq!(executor.current_view_target(), active_before);
    let reference = executor.pane_state.reference().expect("reference pane");
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::SinglePage(source_key)
    );
    assert_eq!(reference.state.source_reveal_block, Some(source));
    assert_eq!(reference.state.editor_mode.selected_block(), None);
}

#[test]
fn test_follow_link_in_select_mode_on_single_page_self_link_normal_row_does_not_use_backlink_exception()
 {
    let mut document = Document::new();

    let self_page_key = PageKey::from_name("Self");
    document.get_or_create_page("Self".to_string());
    let self_block = document.create_block_with_text("[[Self]] then [[Linked]]");
    document.add_root_block_to_page(&self_page_key, self_block);

    let linked_page_key = PageKey::from_name("Linked");
    document.get_or_create_page("Linked".to_string());
    let linked_block = document.create_block_with_text("linked");
    document.add_root_block_to_page(&linked_page_key, linked_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(self_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(self_page_key.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(self_block),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert_eq!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&self_page_key),
        vec![self_block]
    );

    let result = executor.execute(Command::FollowLink);
    assert!(!result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(self_page_key));
    match executor.editor_mode() {
        EditorMode::Select { selected_block, .. } => {
            assert_eq!(selected_block, Some(self_block));
        }
        _ => panic!("expected Select mode"),
    }
}

#[test]
fn test_follow_link_edit_mode_behavior_unchanged() {
    // LINK-5 / N6: Journal page link opens as SinglePage (not Stream)
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("notes");
    document.get_or_create_page("notes".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with journal page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[2026_01_15]] for meeting notes");

    // Cursor inside link (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should open as SinglePage, NOT JournalStream
    let journal_key = PageKey::from_name("2026_01_15");
    assert_eq!(executor.view_mode, ViewMode::single_page(journal_key));
}

#[test]
fn test_follow_link_page_alias_resolves_target_page() {
    let mut document = Document::new();

    // Target page with alias
    let target_key = PageKey::from_name("Project Alpha");
    document.get_or_create_page("Project Alpha".to_string());
    document.add_property_block(&target_key, "alias:: Alpha");
    let target_block = document.create_block();
    document.add_root_block_to_page(&target_key, target_block);

    // Source page with alias link
    let source_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "See [[Alpha]]");

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn test_follow_link_block_reference() {
    // LINK-6: Follow block reference navigates to containing page
    let mut document = Document::new();

    // Create target page with a block
    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    // Set target block text
    let target_block = document.get_block_mut(&target_block_id).unwrap();
    target_block.insert_text(0, "This is the target block");

    // Create source page with a block reference
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    // Set source block text with block reference
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("See (({}))", target_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Create executor with cursor inside block reference (offset 8)
    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    // Cursor should be at target block (offset 0)
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, target_block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Should be in Edit mode"),
    }

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn test_follow_link_block_reference_target_switch_pushes_navigation_history_for_navigate_back() {
    let mut document = Document::new();

    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    source_block.insert_text(0, &format!("See (({}))", target_block_id));

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    let follow_result = executor.execute(Command::FollowLink);
    assert!(follow_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    let back_result = executor.execute(Command::NavigateBack);
    assert!(back_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page_key));
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, source_block_id);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_link_block_reference_same_page_does_not_push_navigation_history() {
    let mut document = Document::new();

    let page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());

    let target_block_id = document.create_block();
    document.add_root_block_to_page(&page_key, target_block_id);

    let source_block_id = document.create_block();
    document.add_root_block_to_page(&page_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, &format!("See (({}))", target_block_id));

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    let follow_result = executor.execute(Command::FollowLink);
    assert!(follow_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    let back_result = executor.execute(Command::NavigateBack);
    assert!(
        !back_result.success,
        "same-page FollowLink should not push navigation history"
    );
}

#[test]
fn test_follow_link_block_reference_not_found() {
    // LINK-6: Block reference to non-existent block does nothing
    use crate::core::document::BlockId;

    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Create a fake block ID that doesn't exist
    let fake_block_id = BlockId::new();

    // Set block text with invalid block reference
    let block = document.get_block_mut(&block_id).unwrap();
    let block_ref_text = format!("See (({}))", fake_block_id);
    block.insert_text(0, &block_ref_text);

    // Cursor inside block reference (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed but do nothing
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Cursor should not move
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 8);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_link_block_reference_nested_block() {
    // LINK-6: Follow block reference to nested block navigates to containing page
    let mut document = Document::new();

    // Create target page with nested blocks
    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let root_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, root_block_id);

    // Create nested child block
    let child_block_id = document.create_block();
    document.set_parent(&child_block_id, Some(root_block_id));

    // Set child block text
    let child_block = document.get_block_mut(&child_block_id).unwrap();
    child_block.insert_text(0, "Nested target block");

    // Create source page with block reference to nested block
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    // Set source block text with block reference to child
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("See (({}))", child_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Create executor with cursor inside block reference
    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page (containing the nested block)
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    // Cursor should be at child block (offset 0)
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, child_block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_link_http_link() {
    // LINK-7: Follow HTTP link does not navigate in Sinota
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with HTTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check https://example.com for info");

    // Cursor inside HTTP link (offset 10)
    let cursor = Cursor::new(block_id, 10);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed (even if browser open fails)
    assert!(result.success);

    // Should stay on same page (no navigation in Sinota)
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Cursor should not move
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 10);
        }
        _ => panic!("Should be in Edit mode"),
    }

    // Undo/redo stacks should NOT be cleared (no navigation)
    // Note: We can't easily test if browser actually opened without mocking
}

#[test]
fn test_follow_link_https_link() {
    // LINK-7: HTTPS links also work
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with HTTPS link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Visit https://rust-lang.org today");

    // Cursor inside HTTPS link (offset 10)
    let cursor = Cursor::new(block_id, 10);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}

#[test]
fn test_follow_link_ftp_link() {
    // LINK-7: FTP links also work
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with FTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Download from ftp://files.example.com/file.txt");

    // Cursor inside FTP link (offset 18)
    let cursor = Cursor::new(block_id, 18);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}
