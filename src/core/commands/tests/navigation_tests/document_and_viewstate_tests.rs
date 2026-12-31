use super::*;
use crate::core::view_state::ViewTarget;

#[test]
fn pck11a_single_page_backlink_view_state_restores_context() {
    use crate::core::view_mode::SinglePageCursorContext;
    use crate::core::view_state::{ViewState, ViewTarget};

    let mut document = Document::new();
    let host = PageKey::from_name("Host");
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Host".to_string());
    document.get_or_create_page("Source".to_string());
    let host_block = document.create_block_with_text("Self [[Host]]");
    document.add_root_block_to_page(&host, host_block);
    let source_block = document.create_block_with_text("See [[Host]]");
    document.add_root_block_to_page(&source, source_block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(host.clone());
    executor.view_state_store.insert(
        ViewTarget::SinglePage(host.clone()),
        ViewState::new(
            EditorMode::Select {
                selected_block: Some(host_block),
                multi_block_selection: None,
                table_row_selection: None,
            },
            7,
            None,
        )
        .with_single_page_cursor_context(SinglePageCursorContext::Backlinks),
    );
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::SinglePage(host.clone())),
        Some(7)
    );
    assert_eq!(executor.selected_block(), Some(host_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );

    executor.view_state_store.insert(
        ViewTarget::SinglePage(host.clone()),
        ViewState::new(
            EditorMode::Select {
                selected_block: Some(source_block),
                multi_block_selection: None,
                table_row_selection: None,
            },
            9,
            None,
        )
        .with_single_page_cursor_context(SinglePageCursorContext::Backlinks),
    );

    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::SinglePage(host.clone())),
        Some(9)
    );
    assert_eq!(executor.selected_block(), Some(source_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );

    executor.document.get_block_mut(&source_block).unwrap().text = Default::default();
    executor.rebuild_link_index();
    executor.view_state_store.insert(
        ViewTarget::SinglePage(host.clone()),
        ViewState::new(
            EditorMode::Select {
                selected_block: Some(source_block),
                multi_block_selection: None,
                table_row_selection: None,
            },
            9,
            None,
        )
        .with_single_page_cursor_context(SinglePageCursorContext::Backlinks),
    );
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::SinglePage(host)),
        Some(9)
    );
    assert_eq!(executor.selected_block(), Some(host_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
}

#[test]
fn single_page_backlink_view_state_keeps_subtree_descendant() {
    use crate::core::view_mode::SinglePageCursorContext;
    use crate::core::view_state::{ViewState, ViewTarget};

    let mut document = Document::new();
    let host = PageKey::from_name("Host");
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Host".to_string());
    document.get_or_create_page("Source".to_string());
    let host_block = document.create_block_with_text("Host text");
    document.add_root_block_to_page(&host, host_block);
    let backlink = document.create_block_with_text("See [[Host]]");
    document.add_root_block_to_page(&source, backlink);
    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(backlink));
    let grandchild = document.create_block_with_text("grandchild");
    document.set_parent(&grandchild, Some(child));
    let unrelated = document.create_block_with_text("unrelated");
    document.add_root_block_to_page(&source, unrelated);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(host.clone());
    let target = ViewTarget::SinglePage(host);
    let store = |executor: &mut CommandExecutor, block| {
        executor.view_state_store.insert(
            target.clone(),
            ViewState::new(
                EditorMode::Select {
                    selected_block: Some(block),
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                3,
                None,
            )
            .with_single_page_cursor_context(SinglePageCursorContext::Backlinks),
        );
    };

    for kept in [child, grandchild] {
        store(&mut executor, kept);
        executor.restore_view_state_for(&target);
        assert_eq!(executor.selected_block(), Some(kept));
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
    }

    store(&mut executor, unrelated);
    executor.restore_view_state_for(&target);
    assert_eq!(executor.selected_block(), Some(host_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
}

#[test]
fn backlink_subtree_selection_survives_navigate_back_and_forward() {
    use crate::core::view_mode::SinglePageCursorContext;

    let mut document = Document::new();
    let host = PageKey::from_name("Host");
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Host".to_string());
    document.get_or_create_page("Source".to_string());
    let host_block = document.create_block_with_text("Host text");
    document.add_root_block_to_page(&host, host_block);
    let backlink = document.create_block_with_text("See [[Host]]");
    document.add_root_block_to_page(&source, backlink);
    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(backlink));
    let other_block = document.create_block_with_text("other");
    document.add_root_block_to_page(&source, other_block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(host.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(child),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Source".to_string()
            })
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(source));
    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(host));
    assert_eq!(executor.selected_block(), Some(child));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );

    assert!(executor.execute(Command::NavigateForward).success);
    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(executor.selected_block(), Some(child));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
}

// ===== Document Home/End Tests (K8) =====

#[test]
fn test_document_home_moves_to_first_block_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("default");
    let second = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, second);

    {
        let block = executor.document.get_block_mut(&second).unwrap();
        block.insert_text(0, "second");
    }

    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.block_id = second;
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 3;
    }

    let result = executor.execute(Command::DocumentHome);
    assert!(result.success);

    // First root block is the original default block
    let first_root = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    assert_eq!(cursor_block_id(&executor), first_root);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_document_end_moves_to_last_block_end_deep() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("default");

    let root2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, root2);

    // Add child to root2 to ensure depth-first deepest selection
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(root2));
    {
        let child_block = executor.document.get_block_mut(&child).unwrap();
        child_block.insert_text(0, "leaf");
    }

    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.block_id = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 0;
    }

    let result = executor.execute(Command::DocumentEnd);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), child);
    assert_eq!(cursor_byte_offset(&executor), 4);
}

#[test]
fn test_navigation_commands_execute() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Navigation commands should execute successfully (even if they're placeholders)
    let result = executor.execute(Command::MoveLeft);
    assert!(result.success);

    let result = executor.execute(Command::MoveRight);
    assert!(result.success);

    let result = executor.execute(Command::MoveUp);
    assert!(result.success);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
}

#[test]
fn test_nav1_save_and_restore_singlepage() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create an extra block on the default page and put some text
    let page_key = crate::core::document::PageKey::from_name("default");
    let block_b = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block_b);
    if let Some(b) = executor.document.get_block_mut(&block_b) {
        b.insert_text(0, "abcdef");
    }

    // Set cursor to block_b offset 3
    set_cursor(&mut executor, block_b, 3);

    // Save current view state (simulating what main.rs does before command execution)
    executor.save_current_view_state(0);

    // Navigate away to another page
    let _ = executor.execute(Command::OpenPageByName {
        query: "other".to_string(),
    });

    // Now navigate back to default page
    let _ = executor.execute(Command::OpenPageByName {
        query: "default".to_string(),
    });

    // Cursor should have been restored to block_b offset 3
    assert_eq!(cursor_block_id(&executor), block_b);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

