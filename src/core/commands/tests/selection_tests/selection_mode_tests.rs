use super::*;

// ===== Selection / mode tests (Phase S1) =====

// Note: The spec says startup should be Select mode with no selection,
// but for testing convenience, CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000) starts in Edit mode.
// The TUI application (main.rs) is responsible for setting the correct startup mode.

#[test]
fn enter_selection_mode_sets_selection_to_cursor_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let cursor_block = cursor_block_id(&executor);

    let result = executor.execute(Command::EnterSelectionMode);
    assert!(result.success);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.selected_block(), Some(cursor_block));
}

#[test]
fn select_next_block_invalidates_only_old_and_new_selection_rows() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let first_block = cursor_block_id(&executor);
    let page_key = match &executor.view_mode {
        ViewMode::SinglePage(page_key) => page_key.clone(),
        mode => panic!("expected single-page test mode, got {mode:?}"),
    };
    let second_block = executor.document.create_block_with_text("second");
    executor
        .document
        .add_root_block_to_page(&page_key, second_block);

    let mode_result = executor.execute(Command::EnterSelectionMode);
    assert!(
        mode_result
            .invalidations
            .invalidations
            .contains(&Invalidation::Viewport)
    );

    let selection_result = executor.execute(Command::SelectNextBlock);

    assert_eq!(executor.selected_block(), Some(second_block));
    assert_eq!(
        selection_result.invalidations.invalidations,
        vec![
            Invalidation::Block(first_block),
            Invalidation::Block(second_block)
        ]
    );
}

#[test]
fn enter_edit_from_selection_places_cursor_at_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    {
        let block = executor.document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "abc");
    }
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

#[test]
fn enter_edit_from_selection_on_rendered_backlink_opens_source_block_without_forcing_edit() {
    let mut document = Document::new();

    let target_page_key = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("target content");
    document.add_root_block_to_page(&target_page_key, target_block);

    let source_page_key = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source_block = document.create_block_with_text("See [[Target]] now");
    document.add_root_block_to_page(&source_page_key, source_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(target_page_key.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor
        .set_single_page_cursor_context(crate::core::view_mode::SinglePageCursorContext::Backlinks);

    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page_key));
    assert_eq!(executor.selected_block(), Some(source_block));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn enter_edit_from_selection_on_rendered_backlink_restores_stored_destination_view_state() {
    let mut document = Document::new();

    let target_page_key = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("target content");
    document.add_root_block_to_page(&target_page_key, target_block);

    let source_page_key = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source_block = document.create_block_with_text("See [[Target]] now");
    let stored_block = document.create_block_with_text("stored destination focus");
    document.add_root_block_to_page(&source_page_key, source_block);
    document.add_root_block_to_page(&source_page_key, stored_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(target_page_key.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor
        .set_single_page_cursor_context(crate::core::view_mode::SinglePageCursorContext::Backlinks);
    executor.view_state_store.insert(
        crate::core::view_state::ViewTarget::SinglePage(source_page_key.clone()),
        crate::core::view_state::ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(stored_block, 3),
                char_selection: None,
            },
            7,
            Some(2),
        ),
    );

    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(7));
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page_key));
    match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, stored_block);
            assert_eq!(cursor.byte_offset, 3);
            assert_eq!(cursor.preferred_visual_x, Some(2));
        }
        _ => panic!("expected stored Edit mode"),
    }
}

#[test]
fn enter_edit_from_selection_on_non_backlink_keeps_existing_select_enter_behavior() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("Page");
    document.get_or_create_page("Page".to_string());
    let selected_block = document.create_block_with_text("plain block");
    document.add_root_block_to_page(&page_key, selected_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(selected_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
    match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, selected_block);
            assert_eq!(cursor.byte_offset, "plain block".len());
        }
        _ => panic!("expected Edit mode"),
    }
}

#[test]
fn pck11a_active_single_page_backlink_matches_enter_view_state_semantics() {
    let mut document = Document::new();
    let host = PageKey::from_name("Host");
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Host".to_string());
    document.get_or_create_page("Source".to_string());
    let host_block = document.create_block_with_text("host");
    document.add_root_block_to_page(&host, host_block);
    let source_ancestor = document.create_block_with_text("collapsed ancestor");
    let source_block = document.create_block_with_text("See [[Host]]");
    let stored_block = document.create_block_with_text("stored");
    document.add_root_block_to_page(&source, source_ancestor);
    document.set_parent(&source_block, Some(source_ancestor));
    document.get_block_mut(&source_ancestor).unwrap().collapsed = true;
    document.add_root_block_to_page(&source, stored_block);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(host);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor
        .set_single_page_cursor_context(crate::core::view_mode::SinglePageCursorContext::Backlinks);
    executor.view_state_store.insert(
        crate::core::view_state::ViewTarget::SinglePage(source.clone()),
        crate::core::view_state::ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(stored_block, 2),
                char_selection: None,
            },
            11,
            Some(4),
        ),
    );

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(source_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        crate::core::view_mode::SinglePageCursorContext::Backlinks
    );

    let result = executor.execute(Command::OpenActionableTarget);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(11));
    assert_eq!(executor.view_mode, ViewMode::single_page(source));
    assert_eq!(cursor_block_id(&executor), stored_block);
    assert_eq!(cursor_byte_offset(&executor), 2);
}

