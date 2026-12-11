//! Integration tests for journal page properties (PP-13, PP-14)
//!
//! These tests verify that journal pages preserve properties through load → save → load cycles,
//! but properties are not rendered in the UI (manual verification required).

// REFACTOR-08: These integration tests are temporarily disabled
// They use the old PageProperties struct which has been removed
// Property preservation in journal pages is now tested in:
// - src/core/persistence.rs: test_refactor_06_property_blocks_round_trip()
//
// TODO: Re-enable these tests after updating them to use property blocks

/*
use sinota::core::config::AppConfig;
use sinota::core::persistence::{load_document, save_page};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

/// Helper to create a test workspace with a journal page file
fn create_test_workspace_with_journal(markdown_content: &str, date: &str) -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().unwrap();
    let workspace_dir = temp_dir.path().to_path_buf();

    // Create journals directory
    let journals_dir = workspace_dir.join("journals");
    fs::create_dir_all(&journals_dir).unwrap();

    // Write journal page file (YYYY-MM-DD.md format)
    let journal_file = journals_dir.join(format!("{}.md", date));
    fs::write(&journal_file, markdown_content).unwrap();

    (temp_dir, workspace_dir)
}

#[test]
fn test_journal_page_properties_are_parsed() {
    // Test that journal pages parse properties correctly
    let markdown = "\
tags:: daily, work
mood:: productive

- Morning standup
- Code review
- Lunch with team
";

    let (_temp_dir, workspace_dir) = create_test_workspace_with_journal(markdown, "2025_12_28");

    // Load document
    let config = AppConfig::default();
    let document = load_document(&workspace_dir, &config).unwrap();

    // Get the journal page
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify it's a journal page
    assert!(page.key.is_journal(), "Page should be identified as journal page");

    // Verify properties were parsed
    assert_eq!(page.properties.tags, vec!["daily", "work"]);
    assert_eq!(page.properties.other.get("mood"), Some(&"productive".to_string()));

    // Verify blocks were parsed
    assert_eq!(page.root_blocks.len(), 3);
}

#[test]
fn test_journal_page_properties_roundtrip() {
    // Test that journal pages preserve properties through save → load cycle
    let markdown = "\
tags:: daily, reflection
weather:: sunny
temperature:: 22°C

- Went for a morning run
- Read a chapter of my book
- Worked on personal project
";

    let (_temp_dir, workspace_dir) = create_test_workspace_with_journal(markdown, "2025_12_28");

    // Load document
    let config = AppConfig::default();
    let mut document = load_document(&workspace_dir, &config).unwrap();

    // Get the journal page
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify properties were loaded
    assert_eq!(page.properties.tags, vec!["daily", "reflection"]);
    assert_eq!(page.properties.other.get("weather"), Some(&"sunny".to_string()));
    assert_eq!(page.properties.other.get("temperature"), Some(&"22°C".to_string()));

    // Save to new workspace
    let new_workspace = TempDir::new().unwrap();
    let new_workspace_dir = new_workspace.path().to_path_buf();
    save_page(&mut document, &page_key, &new_workspace_dir, &config).unwrap();

    // Load from new workspace
    let document2 = load_document(&new_workspace_dir, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();
    let page2 = document2.get_page(&page_key2).unwrap();

    // Verify properties are preserved
    assert_eq!(page2.properties.tags, vec!["daily", "reflection"]);
    assert_eq!(page2.properties.other.get("weather"), Some(&"sunny".to_string()));
    assert_eq!(page2.properties.other.get("temperature"), Some(&"22°C".to_string()));

    // Verify blocks are preserved
    assert_eq!(page2.root_blocks.len(), 3);
}

#[test]
fn test_journal_page_properties_with_year_subdir() {
    // Test that journal pages with year subdirectory preserve properties
    let markdown = "\
tags:: yearly-review
year:: 2025

- Reviewed goals
- Planned next year
";

    let temp_dir = TempDir::new().unwrap();
    let workspace_dir = temp_dir.path().to_path_buf();

    // Create journals/2025 directory
    let journals_dir = workspace_dir.join("journals").join("2025");
    fs::create_dir_all(&journals_dir).unwrap();

    // Write journal page file (use underscore format: YYYY_MM_DD)
    let journal_file = journals_dir.join("2025_12_31.md");
    fs::write(&journal_file, markdown).unwrap();

    // Load document with year_subdir enabled
    let mut config = AppConfig::default();
    config.persistence.journal_year_subdir = true;
    let mut document = load_document(&workspace_dir, &config).unwrap();

    // Get the journal page
    let page_key = document.pages().next().unwrap().key.clone();
    let page = document.get_page(&page_key).unwrap();

    // Verify properties were loaded
    assert_eq!(page.properties.tags, vec!["yearly-review"]);
    assert_eq!(page.properties.other.get("year"), Some(&"2025".to_string()));

    // Save and reload
    let new_workspace = TempDir::new().unwrap();
    let new_workspace_dir = new_workspace.path().to_path_buf();
    save_page(&mut document, &page_key, &new_workspace_dir, &config).unwrap();

    // Verify file was saved in year subdirectory (use underscore format)
    let saved_file = new_workspace_dir.join("journals").join("2025").join("2025_12_31.md");
    assert!(saved_file.exists(), "Journal file should be saved in year subdirectory");

    // Load and verify properties
    let document2 = load_document(&new_workspace_dir, &config).unwrap();
    let page_key2 = document2.pages().next().unwrap().key.clone();
    let page2 = document2.get_page(&page_key2).unwrap();

    assert_eq!(page2.properties.tags, vec!["yearly-review"]);
    assert_eq!(page2.properties.other.get("year"), Some(&"2025".to_string()));
}
*/