#[test]
fn test_p41_view_state_restores_property_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.document.get_or_create_page("Page A".to_string());
    let page_a = PageKey::from_name("Page A");
    let property_id = executor
        .document
        .add_property_block(&page_a, "tags:: alpha")
        .unwrap();
    let content_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_a, content_id);

    let result = executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });
    assert!(result.success);

    set_cursor(&mut executor, property_id, 0);
    executor.save_current_view_state(0);

    let result = executor.execute(Command::OpenPageByName {
        query: "Page B".to_string(),
    });
    assert!(result.success);

    executor.save_current_view_state(0);
    let result = executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });
    assert!(result.success);

    assert_eq!(cursor_block_id(&executor), property_id);
}

#[test]
fn test_first_open_page_prefers_regular_content_over_property_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.document.get_or_create_page("Page A".to_string());
    let page_a = PageKey::from_name("Page A");
    let _property_id = executor
        .document
        .add_property_block(&page_a, "tags:: alpha")
        .unwrap();
    let content_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_a, content_id);

    let result = executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), content_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_nav1_restore_fallback_missing_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create an extra block on the default page and put some text
    let page_key = crate::core::document::PageKey::from_name("default");
    let block_b = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block_b);
    if let Some(b) = executor.document.get_block_mut(&block_b) {
        b.insert_text(0, "abcdef");
    }

    // Set cursor to block_b offset 3 and save state by navigating away
    set_cursor(&mut executor, block_b, 3);
    let _ = executor.execute(Command::OpenPageByName {
        query: "other".to_string(),
    });

    // Remove the block we had stored
    assert!(executor.document.remove_block(&block_b));

    // Navigate back to default page
    let _ = executor.execute(Command::OpenPageByName {
        query: "default".to_string(),
    });

    // Since original block no longer exists, cursor should fall back to first root block
    let page = executor.document.get_page(&page_key).unwrap();
    if !page.root_blocks.is_empty() {
        let first = page.root_blocks[0];
        assert_eq!(cursor_block_id(&executor), first);
    } else {
        // If page has no blocks, it should be Select mode with no selection
        match &executor.editor_mode {
            EditorMode::Select { selected_block, .. } => assert!(selected_block.is_none()),
            _ => panic!("Expected Select mode when no blocks exist"),
        }
    }
}

#[test]
fn test_nav2_blockref_overrides_stored_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create target page and block
    let target_key = crate::core::document::PageKey::from_name("target");
    let _ = executor.document.get_or_create_page("target".to_string());
    let target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_key, target_block);
    if let Some(b) = executor.document.get_block_mut(&target_block) {
        b.insert_text(0, "target text");
    }

    // Store a different view state for target page (simulate previous cursor)
    executor.view_mode = ViewMode::single_page(target_key.clone());
    set_cursor(&mut executor, target_block, 0);
    executor.save_current_view_state(0);

    // Now create a source page with a block linking to target_block
    let source_key = crate::core::document::PageKey::from_name("source");
    let _ = executor.document.get_or_create_page("source".to_string());
    let source_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_key, source_block);
    // Insert a bare block-ref ((<uuid>)) that detect_link_at_cursor will pick up
    let link_text = format!("See (({}))", target_block);
    if let Some(b) = executor.document.get_block_mut(&source_block) {
        b.insert_text(0, &link_text);
    }

    // Put cursor inside the link in the source block and follow link
    set_cursor(&mut executor, source_block, 6); // inside '((...))'
    let result = executor.execute(Command::FollowLink);
    assert!(result.success);

    // Cursor should be at the referenced block, not the previously stored state
    assert_eq!(cursor_block_id(&executor), target_block);
}

#[test]
fn test_nav2_followlink_restores_stored_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create target page and two blocks
    let target_key = crate::core::document::PageKey::from_name("target");
    let _ = executor.document.get_or_create_page("target".to_string());
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&target_key, b1);
    executor.document.add_root_block_to_page(&target_key, b2);
    if let Some(b) = executor.document.get_block_mut(&b2) {
        b.insert_text(0, "restorable");
    }

    // Save a different view state for target page (simulate previous cursor at b2 offset 3)
    executor.view_mode = ViewMode::single_page(target_key.clone());
    set_cursor(&mut executor, b2, 3);
    executor.save_current_view_state(0);

    // Create a source page with a PageLink to target
    let source_key = crate::core::document::PageKey::from_name("source");
    let _ = executor.document.get_or_create_page("source".to_string());
    let source_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_key, source_block);
    if let Some(b) = executor.document.get_block_mut(&source_block) {
        b.insert_text(0, "See [[target]] here");
    }

    // Put cursor inside the link in the source block and follow link
    set_cursor(&mut executor, source_block, 6); // inside '[[target]]'

    // Ensure stored state exists for target page
    assert!(
        executor
            .view_state_store
            .get(&crate::core::view_state::ViewTarget::SinglePage(
                target_key.clone()
            ))
            .is_some()
    );
    let result = executor.execute(Command::FollowLink);
    eprintln!("after FollowLink: mode={:?}", executor.editor_mode);
    assert!(result.success);

    // Cursor should be restored to stored state at b2 offset 3
    assert_eq!(cursor_block_id(&executor), b2);
    assert_eq!(cursor_byte_offset(&executor), 3);
}

#[test]
fn test_nav2_open_first_link_restores_stored_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create target page and two blocks
    let target_key = crate::core::document::PageKey::from_name("target2");
    let _ = executor.document.get_or_create_page("target2".to_string());
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&target_key, b1);
    executor.document.add_root_block_to_page(&target_key, b2);
    if let Some(b) = executor.document.get_block_mut(&b2) {
        b.insert_text(0, "restorable2");
    }

    // Save a different view state for target page (simulate previous cursor at b2 offset 2)
    executor.view_mode = ViewMode::single_page(target_key.clone());
    set_cursor(&mut executor, b2, 2);
    executor.save_current_view_state(0);

    // Create a source page with a first link to target2
    let source_key = crate::core::document::PageKey::from_name("source2");
    let _ = executor.document.get_or_create_page("source2".to_string());
    let source_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_key, source_block);
    if let Some(b) = executor.document.get_block_mut(&source_block) {
        b.insert_text(0, "See [[target2]] here");
    }

    // Put the executor in Select mode with the source block selected and execute OpenFirstLink
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(
        executor
            .view_state_store
            .get(&crate::core::view_state::ViewTarget::SinglePage(
                target_key.clone()
            ))
            .is_some()
    );
    let result = executor.execute(Command::OpenFirstLink);
    assert!(result.success);

    // Cursor should be restored to stored state at b2 offset 2
    assert_eq!(cursor_block_id(&executor), b2);
    assert_eq!(cursor_byte_offset(&executor), 2);
}