#[test]
fn pck11a_active_single_page_self_backlink_opens_main_content_occurrence() {
    for command in [
        Command::OpenActionableTarget,
        Command::EnterEditFromSelection,
    ] {
        let mut document = Document::new();
        let page = PageKey::from_name("Self");
        document.get_or_create_page("Self".to_string());
        let block = document.create_block_with_text("See [[Self]]");
        document.add_root_block_to_page(&page, block);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(block, 0),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        executor.rebuild_link_index();
        executor.view_mode = ViewMode::single_page(page.clone());
        executor.editor_mode = EditorMode::Select {
            selected_block: Some(block),
            multi_block_selection: None,
            table_row_selection: None,
        };
        executor.set_single_page_cursor_context(
            crate::core::view_mode::SinglePageCursorContext::Backlinks,
        );
        executor.save_current_view_state(13);
        let history = executor.navigation_history.clone();

        let result = executor.execute(command);
        assert!(result.success);
        assert_eq!(result.restored_scroll_top, Some(13));
        assert_eq!(executor.view_mode, ViewMode::single_page(page));
        assert_eq!(executor.selected_block(), Some(block));
        assert_eq!(
            executor.single_page_cursor_context(),
            crate::core::view_mode::SinglePageCursorContext::MainContent
        );
        assert_eq!(executor.navigation_history, history);
    }
}

#[test]
fn select_next_bootstraps_first_block_when_none_selected() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let first_block = executor.first_block_in_view().expect("expected a block");

    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(first_block));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn clear_selection_leaves_mode_select() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let first_block = executor.first_block_in_view();
    executor.editor_mode = EditorMode::Select {
        selected_block: first_block,
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::ClearSelection);
    assert!(result.success);
    assert!(executor.selected_block().is_none());
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

// Removed: acceptance_s1_startup_select_mode_no_selection
// The spec says startup should be Select mode with no selection,
// but for testing convenience, CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000) starts in Edit mode.
// The TUI application (main.rs) is responsible for setting the correct startup mode.

#[test]
fn acceptance_s2_arrow_down_bootstrap_first_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    executor.execute(Command::SelectNextBlock);
    let first = executor.first_block_in_view().unwrap();
    assert_eq!(executor.selected_block(), Some(first));
}

#[test]
fn acceptance_s3_arrow_up_bootstrap_last_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    // Get block ID before changing mode
    let block_id = cursor_block_id(&executor);
    executor.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    // add second root
    let page_key = executor
        .document
        .find_page_of_block(&block_id)
        .unwrap()
        .key
        .clone();
    let other = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, other);

    executor.execute(Command::SelectPrevBlock);
    let last = executor.last_block_in_view().unwrap();
    assert_eq!(executor.selected_block(), Some(last));
}

#[test]
fn acceptance_s4_enter_from_select_enters_edit_at_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block = cursor_block_id(&executor);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "abc");

    executor.execute(Command::EnterEditFromSelection);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    assert_eq!(cursor_block_id(&executor), block);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

#[test]
fn acceptance_s5_esc_from_edit_enters_select() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block = cursor_block_id(&executor);

    executor.execute(Command::EnterSelectionMode);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.selected_block(), Some(block));
}

#[test]
fn table_row_navigation_enters_on_down_moves_through_body_and_exits_before_next_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .expect("default page")
        .key
        .clone();

    let before = cursor_block_id(&executor);
    let table_block = executor
        .document
        .create_block_with_text("| Name | Value |\n| --- | --- |\n| one | 1 |\n| two | 2 |");
    executor
        .document
        .add_root_block_to_page(&page_key, table_block);
    let after = executor.document.create_block_with_text("after");
    executor.document.add_root_block_to_page(&page_key, after);

    set_selected_block(&mut executor, Some(table_block));

    executor.execute(Command::SelectNextBlock);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected first table row target");
    assert_eq!(executor.selected_block(), Some(table_block));
    assert_eq!(row_target.active_row_index(), 0);

    executor.execute(Command::SelectNextBlock);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected second table row target");
    assert_eq!(row_target.active_row_index(), 1);

    executor.execute(Command::SelectNextBlock);
    assert_eq!(executor.selected_block(), Some(table_block));
    assert!(
        executor.editor_mode().table_row_selection().is_none(),
        "last body row should exit back to ordinary block selection"
    );

    executor.execute(Command::SelectNextBlock);
    assert_eq!(executor.selected_block(), Some(after));

    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(table_block));

    executor.execute(Command::SelectPrevBlock);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected entry from up to last body row");
    assert_eq!(row_target.active_row_index(), 1);

    executor.execute(Command::SelectPrevBlock);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected move to previous body row");
    assert_eq!(row_target.active_row_index(), 0);

    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(table_block));
    assert!(executor.editor_mode().table_row_selection().is_none());

    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(before));
}

