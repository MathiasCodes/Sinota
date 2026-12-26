use super::*;

#[test]
fn test_reload_integration_single_page() {
    // Create temp directory
    let temp_dir = test_temp_dir("single");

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

    // Load the page to capture mtime (required for external modification detection)
    let file_path = page_path(&temp_dir, &page_key, &display_name);
    let loaded_page_file = sinota::core::persistence::PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded_page_file.to_page_and_blocks();

    // Create new document with loaded page (with mtime)
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page);
    for (_, block) in loaded_blocks {
        doc2.insert_block(block);
    }

    // Create executor and link index
    let first_block = doc2.pages().next().unwrap().root_blocks[0];
    let cursor = Cursor::new(first_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        doc2,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&executor.document);

    // Create file watcher (spawns background thread)
    let watcher = create_watcher(&temp_dir, &config);

    // Simulate external modification
    rewrite_file_with_new_mtime(&file_path, "- Modified content\n");

    // Wait for file watcher to process event (debouncing + processing)
    let event = wait_for_event_matching(&watcher, Duration::from_secs(3), |event| {
        matches!(event, FileEvent::Modified(_, _))
    });
    assert!(event.is_some(), "Expected modification event");
    match event.unwrap() {
        FileEvent::Modified(modified_key, _) => {
            assert_eq!(
                modified_key,
                page_key.as_str(),
                "Expected page key to match"
            );
        }
        FileEvent::Deleted(_) => {
            panic!("Expected Modified event, got Deleted");
        }
        FileEvent::ConfigChanged => {
            panic!("Expected Modified event, got ConfigChanged");
        }
        FileEvent::FolderChanged(_)
        | FileEvent::IgnoreRulesChanged(_)
        | FileEvent::ThemeChanged(_) => {
            panic!("Expected Modified event, got ThemeChanged");
        }
    }

    // Reload the page (no cursor preservation in this test)
    let result = reload_page(&mut executor.document, &page_key, &temp_dir, None, &config);
    assert!(result.is_ok());

    // Clear history and rebuild index (as done in main loop)
    executor.clear_history_for_page(&page_key);
    link_index.rebuild_for_page(&page_key, &executor.document, None);

    // Verify page content changed
    let reloaded_page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(reloaded_page.root_blocks.len(), 1);
    let reloaded_block = executor
        .document
        .get_block(&reloaded_page.root_blocks[0])
        .unwrap();
    assert_eq!(reloaded_block.text_content(), "Modified content");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_integration_multiple_pages() {
    // Create temp directory
    let temp_dir = test_temp_dir("multiple");

    // Create a document with three pages
    let mut doc = Document::new();

    // Page 1
    let (page1_key, page1_display) = {
        let page = doc.get_or_create_page("Page One".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Content 1");
    doc.add_root_block_to_page(&page1_key, block1);

    // Page 2
    let (page2_key, page2_display) = {
        let page = doc.get_or_create_page("Page Two".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Content 2");
    doc.add_root_block_to_page(&page2_key, block2);

    // Page 3
    let (page3_key, page3_display) = {
        let page = doc.get_or_create_page("Page Three".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block3 = doc.create_block();
    doc.get_block_mut(&block3)
        .unwrap()
        .insert_text(0, "Content 3");
    doc.add_root_block_to_page(&page3_key, block3);

    // Save all pages
    let config = AppConfig::default();
    save_page(&mut doc, &page1_key, &temp_dir, &config).unwrap();
    save_page(&mut doc, &page2_key, &temp_dir, &config).unwrap();
    save_page(&mut doc, &page3_key, &temp_dir, &config).unwrap();

    // Load pages to capture mtimes (required for external modification detection)
    let file1 = page_path(&temp_dir, &page1_key, &page1_display);
    let file2 = page_path(&temp_dir, &page2_key, &page2_display);
    let file3 = page_path(&temp_dir, &page3_key, &page3_display);

    let (loaded_page1, loaded_blocks1, _) =
        sinota::core::persistence::PageFile::load_from_file(&file1)
            .unwrap()
            .to_page_and_blocks();
    let (loaded_page2, loaded_blocks2, _) =
        sinota::core::persistence::PageFile::load_from_file(&file2)
            .unwrap()
            .to_page_and_blocks();
    let (loaded_page3, loaded_blocks3, _) =
        sinota::core::persistence::PageFile::load_from_file(&file3)
            .unwrap()
            .to_page_and_blocks();

    // Create new document with loaded pages (with mtimes)
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page1);
    doc2.insert_page(loaded_page2);
    doc2.insert_page(loaded_page3);
    for (_, block) in loaded_blocks1
        .into_iter()
        .chain(loaded_blocks2)
        .chain(loaded_blocks3)
    {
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

    // Create file watcher (spawns background thread)
    let watcher = create_watcher(&temp_dir, &config);

    // Modify pages 1 and 3 externally
    rewrite_file_with_new_mtime(&file1, "- Modified content 1\n");
    rewrite_file_with_new_mtime(&file3, "- Modified content 3\n");

    // Collect modification events with bounded polling until both expected pages are observed.
    let mut modified_keys = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            match event {
                FileEvent::Modified(key, _) => {
                    let key = PageKey::from_canonical(key);
                    if !modified_keys.contains(&key) {
                        modified_keys.push(key);
                    }
                }
                FileEvent::Deleted(_) => panic!("Expected only Modified events"),
                FileEvent::ConfigChanged => panic!("Expected only Modified events"),
                FileEvent::FolderChanged(_) => panic!("Expected only Modified events"),
                FileEvent::IgnoreRulesChanged(_) => panic!("Expected only Modified events"),
                FileEvent::ThemeChanged(_) => panic!("Expected only Modified events"),
            }
        }

        if modified_keys.contains(&page1_key) && modified_keys.contains(&page3_key) {
            break;
        }

        thread::sleep(Duration::from_millis(10));
    }

    // Verify we got events for both modified pages
    assert!(modified_keys.contains(&page1_key));
    assert!(modified_keys.contains(&page3_key));

    // Reload modified pages (no cursor preservation in this test)
    for page_key in &modified_keys {
        let result = reload_page(&mut executor.document, page_key, &temp_dir, None, &config);
        assert!(result.is_ok());
        executor.clear_history_for_page(page_key);
        link_index.rebuild_for_page(page_key, &executor.document, None);
    }

    // Verify page 1 changed
    let page1 = executor.document.get_page(&page1_key).unwrap();
    let block1_new = executor.document.get_block(&page1.root_blocks[0]).unwrap();
    assert_eq!(block1_new.text_content(), "Modified content 1");

    // Verify page 2 unchanged
    let page2 = executor.document.get_page(&page2_key).unwrap();
    let block2_check = executor.document.get_block(&page2.root_blocks[0]).unwrap();
    assert_eq!(block2_check.text_content(), "Content 2");

    // Verify page 3 changed
    let page3 = executor.document.get_page(&page3_key).unwrap();
    let block3_new = executor.document.get_block(&page3.root_blocks[0]).unwrap();
    assert_eq!(block3_new.text_content(), "Modified content 3");

    // Cleanup
    fs::remove_file(&file1).ok();
    fs::remove_file(page_path(&temp_dir, &page2_key, &page2_display)).ok();
    fs::remove_file(&file3).ok();
    fs::remove_dir(&temp_dir).ok();
}