#[test]
fn test_nav2_journalstream_save_restore() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Start by entering JournalStream
    let _ = executor.execute(Command::ToggleJournalStream);

    // Ensure Today's page exists and has first block
    let today = executor.today_date();
    let today_name = crate::core::journal::format_journal_filename(today);
    let today_key = crate::core::document::PageKey::from_name(&today_name);
    let page = executor.document.get_page(&today_key).unwrap();
    let first_block = page.root_blocks[0];

    // Move cursor to today's first block offset 1
    set_cursor(&mut executor, first_block, 1);

    // Toggle to SinglePage (should save stream state)
    let _ = executor.execute(Command::ToggleJournalStream);

    // Toggle back to JournalStream (should restore previous cursor)
    let _ = executor.execute(Command::ToggleJournalStream);

    // Cursor should be restored to the block we set earlier
    assert_eq!(cursor_block_id(&executor), first_block);
}

#[test]
fn test_move_down_within_block_uses_visual_lines() {
    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");
    let block_id = document.create_block();
    {
        let block = document.get_block_mut(&block_id).unwrap();
        block.text = TextBuffer::from_str("abcdefghijk");
    }
    document.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 2);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(4);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_id);

    let wrapped = executor.wrap_block_for(block_id).unwrap();
    let (line, x) = wrapped
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    assert_eq!(line, 1);
    assert_eq!(x, 2);
}

#[test]
fn test_move_down_in_framed_callout_wraps_with_the_frame_inset() {
    use crate::core::config::{BorderStyle, CalloutsConfig};

    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");
    let block_id = document.create_block_with_text("NOTE: aaa bbb cc");
    document.add_root_block_to_page(&page_key, block_id);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 2),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(14);

    // Bar-style callout: two columns go to the bar segment, so the first row
    // holds "NOTE: aaa " and the second "bbb cc".
    let wrapped = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped.rows.len(), 2);
    assert_eq!(wrapped.rows[1].start_byte, 10);

    // Framed: four columns go to the frame, the second row is still "bbb cc".
    let mut callouts = CalloutsConfig::default();
    callouts.note.border_style = BorderStyle::Single;
    executor.set_callouts_config(callouts, "• ");
    let wrapped = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped.rows[1].start_byte, 10);

    assert!(executor.execute(Command::MoveDown).success);
    assert_eq!(cursor_byte_offset(&executor), 12);
}

#[test]
fn test_move_down_in_bar_callout_wraps_with_the_bar_width() {
    use crate::core::config::CalloutsConfig;

    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");
    let block_id = document.create_block_with_text("NOTE: aaa bbb cc");
    document.add_root_block_to_page(&page_key, block_id);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 2),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(14);

    // Default bullet "• ": the bar segment takes two columns.
    let wrapped = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped.rows[1].start_byte, 10);

    // Bullet "-   ": the bar segment takes four columns, so "NOTE: aaa" wraps
    // before "bbb".
    executor.set_callouts_config(CalloutsConfig::default(), "-   ");
    let wrapped = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped.rows[1].start_byte, 10);
    executor.set_wrap_width(12);
    let wrapped = executor.wrap_block_for(block_id).unwrap();
    assert_eq!(wrapped.rows[1].start_byte, 6);

    assert!(executor.execute(Command::MoveDown).success);
    assert_eq!(cursor_byte_offset(&executor), 8);
}

#[test]
fn test_move_down_cross_block_uses_preferred_x() {
    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");

    let block1 = document.create_block();
    {
        let block = document.get_block_mut(&block1).unwrap();
        block.text = TextBuffer::from_str("abcd efgh");
    }

    let block2 = document.create_block();
    {
        let block = document.get_block_mut(&block2).unwrap();
        block.text = TextBuffer::from_str("xyz");
    }

    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let mut cursor = Cursor::new(block1, "abcd efgh".len());
    cursor.set_preferred_visual_x(3);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(4);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block2);
    assert_eq!(cursor_preferred_x(&executor), Some(3));

    let wrapped2 = executor.wrap_block_for(block2).unwrap();
    let (line, x) = wrapped2
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    assert_eq!(line, 0);
    assert!(x <= 3);
}

#[test]
fn test_preferred_visual_x_preserved_across_blocks() {
    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");

    let block1 = document.create_block();
    {
        let block = document.get_block_mut(&block1).unwrap();
        block.text = TextBuffer::from_str("abcd");
    }

    let block2 = document.create_block();
    {
        let block = document.get_block_mut(&block2).unwrap();
        block.text = TextBuffer::from_str("pq");
    }

    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let cursor = Cursor::new(block1, 1);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(2);

    // First Down sets preferred_visual_x based on current column
    executor.execute(Command::MoveDown);
    assert_eq!(cursor_preferred_x(&executor), Some(1));

    // Next Down moves to the next block and keeps preferred_visual_x
    executor.execute(Command::MoveDown);
    assert_eq!(cursor_block_id(&executor), block2);
    assert_eq!(cursor_preferred_x(&executor), Some(1));

    let wrapped2 = executor.wrap_block_for(block2).unwrap();
    let (line, x) = wrapped2
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    assert_eq!(line, 0);
    assert!(x <= 1);
}

#[test]
fn test_move_up_cross_day_in_journal_stream() {
    // Stream is displayed newest-first: Day 21 at top, Day 20 below.
    // MoveUp from Day 20 should go to Day 21 (newer day, visually above).
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();

    // Create two journal pages
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block();

    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    if let Some(block) = document.get_block_mut(&block_20) {
        block.text = TextBuffer::from_str("Day 20 content");
    }
    if let Some(block) = document.get_block_mut(&block_21) {
        block.text = TextBuffer::from_str("Day 21 content");
    }

    // Start cursor at first block of day 20 (older day, visually below)
    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Set up JournalStream mode with both days loaded
    use crate::core::view_mode::DateRange;
    let anchor = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let day_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: anchor,
        loaded_range: DateRange::new(day_20, anchor),
    };

    // MoveUp should cross to newer day (visually above)
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_21);
}