#[test]
fn table_row_navigation_does_not_activate_for_blocks_without_markdown_table() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .expect("default page")
        .key
        .clone();

    let first = cursor_block_id(&executor);
    let plain = executor.document.create_block_with_text("plain text");
    executor.document.add_root_block_to_page(&page_key, plain);
    set_selected_block(&mut executor, Some(plain));

    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(first));
    assert!(executor.editor_mode().table_row_selection().is_none());
}

#[test]
fn table_row_selection_extends_and_shrinks_with_shift_navigation() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .expect("default page")
        .key
        .clone();

    let table_block = executor
        .document
        .create_block_with_text("| Name | Value |\n| --- | --- |\n| one | 1 |\n| two | 2 |");
    executor
        .document
        .add_root_block_to_page(&page_key, table_block);
    set_selected_block(&mut executor, Some(table_block));

    executor.execute(Command::SelectNextBlock);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected initial row target");
    assert_eq!(row_target.selected_row_range(), 0..=0);

    executor.execute(Command::ExtendBlockSelectionDown);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected extended row target");
    assert_eq!(row_target.selected_row_range(), 0..=1);

    executor.execute(Command::ExtendBlockSelectionUp);
    let row_target = executor
        .editor_mode()
        .table_row_selection()
        .cloned()
        .expect("expected shrunk row target");
    assert_eq!(row_target.selected_row_range(), 0..=0);
}

#[test]
fn acceptance_s6_esc_clears_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let first_block = executor.first_block_in_view();
    executor.editor_mode = EditorMode::Select {
        selected_block: first_block,
        multi_block_selection: None,
        table_row_selection: None,
    };

    executor.execute(Command::ClearSelection);
    assert!(executor.selected_block().is_none());
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn acceptance_s7_indent_subtree_in_select_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    let page_key = executor
        .document
        .find_page_of_block(&parent)
        .unwrap()
        .key
        .clone();
    executor.document.add_root_block_to_page(&page_key, child);

    set_selected_block(&mut executor, Some(child));

    executor.execute(Command::Indent);

    // child now child of parent
    let child_block = executor.document.get_block(&child).unwrap();
    assert_eq!(child_block.parent, Some(parent));
}

#[test]
fn acceptance_s8_delete_selection_subtree_moves_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let b1 = cursor_block_id(&executor);
    let b2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, b2);

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(b1),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.execute(Command::DeleteSelectionSubtree);

    assert!(executor.document.get_block(&b1).is_none());
    assert_eq!(executor.selected_block(), Some(b2));
}

#[test]
fn acceptance_s8_delete_selection_subtree_selects_next_visible_block_after_descendant_subtree() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let first_root = cursor_block_id(&executor);
    let selected_root = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, selected_root);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(selected_root));
    let next_root = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, next_root);

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(selected_root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(result.success);
    assert!(executor.document.get_block(&selected_root).is_none());
    assert!(executor.document.get_block(&child).is_none());
    assert_eq!(executor.selected_block(), Some(next_root));
    assert_eq!(
        executor.document.get_page(&page_key).unwrap().root_blocks,
        vec![first_root, next_root]
    );
}

#[test]
fn acceptance_s8_delete_selection_subtree_selects_previous_visible_block_when_deleting_last_visible_subtree()
 {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let first_root = cursor_block_id(&executor);
    let previous_root = executor
        .document
        .create_block_with_text("previous visible block");
    executor
        .document
        .add_root_block_to_page(&page_key, previous_root);
    let selected_root = executor
        .document
        .create_block_with_text("last visible block");
    executor
        .document
        .add_root_block_to_page(&page_key, selected_root);
    let selected_child = executor
        .document
        .create_block_with_text("child of last visible block");
    executor
        .document
        .set_parent(&selected_child, Some(selected_root));

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(selected_root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(result.success);
    assert!(executor.document.get_block(&selected_root).is_none());
    assert!(executor.document.get_block(&selected_child).is_none());
    assert_eq!(executor.selected_block(), Some(previous_root));
    assert_ne!(executor.selected_block(), Some(first_root));
    assert_eq!(
        executor.document.get_page(&page_key).unwrap().root_blocks,
        vec![first_root, previous_root]
    );

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);
    assert!(executor.document.get_block(&selected_root).is_some());
    assert!(executor.document.get_block(&selected_child).is_some());
    assert_eq!(
        executor.document.get_page(&page_key).unwrap().root_blocks,
        vec![first_root, previous_root, selected_root]
    );

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);
    assert!(executor.document.get_block(&selected_root).is_none());
    assert!(executor.document.get_block(&selected_child).is_none());
    assert_eq!(executor.selected_block(), Some(previous_root));
}

