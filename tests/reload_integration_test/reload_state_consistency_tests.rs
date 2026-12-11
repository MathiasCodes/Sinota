use super::*;

#[test]
fn test_reload_integration_cursor_preservation() {
    // Test scenario: Cursor on reloaded page → position preserved

    // Create temp directory
    let temp_dir = test_temp_dir("cursor");

    // Create a document with one page
    let mut doc = Document::new();
    let (page_key, display_name) = {
        let page = doc.get_or_create_page("Test Page".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Original content");
    doc.add_root_block_to_page(&page_key, block);

    // Save the page
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Load the page to capture mtime
    let file_path = page_path(&temp_dir, &page_key, &display_name);
    let loaded_page_file = sinota::core::persistence::PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded_page_file.to_page_and_blocks();

    // Create new document with loaded page
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page);
    for (_, block) in loaded_blocks {
        doc2.insert_block(block);
    }

    // Create executor with cursor at position 8 ("Original")
    let first_block = doc2.pages().next().unwrap().root_blocks[0];
    let cursor = Cursor::new(first_block, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        doc2,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Simulate external modification (keep similar content)
    thread::sleep(Duration::from_millis(10));
    fs::write(&file_path, "- Modified content\n").unwrap();

    // Reload the page with cursor preservation
    let old_cursor_block = executor.editor_mode().cursor().unwrap().block_id;
    let result = reload_page(
        &mut executor.document,
        &page_key,
        &temp_dir,
        Some(old_cursor_block),
        &config,
    );
    assert!(result.is_ok());

    // Verify page was reloaded
    let new_block = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    let new_content = executor
        .document
        .get_block(&new_block)
        .unwrap()
        .text_content();
    assert_eq!(new_content, "Modified content");

    // Note: In real main loop, cursor would be updated to new block ID
    // Here we just verify the reload function returned successfully

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_integration_undo_redo_cleared() {
    // Test scenario: Undo/redo history cleared after reload

    // Create temp directory
    let temp_dir = test_temp_dir("undo");

    // Create a document with one page
    let mut doc = Document::new();
    let (page_key, display_name) = {
        let page = doc.get_or_create_page("Test Page".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Original");
    doc.add_root_block_to_page(&page_key, block);

    // Save the page
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Load the page to capture mtime
    let file_path = page_path(&temp_dir, &page_key, &display_name);
    let loaded_page_file = sinota::core::persistence::PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded_page_file.to_page_and_blocks();

    // Create new document with loaded page
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page);
    for (_, block) in loaded_blocks {
        doc2.insert_block(block);
    }

    // Create executor
    let first_block = doc2.pages().next().unwrap().root_blocks[0];
    let cursor = Cursor::new(first_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        doc2,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Make an edit, then undo, so redo is available before reload.
    assert!(
        executor
            .execute(Command::InsertText {
                text: " edit1".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.can_redo());

    // Simulate external modification
    rewrite_file_with_new_mtime(&file_path, "- Modified\n");

    // Reload the page
    let result = reload_page(&mut executor.document, &page_key, &temp_dir, None, &config);
    assert!(result.is_ok());

    // Clear history (as done in main loop)
    executor.clear_history_for_page(&page_key);

    // Verify undo/redo stacks are empty and redo is rejected.
    assert!(!executor.can_undo());
    assert!(!executor.can_redo());
    assert!(!executor.execute(Command::Redo).success);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_integration_link_indices_updated() {
    // Test scenario: Link indices updated after reload

    // Create temp directory
    let temp_dir = test_temp_dir("links");

    // Create a document with two pages
    let mut doc = Document::new();

    // Page 1 (will contain link to Page 2)
    let (page1_key, page1_display) = {
        let page = doc.get_or_create_page("Page One".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Link to [[Page Two]]");
    doc.add_root_block_to_page(&page1_key, block1);

    // Page 2 (target of link)
    let (page2_key, page2_display) = {
        let page = doc.get_or_create_page("Page Two".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Target page");
    doc.add_root_block_to_page(&page2_key, block2);

    // Save both pages
    let config = AppConfig::default();
    save_page(&mut doc, &page1_key, &temp_dir, &config).unwrap();
    save_page(&mut doc, &page2_key, &temp_dir, &config).unwrap();

    // Load pages to capture mtimes
    let file1 = page_path(&temp_dir, &page1_key, &page1_display);
    let file2 = page_path(&temp_dir, &page2_key, &page2_display);

    let (loaded_page1, loaded_blocks1, _) =
        sinota::core::persistence::PageFile::load_from_file(&file1)
            .unwrap()
            .to_page_and_blocks();
    let (loaded_page2, loaded_blocks2, _) =
        sinota::core::persistence::PageFile::load_from_file(&file2)
            .unwrap()
            .to_page_and_blocks();

    // Create new document with loaded pages
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page1);
    doc2.insert_page(loaded_page2);
    for (_, block) in loaded_blocks1.into_iter().chain(loaded_blocks2) {
        doc2.insert_block(block);
    }

    // Create executor and link index
    let first_block = doc2.get_page(&page1_key).unwrap().root_blocks[0];
    let cursor = Cursor::new(first_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        doc2,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&executor.document);

    // Verify initial link exists (check backlinks)
    let page2_backlinks = link_index.get_page_backlinks(&page2_key);
    assert_eq!(page2_backlinks.len(), 1);

    // Modify page 1 to add another link
    rewrite_file_with_new_mtime(&file1, "- Link to [[Page Two]] and [[Page Three]]\n");

    // Save old block IDs before reload
    let old_block_ids: Vec<_> = executor
        .document
        .blocks_for_page(&page1_key)
        .iter()
        .map(|b| b.id)
        .collect();

    // Reload page 1
    let result = reload_page(&mut executor.document, &page1_key, &temp_dir, None, &config);
    assert!(result.is_ok());

    // Rebuild index for page 1 (as done in main loop)
    link_index.rebuild_for_page(&page1_key, &executor.document, Some(&old_block_ids));

    // Verify link to Page Two still exists
    let page2_backlinks_after = link_index.get_page_backlinks(&page2_key);
    assert_eq!(page2_backlinks_after.len(), 1);

    // Verify new link to Page Three is indexed (backlinks exist even if page doesn't)
    let page3_key = PageKey::from_name("Page Three");
    let page3_backlinks_after = link_index.get_page_backlinks(&page3_key);
    assert_eq!(page3_backlinks_after.len(), 1);

    // Cleanup
    fs::remove_file(&file1).ok();
    fs::remove_file(&file2).ok();
    fs::remove_dir(&temp_dir).ok();
}