#[test]
fn test_move_down_cross_day_in_journal_stream() {
    // Stream is displayed newest-first: Day 21 at top, Day 20 below.
    // MoveDown from Day 21 should go to Day 20 (older day, visually below).
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();

    // Create two journal pages
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block();

    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    if let Some(block) = document.get_block_mut(&block_20) {
        block.text = TextBuffer::from_str("Day 20 content");
    }
    if let Some(block) = document.get_block_mut(&block_21) {
        block.text = TextBuffer::from_str("Day 21 content");
    }

    // Start cursor at last block of day 21 (newer day, visually at top)
    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Set up JournalStream mode with both days loaded
    use crate::core::view_mode::DateRange;
    let anchor = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let day_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: anchor,
        loaded_range: DateRange::new(day_20, anchor),
    };

    // MoveDown should cross to older day (visually below)
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_20);
}

#[test]
fn test_move_up_includes_empty_past_days_in_journal_stream() {
    // Per spec 11.5: Days with existing page files are shown even if empty.
    // Stream: Day 21 (content) -> Day 20 (empty but has file) -> Day 19 (content)
    // MoveUp from Day 19 should go to Day 20 (not skip it)
    use crate::core::view_mode::ViewMode;
    use chrono::FixedOffset;

    let mut document = Document::new();

    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_19 = PageKey::from_name(&name_19);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    document.get_or_create_page(name_19);
    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_19 = document.create_block();
    let block_20 = document.create_block(); // Empty block but page exists
    let block_21 = document.create_block();

    document.add_root_block_to_page(&key_19, block_19);
    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Only days 19 and 21 have content, day 20 is empty
    if let Some(block) = document.get_block_mut(&block_19) {
        block.text = TextBuffer::from_str("Day 19 content");
    }
    // block_20 stays empty (but page exists)
    if let Some(block) = document.get_block_mut(&block_21) {
        block.text = TextBuffer::from_str("Day 21 content");
    }

    // Start cursor at day 19 (oldest, visually at bottom)
    let cursor = Cursor::new(block_19, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Set "today" to Dec 21 via now_fn
    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2025-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    use crate::core::view_mode::DateRange;
    let day_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let day_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: day_21,
        loaded_range: DateRange::new(day_19, day_21),
    };

    // MoveUp should go to day 20 (empty but has file, not skipped)
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    assert_eq!(
        cursor_block_id(&executor),
        block_20,
        "Should navigate to empty day 20, not skip it"
    );
}

#[test]
fn test_move_up_to_empty_today_in_journal_stream() {
    // Scenario: Today (Dec 21) is empty, Yesterday (Dec 20) has content
    // MoveUp from Yesterday should go to Today (because Today is always shown)
    use crate::core::view_mode::ViewMode;
    use chrono::FixedOffset;

    let mut document = Document::new();

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block(); // Empty (today's placeholder)

    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Only yesterday has content, today is empty
    if let Some(block) = document.get_block_mut(&block_20) {
        block.text = TextBuffer::from_str("Yesterday's content");
    }
    // block_21 stays empty (today's placeholder)

    // Start cursor at first block of yesterday (visually below today)
    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Set "today" to Dec 21 via now_fn
    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2025-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    use crate::core::view_mode::DateRange;
    let day_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let day_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: day_21,
        loaded_range: DateRange::new(day_20, day_21),
    };

    // MoveUp should go to today (even though today is empty)
    let result = executor.execute(Command::MoveUp);
    assert!(result.success, "MoveUp should succeed");
    assert_eq!(
        cursor_block_id(&executor),
        block_21,
        "Cursor should be in today's empty block"
    );
}

#[test]
fn test_move_down_includes_empty_past_days_in_journal_stream() {
    // Per spec 11.5: Days with existing page files are shown even if empty.
    // Stream: Day 21 (content) -> Day 20 (empty but has file) -> Day 19 (content)
    // MoveDown from Day 21 should go to Day 20 (not skip it)
    use crate::core::view_mode::ViewMode;
    use chrono::FixedOffset;

    let mut document = Document::new();

    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_19 = PageKey::from_name(&name_19);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    document.get_or_create_page(name_19);
    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_19 = document.create_block();
    let block_20 = document.create_block(); // Empty block but page exists
    let block_21 = document.create_block();

    document.add_root_block_to_page(&key_19, block_19);
    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Only days 19 and 21 have content, day 20 is empty
    if let Some(block) = document.get_block_mut(&block_19) {
        block.text = TextBuffer::from_str("Day 19 content");
    }
    // block_20 stays empty (but page exists)
    if let Some(block) = document.get_block_mut(&block_21) {
        block.text = TextBuffer::from_str("Day 21 content");
    }

    // Start cursor at day 21 (newest, visually at top)
    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Set "today" to Dec 21 via now_fn
    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2025-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    use crate::core::view_mode::DateRange;
    let day_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let day_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: day_21,
        loaded_range: DateRange::new(day_19, day_21),
    };

    // MoveDown should go to day 20 (empty but has file, not skipped)
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(
        cursor_block_id(&executor),
        block_20,
        "Should navigate to empty day 20, not skip it"
    );
}

#[test]
fn test_move_up_stays_in_page_in_single_page_mode() {
    let mut document = Document::new();

    // Create two journal pages
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    document.get_or_create_page(name_20.clone());
    document.get_or_create_page(name_21.clone());

    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block();

    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Start cursor at first block of day 21
    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(80);

    // Default is SinglePage mode - MoveUp should NOT cross to previous day
    let result = executor.execute(Command::MoveUp);
    assert!(result.success);
    // Cursor should stay on block_21 (no previous block in this page)
    assert_eq!(cursor_block_id(&executor), block_21);
}

#[test]
fn test_toggle_journal_stream_from_single_page() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let page_key = PageKey::from_name(&name_21);
    document.get_or_create_page(name_21);
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Start in SinglePage mode
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));

    // Toggle to JournalStream
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);
    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));

    // Toggle back to SinglePage
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));
}

#[test]
fn test_toggle_journal_stream_preserves_anchor_date() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let date_15 = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let name_15 = crate::core::journal::format_journal_filename(date_15);
    let page_key = PageKey::from_name(&name_15);
    document.get_or_create_page(name_15);
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Toggle to JournalStream - per spec 11.2, anchor_date should be Today (not current page date)
    executor.execute(Command::ToggleJournalStream);

    if let ViewMode::JournalStream { anchor_date, .. } = executor.view_mode {
        // Per spec 11.2: anchor_date = Today (current OS date)
        // The executor uses a fixed today_date() for testing
        let expected_today = executor.today_date();
        assert_eq!(anchor_date, expected_today);
    } else {
        panic!("Expected JournalStream mode");
    }

    // Toggle back - should return to Today page (not 2025-12-15)
    executor.execute(Command::ToggleJournalStream);

    if let ViewMode::SinglePage(key) = &executor.view_mode {
        // Cursor should be in Today's page (where it was placed when stream opened)
        let expected_today = executor.today_date();
        let expected_name = crate::core::journal::format_journal_filename(expected_today);
        assert_eq!(key.as_str(), expected_name);
    } else {
        panic!("Expected SinglePage mode");
    }
}

