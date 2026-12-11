//! Integration tests for page properties round-trip (PP-12)
//!
//! These tests verify that page properties are preserved through load → save → load cycles.

// REFACTOR-08: These integration tests are temporarily disabled
// They use the old PageProperties struct which has been removed
// Property round-trip functionality is now tested in:
// - src/core/persistence.rs: test_refactor_06_property_blocks_round_trip()
// - src/core/persistence.rs: test_refactor_06_frontmatter_serialization()
//
// TODO: Re-enable these tests after updating them to use property blocks

/*
use sinota::core::config::AppConfig;
use sinota::core::persistence::{load_document, save_page};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

/// Helper to create a test workspace with a page file
fn create_test_workspace_with_page(markdown_content: &str, page_name: &str) -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().unwrap();
    let workspace_dir = temp_dir.path().to_path_buf();

    // Create pages directory
    let pages_dir = workspace_dir.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();

    // Write page file
    let page_file = pages_dir.join(format!("{}.md", page_name));
    fs::write(&page_file, markdown_content).unwrap();

    (temp_dir, workspace_dir)
}

#[test]
fn test_roundtrip_all_property_types() {
    // Test markdown with all property types
    let markdown = "\
tags:: project, work/personal, urgent
alias:: Project Alpha, Alpha\\Beta
status:: in progress
priority:: high
author:: John Doe

- First block
    - Child block
- Second block
";

    let (_temp_dir, workspace_dir) = create_test_workspace_with_page(markdown, "test-page");

    // Load document
    let config = AppConfig::default();
    let mut document = load_document(&workspace_dir, &config).unwrap();

    // Get the page
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify properties were loaded correctly
    assert_eq!(page.properties.tags, vec!["project", "work/personal", "urgent"]);
    assert_eq!(page.properties.aliases, vec!["Project Alpha", "Alpha\\Beta"]);
    assert_eq!(page.properties.other.get("status"), Some(&"in progress".to_string()));
    assert_eq!(page.properties.other.get("priority"), Some(&"high".to_string()));
    assert_eq!(page.properties.other.get("author"), Some(&"John Doe".to_string()));

    // Save to new file
    let new_workspace = TempDir::new().unwrap();
    let new_workspace_dir = new_workspace.path().to_path_buf();
    save_page(&mut document, &page_key, &new_workspace_dir, &config).unwrap();

    // Load from new file
    let document2 = load_document(&new_workspace_dir, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();
    let page2 = document2.get_page(&page_key2).unwrap();

    // Verify properties are identical
    assert_eq!(page2.properties.tags, vec!["project", "work/personal", "urgent"]);
    assert_eq!(page2.properties.aliases, vec!["Project Alpha", "Alpha\\Beta"]);
    assert_eq!(page2.properties.other.get("status"), Some(&"in progress".to_string()));
    assert_eq!(page2.properties.other.get("priority"), Some(&"high".to_string()));
    assert_eq!(page2.properties.other.get("author"), Some(&"John Doe".to_string()));

    // Verify blocks are preserved
    assert_eq!(page2.root_blocks.len(), 2);
}

#[test]
fn test_roundtrip_empty_page_with_properties() {
    // Test markdown with properties but no blocks (should write `- ` line)
    let markdown = "\
tags:: project

- 
";

    let (_temp_dir, workspace_dir) = create_test_workspace_with_page(markdown, "empty-page");

    // Load document
    let config = AppConfig::default();
    let mut document = load_document(&workspace_dir, &config).unwrap();

    // Get the page
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify properties were loaded
    assert_eq!(page.properties.tags, vec!["project"]);

    // Save to new file
    let new_workspace = TempDir::new().unwrap();
    let new_workspace_dir = new_workspace.path().to_path_buf();
    save_page(&mut document, &page_key, &new_workspace_dir, &config).unwrap();

    // Load from new file
    let document2 = load_document(&new_workspace_dir, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();
    let page2 = document2.get_page(&page_key2).unwrap();

    // Verify properties are preserved
    assert_eq!(page2.properties.tags, vec!["project"]);
}

#[test]
fn test_roundtrip_idempotent() {
    // Test that saving twice produces the same result
    let markdown = "\
tags:: project, work
alias:: Alpha

- First block
- Second block
";

    let (_temp_dir, workspace_dir) = create_test_workspace_with_page(markdown, "test-page");

    // Load document
    let config = AppConfig::default();
    let mut document = load_document(&workspace_dir, &config).unwrap();
    let page_key = document.pages().next().unwrap().key.clone();

    // Save first time
    let temp1 = TempDir::new().unwrap();
    let workspace1 = temp1.path().to_path_buf();
    save_page(&mut document, &page_key, &workspace1, &config).unwrap();

    // Read saved file
    let saved_file1 = workspace1.join("pages").join("test-page.md");
    let content1 = fs::read_to_string(&saved_file1).unwrap();

    // Load and save again
    let mut document2 = load_document(&workspace1, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();

    let temp2 = TempDir::new().unwrap();
    let workspace2 = temp2.path().to_path_buf();
    save_page(&mut document2, &page_key2, &workspace2, &config).unwrap();

    // Read saved file again
    let saved_file2 = workspace2.join("pages").join("test-page.md");
    let content2 = fs::read_to_string(&saved_file2).unwrap();

    // Content should be identical (idempotent)
    assert_eq!(content1, content2);
}

#[test]
fn test_external_edit_simulation() {
    // Test that external edits to properties are detected and loaded correctly
    let markdown = "\
tags:: project
status:: draft

- First block
- Second block
";

    let temp_dir = TempDir::new().unwrap();
    let workspace_dir = temp_dir.path().to_path_buf();

    // Create pages directory and write initial file
    let pages_dir = workspace_dir.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();
    let page_file = pages_dir.join("test-page.md");
    fs::write(&page_file, markdown).unwrap();

    // Load document
    let config = AppConfig::default();
    let document = load_document(&workspace_dir, &config).unwrap();
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify initial properties
    assert_eq!(page.properties.tags, vec!["project"]);
    assert_eq!(page.properties.other.get("status"), Some(&"draft".to_string()));

    // Simulate external edit: modify the file directly
    let modified_markdown = "\
tags:: project, urgent
status:: in-review
priority:: high

- First block
- Second block
- Third block (added externally)
";
    fs::write(&page_file, modified_markdown).unwrap();

    // Reload document (simulating external edit detection)
    let document2 = load_document(&workspace_dir, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();
    let page2 = document2.get_page(&page_key2).unwrap();

    // Verify properties were updated from external edit
    assert_eq!(page2.properties.tags, vec!["project", "urgent"]);
    assert_eq!(page2.properties.other.get("status"), Some(&"in-review".to_string()));
    assert_eq!(page2.properties.other.get("priority"), Some(&"high".to_string()));

    // Verify blocks were updated
    assert_eq!(page2.root_blocks.len(), 3);
}
*/