#[test]
fn test_delete_selection_subtree_marks_page_dirty_for_autosave_in_select_mode() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let root = document.create_block_with_text("root");
    document.add_root_block_to_page(&page_key, root);

    let cursor = Cursor::new(root, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    executor.document.clear_all_dirty_flags();
    assert_eq!(executor.document.dirty_page_count(), 0);

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(result.success);
    let recreated_block = executor.selected_block().expect("recreated empty block");
    assert_eq!(executor.document.dirty_page_count(), 1);
    let page = executor.document.get_page(&page_key).unwrap();
    assert!(page.dirty);
    assert_eq!(page.root_blocks, vec![recreated_block]);
    assert_eq!(
        executor
            .document
            .get_block(&recreated_block)
            .expect("recreated block exists")
            .text_content(),
        ""
    );
}

#[test]
fn test_delete_multi_block_selection_recreates_empty_root_on_normal_page() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_a));
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    let recreated_block = executor.selected_block().expect("recreated empty block");
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![recreated_block]);
    assert_eq!(
        executor
            .document
            .get_block(&recreated_block)
            .expect("recreated block exists")
            .text_content(),
        ""
    );
}

#[test]
fn test_delete_selection_subtree_recreates_empty_root_on_journal_day_page() {
    let mut document = Document::new();
    let page_name = "2026-03-20";
    let page_key = PageKey::from_name(page_name);
    document.get_or_create_page(page_name.to_string());
    let root = document.create_block_with_text("journal");
    document.add_root_block_to_page(&page_key, root);

    let cursor = Cursor::new(root, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 3, 20).unwrap(),
        loaded_range: crate::core::view_mode::DateRange::single(
            chrono::NaiveDate::from_ymd_opt(2026, 3, 20).unwrap(),
        ),
    };
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(result.success);

    let recreated_block = executor.selected_block().expect("recreated empty block");
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![recreated_block]);
    assert_eq!(
        executor
            .document
            .get_block(&recreated_block)
            .expect("recreated block exists")
            .text_content(),
        ""
    );
}

#[test]
fn test_delete_selection_subtree_undo_redo_is_symmetric_and_restores_root_ownership() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();

    let root = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(root));

    let sibling = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, sibling);

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let delete_result = executor.execute(Command::DeleteSelectionSubtree);
    assert!(delete_result.success);
    assert!(executor.document.get_block(&root).is_none());
    assert!(executor.document.get_block(&child).is_none());

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);
    assert!(executor.document.get_block(&root).is_some());
    assert!(executor.document.get_block(&child).is_some());

    let owner_page = executor
        .document
        .find_page_of_block(&root)
        .map(|page| page.key.clone());
    assert_eq!(owner_page, Some(page_key.clone()));

    let page_after_undo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_undo.root_blocks, vec![root, sibling]);

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);
    assert!(executor.document.get_block(&root).is_none());
    assert!(executor.document.get_block(&child).is_none());

    let page_after_redo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_redo.root_blocks, vec![sibling]);
}

#[test]
fn test_delete_selection_subtree_last_root_undo_redo_restores_text_and_placeholder_side_effects() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let root = document.create_block_with_text("Root text");
    document.add_root_block_to_page(&page_key, root);

    let cursor = Cursor::new(root, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(executor.execute(Command::DeleteSelectionSubtree).success);
    let page_after_delete = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_delete.root_blocks.len(), 1);
    let placeholder_after_delete = page_after_delete.root_blocks[0];
    assert_ne!(placeholder_after_delete, root);
    assert!(executor.document.get_block(&root).is_none());

    assert!(executor.execute(Command::Undo).success);
    let page_after_undo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_undo.root_blocks, vec![root]);
    assert_eq!(
        executor.document.get_block(&root).unwrap().text_content(),
        "Root text"
    );
    assert!(
        executor
            .document
            .get_block(&placeholder_after_delete)
            .is_none()
    );

    assert!(executor.execute(Command::Redo).success);
    let page_after_redo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_redo.root_blocks.len(), 1);
    let placeholder_after_redo = page_after_redo.root_blocks[0];
    assert_ne!(placeholder_after_redo, root);
    let placeholder_block = executor
        .document
        .get_block(&placeholder_after_redo)
        .unwrap();
    assert_eq!(placeholder_block.parent, None);
    assert_eq!(placeholder_block.text_content(), "");
}

#[test]
fn select_next_and_prev_follow_dfs_order() {
    // root -> child1 -> child2
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let root = cursor_block_id(&executor);
    let child1 = executor.document.create_block();
    let child2 = executor.document.create_block();
    executor.document.set_parent(&child1, Some(root));
    executor.document.set_parent(&child2, Some(child1));

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    }; // Next should go to first child
    executor.execute(Command::SelectNextBlock);
    assert_eq!(executor.selected_block(), Some(child1));

    // Next should go to child's child
    executor.execute(Command::SelectNextBlock);
    assert_eq!(executor.selected_block(), Some(child2));

    // Prev should go back to child1 then root
    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(child1));
    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(root));
}

#[test]
fn select_next_skips_children_of_collapsed_top_level_blocks() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();

    let root1 = cursor_block_id(&executor);
    let child1 = executor.document.create_block();
    executor.document.set_parent(&child1, Some(root1));

    let root2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, root2);
    let child2 = executor.document.create_block();
    executor.document.set_parent(&child2, Some(root2));

    executor.document.get_block_mut(&root1).unwrap().collapsed = true;
    executor.document.get_block_mut(&root2).unwrap().collapsed = true;

    set_selected_block(&mut executor, Some(root1));

    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(root2));

    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(root1));
}