#[test]
fn test_jump_to_previous_day_in_stream() {
    // Stream is displayed newest-first: Day 21 at top, Day 20 below.
    // JumpToPreviousDay (Ctrl+Up) from Day 20 should go to Day 21 (newer, visually above).
    use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};

    let mut document = Document::new();

    // Create two journal pages: Dec 20 and Dec 21
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);
    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Start cursor on Dec 20 (older day, visually below)
    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Set up JournalStream mode with both days loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::new(date_20, date_21),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: key_20,
    });

    // Jump to previous day (visually above = newer day)
    let result = executor.execute(Command::JumpToPreviousDay);
    assert!(result.success);

    // Cursor should now be on block_21 (newer day)
    assert_eq!(cursor_block_id(&executor), block_21);
    assert_eq!(cursor_byte_offset(&executor), 0);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent,
        "jumping to normal day content must leave Backlinks context"
    );

    // Anchor should be updated to Dec 21
    if let ViewMode::JournalStream { anchor_date, .. } = executor.view_mode {
        assert_eq!(anchor_date, date_21);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_jump_to_next_day_in_stream() {
    // Stream is displayed newest-first: Day 21 at top, Day 20 below.
    // JumpToNextDay (Ctrl+Down) from Day 21 should go to Day 20 (older, visually below).
    use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};

    let mut document = Document::new();

    // Create two journal pages: Dec 20 and Dec 21
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);
    document.get_or_create_page(name_20);
    document.get_or_create_page(name_21);

    let block_20 = document.create_block();
    let block_21 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);
    document.add_root_block_to_page(&key_21, block_21);

    // Start cursor on Dec 21 (newer day, visually at top)
    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Set up JournalStream mode with both days loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_20, date_21),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: key_21,
    });

    // Jump to next day (visually below = older day)
    let result = executor.execute(Command::JumpToNextDay);
    assert!(result.success);

    // Cursor should now be on block_20 (older day)
    assert_eq!(cursor_block_id(&executor), block_20);
    assert_eq!(cursor_byte_offset(&executor), 0);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent,
        "jumping to normal day content must leave Backlinks context"
    );

    // Anchor should be updated to Dec 20
    if let ViewMode::JournalStream { anchor_date, .. } = executor.view_mode {
        assert_eq!(anchor_date, date_20);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_jump_to_previous_day_at_boundary_fails() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create only Dec 21
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    let key_21 = PageKey::from_name(&name_21);
    document.get_or_create_page(name_21);
    let block_21 = document.create_block();
    document.add_root_block_to_page(&key_21, block_21);

    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Only Dec 21 is loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::single(date_21),
    };

    // Jump to previous day should fail (Dec 20 not loaded)
    let result = executor.execute(Command::JumpToPreviousDay);
    assert!(!result.success);

    // Cursor should stay on block_21
    assert_eq!(cursor_block_id(&executor), block_21);
}

#[test]
fn test_jump_commands_fail_in_single_page_mode() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let page_key = PageKey::from_name("notes");
    document.get_or_create_page("notes".to_string());
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Both jump commands should fail in SinglePage mode
    let result = executor.execute(Command::JumpToPreviousDay);
    assert!(!result.success);

    let result = executor.execute(Command::JumpToNextDay);
    assert!(!result.success);
}

#[test]
fn test_jump_to_journal_date_from_single_page() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let page_key = PageKey::from_name("notes");
    document.get_or_create_page("notes".to_string());
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Jump to a specific date
    let target_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let result = executor.execute(Command::JumpToJournalDate { date: target_date });
    assert!(result.success);

    // Should now be in JournalStream mode
    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        assert_eq!(*anchor_date, target_date);
        assert!(loaded_range.contains(target_date));
    } else {
        panic!("Expected JournalStream mode");
    }

    // Cursor should be on first block of target day
    let target_name = crate::core::journal::format_journal_filename(target_date);
    let page = executor.document.get_page_by_name(&target_name).unwrap();
    assert_eq!(cursor_block_id(&executor), page.root_blocks[0]);
}

#[test]
fn test_jump_to_journal_date_extends_range() {
    use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};

    let mut document = Document::new();

    // Create Dec 20 page
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let key_20 = PageKey::from_name(&name_20);
    document.get_or_create_page(name_20);
    let block_20 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);

    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Start in JournalStream with only Dec 20 loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: key_20,
    });

    // Jump to Dec 15 - should extend range backward
    let date_15 = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let result = executor.execute(Command::JumpToJournalDate { date: date_15 });
    assert!(result.success);

    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        assert_eq!(*anchor_date, date_15);
        assert!(loaded_range.contains(date_15));
        assert!(loaded_range.contains(date_20)); // Original date still in range
    } else {
        panic!("Expected JournalStream mode");
    }
    let target_page = executor
        .document
        .get_page_by_name(&crate::core::journal::format_journal_filename(date_15))
        .unwrap();
    assert_eq!(cursor_block_id(&executor), target_page.root_blocks[0]);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent,
        "jumping to normal day content must leave Backlinks context"
    );
}

#[test]
fn test_jump_to_journal_date_creates_page_if_missing() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    document.get_or_create_page("notes".to_string());
    let page_key = PageKey::from_name("notes");
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Jump to a date that doesn't have a page yet
    let target_date = chrono::NaiveDate::from_ymd_opt(2025, 11, 1).unwrap();
    let result = executor.execute(Command::JumpToJournalDate { date: target_date });
    assert!(result.success);

    // Page should have been created
    let target_name = crate::core::journal::format_journal_filename(target_date);
    let page = executor.document.get_page_by_name(&target_name);
    assert!(page.is_some());
    assert!(!page.unwrap().root_blocks.is_empty());
}

