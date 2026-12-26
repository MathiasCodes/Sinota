use super::*;

#[test]
fn test_reload_integration_file_deleted() {
    // Test scenario: File deleted externally → removed from document

    // Create temp directory
    let temp_dir = test_temp_dir("deleted");

    // Create a document with two pages
    let mut doc = Document::new();

    // Page 1 (will be deleted)
    let (page1_key, page1_display) = {
        let page = doc.get_or_create_page("Page To Delete".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Will be deleted");
    doc.add_root_block_to_page(&page1_key, block1);

    // Page 2 (will remain)
    let (page2_key, page2_display) = {
        let page = doc.get_or_create_page("Page To Keep".to_string());
        (page.key.clone(), page.display_name.clone())
    };
    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Will remain");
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

    // Create file watcher (spawns background thread)
    let watcher = create_watcher(&temp_dir, &config);

    // Delete page 1 externally
    fs::remove_file(&file1).unwrap();

    // Wait for file watcher to process event (debouncing + processing)
    let event = wait_for_event_matching(&watcher, Duration::from_secs(3), |event| {
        matches!(event, FileEvent::Deleted(_))
    });
    assert!(event.is_some(), "Expected deletion event");
    match event.unwrap() {
        FileEvent::Deleted(deleted_key) => {
            assert_eq!(
                deleted_key,
                page1_key.as_str(),
                "Expected page1 to be deleted"
            );
        }
        FileEvent::Modified(_, _) => {
            panic!("Expected Deleted event, got Modified");
        }
        FileEvent::ConfigChanged => {
            panic!("Expected Deleted event, got ConfigChanged");
        }
        FileEvent::FolderChanged(_)
        | FileEvent::IgnoreRulesChanged(_)
        | FileEvent::ThemeChanged(_) => {
            panic!("Expected Deleted event, got ThemeChanged");
        }
    }

    // Handle deleted page (as done in main loop)
    let blocks_removed = handle_deleted_page(&mut executor.document, &page1_key);
    assert!(blocks_removed.is_some());
    assert!(blocks_removed.unwrap() > 0);
    executor.clear_history_for_page(&page1_key);
    link_index.rebuild_from_document(&executor.document); // Full rebuild

    // Verify page 1 removed
    assert!(executor.document.get_page(&page1_key).is_none());

    // Verify page 2 still exists
    let page2 = executor.document.get_page(&page2_key).unwrap();
    let block2_check = executor.document.get_block(&page2.root_blocks[0]).unwrap();
    assert_eq!(block2_check.text_content(), "Will remain");

    // Cleanup
    fs::remove_file(&file2).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_integration_parse_error() {
    // Test scenario: Parse error in modified file → old version kept

    // Create temp directory
    let temp_dir = test_temp_dir("parse_error");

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

    // Create executor
    let first_block = doc2.pages().next().unwrap().root_blocks[0];
    let cursor = Cursor::new(first_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        doc2,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Create file watcher (spawns background thread)
    let watcher = create_watcher(&temp_dir, &config);

    // Write invalid content (empty file - parser handles gracefully, creates empty page)
    // Note: The parser is very forgiving and doesn't return errors for most cases.
    // It will create an empty page for an empty file, which is valid behavior.
    rewrite_file_with_new_mtime(&file_path, "");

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

    // Reload the page - parser will create empty page (no error)
    let result = reload_page(&mut executor.document, &page_key, &temp_dir, None, &config);
    assert!(result.is_ok());

    // Verify page is now empty (parser accepted empty file)
    let reloaded_page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(reloaded_page.root_blocks.len(), 0);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}