#[test]
fn select_next_from_hidden_child_normalizes_then_moves_to_next_visible_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();

    let root1 = cursor_block_id(&executor);
    let hidden_child = executor.document.create_block();
    executor.document.set_parent(&hidden_child, Some(root1));

    let root2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, root2);
    let root2_child = executor.document.create_block();
    executor.document.set_parent(&root2_child, Some(root2));

    executor.document.get_block_mut(&root1).unwrap().collapsed = true;
    executor.document.get_block_mut(&root2).unwrap().collapsed = true;

    set_selected_block(&mut executor, Some(hidden_child));

    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(root2));
}

#[test]
fn test_toggle_block_collapse_select_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::ToggleBlockCollapse);
    assert!(result.success);
    assert!(executor.document.get_block(&parent).unwrap().collapsed);

    let result = executor.execute(Command::ToggleBlockCollapse);
    assert!(result.success);
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
}

#[test]
fn test_collapse_block_is_idempotent() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::CollapseBlock);
    assert!(result.success);
    assert!(executor.document.get_block(&parent).unwrap().collapsed);

    let result = executor.execute(Command::CollapseBlock);
    assert!(result.success);
    assert!(executor.document.get_block(&parent).unwrap().collapsed);
}

#[test]
fn test_expand_block_is_idempotent() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));

    executor.document.get_block_mut(&parent).unwrap().collapsed = true;
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::ExpandBlock);
    assert!(result.success);
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);

    let result = executor.execute(Command::ExpandBlock);
    assert!(result.success);
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
}

#[test]
fn test_toggle_block_collapse_leaf_noop() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let leaf = cursor_block_id(&executor);

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(leaf),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let result = executor.execute(Command::ToggleBlockCollapse);
    assert!(result.success);
    assert!(!executor.document.get_block(&leaf).unwrap().collapsed);
}

#[test]
fn test_toggle_block_collapse_from_edit_switches_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));

    let result = executor.execute(Command::ToggleBlockCollapse);
    assert!(result.success);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.selected_block(), Some(parent));
    assert!(executor.document.get_block(&parent).unwrap().collapsed);
}

#[test]
fn test_external_collapse_moves_cursor_to_parent() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent = cursor_block_id(&executor);
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(parent));
    set_cursor(&mut executor, child, 0);

    executor.document.get_block_mut(&parent).unwrap().collapsed = true;

    let changed = executor.ensure_visible_selection();
    assert!(changed);
    assert_eq!(cursor_block_id(&executor), parent);
}

#[test]
fn select_prev_bootstraps_last_block_when_none_selected() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    // Add a second root
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let other = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, other);
    let last = executor.last_block_in_view().expect("last block");

    executor.execute(Command::SelectPrevBlock);
    assert_eq!(executor.selected_block(), Some(last));
}

#[test]
fn select_next_in_stream_skips_empty_day() {
    use chrono::NaiveDate;
    // Create executor with two days in stream; first day has no blocks, second has one.
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let today = NaiveDate::from_ymd_opt(2025, 12, 23).unwrap();
    executor.view_mode = ViewMode::journal_stream(today);

    // Day 1 (today) remains empty (no blocks)
    // Day 2 (yesterday) gets a block
    let yesterday = today.pred_opt().unwrap();
    let y_page_name = format_journal_filename(yesterday);
    let y_key = PageKey::from_name(&y_page_name);
    executor.document.get_or_create_page(y_page_name.clone());
    let b = executor.document.create_block();
    executor.document.add_root_block_to_page(&y_key, b);

    // Load yesterday into range
    if let ViewMode::JournalStream { loaded_range, .. } = &mut executor.view_mode {
        loaded_range.extend_start(yesterday);
    }
    executor.execute(Command::SelectNextBlock);
    assert_eq!(executor.selected_block(), Some(b));
}

// ========================================================================
// EditorMode Tests
// ========================================================================

#[test]
fn test_editor_mode_v2_edit_mode_helpers() {
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 5);
    let mode = EditorMode::Edit {
        cursor: cursor.clone(),
        char_selection: None,
    };

    assert!(mode.is_edit_mode());
    assert!(!mode.is_select_mode());
    assert!(!mode.is_visual_mode());
    assert_eq!(mode.cursor(), Some(&cursor));
    assert_eq!(mode.selected_block(), None);
}

#[test]
fn test_editor_mode_v2_select_mode_with_block() {
    let block_id = BlockId::new();
    let mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(!mode.is_edit_mode());
    assert!(mode.is_select_mode());
    assert!(!mode.is_visual_mode());
    assert_eq!(mode.cursor(), None);
    assert_eq!(mode.selected_block(), Some(block_id));
}