#[test]
fn test_extend_stream_upward_loads_newer_days() {
    // Stream is displayed newest-first: newer days at top.
    // ExtendStreamUpward loads NEWER days (visually above).
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create Dec 10 page
    let date_10 = chrono::NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let name_10 = crate::core::journal::format_journal_filename(date_10);
    let key_10 = PageKey::from_name(&name_10);
    document.get_or_create_page(name_10);
    let block_10 = document.create_block();
    document.add_root_block_to_page(&key_10, block_10);

    let cursor = Cursor::new(block_10, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Start in JournalStream with only Dec 10 loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_10,
        loaded_range: DateRange::single(date_10),
    };

    // Extend upward (loads newer days)
    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(result.success);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        // Should now include Dec 10-17 (7 days forward)
        let date_17 = chrono::NaiveDate::from_ymd_opt(2025, 12, 17).unwrap();
        assert!(loaded_range.contains(date_10));
        assert!(loaded_range.contains(date_17));
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_extend_stream_downward_loads_older_days() {
    // Stream is displayed newest-first: older days at bottom.
    // ExtendStreamDownward loads OLDER days (visually below).
    // Per spec 12.2: Load next 7 ENTRIES (days with files), not 7 calendar days.
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create pages for Dec 20, 19, 18, 16, 15, 13, 12, 10, 9, 8
    // (sparse files to test entry-based loading)
    let dates = vec![20, 19, 18, 16, 15, 13, 12, 10, 9, 8];
    for day in &dates {
        let date = chrono::NaiveDate::from_ymd_opt(2025, 12, *day).unwrap();
        let page_name = crate::core::journal::format_journal_filename(date);
        let key = PageKey::from_name(&page_name);
        document.get_or_create_page(page_name);
        let block = document.create_block();
        document.add_root_block_to_page(&key, block);
    }

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let key_20 = PageKey::from_name(&name_20);
    let block_20 = document.get_page(&key_20).unwrap().root_blocks[0];
    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Start in JournalStream with only Dec 20 loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };

    // Extend downward (loads next 7 entries: 19, 18, 16, 15, 13, 12, 10)
    let result = executor.execute(Command::ExtendStreamDownward);
    assert!(result.success);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        // Should now include Dec 10-20 (oldest entry = 10, newest = 20)
        let date_10 = chrono::NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
        let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
        assert!(
            loaded_range.contains(date_10),
            "Should contain Dec 10 (oldest loaded entry)"
        );
        assert!(
            loaded_range.contains(date_20),
            "Should contain Dec 20 (original entry)"
        );

        // Verify range boundaries
        assert_eq!(
            loaded_range.start, date_10,
            "Range should start at oldest entry (Dec 10)"
        );
        assert_eq!(
            loaded_range.end, date_20,
            "Range should end at original anchor (Dec 20)"
        );
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_extend_stream_upward_stops_at_today() {
    // ExtendStreamUpward loads newer days but stops at today.
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create yesterday's page
    let yesterday = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let name_yesterday = crate::core::journal::format_journal_filename(yesterday);
    let key = PageKey::from_name(&name_yesterday);
    document.get_or_create_page(name_yesterday);
    let block = document.create_block();
    document.add_root_block_to_page(&key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Start with yesterday
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: yesterday,
        loaded_range: DateRange::single(yesterday),
    };

    // Extend upward - should include today (2025-12-21)
    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(result.success);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        // Today is 2025-12-21, so it should stop there
        let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
        assert!(loaded_range.contains(today));
        // But not Dec 28 (7 days forward would be Dec 27)
        let future = chrono::NaiveDate::from_ymd_opt(2025, 12, 28).unwrap();
        assert!(!loaded_range.contains(future));
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_extend_stream_upward_crosses_sparse_gap_to_next_existing_days() {
    use crate::core::view_mode::{DateRange, ViewMode};
    use chrono::FixedOffset;

    let mut document = Document::new();

    let old_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let newer_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    for date in [old_date, newer_date, today] {
        let name = crate::core::journal::format_journal_filename(date);
        let key = PageKey::from_name(&name);
        document.get_or_create_page(name);
        let block = document.create_block();
        document.add_root_block_to_page(&key, block);
    }

    let old_name = crate::core::journal::format_journal_filename(old_date);
    let old_key = PageKey::from_name(&old_name);
    let old_block = document.get_page(&old_key).unwrap().root_blocks[0];

    let cursor = Cursor::new(old_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = || {
        chrono::DateTime::parse_from_rfc3339("2025-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: old_date,
        loaded_range: DateRange::single(old_date),
    };

    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(result.success);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.start, old_date);
        assert_eq!(loaded_range.end, today);
        assert!(
            loaded_range.contains(newer_date),
            "Range should bridge sparse gaps to the next existing newer day"
        );
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_extend_stream_fails_in_single_page_mode() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let page_key = PageKey::from_name("notes");
    document.get_or_create_page("notes".to_string());
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Both extend commands should fail in SinglePage mode
    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(!result.success);

    let result = executor.execute(Command::ExtendStreamDownward);
    assert!(!result.success);
}

#[test]
fn test_check_stream_extension_at_oldest_boundary() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create Dec 19 and Dec 20 pages (Dec 19 is oldest, Dec 20 is newest)
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let key_19 = PageKey::from_name(&name_19);
    document.get_or_create_page(name_19);
    let block_19 = document.create_block();
    document.add_root_block_to_page(&key_19, block_19);

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let key_20 = PageKey::from_name(&name_20);
    document.get_or_create_page(name_20);
    let block_20 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);

    // Cursor on last block of oldest day (Dec 19)
    let cursor = Cursor::new(block_19, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::new(date_19, date_20),
    };

    // Per spec 12.2: When cursor reaches last block of oldest day, load older days (downward)
    let cmd = executor.check_stream_extension();
    assert!(matches!(cmd, Some(Command::ExtendStreamDownward)));
}

#[test]
fn test_check_stream_extension_at_newest_boundary() {
    use crate::core::view_mode::{DateRange, ViewMode};
    use chrono::FixedOffset;

    let mut document = Document::new();

    // Create Dec 20 page with one block (before today)
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let key_20 = PageKey::from_name(&name_20);
    document.get_or_create_page(name_20);
    let block = document.create_block();
    document.add_root_block_to_page(&key_20, block);

    // Cursor on first block of newest day (before today)
    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Set "today" to Dec 21 via now_fn
    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2025-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };

    // When cursor reaches first block of newest day (and newest < today), load newer days (upward)
    let cmd = executor.check_stream_extension();
    assert!(matches!(cmd, Some(Command::ExtendStreamUpward)));
}

#[test]
fn test_check_stream_extension_in_middle_returns_none() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create 3 days: Dec 18, 19, 20
    for day in 18..=20 {
        let date = chrono::NaiveDate::from_ymd_opt(2025, 12, day).unwrap();
        let name = crate::core::journal::format_journal_filename(date);
        let key = PageKey::from_name(&name);
        document.get_or_create_page(name);
        let block = document.create_block();
        document.add_root_block_to_page(&key, block);
    }

    // Cursor on Dec 19 (middle day)
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let key_19 = PageKey::from_name(&name_19);
    let block_19 = document.get_page(&key_19).unwrap().root_blocks[0];
    let cursor = Cursor::new(block_19, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let date_18 = chrono::NaiveDate::from_ymd_opt(2025, 12, 18).unwrap();
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_19,
        loaded_range: DateRange::new(date_18, date_20),
    };

    // Should not trigger any extension
    let cmd = executor.check_stream_extension();
    assert!(cmd.is_none());
}

