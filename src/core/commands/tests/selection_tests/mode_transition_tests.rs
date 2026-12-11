use super::*;

// ===== CHAR-03: Mode Transition on Block Boundary Crossing =====

#[test]
fn test_extend_selection_up_at_block_boundary_switches_to_select_mode() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create two blocks
    let page_key = crate::core::document::PageKey::from_name("default");
    let block1 = executor.document.create_block();
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);
    executor.document.add_root_block_to_page(&page_key, block2);

    // Add text to both blocks
    executor
        .document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "First block");
    executor
        .document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Second block");

    // Position cursor at start of second block (first visual line)
    set_cursor(&mut executor, block2, 0);

    // Execute ExtendSelectionUp (should cross block boundary)
    let result = executor.execute(Command::ExtendSelectionUp);
    assert!(result.success);

    // Verify mode switched to Select with multi-block selection (both blocks selected)
    // Per spec §11.3: "Both blocks (start block and target block) become selected"
    match &executor.editor_mode {
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } => {
            // selected_block is the anchor (original block)
            assert_eq!(*selected_block, Some(block2));
            // Multi-block selection includes both blocks
            let mbs = multi_block_selection
                .as_ref()
                .expect("Expected multi-block selection");
            assert_eq!(mbs.anchor_block_id, block2);
            assert_eq!(mbs.selected_block_ids.len(), 2);
            assert!(mbs.selected_block_ids.contains(&block1));
            assert!(mbs.selected_block_ids.contains(&block2));
        }
        _ => panic!("Expected Select mode, got {:?}", executor.editor_mode),
    }
}

#[test]
fn test_extend_selection_down_at_block_boundary_switches_to_select_mode() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Create two blocks
    let page_key = crate::core::document::PageKey::from_name("default");
    let block1 = executor.document.create_block();
    let block2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block1);
    executor.document.add_root_block_to_page(&page_key, block2);

    // Add text to both blocks
    executor
        .document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "First block");
    executor
        .document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Second block");

    // Position cursor at end of first block (last visual line)
    let block1_len = executor
        .document
        .get_block(&block1)
        .unwrap()
        .text
        .len_bytes();
    set_cursor(&mut executor, block1, block1_len);

    // Execute ExtendSelectionDown (should cross block boundary)
    let result = executor.execute(Command::ExtendSelectionDown);
    assert!(result.success);

    // Verify mode switched to Select with multi-block selection (both blocks selected)
    // Per spec §11.3: "Both blocks (start block and target block) become selected"
    match &executor.editor_mode {
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } => {
            // selected_block is the anchor (original block)
            assert_eq!(*selected_block, Some(block1));
            // Multi-block selection includes both blocks
            let mbs = multi_block_selection
                .as_ref()
                .expect("Expected multi-block selection");
            assert_eq!(mbs.anchor_block_id, block1);
            assert_eq!(mbs.selected_block_ids.len(), 2);
            assert!(mbs.selected_block_ids.contains(&block1));
            assert!(mbs.selected_block_ids.contains(&block2));
        }
        _ => panic!("Expected Select mode, got {:?}", executor.editor_mode),
    }
}

#[test]
fn test_extend_selection_up_at_first_block_is_noop() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Get the default block (only block in page)
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Only block");

    // Position cursor at start of block
    set_cursor(&mut executor, block_id, 0);

    // Execute ExtendSelectionUp (no previous block)
    let result = executor.execute(Command::ExtendSelectionUp);
    assert!(result.success);

    // Verify mode stayed in Edit (no mode transition)
    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Expected Edit mode, got {:?}", executor.editor_mode),
    }
}

#[test]
fn test_extend_selection_down_at_last_block_is_noop() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    // Get the default block (only block in page)
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Only block");

    // Position cursor at end of block
    let block_len = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text
        .len_bytes();
    set_cursor(&mut executor, block_id, block_len);

    // Execute ExtendSelectionDown (no next block)
    let result = executor.execute(Command::ExtendSelectionDown);
    assert!(result.success);

    // Verify mode stayed in Edit (no mode transition)
    match &executor.editor_mode {
        EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, block_len);
        }
        _ => panic!("Expected Edit mode, got {:?}", executor.editor_mode),
    }
}