#[test]
fn test_editor_mode_v2_select_mode_no_block() {
    let mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(!mode.is_edit_mode());
    assert!(mode.is_select_mode());
    assert!(!mode.is_visual_mode());
    assert_eq!(mode.cursor(), None);
    assert_eq!(mode.selected_block(), None);
}

#[test]
fn test_editor_mode_v2_visual_mode() {
    let block_id = BlockId::new();
    let anchor = Cursor::new(block_id, 0);
    let head = Cursor::new(block_id, 10);
    let mode = EditorMode::Visual {
        anchor: anchor.clone(),
        head: head.clone(),
    };

    assert!(!mode.is_edit_mode());
    assert!(!mode.is_select_mode());
    assert!(mode.is_visual_mode());
    assert_eq!(mode.cursor(), None);
    assert_eq!(mode.selected_block(), None);
}

#[test]
fn test_editor_mode_v2_cursor_mut() {
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 5);
    let mut mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };

    // Modify cursor through mutable reference
    if let Some(c) = mode.cursor_mut() {
        c.byte_offset = 10;
    }

    assert_eq!(mode.cursor().unwrap().byte_offset, 10);
}

#[test]
fn test_editor_mode_cursor_block_id() {
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 5);
    let mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };

    assert_eq!(mode.cursor_block_id(), Some(block_id));

    let select_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert_eq!(select_mode.cursor_block_id(), None);
}

#[test]
fn test_editor_mode_cursor_block_id_or_panic() {
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 5);
    let mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };

    assert_eq!(mode.cursor_block_id_or_panic(), block_id);
}

#[test]
#[should_panic(expected = "Not in Edit mode")]
fn test_editor_mode_cursor_block_id_or_panic_fails_in_select() {
    let mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    mode.cursor_block_id_or_panic();
}

#[test]
fn test_editor_mode_cursor_byte_offset() {
    let block_id = BlockId::new();
    let cursor = Cursor::new(block_id, 42);
    let mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };

    assert_eq!(mode.cursor_byte_offset(), Some(42));

    let select_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert_eq!(select_mode.cursor_byte_offset(), None);
}

#[test]
fn test_multi_block_selection_helpers_select_mode() {
    let anchor = BlockId::new();
    let other = BlockId::new();
    let mut mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(!mode.has_multi_block_selection());
    assert!(mode.get_selected_blocks().is_empty());

    mode.set_multi_block_selection(anchor, vec![anchor, other]);
    assert!(mode.has_multi_block_selection());
    assert_eq!(mode.selected_block(), Some(anchor));
    assert_eq!(mode.get_selected_blocks(), &[anchor, other]);

    mode.clear_multi_block_selection();
    assert!(!mode.has_multi_block_selection());
    assert!(mode.get_selected_blocks().is_empty());
}

#[test]
fn test_multi_block_selection_helpers_ignore_edit_mode() {
    let anchor = BlockId::new();
    let other = BlockId::new();
    let mut mode = EditorMode::Edit {
        cursor: Cursor::new(anchor, 0),
        char_selection: None,
    };

    mode.set_multi_block_selection(anchor, vec![anchor, other]);
    assert!(!mode.has_multi_block_selection());
    assert!(mode.get_selected_blocks().is_empty());
}

#[test]
fn test_extend_block_selection_down_creates_selection_and_uses_root_siblings() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(block_b));

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    let result = executor.execute(Command::ExtendBlockSelectionDown);
    assert!(result.success);

    let EditorMode::Select {
        selected_block,
        multi_block_selection: Some(selection),
        table_row_selection: None,
    } = executor.editor_mode()
    else {
        panic!("Expected Select mode with multi-block selection");
    };

    assert_eq!(selected_block, Some(block_b));
    assert_eq!(selection.anchor_block_id, block_b);
    assert_eq!(selection.selected_block_ids, vec![block_b, block_c]);
    assert!(!selection.selected_block_ids.contains(&child));

    let result = executor.execute(Command::ExtendBlockSelectionDown);
    assert!(result.success);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected Select mode with multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_b, block_c]);
}

#[test]
fn test_extend_block_selection_down_noops_for_unresolved_sibling_container() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let parent_a = document.create_block_with_text("parent A");
    let parent_b = document.create_block_with_text("parent B");
    document.add_root_block_to_page(&page_key, parent_a);
    document.add_root_block_to_page(&page_key, parent_b);

    let child_a = document.create_block_with_text("child A");
    document.set_parent(&child_a, Some(parent_a));
    let child_b = document.create_block_with_text("child B");
    document.set_parent(&child_b, Some(parent_b));

    let cursor = Cursor::new(child_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(child_a));
    executor
        .editor_mode
        .set_multi_block_selection(child_a, vec![child_a, child_b]);

    let before_mode = executor.editor_mode().clone();
    let result = executor.execute(Command::ExtendBlockSelectionDown);
    assert!(result.success);
    assert_eq!(executor.editor_mode(), before_mode);
}

#[test]
fn test_extend_block_selection_up_shrinks_then_extends() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionUp);

    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.anchor_block_id, block_b);
    assert!(selection.selected_block_ids.contains(&block_b));
    assert!(!selection.selected_block_ids.contains(&block_c));

    executor.execute(Command::ExtendBlockSelectionUp);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert!(selection.selected_block_ids.contains(&block_a));
}