#[test]
fn test_check_stream_extension_returns_none_in_single_page() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();
    let page_key = PageKey::from_name("notes");
    document.get_or_create_page("notes".to_string());
    let block = document.create_block();
    document.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(page_key);

    // Should return None in SinglePage mode
    let cmd = executor.check_stream_extension();
    assert!(cmd.is_none());
}

#[test]
fn test_nav3_scroll_top_restored_on_page_switch() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page1 with a block
    let page_key = crate::core::document::PageKey::from_name("page1");
    let _ = executor.document.get_or_create_page("page1".to_string());
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);
    if let Some(b) = executor.document.get_block_mut(&block) {
        b.insert_text(0, "test");
    }

    // Set view mode and cursor, then save state with scroll_top=42
    executor.view_mode = ViewMode::single_page(page_key.clone());
    set_cursor(&mut executor, block, 2);
    executor.save_current_view_state(42);

    // Create another page to navigate to
    let _ = executor.document.get_or_create_page("other".to_string());

    // Navigate away
    let _ = executor.execute(Command::OpenPageByName {
        query: "other".to_string(),
    });

    // Navigate back
    let result = executor.execute(Command::OpenPageByName {
        query: "page1".to_string(),
    });

    // Should have restored scroll_top
    assert_eq!(result.restored_scroll_top, Some(42));
}

#[test]
fn test_nav3_preferred_visual_x_restored() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create page1 with a block
    let page_key = crate::core::document::PageKey::from_name("page1");
    let _ = executor.document.get_or_create_page("page1".to_string());
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);
    if let Some(b) = executor.document.get_block_mut(&block) {
        b.insert_text(0, "test");
    }

    // Set view mode and cursor with preferred_visual_x
    executor.view_mode = ViewMode::single_page(page_key.clone());
    let mut cursor = Cursor::new(block, 2);
    cursor.set_preferred_visual_x(5);
    executor.editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    executor.save_current_view_state(0);

    // Create another page to navigate to
    let _ = executor.document.get_or_create_page("other".to_string());

    // Navigate away
    let _ = executor.execute(Command::OpenPageByName {
        query: "other".to_string(),
    });

    // Navigate back
    let _ = executor.execute(Command::OpenPageByName {
        query: "page1".to_string(),
    });

    // Should have restored preferred_visual_x
    assert_eq!(cursor_preferred_x(&executor), Some(5));
}

#[test]
fn test_nav3_journal_stream_scroll_top_restored() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Enter JournalStream
    let _ = executor.execute(Command::ToggleJournalStream);

    // Save state with scroll_top=100
    executor.save_current_view_state(100);

    // Toggle to SinglePage
    let _ = executor.execute(Command::ToggleJournalStream);

    // Toggle back to JournalStream
    let result = executor.execute(Command::ToggleJournalStream);

    // Should have restored scroll_top
    assert_eq!(result.restored_scroll_top, Some(100));
}

#[test]
fn test_nav_history_open_link_at_index_from_journal_stream_pushes_history() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let journal_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(journal_date);
    let journal_key = PageKey::from_name(&journal_name);
    executor.document.get_or_create_page(journal_name);

    let journal_block = executor.document.create_block();
    executor
        .document
        .get_block_mut(&journal_block)
        .unwrap()
        .insert_text(0, "[[TargetPage]]");
    executor
        .document
        .add_root_block_to_page(&journal_key, journal_block);

    let target_key = PageKey::from_name("TargetPage");
    executor
        .document
        .ensure_page_with_root_block("TargetPage")
        .unwrap();

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: journal_date,
        loaded_range: DateRange::single(journal_date),
    };
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(journal_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.save_current_view_state(0);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(ref k) if k == &target_key));

    let result = executor.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date,
            loaded_range
        } if anchor_date == journal_date && loaded_range == DateRange::single(journal_date)
    ));
}

#[test]
fn test_nav_history_restores_exact_journal_stream_anchor_and_range() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let older_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let newer_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let older_key = PageKey::from_name(&crate::core::journal::format_journal_filename(older_date));
    let newer_key = PageKey::from_name(&crate::core::journal::format_journal_filename(newer_date));
    executor
        .document
        .get_or_create_page(crate::core::journal::format_journal_filename(older_date));
    executor
        .document
        .get_or_create_page(crate::core::journal::format_journal_filename(newer_date));

    let older_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_block);
    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);

    executor
        .document
        .ensure_page_with_root_block("Regular")
        .unwrap();
    let regular_key = PageKey::from_name("Regular");

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    set_cursor(&mut executor, older_block, 0);
    executor.save_current_view_state(0);

    let result = executor.execute(Command::OpenPageByName {
        query: "Regular".to_string(),
    });
    assert!(result.success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(ref k) if k == &regular_key));

    let result = executor.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date,
            loaded_range
        } if anchor_date == newer_date
            && loaded_range == DateRange::new(older_date, newer_date)
    ));
}

#[test]
fn test_nav3_property_target_scroll_top_restored() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let source_key = PageKey::from_name("Notes");
    executor.document.get_or_create_page("Notes".to_string());
    executor
        .document
        .add_property_block(&source_key, "status:: Open");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let _ = executor.execute(Command::OpenPageByName {
        query: "property:status".to_string(),
    });
    executor.save_current_view_state(77);

    let _ = executor.execute(Command::OpenPageByName {
        query: "Notes".to_string(),
    });

    let result = executor.execute(Command::OpenPageByName {
        query: "property:status".to_string(),
    });

    assert_eq!(result.restored_scroll_top, Some(77));
    assert!(matches!(
        executor.view_mode,
        ViewMode::PropertyKeyTarget { ref property_key } if property_key == "status"
    ));
}

#[test]
fn test_nav3_property_target_selected_row_restored() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let notes = PageKey::from_name("Notes");
    let ideas = PageKey::from_name("Ideas");
    executor.document.get_or_create_page("Notes".to_string());
    executor.document.get_or_create_page("Ideas".to_string());
    executor
        .document
        .add_property_block(&notes, "status:: Open");
    executor
        .document
        .add_property_block(&ideas, "status:: Closed");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let _ = executor.execute(Command::OpenPageByName {
        query: "property:status".to_string(),
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    executor.save_current_view_state(12);

    let _ = executor.execute(Command::OpenPageByName {
        query: "Notes".to_string(),
    });

    let result = executor.execute(Command::OpenPageByName {
        query: "property:status".to_string(),
    });

    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(12));
    assert_eq!(executor.property_browse_row_position(), Some(1));
}

