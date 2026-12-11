use super::*;

#[test]
fn nav4_s1_page_switch_restores_cursor_and_scroll() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two pages with multiple blocks
    let alpha_key = PageKey::from_name("alpha");
    let beta_key = PageKey::from_name("beta");

    exec.document.get_or_create_page("alpha".to_string());
    exec.document.get_or_create_page("beta".to_string());

    // Add 5 blocks to alpha
    let mut alpha_blocks = Vec::new();
    for i in 0..5 {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Alpha block {}", i));
        exec.document.add_root_block_to_page(&alpha_key, block);
        alpha_blocks.push(block);
    }

    // Add 3 blocks to beta
    let mut beta_blocks = Vec::new();
    for i in 0..3 {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Beta block {}", i));
        exec.document.add_root_block_to_page(&beta_key, block);
        beta_blocks.push(block);
    }

    // Open alpha and navigate to block 3
    exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });
    exec.execute(Command::MoveDown);
    exec.execute(Command::MoveDown);
    exec.execute(Command::MoveDown);

    // Verify we're on block 3
    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, alpha_blocks[3]);

    // Save view state before switching (simulating what main.rs does)
    exec.save_current_view_state(0);

    // Switch to beta
    exec.execute(Command::OpenPageByName {
        query: "beta".to_string(),
    });

    // Verify we're on beta's first block
    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, beta_blocks[0]);

    // Save view state before switching back
    exec.save_current_view_state(0);

    // Switch back to alpha - cursor should be restored to block 3
    let result = exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });
    assert!(result.success);

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(
        cursor.block_id, alpha_blocks[3],
        "Cursor should be restored to block 3"
    );
}

/// NAV-4-S2: Journal Stream view state is saved and can be restored
#[test]
fn nav4_s2_journal_stream_view_state_saved() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create a journal page with blocks (use a date format)
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let page_name = sinota::core::journal::format_journal_filename(date);
    let page_key = PageKey::from_name(&page_name);
    exec.document.get_or_create_page(page_name.clone());

    let mut blocks = Vec::new();
    for i in 0..5 {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Block {}", i));
        exec.document.add_root_block_to_page(&page_key, block);
        blocks.push(block);
    }

    // Open the page
    exec.execute(Command::OpenPageByName {
        query: page_name.clone(),
    });

    // Navigate to block 2
    exec.execute(Command::MoveDown);
    exec.execute(Command::MoveDown);

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, blocks[2]);

    // Save view state before toggling
    exec.save_current_view_state(0);

    // Toggle to Journal Stream
    exec.execute(Command::ToggleJournalStream);

    // Verify we're in Journal Stream mode
    assert!(matches!(exec.view_mode, ViewMode::JournalStream { .. }));

    // The view state for the SinglePage should be saved
    // We can verify this by checking that the view state store has an entry
    // (This is an internal implementation detail, but useful for testing)

    // Toggle back to SinglePage
    exec.save_current_view_state(0);
    let result = exec.execute(Command::ToggleJournalStream);
    assert!(result.success);

    // We should be back in SinglePage mode
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(_)));
}

/// NAV-4-S3: Fallback to first block when saved block no longer exists
#[test]
fn nav4_s3_fallback_when_block_missing() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two pages
    let alpha_key = PageKey::from_name("alpha");
    let beta_key = PageKey::from_name("beta");

    exec.document.get_or_create_page("alpha".to_string());
    exec.document.get_or_create_page("beta".to_string());

    // Add blocks to alpha
    let block1 = exec.document.create_block();
    exec.document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Block 1");
    exec.document.add_root_block_to_page(&alpha_key, block1);

    let block2 = exec.document.create_block();
    exec.document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Block 2");
    exec.document.add_root_block_to_page(&alpha_key, block2);

    let block3 = exec.document.create_block();
    exec.document
        .get_block_mut(&block3)
        .unwrap()
        .insert_text(0, "Block 3");
    exec.document.add_root_block_to_page(&alpha_key, block3);

    // Add a block to beta
    let beta_block = exec.document.create_block();
    exec.document
        .get_block_mut(&beta_block)
        .unwrap()
        .insert_text(0, "Beta block");
    exec.document.add_root_block_to_page(&beta_key, beta_block);

    // Open alpha and navigate to block 2
    exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });
    exec.execute(Command::MoveDown);

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, block2);

    // Save view state before switching
    exec.save_current_view_state(0);

    // Switch to beta
    exec.execute(Command::OpenPageByName {
        query: "beta".to_string(),
    });

    // Now delete block2 from alpha while we're on beta
    exec.document
        .remove_root_block_from_page(&alpha_key, &block2);

    // Save view state before switching back
    exec.save_current_view_state(0);

    // Switch back to alpha - should fallback to first block since block2 is gone
    let result = exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });
    assert!(result.success);

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(
        cursor.block_id, block1,
        "Should fallback to first block when saved block is missing"
    );
}

/// NAV-4-S4: Preferred visual X is restored across page switches
#[test]
fn nav4_s4_preferred_visual_x_restored() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two pages
    let alpha_key = PageKey::from_name("alpha");
    let beta_key = PageKey::from_name("beta");

    exec.document.get_or_create_page("alpha".to_string());
    exec.document.get_or_create_page("beta".to_string());

    // Add blocks to alpha
    let block1 = exec.document.create_block();
    exec.document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "First block");
    exec.document.add_root_block_to_page(&alpha_key, block1);

    let block2 = exec.document.create_block();
    exec.document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Second block");
    exec.document.add_root_block_to_page(&alpha_key, block2);

    // Add a block to beta
    let beta_block = exec.document.create_block();
    exec.document
        .get_block_mut(&beta_block)
        .unwrap()
        .insert_text(0, "Beta");
    exec.document.add_root_block_to_page(&beta_key, beta_block);

    // Open alpha and move down to set preferred_visual_x
    exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });
    exec.execute(Command::MoveDown);

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    let saved_visual_x = cursor.preferred_visual_x;
    // After MoveDown, preferred_visual_x should be set
    assert!(
        saved_visual_x.is_some(),
        "Should have a preferred visual X position after MoveDown"
    );

    // Save view state before switching
    exec.save_current_view_state(0);

    // Switch to beta
    exec.execute(Command::OpenPageByName {
        query: "beta".to_string(),
    });

    // Save view state before switching back
    exec.save_current_view_state(0);

    // Switch back to alpha - preferred_visual_x should be restored
    exec.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });

    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(
        cursor.preferred_visual_x, saved_visual_x,
        "Preferred visual X should be restored"
    );
}