#[test]
fn test_extend_block_selection_down_shrinks_upward() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionUp);
    executor.execute(Command::ExtendBlockSelectionDown);

    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };

    assert!(selection.selected_block_ids.contains(&block_b));
    assert!(!selection.selected_block_ids.contains(&block_a));
}

#[test]
fn test_delete_multi_block_selection_removes_blocks_and_children() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(block_b));

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection before delete");
    };
    assert!(selection.selected_block_ids.contains(&block_c));

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&child).is_none());
    assert!(executor.document.get_block(&block_c).is_none());
    assert!(executor.document.get_block(&block_a).is_some());

    let EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: None,
        table_row_selection: None,
    } = executor.editor_mode()
    else {
        panic!("Expected selection after delete");
    };
    assert_eq!(selected, block_a);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a]);
}

#[test]
fn test_delete_multi_block_selection_undo_restores_blocks() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    assert!(executor.document.get_block(&block_b).is_some());
    assert!(executor.document.get_block(&block_c).is_some());

    let EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: Some(selection),
        table_row_selection: None,
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection after undo");
    };
    assert_eq!(selected, block_b);
    assert!(selection.selected_block_ids.contains(&block_b));
    assert!(selection.selected_block_ids.contains(&block_c));
}

#[test]
fn test_delete_multi_block_selection_redo_keeps_valid_selection() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);

    assert!(executor.document.get_block(&block_a).is_some());
    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&block_c).is_none());

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a]);

    let EditorMode::Select {
        selected_block,
        multi_block_selection,
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected Select mode after redo");
    };
    assert_eq!(selected_block, Some(block_a));
    assert!(multi_block_selection.is_none());
}

#[test]
fn test_move_selection_down_reorders_root_blocks_and_keeps_selection() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    let result = executor.execute(Command::MoveSelectionDown);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_c, block_b]);
    assert_eq!(executor.selected_block(), Some(block_b));
}

#[test]
fn test_move_selection_up_blocks_frontmatter_crossing() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let property = crate::core::document::Block::new_property("title:: Test");
    let property_id = property.id;
    document.insert_block(property);
    let content = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, property_id);
    document.add_root_block_to_page(&page_key, content);

    let cursor = Cursor::new(content, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(content));

    let result = executor.execute(Command::MoveSelectionUp);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![property_id, content]);
    assert_eq!(executor.selected_block(), Some(content));
}

#[test]
fn test_move_selection_down_reparents_last_child_under_next_parent_sibling() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_1 = document.create_block_with_text("1");
    let block_2 = document.create_block_with_text("2");
    let block_3 = document.create_block_with_text("3");
    document.add_root_block_to_page(&page_key, block_1);
    document.add_root_block_to_page(&page_key, block_2);
    document.add_root_block_to_page(&page_key, block_3);

    let block_12 = document.create_block_with_text("1.2");
    document.set_parent(&block_12, Some(block_1));

    let cursor = Cursor::new(block_12, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_12));

    let result = executor.execute(Command::MoveSelectionDown);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_1, block_2, block_3]);
    assert!(
        executor
            .document
            .get_block(&block_1)
            .unwrap()
            .children
            .is_empty()
    );
    assert_eq!(
        executor.document.get_block(&block_2).unwrap().children,
        vec![block_12]
    );
    assert_eq!(
        executor.document.get_block(&block_12).unwrap().parent,
        Some(block_2)
    );
    assert_eq!(executor.selected_block(), Some(block_12));
}

#[test]
fn test_move_multi_block_selection_reorders_group_and_undo_redo_restores_it() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    let block_d = document.create_block_with_text("D");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);
    document.add_root_block_to_page(&page_key, block_d);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);

    let move_result = executor.execute(Command::MoveSelectionDown);
    assert!(move_result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_d, block_b, block_c]);

    let EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: Some(selection),
        table_row_selection: None,
    } = executor.editor_mode()
    else {
        panic!("expected multi-block selection after move");
    };
    assert_eq!(selected, block_b);
    assert_eq!(selection.anchor_block_id, block_b);
    assert_eq!(selection.selected_block_ids, vec![block_b, block_c]);

    assert!(executor.execute(Command::Undo).success);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_b, block_c, block_d]);

    assert!(executor.execute(Command::Redo).success);
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_d, block_b, block_c]);
}