#[test]
fn pck11e_view_state_and_history_restore_row_position() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    for name in ["Area/Alpha", "Area/Beta", "Other"] {
        executor.document.get_or_create_page(name.to_string());
    }
    let other = PageKey::from_name("Other");
    let other_block = executor.document.create_block_with_text("other");
    executor
        .document
        .add_root_block_to_page(&other, other_block);
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Area".into()
            })
            .success
    );
    assert!(executor.execute(Command::SelectNextBlock).success);
    executor.save_current_view_state(27);
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Other".into()
            })
            .success
    );
    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::NamespaceTarget(PageKey::from_name("Area"))
    );
    assert_eq!(executor.namespace_tag_row_position(), Some(1));
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
}

#[test]
fn stream_backlinks_context_restore_keeps_descendant_and_resets_stale() {
    use crate::core::view_mode::{DateRange, StreamCursorContext};
    use crate::core::view_state::{JournalStreamViewState, ViewState};

    let host_date = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let source_date = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let host = PageKey::from_name(&crate::core::journal::format_journal_filename(host_date));
    let source = PageKey::from_name(&crate::core::journal::format_journal_filename(source_date));
    let mut document = Document::new();
    document.get_or_create_page(host.as_str().to_string());
    document.get_or_create_page(source.as_str().to_string());
    let host_block = document.create_block_with_text("host");
    document.add_root_block_to_page(&host, host_block);
    let second_host_block = document.create_block_with_text("second");
    document.add_root_block_to_page(&host, second_host_block);
    let backlink = document.create_block_with_text(&format!("See [[{}]]", host.as_str()));
    document.add_root_block_to_page(&source, backlink);
    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(backlink));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        index,
        1000,
    );
    let range = DateRange::new(source_date, host_date);
    let make_state = |block| {
        ViewState::new(
            EditorMode::Select {
                selected_block: Some(block),
                multi_block_selection: None,
                table_row_selection: None,
            },
            3,
            None,
        )
        .with_journal_stream_state(Some(JournalStreamViewState {
            anchor_date: host_date,
            loaded_range: range.clone(),
            stream_cursor_context: StreamCursorContext::Backlinks {
                host_page_key: host.clone(),
            },
        }))
    };

    executor
        .view_state_store
        .insert(ViewTarget::JournalStream, make_state(child));
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::JournalStream),
        Some(3)
    );
    assert_eq!(executor.selected_block(), Some(child));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::Backlinks {
            host_page_key: host.clone()
        }
    );

    executor
        .view_state_store
        .insert(ViewTarget::JournalStream, make_state(second_host_block));
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::JournalStream),
        Some(3)
    );
    // The first content block of the anchor day, in Select mode.
    assert_eq!(executor.selected_block(), Some(host_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

/// Stored stream views whose cursor cannot be restored: a lost block with the
/// anchor day outside the loaded range, a block which is now on a normal page,
/// and no selection in a Backlinks section.
#[test]
fn stream_view_state_restore_places_the_cursor_on_a_loaded_day() {
    use crate::core::view_mode::{DateRange, StreamCursorContext};
    use crate::core::view_state::{JournalStreamViewState, ViewState};

    let day = |day| chrono::NaiveDate::from_ymd_opt(2026, 1, day).unwrap();
    let older = PageKey::from_name(&crate::core::journal::format_journal_filename(day(1)));
    let other = PageKey::from_name("Other");
    let mut document = Document::new();
    document.get_or_create_page(older.as_str().to_string());
    document.get_or_create_page("Other".to_string());
    let older_block = document.create_block_with_text("older");
    document.add_root_block_to_page(&older, older_block);
    let other_block = document.create_block_with_text("other");
    document.add_root_block_to_page(&other, other_block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(older_block, 0),
        index,
        1000,
    );
    let backlinks = StreamCursorContext::Backlinks {
        host_page_key: other.clone(),
    };
    let edit = |block| EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    };
    let nothing = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    for (mode, context) in [
        (edit(BlockId::new()), StreamCursorContext::MainContent),
        (edit(other_block), StreamCursorContext::MainContent),
        (nothing, backlinks),
    ] {
        let state = ViewState::new(mode.clone(), 0, None).with_journal_stream_state(Some(
            JournalStreamViewState {
                anchor_date: day(3),
                loaded_range: DateRange::new(day(1), day(2)),
                stream_cursor_context: context,
            },
        ));
        executor
            .view_state_store
            .insert(ViewTarget::JournalStream, state);
        let pages = executor.document.pages().count();

        executor.restore_view_state_for(&ViewTarget::JournalStream);

        assert_eq!(executor.editor_mode(), edit(older_block), "{mode:?}");
        assert_eq!(executor.document.pages().count(), pages, "{mode:?}");
    }
}

#[test]
fn stream_backlinks_context_restore_in_edit_mode_keeps_journal_cursor_only() {
    use crate::core::view_mode::{DateRange, StreamCursorContext};
    use crate::core::view_state::{JournalStreamViewState, ViewState};

    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal = PageKey::from_name(&journal_name);
    let other = PageKey::from_name("Other");
    let mut document = Document::new();
    document.get_or_create_page(journal_name);
    document.get_or_create_page("Other".to_string());
    let journal_block = document.create_block_with_text("journal");
    document.add_root_block_to_page(&journal, journal_block);
    let other_block = document.create_block_with_text("other");
    document.add_root_block_to_page(&other, other_block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(journal_block, 0),
        index,
        1000,
    );
    let make_state = |block| {
        ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(block, 0),
                char_selection: None,
            },
            5,
            None,
        )
        .with_journal_stream_state(Some(JournalStreamViewState {
            anchor_date: date,
            loaded_range: DateRange::single(date),
            stream_cursor_context: StreamCursorContext::Backlinks {
                host_page_key: PageKey::from_name("Host"),
            },
        }))
    };

    executor
        .view_state_store
        .insert(ViewTarget::JournalStream, make_state(journal_block));
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::JournalStream),
        Some(5)
    );
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    executor
        .view_state_store
        .insert(ViewTarget::JournalStream, make_state(other_block));
    assert_eq!(
        executor.restore_view_state_for(&ViewTarget::JournalStream),
        Some(5)
    );
    // The first content block of the anchor day, still in Edit mode.
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit { cursor, .. }
            if cursor.block_id == journal_block && cursor.byte_offset == 0
    ));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}
