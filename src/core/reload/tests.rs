use super::*;
use crate::core::document::{Document, Page, PageOrigin};
use crate::core::persistence::{PageFile, page_file_path, page_file_path_for_page, save_page};
use std::fs;
use std::thread;
use std::time::Duration;

mod group_tests;

#[test]
fn test_reload_page_simple() {
    use crate::core::document::Block;
    use std::collections::HashMap;

    // Create temp directory
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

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
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Modify the file externally by creating a new PageFile with different content
    let file_path = page_file_path(
        &page_key,
        &display_name,
        &temp_dir,
        &config.persistence,
        true, // ensure_dirs: test setup
    )
    .unwrap();

    // Create a new block with modified content
    let new_block = Block::with_text("Modified content");
    let mut page = Page::new(display_name.clone());
    page.root_blocks.push(new_block.id);

    let mut blocks = HashMap::new();
    blocks.insert(new_block.id, &new_block);

    let modified_page_file = PageFile::from_page(&page, &blocks);
    modified_page_file.save_to_file(&file_path).unwrap();

    // Reload the page (no cursor preservation)
    let report = reload_page(&mut doc, &page_key, &temp_dir, None, &config).unwrap();

    // Verify report
    assert_eq!(report.page_key, page_key);
    // Old block removed, new block added
    assert_eq!(report.blocks_removed, 1);
    assert_eq!(report.blocks_added, 1);

    // Verify page content changed
    let reloaded_page = doc.get_page(&page_key).unwrap();
    assert_eq!(reloaded_page.root_blocks.len(), 1);
    let reloaded_block = doc.get_block(&reloaded_page.root_blocks[0]).unwrap();
    assert_eq!(reloaded_block.text_content(), "Modified content");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_preserves_structure() {
    // Create temp directory
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with a page containing nested blocks
    let mut doc = Document::new();
    let (page_key, display_name) = {
        let page = doc.get_or_create_page("Test Page".to_string());
        (page.key.clone(), page.display_name.clone())
    };

    let parent = doc.create_block();
    doc.get_block_mut(&parent).unwrap().insert_text(0, "Parent");
    doc.add_root_block_to_page(&page_key, parent);

    let child = doc.create_block();
    doc.get_block_mut(&child).unwrap().insert_text(0, "Child");
    doc.set_parent(&child, Some(parent));

    // Save the page
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Modify the file externally (add another child)
    let file_path = page_file_path(
        &page_key,
        &display_name,
        &temp_dir,
        &config.persistence,
        true, // ensure_dirs: test setup
    )
    .unwrap();
    fs::write(&file_path, "- Parent\n  - Child\n  - New Child\n").unwrap();

    // Reload the page (no cursor preservation)
    let report = reload_page(&mut doc, &page_key, &temp_dir, None, &config).unwrap();

    // Verify report shows one block added
    assert!(report.blocks_added >= 1);

    // Verify structure
    let reloaded_page = doc.get_page(&page_key).unwrap();
    assert_eq!(reloaded_page.root_blocks.len(), 1);

    let parent_block = doc.get_block(&reloaded_page.root_blocks[0]).unwrap();
    assert_eq!(parent_block.text_content(), "Parent");
    assert_eq!(parent_block.children.len(), 2);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_not_found() {
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    let mut doc = Document::new();
    let fake_key = PageKey::from_name("Nonexistent Page");

    // Try to reload a page that doesn't exist
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    let result = reload_page(&mut doc, &fake_key, &temp_dir, None, &config);
    assert!(result.is_err());

    match result {
        Err(ReloadError::PageNotFound(key)) => {
            assert_eq!(key, "nonexistent page");
        }
        _ => panic!("Expected PageNotFound error"),
    }

    // Cleanup
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_file_not_found() {
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with a page but don't save it
    let mut doc = Document::new();
    let page_key = {
        let page = doc.get_or_create_page("Test Page".to_string());
        page.key.clone()
    };

    // Try to reload - file doesn't exist
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    let result = reload_page(&mut doc, &page_key, &temp_dir, None, &config);
    assert!(result.is_err());

    match result {
        Err(ReloadError::Io(_)) => {
            // Expected I/O error
        }
        _ => panic!("Expected I/O error"),
    }

    // Cleanup
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_statistics() {
    // Create temp directory
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with multiple blocks
    let mut doc = Document::new();
    let (page_key, display_name) = {
        let page = doc.get_or_create_page("Test Page".to_string());
        (page.key.clone(), page.display_name.clone())
    };

    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Block 1");
    doc.add_root_block_to_page(&page_key, block1);

    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Block 2");
    doc.add_root_block_to_page(&page_key, block2);

    // Save the page
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Modify the file: remove block2, add block3
    let file_path = page_file_path(
        &page_key,
        &display_name,
        &temp_dir,
        &config.persistence,
        true, // ensure_dirs: test setup
    )
    .unwrap();
    fs::write(&file_path, "- Block 1\n- Block 3\n").unwrap();

    // Reload the page (no cursor preservation)
    let report = reload_page(&mut doc, &page_key, &temp_dir, None, &config).unwrap();

    // Verify statistics
    // Note: With Markdown format, temporary IDs are regenerated on each load.
    // So both old blocks are "removed" and both new blocks are "added".
    // This is correct behavior - the statistics reflect ID changes, not content changes.
    assert_eq!(report.blocks_added, 2); // Both blocks get new temporary IDs
    assert_eq!(report.blocks_removed, 2); // Both old blocks removed
    assert_eq!(report.blocks_modified, 0); // No IDs match between old and new

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_cursor_preservation_content_match() {
    // Test cursor preservation when content matches (fuzzy matching)
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with a page
    let mut doc = Document::new();
    let display_name = "Test Page".to_string();
    let page_key = {
        let page = doc.get_or_create_page(display_name.clone());
        page.key.clone()
    };

    // Add a block with distinctive content
    let block = doc.create_block();
    doc.get_block_mut(&block).unwrap().insert_text(
        0,
        "This is a very distinctive block with unique content that should match",
    );
    doc.add_root_block_to_page(&page_key, block);

    // Save the page
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Load the page to capture mtime and get actual block IDs
    let file_path = page_file_path(
        &page_key,
        &display_name,
        &temp_dir,
        &config.persistence,
        true, // ensure_dirs: test setup
    )
    .unwrap();
    let loaded_page_file = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded_page_file.to_page_and_blocks();

    // Get the loaded block ID
    let loaded_block_id = *loaded_blocks.keys().next().unwrap();

    // Update document with loaded page (with mtime)
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page.clone());
    for (_, loaded_block) in loaded_blocks {
        doc2.insert_block(loaded_block);
    }

    // Modify the file externally (same content start, different end)
    thread::sleep(Duration::from_millis(10));
    fs::write(
        &file_path,
        "- This is a very distinctive block with unique content that should match (modified)\n",
    )
    .unwrap();

    // Reload with cursor on loaded block
    let report = reload_page(
        &mut doc2,
        &page_key,
        &temp_dir,
        Some(loaded_block_id),
        &config,
    )
    .unwrap();

    // Verify cursor mapping is Some (content matches at start, even though IDs differ)
    assert!(report.cursor_mapping.is_some());

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_cursor_preservation_no_match() {
    // Test cursor preservation when content changes completely
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with a page
    let mut doc = Document::new();
    let display_name = "Test Page".to_string();
    let page_key = {
        let page = doc.get_or_create_page(display_name.clone());
        page.key.clone()
    };

    // Add a block
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Original content");
    doc.add_root_block_to_page(&page_key, block);

    // Save the page
    use crate::core::config::AppConfig;
    let config = AppConfig::default();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    // Load the page to capture mtime and get actual block IDs
    let file_path = page_file_path(
        &page_key,
        &display_name,
        &temp_dir,
        &config.persistence,
        true, // ensure_dirs: test setup
    )
    .unwrap();
    let loaded_page_file = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded_page_file.to_page_and_blocks();

    // Get the loaded block ID
    let loaded_block_id = *loaded_blocks.keys().next().unwrap();

    // Update document with loaded page (with mtime)
    let mut doc2 = Document::new();
    doc2.insert_page(loaded_page.clone());
    for (_, loaded_block) in loaded_blocks {
        doc2.insert_block(loaded_block);
    }

    // Modify the file externally (completely different content)
    thread::sleep(Duration::from_millis(10));
    fs::write(&file_path, "- Completely different content\n").unwrap();

    // Reload with cursor on loaded block
    let report = reload_page(
        &mut doc2,
        &page_key,
        &temp_dir,
        Some(loaded_block_id),
        &config,
    )
    .unwrap();

    // Verify cursor mapping is None (no match found - content too different)
    assert_eq!(report.cursor_mapping, None);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_recomputes_journal_display_name_from_template() {
    use crate::core::config::AppConfig;
    use crate::core::journal::format_journal_display_name;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    let mut doc = Document::new();
    let page = doc.get_or_create_page("2025_12_21".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Journal content");
    doc.add_root_block_to_page(&page_key, block);

    let mut config = AppConfig::default();
    config.persistence.journal_title_template = "{WEEKDAY} {DD}.{MM}.{YYYY}".to_string();
    save_page(&mut doc, &page_key, &temp_dir, &config).unwrap();

    let report = reload_page(&mut doc, &page_key, &temp_dir, None, &config).unwrap();
    assert_eq!(report.page_key, page_key);

    let expected_name = format_journal_display_name(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
        &config.persistence.journal_title_template,
    );
    let reloaded = doc.get_page(&page_key).unwrap();
    assert_eq!(reloaded.display_name, expected_name);

    let file_path = page_file_path(
        &page_key,
        &expected_name,
        &temp_dir,
        &config.persistence,
        false,
    )
    .unwrap();
    fs::remove_file(file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_reload_page_preserves_mounted_origin_and_mount_save_target() {
    use crate::core::config::AppConfig;
    use crate::core::document::{PageKey, PageOrigin};

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    fs::create_dir_all(mount_root.path().join("nested")).unwrap();

    let mut doc = Document::new();
    let mounted_page = Page::new_mounted(
        "2026_05_05".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("nested/2026_05_05.md"),
    );
    let page_key = mounted_page.key.clone();
    doc.insert_page(mounted_page);
    let block_id = doc.create_block_with_text("before reload");
    doc.add_root_block_to_page(&page_key, block_id);

    let config = AppConfig::default();
    save_page(&mut doc, &page_key, workspace.path(), &config).unwrap();

    let mount_file = mount_root.path().join("nested/2026_05_05.md");
    fs::write(&mount_file, "- after external reload\n").unwrap();

    let report = reload_page(&mut doc, &page_key, workspace.path(), None, &config).unwrap();
    assert_eq!(report.page_key, PageKey::from_name("2026_05_05"));

    let reloaded_page = doc.get_page(&page_key).unwrap();
    assert!(matches!(
        &reloaded_page.origin,
        PageOrigin::Mounted { mount_alias, relative_path }
            if mount_alias == "kb"
                && relative_path == &std::path::PathBuf::from("nested/2026_05_05.md")
    ));
    assert_eq!(reloaded_page.display_name, "2026_05_05");

    let saved_path =
        page_file_path_for_page(reloaded_page, workspace.path(), &config.persistence, false)
            .unwrap();
    assert_eq!(
        fs::canonicalize(&saved_path).unwrap(),
        fs::canonicalize(&mount_file).unwrap()
    );

    let root_id = reloaded_page.root_blocks[0];
    let block = doc.get_block_mut(&root_id).unwrap();
    let len = block.text_len_bytes();
    block.delete_text(0, len);
    block.insert_text(0, "saved after reload");

    save_page(&mut doc, &page_key, workspace.path(), &config).unwrap();
    let saved_content = fs::read_to_string(&mount_file).unwrap();
    assert!(saved_content.contains("saved after reload"));
    assert!(!workspace.path().join("pages/2026_05_05.md").exists());
    assert!(!workspace.path().join("journals/2026_05_05.md").exists());
}

#[test]
fn test_handle_deleted_page_simple() {
    // Create a document with one page
    let mut doc = Document::new();
    let page_key = {
        let page = doc.get_or_create_page("Test Page".to_string());
        page.key.clone()
    };
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Test content");
    doc.add_root_block_to_page(&page_key, block);

    // Verify page exists
    assert!(doc.get_page(&page_key).is_some());
    assert_eq!(doc.blocks_for_page(&page_key).len(), 1);

    // Handle deletion
    let blocks_removed = handle_deleted_page(&mut doc, &page_key);
    assert_eq!(blocks_removed, Some(1));

    // Verify page and blocks are gone
    assert!(doc.get_page(&page_key).is_none());
    assert_eq!(doc.blocks_for_page(&page_key).len(), 0);
    assert!(doc.get_block(&block).is_none());
}

#[test]
fn test_handle_deleted_page_with_nested_blocks() {
    // Create a document with a page containing nested blocks
    let mut doc = Document::new();
    let page_key = {
        let page = doc.get_or_create_page("Test Page".to_string());
        page.key.clone()
    };

    let parent = doc.create_block();
    doc.get_block_mut(&parent).unwrap().insert_text(0, "Parent");
    doc.add_root_block_to_page(&page_key, parent);

    let child1 = doc.create_block();
    doc.get_block_mut(&child1)
        .unwrap()
        .insert_text(0, "Child 1");
    doc.set_parent(&child1, Some(parent));

    let child2 = doc.create_block();
    doc.get_block_mut(&child2)
        .unwrap()
        .insert_text(0, "Child 2");
    doc.set_parent(&child2, Some(parent));

    // Verify structure
    assert_eq!(doc.blocks_for_page(&page_key).len(), 3);

    // Handle deletion
    let blocks_removed = handle_deleted_page(&mut doc, &page_key);
    assert_eq!(blocks_removed, Some(3));

    // Verify all blocks are gone
    assert!(doc.get_page(&page_key).is_none());
    assert!(doc.get_block(&parent).is_none());
    assert!(doc.get_block(&child1).is_none());
    assert!(doc.get_block(&child2).is_none());
}

#[test]
fn test_handle_deleted_page_nonexistent() {
    let mut doc = Document::new();
    let fake_key = PageKey::from_name("Nonexistent Page");

    // Try to handle deletion of page that doesn't exist
    let result = handle_deleted_page(&mut doc, &fake_key);
    assert_eq!(result, None);
}

#[test]
fn test_handle_deleted_page_multiple_pages() {
    // Create a document with two pages
    let mut doc = Document::new();

    let page1_key = {
        let page = doc.get_or_create_page("Page 1".to_string());
        page.key.clone()
    };
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Content 1");
    doc.add_root_block_to_page(&page1_key, block1);

    let page2_key = {
        let page = doc.get_or_create_page("Page 2".to_string());
        page.key.clone()
    };
    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Content 2");
    doc.add_root_block_to_page(&page2_key, block2);

    // Delete page 1
    let blocks_removed = handle_deleted_page(&mut doc, &page1_key);
    assert_eq!(blocks_removed, Some(1));

    // Verify page 1 is gone but page 2 remains
    assert!(doc.get_page(&page1_key).is_none());
    assert!(doc.get_block(&block1).is_none());
    assert!(doc.get_page(&page2_key).is_some());
    assert!(doc.get_block(&block2).is_some());
}

// ===== FR-D2: Error Handling and Recovery Tests =====

#[test]
fn test_retry_manager_first_attempt() {
    // Test that first attempt is always allowed
    let manager = RetryManager::new();
    let page_key = PageKey::from_name("test");

    assert!(manager.should_retry(&page_key));
    assert_eq!(manager.retry_count(&page_key), 0);
    assert!(manager.last_error(&page_key).is_none());
}

#[test]
fn test_retry_manager_record_failure() {
    // Test recording a failure
    let mut manager = RetryManager::new();
    let page_key = PageKey::from_name("test");

    manager.record_failure(&page_key, "I/O error".to_string());

    assert_eq!(manager.retry_count(&page_key), 1);
    assert_eq!(manager.last_error(&page_key), Some("I/O error"));
}

#[test]
fn test_retry_manager_exponential_backoff() {
    // Test exponential backoff calculation
    let mut manager = RetryManager::new();
    let page_key = PageKey::from_name("test");

    // First failure: backoff = 2^1 = 2 seconds
    manager.record_failure(&page_key, "Error 1".to_string());
    assert_eq!(manager.retry_count(&page_key), 1);
    assert!(!manager.should_retry(&page_key)); // Too soon

    // Second failure: backoff = 2^2 = 4 seconds
    manager.record_failure(&page_key, "Error 2".to_string());
    assert_eq!(manager.retry_count(&page_key), 2);

    // Third failure: backoff = 2^3 = 8 seconds
    manager.record_failure(&page_key, "Error 3".to_string());
    assert_eq!(manager.retry_count(&page_key), 3);
}

#[test]
fn test_retry_manager_clear() {
    // Test clearing retry state after success
    let mut manager = RetryManager::new();
    let page_key = PageKey::from_name("test");

    manager.record_failure(&page_key, "Error".to_string());
    assert_eq!(manager.retry_count(&page_key), 1);

    manager.clear(&page_key);
    assert_eq!(manager.retry_count(&page_key), 0);
    assert!(manager.last_error(&page_key).is_none());
    assert!(manager.should_retry(&page_key)); // Back to first attempt
}

#[test]
fn test_retry_manager_multiple_pages() {
    // Test managing retry state for multiple pages
    let mut manager = RetryManager::new();
    let page1 = PageKey::from_name("page1");
    let page2 = PageKey::from_name("page2");

    manager.record_failure(&page1, "Error 1".to_string());
    manager.record_failure(&page2, "Error 2".to_string());

    assert_eq!(manager.retry_count(&page1), 1);
    assert_eq!(manager.retry_count(&page2), 1);
    assert_eq!(manager.last_error(&page1), Some("Error 1"));
    assert_eq!(manager.last_error(&page2), Some("Error 2"));

    // Clear one page
    manager.clear(&page1);
    assert_eq!(manager.retry_count(&page1), 0);
    assert_eq!(manager.retry_count(&page2), 1); // Other page unaffected
}

#[test]
fn test_import_new_page_rejects_duplicate_alias_conflict() {
    let temp_dir = tempfile::tempdir().unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut doc = Document::new();

    let existing_key = doc.get_or_create_page("Existing".to_string()).key.clone();
    doc.add_property_block(&existing_key, "alias:: shared");

    let file_path = temp_dir.path().join("Imported.md");
    fs::write(&file_path, "alias:: shared\n- body\n").unwrap();

    let imported_key = crate::core::document::PageKey::from_name("Imported");
    let result = import_new_page(
        &mut doc,
        &imported_key,
        &file_path,
        temp_dir.path(),
        &config,
        None,
    );
    assert!(matches!(result, Err(ReloadError::DuplicateConflict(_))));
    assert!(doc.get_page(&imported_key).is_none());
}

#[test]
fn test_import_new_page_mounted_date_like_keeps_normal_display_name() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = crate::core::config::AppConfig::default();
    config.persistence.journal_title_template = "JOURNAL {YYYY}-{MM}-{DD}".to_string();
    let mut doc = Document::new();

    let file_path = temp_dir.path().join("2026_05_05.md");
    fs::write(&file_path, "- body\n").unwrap();
    let imported_key = PageKey::from_name("2026_05_05");

    let result = import_new_page(
        &mut doc,
        &imported_key,
        &file_path,
        temp_dir.path(),
        &config,
        Some(PageOrigin::Mounted {
            mount_alias: "kb".to_string(),
            relative_path: std::path::PathBuf::from("2026_05_05.md"),
        }),
    )
    .unwrap();

    assert_eq!(result.page_key, imported_key);
    let page = doc
        .get_page(&imported_key)
        .expect("imported page should exist");
    assert!(matches!(page.origin, PageOrigin::Mounted { .. }));
    assert_eq!(page.display_name, "2026_05_05");
}

#[test]
fn test_reload_page_rejects_alias_collision_and_keeps_document_unambiguous() {
    use crate::core::document::Block;
    use std::collections::HashMap;

    let temp_dir = tempfile::tempdir().unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut doc = Document::new();

    let target_key = doc.get_or_create_page("Target".to_string()).key.clone();
    doc.add_property_block(&target_key, "alias:: shared");

    let page_key = doc.get_or_create_page("Reloaded".to_string()).key.clone();
    let block_id = doc.create_block_with_text("old");
    doc.add_root_block_to_page(&page_key, block_id);
    save_page(&mut doc, &page_key, temp_dir.path(), &config).unwrap();

    let file_path = page_file_path(
        &page_key,
        "Reloaded",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();

    let new_block = Block::with_text("new");
    let mut page = Page::new("Reloaded".to_string());
    let alias_block = crate::core::document::Block::new_property("alias:: shared");
    page.root_blocks.push(alias_block.id);
    page.root_blocks.push(new_block.id);

    let mut blocks = HashMap::new();
    blocks.insert(alias_block.id, &alias_block);
    blocks.insert(new_block.id, &new_block);
    let page_file = PageFile::from_page(&page, &blocks);
    page_file.save_to_file(&file_path).unwrap();

    let result = reload_page(&mut doc, &page_key, temp_dir.path(), None, &config);
    assert!(matches!(result, Err(ReloadError::DuplicateConflict(_))));
    let reloaded_page = doc
        .get_page(&page_key)
        .expect("page should remain unchanged");
    assert!(
        reloaded_page
            .root_blocks
            .iter()
            .all(|id| !doc.get_block(id).unwrap().is_property_block()),
        "rejected reload must not inject conflicting alias property blocks"
    );
}

#[test]
fn reload_external_template_declaration_updates_link_index_membership() {
    use crate::core::index::LinkIndex;

    let workspace = tempfile::tempdir().unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut document = Document::new();
    let page_key = document.get_or_create_page("Notes".to_string()).key.clone();
    let container = document.create_block_with_text("Container");
    let source = document.create_block_with_text("[[Alice]] #Meeting");
    document.add_root_block_to_page(&page_key, container);
    document.set_parent(&source, Some(container));
    document.get_or_create_page("Alice".to_string());
    save_page(&mut document, &page_key, workspace.path(), &config).unwrap();

    document
        .get_block_mut(&container)
        .unwrap()
        .text
        .insert(0, "template:: Weekly\n");
    let page = document.get_page(&page_key).unwrap();
    let external_file = PageFile::from_page_in_document(page, &document);
    let path = page_file_path(
        &page_key,
        "Notes",
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    external_file.save_to_file(&path).unwrap();

    let block = document.get_block_mut(&container).unwrap();
    let len = block.text.len_bytes();
    block.text.delete(0, len);
    block.text.insert(0, "Container");
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);
    assert_eq!(
        index.get_page_backlinks(&PageKey::from_name("Alice")),
        vec![source]
    );

    reload_page(&mut document, &page_key, workspace.path(), None, &config).unwrap();
    index.rebuild_from_document(&document);
    assert!(
        index
            .get_page_backlinks(&PageKey::from_name("Alice"))
            .is_empty()
    );
    assert!(index.blocks_by_tag("meeting").is_empty());
}

#[test]
fn test_reload_page_duplicate_of_other_page_block_becomes_temporary() {
    use crate::core::config::AppConfig;
    const DUP: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(pages.join("a.md"), format!("- Text A\n  id:: {DUP}\n")).unwrap();
    fs::write(pages.join("b.md"), "- Text B\n").unwrap();
    let config = AppConfig::default();
    let mut doc = crate::core::persistence::load_document(dir.path(), &config).unwrap();

    // External edit adds a duplicate of page A's block to page B
    fs::write(
        pages.join("b.md"),
        format!("- Text B2\n  id:: {DUP}\n  - Child B\n"),
    )
    .unwrap();
    let key_b = PageKey::from_name("b");
    reload_page(&mut doc, &key_b, dir.path(), None, &config).unwrap();

    let dup = BlockId::from_str(DUP).unwrap();
    assert_eq!(doc.get_block(&dup).unwrap().text_content(), "Text A");
    let page_b = doc.get_page(&key_b).unwrap();
    assert!(!page_b.dirty);
    let copy_id = page_b.root_blocks[0];
    assert_ne!(copy_id, dup);
    let copy = doc.get_block(&copy_id).unwrap();
    assert_eq!(copy.text_content(), "Text B2");
    assert!(!copy.is_permanent());
    let child = doc.get_block(&copy.children[0]).unwrap();
    assert_eq!(child.parent, Some(copy_id));

    // Reloading page A itself keeps its own ID (own old blocks do not count)
    reload_page(
        &mut doc,
        &PageKey::from_name("a"),
        dir.path(),
        None,
        &config,
    )
    .unwrap();
    assert_eq!(doc.get_block(&dup).unwrap().text_content(), "Text A");
    assert!(doc.get_block(&dup).unwrap().is_permanent());
}