#[test]
fn test_move_selection_down_in_journal_stream_does_not_cross_day_boundary() {
    let mut document = Document::new();
    let day_one = chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
    let day_two = chrono::NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
    let day_one_name = crate::core::journal::format_journal_filename(day_one);
    let day_two_name = crate::core::journal::format_journal_filename(day_two);
    let day_one_key = PageKey::from_name(&day_one_name);
    let day_two_key = PageKey::from_name(&day_two_name);
    document.get_or_create_page(day_one_name);
    document.get_or_create_page(day_two_name);

    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&day_one_key, block_a);
    document.add_root_block_to_page(&day_two_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: day_two,
        loaded_range: crate::core::view_mode::DateRange::new(day_one, day_two),
    };
    set_selected_block(&mut executor, Some(block_a));

    let result = executor.execute(Command::MoveSelectionDown);
    assert!(result.success);

    let day_one_page = executor.document.get_page(&day_one_key).unwrap();
    let day_two_page = executor.document.get_page(&day_two_key).unwrap();
    assert_eq!(day_one_page.root_blocks, vec![block_a]);
    assert_eq!(day_two_page.root_blocks, vec![block_b]);
    assert_eq!(executor.selected_block(), Some(block_a));
}

#[test]
fn test_sanitize_select_mode_missing_block_falls_back() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor
        .document
        .remove_root_block_from_page(&page_key, &block_b);
    executor.document.remove_block(&block_b);

    let changed = executor.sanitize_editor_mode_after_mutation();
    assert!(changed);

    let EditorMode::Select {
        selected_block,
        multi_block_selection,
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected Select mode after sanitize");
    };
    assert_eq!(selected_block, Some(block_a));
    assert!(multi_block_selection.is_none());
}

#[test]
fn test_sanitize_edit_mode_missing_block_falls_back() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_b, 3);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    executor
        .document
        .remove_root_block_from_page(&page_key, &block_b);
    executor.document.remove_block(&block_b);

    let changed = executor.sanitize_editor_mode_after_mutation();
    assert!(changed);

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode after sanitize");
    };
    assert_eq!(cursor.block_id, block_a);
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn test_sanitize_multi_block_selection_clears_invalid_ids() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b, block_c],
        }),
        table_row_selection: None,
    };

    executor
        .document
        .remove_root_block_from_page(&page_key, &block_b);
    executor.document.remove_block(&block_b);

    let changed = executor.sanitize_editor_mode_after_mutation();
    assert!(changed);

    let EditorMode::Select {
        selected_block,
        multi_block_selection,
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected Select mode after sanitize");
    };
    assert_eq!(selected_block, Some(block_a));
    assert!(multi_block_selection.is_none());
}

#[test]
fn test_indent_multi_block_selection_indents_as_group() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_b));

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a]);

    let block_b = executor.document.get_block(&block_b).unwrap();
    let block_c = executor.document.get_block(&block_c).unwrap();
    assert_eq!(block_b.parent, Some(block_a));
    assert_eq!(block_c.parent, Some(block_a));

    let parent = executor.document.get_block(&block_a).unwrap();
    assert_eq!(parent.children, vec![block_b.id, block_c.id]);
}

#[test]
fn test_indent_multi_block_selection_marks_page_dirty_for_autosave() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.add_root_block_to_page(&page_key, block_c);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.document.clear_all_dirty_flags();
    assert_eq!(executor.document.dirty_page_count(), 0);

    set_selected_block(&mut executor, Some(block_b));
    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(result.success);
    assert_eq!(executor.document.dirty_page_count(), 1);
    assert!(executor.document.get_page(&page_key).unwrap().dirty);
}

#[test]
fn test_indent_multi_block_selection_aborts_on_invalid_block() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_a));

    executor.execute(Command::ExtendBlockSelectionDown);
    let result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(!result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_b]);
}

#[test]
fn test_indent_multi_block_selection_rejects_property_parent_with_warning() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let property = crate::core::document::Block::new_property("# Heading");
    let property_id = property.id;
    let content = document.create_block_with_text("B");
    document.insert_block(property);
    document.add_root_block_to_page(&page_key, property_id);
    document.add_root_block_to_page(&page_key, content);

    let cursor = Cursor::new(content, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(content),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: content,
            selected_block_ids: vec![content],
        }),
        table_row_selection: None,
    };

    let result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(!result.success);
    assert_eq!(executor.document.get_block(&content).unwrap().parent, None);
    let alert = executor.status_alert().expect("warning should be set");
    assert_eq!(alert.level, StatusAlertLevel::Warning);
    assert_eq!(
        alert.message,
        "Indent not possible: frontmatter lines cannot have child blocks."
    );
}

#[test]
fn test_outdent_multi_block_selection_moves_after_parent() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let block_c = document.create_block_with_text("C");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    document.set_parent(&block_c, Some(block_b));

    let cursor = Cursor::new(block_c, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_c),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_c,
            selected_block_ids: vec![block_c],
        }),
        table_row_selection: None,
    };

    let result = executor.execute(Command::OutdentMultiBlockSelection);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_b, block_c]);
    let block_c = executor.document.get_block(&block_c).unwrap();
    assert!(block_c.parent.is_none());
}

#[test]
fn test_enter_edit_from_multi_block_selection_uses_anchor() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("Alpha");
    let block_b = document.create_block_with_text("Beta");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b],
        }),
        table_row_selection: None,
    };

    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode");
    };
    assert_eq!(cursor.block_id, block_a);

    let block = executor.document.get_block(&block_a).unwrap();
    assert_eq!(cursor.byte_offset, block.text.len_bytes());
}
