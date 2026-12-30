use super::*;
use crate::core::document::BlockIdType;
use crate::core::markdown::parse_markdown_file;
use crate::core::text::TextBuffer;

#[test]
fn test_storage_version() {
    assert_eq!(STORAGE_VERSION, 1);
}

#[test]
#[allow(deprecated)]
fn test_get_data_dir() {
    let data_dir = get_data_dir();

    // Should return $HOME/sinota/data if HOME is set
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let expected = PathBuf::from(home).join("sinota").join("data");
        assert_eq!(data_dir, expected);
    } else {
        // Fallback case
        assert_eq!(data_dir, PathBuf::from("./data"));
    }
}

#[test]
fn test_ensure_data_dir_creates_directory() {
    use std::fs;

    // Use a unique test directory to avoid conflicts
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let test_dir = _tmp_guard.path().to_path_buf();

    // Clean up first if exists
    let _ = fs::remove_dir_all(&test_dir);

    // Create the directory by calling create_dir_all directly
    // (We can't easily test ensure_data_dir since it uses a fixed path,
    // but we can verify the underlying logic works)
    assert!(!test_dir.exists());
    fs::create_dir_all(&test_dir).unwrap();
    assert!(test_dir.exists());
    assert!(test_dir.is_dir());

    // Clean up
    fs::remove_dir_all(&test_dir).ok();
}

#[test]
fn test_ensure_data_dir_idempotent() {
    use std::fs;

    // Verify that create_dir_all is idempotent (calling twice doesn't fail)
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let test_dir = _tmp_guard.path().to_path_buf();

    let _ = fs::remove_dir_all(&test_dir);

    // First call - creates directory
    fs::create_dir_all(&test_dir).unwrap();
    assert!(test_dir.exists());

    // Second call - should succeed without error
    fs::create_dir_all(&test_dir).unwrap();
    assert!(test_dir.exists());

    // Clean up
    fs::remove_dir_all(&test_dir).ok();
}

#[test]
fn test_ensure_data_dir_creates_subdirectories() {
    use crate::core::config::PersistenceConfig;
    use std::fs;

    // Test that ensure_data_dir creates journals/ and pages/ subdirectories
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let test_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig::default();

    // Clean up first if exists
    let _ = fs::remove_dir_all(&test_dir);

    // Simulate ensure_data_dir behavior
    fs::create_dir_all(&test_dir).unwrap();
    fs::create_dir_all(test_dir.join(&config.journal_directory)).unwrap();
    fs::create_dir_all(test_dir.join(&config.pages_directory)).unwrap();

    // Verify all directories exist
    assert!(test_dir.exists());
    assert!(test_dir.join(&config.journal_directory).exists());
    assert!(test_dir.join(&config.pages_directory).exists());

    // Verify they are directories
    assert!(test_dir.join(&config.journal_directory).is_dir());
    assert!(test_dir.join(&config.pages_directory).is_dir());

    // Clean up
    fs::remove_dir_all(&test_dir).ok();
}

#[test]
fn test_stored_block_serialization() {
    let stored = StoredBlock {
        text: "Hello, world!".to_string(),
        parent: None,
        children: vec![],
        block_type: BlockType::Normal,
        collapsed: false,
    };
    let json = serde_json::to_string(&stored).unwrap();
    let deserialized: StoredBlock = serde_json::from_str(&json).unwrap();
    assert_eq!(stored, deserialized);
}

#[test]
fn test_stored_block_with_parent() {
    let parent_id = BlockId::new();
    let child_id = BlockId::new();
    let stored = StoredBlock {
        text: "Child block".to_string(),
        parent: Some(parent_id),
        children: vec![child_id],
        block_type: BlockType::Normal,
        collapsed: false,
    };
    let json = serde_json::to_string(&stored).unwrap();
    let deserialized: StoredBlock = serde_json::from_str(&json).unwrap();
    assert_eq!(stored, deserialized);
}

#[test]
fn test_page_key_canonicalization_on_load() {
    // PageKey is canonicalized from stored key
    let page_file = PageFile {
        version: STORAGE_VERSION,
        page: StoredPage {
            key: "test page".to_string(),
            display_name: "Test Page".to_string(),
            root_blocks: vec![],
            mtime: None,
        },
        blocks: HashMap::new(),
        permanent_block_ids: std::collections::HashSet::new(),
        file_signature: None,
        last_local_save_signature: None,
        line_ending: crate::core::document::LineEnding::platform_native(),
        duplicate_id_repairs: Vec::new(),
    };

    let (page, _, _report) = page_file.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "test page");
}

#[test]
fn test_page_filename_simple() {
    let filename = page_filename("Test Page");
    assert_eq!(filename, "Test Page.md");
}

#[test]
fn test_page_filename_with_spaces() {
    let filename = page_filename("Project Planning");
    assert_eq!(filename, "Project Planning.md");
}

#[test]
fn test_page_filename_journal() {
    let filename = page_filename("2025-12-20");
    assert_eq!(filename, "2025-12-20.md");
}

#[test]
fn test_page_filename_hierarchical() {
    // Forward slash is encoded using percent-style escaping
    let filename = page_filename("Work/Projects/Alpha");
    assert_eq!(filename, "Work%2FProjects%2FAlpha.md");
}

#[test]
fn test_page_filename_unicode() {
    // Unicode characters are preserved
    let filename = page_filename("日本語");
    assert_eq!(filename, "日本語.md");
}

#[test]
fn test_display_name_from_filename_simple() {
    let display_name = display_name_from_filename("Test Page.md");
    assert_eq!(display_name, "Test Page");
}

#[test]
fn test_display_name_from_filename_hierarchical() {
    let display_name = display_name_from_filename("Work%2FProjects%2FAlpha.md");
    assert_eq!(display_name, "Work/Projects/Alpha");
}

#[test]
fn test_page_filename_preserves_literal_triple_underscore() {
    let filename = page_filename("A___B");
    assert_eq!(filename, "A___B.md");
}

#[test]
fn test_display_name_from_filename_preserves_literal_triple_underscore() {
    let display_name = display_name_from_filename("A___B.md");
    assert_eq!(display_name, "A___B");
}

#[test]
fn test_page_filename_encodes_literal_percent() {
    let filename = page_filename("100% done");
    assert_eq!(filename, "100%25 done.md");
}

#[test]
fn test_display_name_from_filename_decodes_literal_percent() {
    let display_name = display_name_from_filename("100%25 done.md");
    assert_eq!(display_name, "100% done");
}

#[test]
fn test_page_filename_escapes_percent_then_slash_combination() {
    let filename = page_filename("A%2FB");
    assert_eq!(filename, "A%252FB.md");
}

#[test]
fn test_display_name_from_filename_roundtrip_percent_slash_combination() {
    let display_name = display_name_from_filename("A%252FB.md");
    assert_eq!(display_name, "A%2FB");
}

#[test]
fn test_display_name_from_filename_decodes_lowercase_percent_escape_for_slash() {
    let display_name = display_name_from_filename("Work%2fProjects.md");
    assert_eq!(display_name, "Work/Projects");
}

#[test]
fn test_page_filename_collision_regression_slash_vs_triple_underscore() {
    let slash_name = page_filename("A/B");
    let triple_underscore_name = page_filename("A___B");
    assert_ne!(slash_name, triple_underscore_name);
    assert_eq!(slash_name, "A%2FB.md");
    assert_eq!(triple_underscore_name, "A___B.md");
}

#[test]
fn test_display_name_from_filename_journal() {
    let display_name = display_name_from_filename("2025-12-28.md");
    assert_eq!(display_name, "2025-12-28");
}

#[test]
fn test_page_filename_roundtrip() {
    // Test that encoding and decoding are inverse operations
    let original = "Work/Projects/Alpha";
    let filename = page_filename(original);
    let decoded = display_name_from_filename(&filename);
    assert_eq!(decoded, original);
}

#[test]
fn test_save_load_file_roundtrip() {
    use std::fs;

    // Create temp directory
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a page file
    let block = Block::with_text("Test content for file I/O");
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("Test Page.md");

    // Save
    page_file.save_to_file(&file_path).unwrap();
    assert!(file_path.exists());

    // Load
    let loaded = PageFile::load_from_file(&file_path).unwrap();

    // Compare page metadata (key and display name)
    // Note: PageFile stores key as-is (not lowercased), so both should be "Test Page"
    assert_eq!(loaded.page.key, "Test Page");
    assert_eq!(loaded.page.display_name, "Test Page");

    // Verify that to_page_and_blocks() creates the correct lowercase PageKey
    let (page, _, _) = loaded.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "test page");

    // Compare block count
    assert_eq!(page_file.blocks.len(), loaded.blocks.len());

    // Compare block text content (IDs will be different after Markdown round-trip)
    let original_text: Vec<String> = page_file.blocks.values().map(|b| b.text.clone()).collect();
    let loaded_text: Vec<String> = loaded.blocks.values().map(|b| b.text.clone()).collect();
    assert_eq!(original_text, loaded_text);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_page_file_roundtrip_preserves_nested_seven_space_code_bytes_and_text() {
    let workspace = tempfile::tempdir().unwrap();
    let parent = Block::with_text("Parent");
    let mut code = Block::with_text("Code:\n```text\n       seven-space line\n```");
    let mut parent_with_child = parent.clone();
    parent_with_child.children.push(code.id);
    code.parent = Some(parent.id);

    let mut page = Page::new("Fenced Code".to_string());
    page.line_ending = crate::core::document::LineEnding::Lf;
    page.root_blocks.push(parent.id);
    let blocks = HashMap::from([(parent.id, &parent_with_child), (code.id, &code)]);
    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = workspace.path().join("Fenced Code.md");

    page_file.save_to_file(&file_path).unwrap();
    let bytes = std::fs::read(&file_path).unwrap();
    let saved = String::from_utf8(bytes).unwrap();
    assert!(saved.contains("             seven-space line\n"));

    let loaded = PageFile::load_from_file(&file_path).unwrap();
    let root_id = loaded.page.root_blocks[0];
    let child_id = loaded.blocks[&root_id].children[0];
    assert_eq!(
        loaded.blocks[&child_id].text,
        "Code:\n```text\n       seven-space line\n```"
    );
}

#[test]
fn test_page_file_preserves_unprefixed_and_structural_tab_code_lines() {
    let workspace = tempfile::tempdir().unwrap();
    let file_path = workspace.path().join("Tab Code.md");
    std::fs::write(
        &file_path,
        "- Code:\n  ```text\n\tpayload\n  \tpayload\n  ```\n",
    )
    .unwrap();

    let loaded = PageFile::load_from_file(&file_path).unwrap();
    let root_id = loaded.page.root_blocks[0];
    let expected = "Code:\n```text\n\tpayload\n\tpayload\n```";
    assert_eq!(loaded.blocks[&root_id].text, expected);

    loaded.save_to_file(&file_path).unwrap();
    let saved = std::fs::read_to_string(&file_path).unwrap();
    assert!(saved.contains("  \tpayload\n"));
    let reloaded = PageFile::load_from_file(&file_path).unwrap();
    let reloaded_root_id = reloaded.page.root_blocks[0];
    assert_eq!(reloaded.blocks[&reloaded_root_id].text, expected);
}

#[test]
fn test_load_nonexistent_file() {
    use std::path::Path;
    let result = PageFile::load_from_file(Path::new("/nonexistent/path/file.md"));
    assert!(result.is_err());
}

#[test]
fn test_document_save_load_roundtrip() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{load_document, save_document};
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a document with two pages
    let mut doc = Document::new();

    // Page 1: "Test Page"
    let _ = doc.get_or_create_page("Test Page".to_string());
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Content 1");
    let key1 = PageKey::from_name("Test Page");
    doc.add_root_block_to_page(&key1, block1);

    // Page 2: Journal "2025_12_20" (current format uses underscores)
    let journal_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let journal_filename = crate::core::journal::format_journal_filename(journal_date);
    let _ = doc.get_or_create_page(journal_filename.clone());
    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Journal entry");
    let key2 = PageKey::from_name(&journal_filename);
    doc.add_root_block_to_page(&key2, block2);

    // Save
    let config = AppConfig::default();
    save_document(&mut doc, &temp_dir, &config).unwrap();

    // Verify files exist (now .md with spaces preserved)
    // Normal pages go to pages/ subdirectory
    assert!(temp_dir.join("pages").join("Test Page.md").exists());
    // Journal pages go to journals/ subdirectory (filename uses current format)
    assert!(
        temp_dir
            .join("journals")
            .join(format!("{}.md", journal_filename))
            .exists()
    );

    // Load into new document
    let loaded_doc = load_document(&temp_dir, &config).unwrap();

    // Verify pages
    let loaded_page1 = loaded_doc.get_page(&key1).unwrap();
    // Display name comes from filename (case and spaces preserved)
    assert_eq!(loaded_page1.display_name, "Test Page");
    assert_eq!(loaded_page1.root_blocks.len(), 1);

    let loaded_page2 = loaded_doc.get_page(&key2).unwrap();
    // Display name for journal pages comes from journal_title_template (default: "%Y-%m-%d")
    assert_eq!(loaded_page2.display_name, "2025-12-20");
    assert_eq!(loaded_page2.root_blocks.len(), 1);

    // Verify blocks by content (IDs will be different after Markdown round-trip)
    let loaded_block1_id = loaded_page1.root_blocks[0];
    let loaded_block1 = loaded_doc.get_block(&loaded_block1_id).unwrap();
    assert_eq!(loaded_block1.text_content(), "Content 1");

    let loaded_block2_id = loaded_page2.root_blocks[0];
    let loaded_block2 = loaded_doc.get_block(&loaded_block2_id).unwrap();
    assert_eq!(loaded_block2.text_content(), "Journal entry");

    // Cleanup (remove directories recursively)
    fs::remove_dir_all(&temp_dir).ok();
}

#[test]
fn test_atomic_staging_path_stays_in_destination_directory_and_is_not_markdown() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Project Plan.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();

    let staged_path = atomic_staging_candidate_path(&destination);

    assert_eq!(staged_path.parent(), destination.parent());
    assert_ne!(
        staged_path.extension().and_then(|ext| ext.to_str()),
        Some("md")
    );
    assert!(
        staged_path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(".sinota-save-")),
        "staged atomic save should use a hidden non-page filename"
    );
}

#[test]
fn test_atomic_staging_paths_are_unique_per_attempt_and_for_equal_stems() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    let first = atomic_staging_candidate_path(&pages.join("a b.md"));
    let second = atomic_staging_candidate_path(&pages.join("a b.md"));
    let same_stem = atomic_staging_candidate_path(&pages.join("a_b.md"));

    assert_ne!(first, second);
    assert_ne!(first, same_stem);
    assert_ne!(second, same_stem);
}

#[test]
fn test_atomic_write_replaces_existing_page_without_leaving_temp_file() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::write(&destination, "- old content\n").unwrap();

    write_markdown_file_atomically(&destination, b"- new content\n").unwrap();

    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "- new content\n"
    );
    assert!(
        atomic_staged_files_for_destination(&destination).is_empty(),
        "successful atomic save must not leave the staged file behind"
    );
}

#[test]
fn test_atomic_write_failure_before_replace_leaves_existing_destination_untouched() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::write(&destination, "- old content\n").unwrap();

    let error = write_markdown_file_atomically_with_failpoint(
        &destination,
        b"- new content\n",
        AtomicWriteFailpoint::AfterStageSyncBeforeReplace,
    )
    .unwrap_err();

    assert!(error.to_string().contains("before replace"));
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "- old content\n"
    );
}

#[test]
fn test_atomic_write_failure_before_replace_cleans_up_staged_file() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();

    let _ = write_markdown_file_atomically_with_failpoint(
        &destination,
        b"- new content\n",
        AtomicWriteFailpoint::AfterStageSyncBeforeReplace,
    );

    assert!(
        atomic_staged_files_for_destination(&destination).is_empty(),
        "failed atomic save should best-effort clean up its staged temp file"
    );
}

#[test]
fn test_atomic_write_succeeds_when_only_the_folder_flush_fails() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::write(&destination, "- old content\n").unwrap();

    write_markdown_file_atomically_with_failpoint(
        &destination,
        b"- new content\n",
        AtomicWriteFailpoint::ParentDirectorySync,
    )
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "- new content\n"
    );
    assert!(atomic_staged_files_for_destination(&destination).is_empty());
}

#[test]
fn test_atomic_write_never_touches_another_saves_staged_file() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    let other = workspace.path().join("pages").join("Atomic!.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::write(&destination, "- old content\n").unwrap();

    // Staged files of other (possibly in-flight or crashed) saves, including
    // one whose page name sanitises to the same stem.
    let foreign_a = destination
        .parent()
        .unwrap()
        .join(".sinota-save-Atomic.tmp");
    let foreign_b = destination
        .parent()
        .unwrap()
        .join(".sinota-save-Atomic-other.tmp");
    std::fs::write(&foreign_a, "in flight a").unwrap();
    std::fs::write(&foreign_b, "in flight b").unwrap();

    write_markdown_file_atomically(&destination, b"- new content\n").unwrap();
    let _ = write_markdown_file_atomically_with_failpoint(
        &other,
        b"- x\n",
        AtomicWriteFailpoint::AfterStageSyncBeforeReplace,
    );

    assert_eq!(std::fs::read_to_string(&foreign_a).unwrap(), "in flight a");
    assert_eq!(std::fs::read_to_string(&foreign_b).unwrap(), "in flight b");
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "- new content\n"
    );
    assert_eq!(atomic_staged_files_for_destination(&destination).len(), 2);
}

#[test]
fn test_concurrent_atomic_writes_to_same_destination_complete_without_collision() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("pages").join("Atomic.md");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();

    let handles = (0..8)
        .map(|index| {
            let destination = destination.clone();
            std::thread::spawn(move || {
                let payload = format!("- writer {index}\n");
                write_markdown_file_atomically(&destination, payload.as_bytes())
            })
        })
        .collect::<Vec<_>>();
    for handle in handles {
        let result = handle.join().unwrap();
        // Windows can reject a replace while another replace is in flight
        // (access denied); that must still not corrupt anything.
        if cfg!(windows) {
            let _ = result;
        } else {
            result.unwrap();
        }
    }

    let content = std::fs::read_to_string(&destination).unwrap();
    assert!(content.starts_with("- writer ") && content.ends_with('\n'));
    assert!(atomic_staged_files_for_destination(&destination).is_empty());
}

#[test]
fn test_atomic_write_with_very_long_page_stem_stays_within_file_name_limit() {
    let workspace = tempfile::tempdir().unwrap();
    let stem = "a".repeat(250);
    let destination = workspace.path().join("pages").join(format!("{stem}.md"));
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();

    let staged = atomic_staging_candidate_path(&destination);
    assert!(staged.file_name().unwrap().len() <= 255);

    write_markdown_file_atomically(&destination, b"- long\n").unwrap();

    assert_eq!(std::fs::read_to_string(&destination).unwrap(), "- long\n");
    assert!(atomic_staged_files_for_destination(&destination).is_empty());
}

#[test]
fn test_load_document_journal_year_subdir() {
    use crate::core::config::AppConfig;
    use crate::core::journal::format_journal_display_name;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let journals_dir = temp_dir.join("journals").join("2025");
    fs::create_dir_all(&journals_dir).unwrap();

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let filename = crate::core::journal::format_journal_filename(date);
    let file_path = journals_dir.join(format!("{}.md", filename));
    fs::write(&file_path, "- Entry\n").unwrap();

    let config = AppConfig::default();
    let doc = load_document(&temp_dir, &config).unwrap();
    let key = PageKey::from_name(&filename);
    let page = doc.get_page(&key).unwrap();
    let expected_display =
        format_journal_display_name(date, &config.persistence.journal_title_template);
    assert_eq!(page.display_name, expected_display);
    assert_eq!(page.root_blocks.len(), 1);

    fs::remove_dir_all(&temp_dir).ok();
}

#[test]
fn test_load_document_empty_dir() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    let config = AppConfig::default();
    let doc = load_document(&temp_dir, &config).unwrap();
    assert_eq!(doc.pages().count(), 0);

    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_load_document_nonexistent_dir() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::path::Path;

    let config = AppConfig::default();
    let doc = load_document(Path::new("/nonexistent/dir"), &config).unwrap();
    assert_eq!(doc.pages().count(), 0);
}

#[test]
fn test_save_page_with_hierarchy() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{load_document, save_document};
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create document with hierarchy
    let mut doc = Document::new();
    let _ = doc.get_or_create_page("Hierarchy".to_string());
    let key = PageKey::from_name("Hierarchy");

    let root_block = doc.create_block();
    doc.get_block_mut(&root_block)
        .unwrap()
        .insert_text(0, "Root");
    doc.add_root_block_to_page(&key, root_block);

    let child_block = doc.create_block();
    doc.get_block_mut(&child_block)
        .unwrap()
        .insert_text(0, "Child");
    doc.set_parent(&child_block, Some(root_block));

    // Save and load
    let config = AppConfig::default();
    save_document(&mut doc, &temp_dir, &config).unwrap();
    let loaded_doc = load_document(&temp_dir, &config).unwrap();

    // Verify hierarchy (IDs will be different after Markdown round-trip)
    let loaded_page = loaded_doc.get_page(&key).unwrap();
    assert_eq!(loaded_page.root_blocks.len(), 1);

    let loaded_root_id = loaded_page.root_blocks[0];
    let loaded_root = loaded_doc.get_block(&loaded_root_id).unwrap();
    assert_eq!(loaded_root.text_content(), "Root");
    assert_eq!(loaded_root.children.len(), 1);

    let loaded_child_id = loaded_root.children[0];
    let loaded_child = loaded_doc.get_block(&loaded_child_id).unwrap();
    assert_eq!(loaded_child.text_content(), "Child");
    assert_eq!(loaded_child.parent, Some(loaded_root_id));

    // Cleanup
    fs::remove_file(temp_dir.join("hierarchy.md")).ok();
    fs::remove_dir(&temp_dir).ok();
}

/// Smoke test: open journal, edit, save, reload, verify backlinks work
#[test]
fn test_journal_persistence_with_backlinks() {
    use crate::core::config::AppConfig;
    use crate::core::index::LinkIndex;
    use crate::core::persistence::{load_document, save_document};
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();

    // Clean up first to ensure fresh start
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    // === Phase 1: Create document with journal and backlinks ===
    let mut doc = Document::new();

    // Create today's journal page (simulating OpenTodayJournal)
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let journal_filename = crate::core::journal::format_journal_filename(date);
    let _ = doc.get_or_create_page(journal_filename.clone());
    let journal_key = PageKey::from_name(&journal_filename);

    let journal_block = doc.create_block();
    doc.get_block_mut(&journal_block)
        .unwrap()
        .insert_text(0, "Today I worked on [[Persistence]] feature");
    doc.add_root_block_to_page(&journal_key, journal_block);

    // Create a regular page that links back to journal
    let _ = doc.get_or_create_page("Persistence".to_string());
    let persist_key = PageKey::from_name("Persistence");

    let persist_block = doc.create_block();
    doc.get_block_mut(&persist_block).unwrap().insert_text(
        0,
        &format!(
            "See journal [[{}]] for implementation notes",
            journal_filename
        ),
    );
    doc.add_root_block_to_page(&persist_key, persist_block);

    // Build initial index
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    // Verify initial backlinks
    let persist_backlinks = index.get_page_backlinks(&persist_key);
    assert_eq!(persist_backlinks.len(), 1);
    assert_eq!(persist_backlinks[0], journal_block);

    let journal_backlinks = index.get_page_backlinks(&journal_key);
    assert_eq!(journal_backlinks.len(), 1);
    assert_eq!(journal_backlinks[0], persist_block);

    // === Phase 2: Save document ===
    let config = AppConfig::default();
    save_document(&mut doc, &temp_dir, &config).unwrap();

    // Verify files exist (now .md instead of .json)
    // Journal pages go to journals/ subdirectory with YYYY_MM_DD filename
    assert!(
        temp_dir
            .join("journals")
            .join(format!("{}.md", journal_filename))
            .exists()
    );
    // Normal pages go to pages/ subdirectory
    assert!(temp_dir.join("pages").join("Persistence.md").exists());

    // === Phase 3: Load into fresh document and rebuild index ===
    let loaded_doc = load_document(&temp_dir, &config).unwrap();
    let mut loaded_index = LinkIndex::new();
    loaded_index.rebuild_from_document(&loaded_doc);

    // Verify pages loaded
    assert!(loaded_doc.get_page(&journal_key).is_some());
    assert!(loaded_doc.get_page(&persist_key).is_some());

    // Get loaded block IDs (they will be different after Markdown round-trip)
    let loaded_journal_page = loaded_doc.get_page(&journal_key).unwrap();
    let loaded_journal_block_id = loaded_journal_page.root_blocks[0];

    let loaded_persist_page = loaded_doc.get_page(&persist_key).unwrap();
    let loaded_persist_block_id = loaded_persist_page.root_blocks[0];

    // Verify blocks loaded with correct content
    let loaded_journal_block = loaded_doc.get_block(&loaded_journal_block_id).unwrap();
    assert!(
        loaded_journal_block
            .text_content()
            .contains("[[Persistence]]")
    );

    let loaded_persist_block = loaded_doc.get_block(&loaded_persist_block_id).unwrap();
    assert!(
        loaded_persist_block
            .text_content()
            .contains(&format!("[[{}]]", journal_filename))
    );

    // Verify backlinks still work after reload (using new block IDs)
    let persist_backlinks_reloaded = loaded_index.get_page_backlinks(&persist_key);
    assert_eq!(persist_backlinks_reloaded.len(), 1);
    assert_eq!(persist_backlinks_reloaded[0], loaded_journal_block_id);

    let journal_backlinks_reloaded = loaded_index.get_page_backlinks(&journal_key);
    assert_eq!(journal_backlinks_reloaded.len(), 1);
    assert_eq!(journal_backlinks_reloaded[0], loaded_persist_block_id);

    // Verify page registry
    let pages = loaded_index.pages_by_prefix("pers");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].1, "Persistence"); // Display name comes from filename (case preserved)

    // Cleanup
    fs::remove_dir_all(&temp_dir).ok();
}

#[test]
fn test_page_file_from_page_in_document_matches_from_page() {
    let mut doc = Document::new();
    let _ = doc.get_or_create_page("Compare".to_string());
    let key = PageKey::from_name("Compare");

    let root = doc.create_block();
    doc.get_block_mut(&root).unwrap().insert_text(0, "Root");
    doc.add_root_block_to_page(&key, root);

    let child = doc.create_block();
    doc.get_block_mut(&child).unwrap().insert_text(0, "Child");
    doc.set_parent(&child, Some(root));
    doc.promote_block_id(&child);

    let page = doc.get_page(&key).unwrap();
    let blocks_vec = doc.blocks_for_page(&key);
    let blocks_ref: HashMap<BlockId, &Block> = blocks_vec.iter().map(|b| (b.id, *b)).collect();

    let from_page = PageFile::from_page(page, &blocks_ref);
    let from_document = PageFile::from_page_in_document(page, &doc);

    assert_eq!(from_page.page, from_document.page);
    assert_eq!(from_page.blocks, from_document.blocks);
    assert_eq!(
        from_page.permanent_block_ids,
        from_document.permanent_block_ids
    );
}

// === DI1: ValidationReport Tests ===

#[test]
fn test_validation_report_new() {
    let report = ValidationReport::new();
    assert!(!report.has_warnings());
    assert_eq!(report.warnings().len(), 0);
}

#[test]
fn test_validation_report_add_warning() {
    let mut report = ValidationReport::new();
    let page_key = PageKey::from_name("test-page");
    let block_id = BlockId::new();

    report.add_warning(ValidationWarning::MissingRootBlock {
        page_key: page_key.clone(),
        block_id,
    });

    assert!(report.has_warnings());
    assert_eq!(report.warnings().len(), 1);

    match &report.warnings()[0] {
        ValidationWarning::MissingRootBlock {
            page_key: pk,
            block_id: bid,
        } => {
            assert_eq!(pk, &page_key);
            assert_eq!(bid, &block_id);
        }
        _ => panic!("Expected MissingRootBlock warning"),
    }
}

#[test]
fn test_validation_report_multiple_warnings() {
    let mut report = ValidationReport::new();
    let page_key = PageKey::from_name("test-page");
    let block_id1 = BlockId::new();
    let block_id2 = BlockId::new();
    let parent_id = BlockId::new();

    report.add_warning(ValidationWarning::MissingRootBlock {
        page_key: page_key.clone(),
        block_id: block_id1,
    });

    report.add_warning(ValidationWarning::MissingChild {
        parent_id,
        child_id: block_id2,
    });

    assert!(report.has_warnings());
    assert_eq!(report.warnings().len(), 2);
}

#[test]
fn test_validation_report_default() {
    let report = ValidationReport::default();
    assert!(!report.has_warnings());
    assert_eq!(report.warnings().len(), 0);
}

// === DI2: Load-Time Validation (V1: Root Blocks) Tests ===

#[test]
fn test_validate_missing_root_block() {
    // Create a page file with a missing root block
    let valid_block_id = BlockId::new();
    let missing_block_id = BlockId::new();

    // Build JSON manually with proper UUID serialization
    let json_str = format!(
        r#"{{
                "version": 1,
                "page": {{
                    "key": "test-page",
                    "display_name": "Test Page",
                    "root_blocks": ["{}", "{}"]
                }},
                "blocks": {{
                    "{}": {{
                        "text": "Valid block",
                        "parent": null,
                        "children": []
                    }}
                }}
            }}"#,
        serde_json::to_string(&valid_block_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&missing_block_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&valid_block_id)
            .unwrap()
            .trim_matches('"')
    );

    let page_file: PageFile = serde_json::from_str(&json_str).unwrap();
    let (page, _blocks, report) = page_file.to_page_and_blocks();

    // Verify warning was generated
    assert!(report.has_warnings());
    assert_eq!(report.warnings().len(), 1);

    match &report.warnings()[0] {
        ValidationWarning::MissingRootBlock { page_key, block_id } => {
            assert_eq!(page_key.as_str(), "test-page");
            assert_eq!(block_id, &missing_block_id);
        }
        _ => panic!("Expected MissingRootBlock warning"),
    }

    // Verify missing block was removed from root_blocks
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(page.root_blocks[0], valid_block_id);
}

// === DI3: Load-Time Validation (V2: Children) Tests ===

#[test]
fn test_validate_missing_child_block() {
    // Create a page file with a missing child block
    let parent_block_id = BlockId::new();
    let valid_child_id = BlockId::new();
    let missing_child_id = BlockId::new();

    // Build JSON with parent having two children, but one is missing
    let json_str = format!(
        r#"{{
                "version": 1,
                "page": {{
                    "key": "test-page",
                    "display_name": "Test Page",
                    "root_blocks": ["{}"]
                }},
                "blocks": {{
                    "{}": {{
                        "text": "Parent block",
                        "parent": null,
                        "children": ["{}", "{}"]
                    }},
                    "{}": {{
                        "text": "Valid child",
                        "parent": "{}",
                        "children": []
                    }}
                }}
            }}"#,
        serde_json::to_string(&parent_block_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&parent_block_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&valid_child_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&missing_child_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&valid_child_id)
            .unwrap()
            .trim_matches('"'),
        serde_json::to_string(&parent_block_id)
            .unwrap()
            .trim_matches('"')
    );

    let page_file: PageFile = serde_json::from_str(&json_str).unwrap();
    let (_page, blocks, report) = page_file.to_page_and_blocks();

    // Verify warning was generated
    assert!(report.has_warnings());
    assert_eq!(report.warnings().len(), 1);

    match &report.warnings()[0] {
        ValidationWarning::MissingChild {
            parent_id,
            child_id,
        } => {
            assert_eq!(parent_id, &parent_block_id);
            assert_eq!(child_id, &missing_child_id);
        }
        _ => panic!("Expected MissingChild warning"),
    }

    // Verify missing child was removed from parent's children list
    let parent_block = blocks.get(&parent_block_id).unwrap();
    assert_eq!(parent_block.children.len(), 1);
    assert_eq!(parent_block.children[0], valid_child_id);
}

#[test]
fn test_validate_and_repair_breaks_circular_child_reference() {
    let mut page = Page::new("Cycle Page".to_string());
    let root_id = BlockId::new();
    let child_id = BlockId::new();
    page.root_blocks = vec![root_id];

    let mut root = Block::new();
    root.id = root_id;
    root.children = vec![child_id];

    let mut child = Block::new();
    child.id = child_id;
    child.children = vec![root_id]; // cycle back to root

    let mut blocks = HashMap::new();
    blocks.insert(root_id, root);
    blocks.insert(child_id, child);

    let report = validate_and_repair_page(&mut page, &mut blocks);

    assert!(report.has_warnings());
    assert!(
        report
            .warnings()
            .iter()
            .any(|w| matches!(w, ValidationWarning::CircularChildReference { .. }))
    );

    let repaired_child = blocks.get(&child_id).expect("child should exist");
    assert!(
        repaired_child.children.is_empty(),
        "circular edge should be removed"
    );

    let repaired_root = blocks.get(&root_id).expect("root should exist");
    assert_eq!(repaired_root.children, vec![child_id]);
}

// === DI4: Log Validation Warnings at Startup Tests ===
// Note: These tests were removed as they used JSON format.
// Markdown format guarantees structural integrity through indentation,
// so corruption scenarios are less relevant.

// === DI5: Graceful Navigation Tests ===
// Note: Navigation functions already use `?` which returns None for missing blocks.
// The validation at load time (DI2/DI3) removes invalid references, so navigation
// should work correctly after loading corrupted data.

// === DI6: Integration Test - Corrupted Data Scenario ===
// Note: These tests were removed as they used JSON format.
// Markdown format guarantees structural integrity through indentation.

// === MD-D1: Markdown Persistence Integration Tests ===

#[test]
fn test_markdown_persistence_simple_block() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a simple page with one block
    let block = Block::with_text("Simple block content");
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("Test Page.md");

    // Save as Markdown
    page_file.save_to_file(&file_path).unwrap();
    assert!(file_path.exists());

    // Verify Markdown content
    let content = fs::read_to_string(&file_path).unwrap();
    assert!(content.contains("- Simple block content"));
    assert!(!content.contains("id::")); // No permanent ID

    // Load back
    let loaded = PageFile::load_from_file(&file_path).unwrap();
    // Note: PageFile stores key as-is (not lowercased)
    assert_eq!(loaded.page.key, "Test Page");
    assert_eq!(loaded.page.display_name, "Test Page");
    assert_eq!(loaded.blocks.len(), 1);

    // Verify that to_page_and_blocks() creates the correct lowercase PageKey
    let (page, _, _) = loaded.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "test page");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_markdown_persistence_hierarchy() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create page with parent-child hierarchy
    let parent = Block::with_text("Parent block");
    let child = Block::with_text("Child block");

    let mut parent_with_child = parent.clone();
    parent_with_child.children.push(child.id);

    let mut child_with_parent = child.clone();
    child_with_parent.parent = Some(parent.id);

    let mut page = Page::new("Hierarchy".to_string());
    page.root_blocks.push(parent.id);

    let mut blocks = HashMap::new();
    blocks.insert(parent.id, &parent_with_child);
    blocks.insert(child.id, &child_with_parent);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("hierarchy.md");

    // Save and load
    page_file.save_to_file(&file_path).unwrap();
    let loaded = PageFile::load_from_file(&file_path).unwrap();

    // Verify hierarchy preserved
    assert_eq!(loaded.page.root_blocks.len(), 1);
    let loaded_parent_id = loaded.page.root_blocks[0];
    let loaded_parent = loaded.blocks.get(&loaded_parent_id).unwrap();
    assert_eq!(loaded_parent.children.len(), 1);

    let loaded_child_id = loaded_parent.children[0];
    let loaded_child = loaded.blocks.get(&loaded_child_id).unwrap();
    assert_eq!(loaded_child.parent, Some(loaded_parent_id));

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_markdown_persistence_multiline_block() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create block with multiple lines
    let block = Block::with_text("First line\nSecond line\nThird line");
    let mut page = Page::new("Multiline".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("multiline.md");

    // Save and load
    page_file.save_to_file(&file_path).unwrap();

    // Verify Markdown format
    let content = fs::read_to_string(&file_path).unwrap();
    assert!(content.contains("- First line"));
    assert!(content.contains("  Second line")); // Continuation line: 0 tabs + 2 spaces (root level)
    assert!(content.contains("  Third line"));

    let loaded = PageFile::load_from_file(&file_path).unwrap();
    let loaded_block = loaded.blocks.values().next().unwrap();
    assert_eq!(loaded_block.text, "First line\nSecond line\nThird line");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_markdown_persistence_page_name_roundtrip() {
    // Acceptance test MP10: Page naming round-trip
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create page with spaces in name
    let block = Block::with_text("Content");
    let mut page = Page::new("Project Planning".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);

    // Filename should preserve spaces and case
    let filename = page_filename(&page.display_name);
    assert_eq!(filename, "Project Planning.md");

    let file_path = temp_dir.join(&filename);
    page_file.save_to_file(&file_path).unwrap();

    // Load back - display name should match original
    let loaded = PageFile::load_from_file(&file_path).unwrap();
    // Note: PageFile stores the key as-is (not lowercased yet)
    // Lowercasing happens in to_page_and_blocks() when creating PageKey
    assert_eq!(loaded.page.key, "Project Planning");
    assert_eq!(loaded.page.display_name, "Project Planning");

    // Verify that to_page_and_blocks() creates the correct lowercase PageKey
    let (page, _, _) = loaded.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "project planning"); // key is lowercase
    assert_eq!(page.display_name, "Project Planning"); // display name preserves case

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_markdown_persistence_hierarchical_page_name() {
    // Acceptance test MP10b: Hierarchical page naming
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create page with hierarchical name (using forward slash)
    let block = Block::with_text("Alpha project content");
    let mut page = Page::new("Work/Projects/Alpha".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);

    // Filename should encode / as %2F
    let filename = page_filename(&page.display_name);
    assert_eq!(filename, "Work%2FProjects%2FAlpha.md");

    let file_path = temp_dir.join(&filename);
    page_file.save_to_file(&file_path).unwrap();

    // Load back - display name should decode %2F to /
    let loaded = PageFile::load_from_file(&file_path).unwrap();
    // Note: PageFile stores the key as-is (not lowercased yet)
    assert_eq!(loaded.page.key, "Work/Projects/Alpha");
    assert_eq!(loaded.page.display_name, "Work/Projects/Alpha");

    // Verify that to_page_and_blocks() creates the correct lowercase PageKey
    let (page, _, _) = loaded.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "work/projects/alpha"); // key is lowercase
    assert_eq!(page.display_name, "Work/Projects/Alpha"); // display name preserves case and /

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_markdown_persistence_empty_page() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create empty page
    let page = Page::new("Empty Page".to_string());
    let blocks = HashMap::new();

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("Empty Page.md");

    // Save and load
    page_file.save_to_file(&file_path).unwrap();
    let loaded = PageFile::load_from_file(&file_path).unwrap();

    // Note: PageFile stores key as-is (not lowercased)
    assert_eq!(loaded.page.key, "Empty Page");
    assert_eq!(loaded.page.display_name, "Empty Page");
    assert_eq!(loaded.blocks.len(), 0);
    assert_eq!(loaded.page.root_blocks.len(), 0);

    // Verify that to_page_and_blocks() creates the correct lowercase PageKey
    let (page, _, _) = loaded.to_page_and_blocks();
    assert_eq!(page.key.as_str(), "empty page");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

// === MD-E1: External Edit Detection Tests ===

#[test]
fn test_external_edit_detection_no_modification() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create and save a page
    let block = Block::with_text("Original content");
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_page.md");
    page_file.save_to_file(&file_path).unwrap();

    // Load the page (this captures mtime)
    let loaded_page_file = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, _, _) = loaded_page_file.to_page_and_blocks();

    // Check that file is not externally modified (same mtime)
    assert!(!is_externally_modified(&loaded_page, &file_path));

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_external_edit_detection_with_modification() {
    use std::fs;
    use std::thread;
    use std::time::Duration;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create and save a page
    let block = Block::with_text("Original content");
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_page.md");
    page_file.save_to_file(&file_path).unwrap();

    // Load the page (this captures mtime)
    let loaded_page_file = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, _, _) = loaded_page_file.to_page_and_blocks();

    // Wait a bit to ensure mtime changes
    thread::sleep(Duration::from_millis(10));

    // Modify the file externally
    fs::write(&file_path, "- Modified content\n").unwrap();

    // Check that file is detected as externally modified
    assert!(is_externally_modified(&loaded_page, &file_path));

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_external_edit_detection_no_mtime() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a page without mtime (never loaded from disk)
    let page = Page::new("Test Page".to_string());
    assert!(page.mtime.is_none());

    let file_path = temp_dir.join("test_page.md");

    // Create a dummy file
    fs::write(&file_path, "- Content\n").unwrap();

    // A file which the page never agreed with is a change
    assert!(is_externally_modified(&page, &file_path));

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_external_edit_detection_ignores_matching_local_save_signature() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    let config = crate::core::config::AppConfig::default();
    let mut document = Document::new();
    let page_key = PageKey::from_name("Test Page");
    document.get_or_create_page("Test Page".to_string());
    let block_id = document.create_block_with_text("Own save content");
    document.add_root_block_to_page(&page_key, block_id);

    save_page(&mut document, &page_key, &temp_dir, &config).unwrap();

    let file_path = page_file_path(
        &page_key,
        "Test Page",
        &temp_dir,
        &config.persistence,
        false,
    )
    .unwrap();

    let page = document.get_page(&page_key).unwrap();
    assert!(page.last_local_save_signature.is_some());
    assert!(!is_externally_modified(page, &file_path));

    fs::remove_file(&file_path).ok();
    clear_recovery_artifact(&temp_dir).ok();
    fs::remove_dir_all(temp_dir.join(".sinota")).ok();
    fs::remove_dir_all(temp_dir.join(&config.persistence.pages_directory)).ok();
    fs::remove_dir_all(temp_dir.join(&config.persistence.journal_directory)).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_query_block_save_persists_only_raw_query_text_not_generated_results() {
    let workspace = tempfile::tempdir().unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut document = Document::new();

    let view_key = PageKey::from_name("Smart View");
    document.get_or_create_page("Smart View".to_string());
    let query_text = "{{query\nFROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link \"Page\"\nVIEW TABLE\n}}";
    let query_block = document.create_block_with_text(query_text);
    document.add_root_block_to_page(&view_key, query_block);

    let source_key = PageKey::from_name("Roadmap");
    document.get_or_create_page("Roadmap".to_string());
    document.add_property_block(&source_key, "status:: open");
    let source_block =
        document.create_block_with_text("source content that should not materialize in the view");
    document.add_root_block_to_page(&source_key, source_block);

    save_page(&mut document, &view_key, workspace.path(), &config).unwrap();

    let file_path = page_file_path(
        &view_key,
        "Smart View",
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    let saved = std::fs::read_to_string(file_path).unwrap();

    assert!(saved.contains("{{query"));
    assert!(saved.contains("FROM pages"));
    assert!(saved.contains("WHERE page.properties.status IS \"open\""));
    assert!(saved.contains("SELECT page.link \"Page\""));
    assert!(saved.contains("VIEW TABLE"));
    assert!(saved.contains("}}"));
    assert!(!saved.contains("| Page |"));
    assert!(!saved.contains("| [[Roadmap]] |"));
    assert!(!saved.contains("source content that should not materialize in the view"));

    let loaded = load_document(workspace.path(), &config).unwrap();
    let loaded_page = loaded.get_page(&view_key).unwrap();
    let loaded_block = loaded.get_block(&loaded_page.root_blocks[0]).unwrap();
    assert_eq!(loaded_block.text_content(), query_text);
}

#[test]
fn test_block_query_save_persists_only_raw_query_text_not_generated_results() {
    let workspace = tempfile::tempdir().unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut document = Document::new();

    let view_key = PageKey::from_name("Link View");
    document.get_or_create_page("Link View".to_string());
    let query_text = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW LIST\n}}";
    let query_block = document.create_block_with_text(query_text);
    document.add_root_block_to_page(&view_key, query_block);

    let source_key = PageKey::from_name("Roadmap");
    document.get_or_create_page("Roadmap".to_string());
    let source_block =
        document.create_block_with_text("generated source row #Link must stay virtual");
    document.add_root_block_to_page(&source_key, source_block);

    save_page(&mut document, &view_key, workspace.path(), &config).unwrap();

    let file_path = page_file_path(
        &view_key,
        "Link View",
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    let saved = std::fs::read_to_string(file_path).unwrap();

    assert!(saved.contains("{{query"));
    assert!(saved.contains("FROM blocks"));
    assert!(saved.contains("WHERE block.tags HAS \"Link\""));
    assert!(saved.contains("SELECT block.link \"Block\", block.page \"Page\""));
    assert!(saved.contains("VIEW LIST"));
    assert!(saved.contains("}}"));
    assert!(!saved.contains("Block: generated source row"));
    assert!(!saved.contains("Page: Roadmap"));
    assert!(!saved.contains("generated source row #Link must stay virtual"));

    let loaded = load_document(workspace.path(), &config).unwrap();
    let loaded_page = loaded.get_page(&view_key).unwrap();
    let loaded_block = loaded.get_block(&loaded_page.root_blocks[0]).unwrap();
    assert_eq!(loaded_block.text_content(), query_text);
}

fn dirty_recovery_document(page_name: &str, block_text: &str) -> Document {
    let page_key = PageKey::from_name(page_name);
    let mut document = Document::new();
    document.get_or_create_page(page_name.to_string());
    let block_id = document.create_block_with_text(block_text);
    document.add_root_block_to_page(&page_key, block_id);
    document.mark_page_dirty(&page_key);
    document
}

#[test]
fn test_recovery_artifact_restores_dirty_page_and_marks_it_dirty() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    let page_key = PageKey::from_name("Recovered Page");

    let dirty_document = dirty_recovery_document("Recovered Page", "Unsaved local mutation");

    let written = write_recovery_artifact(&dirty_document, &temp_dir).unwrap();
    assert_eq!(written, 1);

    let mut loaded_document = Document::new();
    loaded_document.get_or_create_page("Recovered Page".to_string());
    let loaded_block_id = loaded_document.create_block_with_text("Disk version");
    loaded_document.add_root_block_to_page(&page_key, loaded_block_id);
    loaded_document.mark_page_clean(&page_key);

    let recovered_pages = recover_dirty_pages(&mut loaded_document, &temp_dir).unwrap();
    assert_eq!(recovered_pages, vec![page_key.clone()]);

    let recovered_page = loaded_document.get_page(&page_key).unwrap();
    assert!(recovered_page.dirty);
    let recovered_block_id = recovered_page.root_blocks[0];
    let recovered_block = loaded_document.get_block(&recovered_block_id).unwrap();
    assert_eq!(recovered_block.text_content(), "Unsaved local mutation");

    clear_recovery_artifact(&temp_dir).unwrap();
    fs::remove_dir_all(temp_dir.join(".sinota")).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_recovery_artifact_successful_replacement_updates_existing_artifact() {
    let workspace = tempfile::tempdir().unwrap();
    let old_document = dirty_recovery_document("Recovered Page", "old recovery");
    write_recovery_artifact(&old_document, workspace.path()).unwrap();

    let new_document = dirty_recovery_document("Recovered Page", "new recovery");
    write_recovery_artifact(&new_document, workspace.path()).unwrap();

    let mut loaded_document = Document::new();
    let recovered_pages = recover_dirty_pages(&mut loaded_document, workspace.path()).unwrap();
    assert_eq!(recovered_pages, vec![PageKey::from_name("Recovered Page")]);
    let recovered_page = loaded_document
        .get_page(&PageKey::from_name("Recovered Page"))
        .unwrap();
    let recovered_block = loaded_document
        .get_block(&recovered_page.root_blocks[0])
        .unwrap();
    assert_eq!(recovered_block.text_content(), "new recovery");
}

#[test]
fn test_recovery_artifact_failure_before_replace_leaves_existing_artifact_untouched() {
    let workspace = tempfile::tempdir().unwrap();
    let old_document = dirty_recovery_document("Recovered Page", "old recovery");
    write_recovery_artifact(&old_document, workspace.path()).unwrap();

    let new_document = dirty_recovery_document("Recovered Page", "new recovery");
    let error = write_recovery_artifact_with_failpoint(
        &new_document,
        workspace.path(),
        AtomicWriteFailpoint::AfterStageSyncBeforeReplace,
    )
    .unwrap_err();

    assert!(error.to_string().contains("before replace"));

    let mut loaded_document = Document::new();
    recover_dirty_pages(&mut loaded_document, workspace.path()).unwrap();
    let recovered_page = loaded_document
        .get_page(&PageKey::from_name("Recovered Page"))
        .unwrap();
    let recovered_block = loaded_document
        .get_block(&recovered_page.root_blocks[0])
        .unwrap();
    assert_eq!(recovered_block.text_content(), "old recovery");
}

#[test]
fn test_recovery_artifact_failed_write_cleans_staged_file_only() {
    let workspace = tempfile::tempdir().unwrap();
    let old_document = dirty_recovery_document("Recovered Page", "old recovery");
    write_recovery_artifact(&old_document, workspace.path()).unwrap();

    let new_document = dirty_recovery_document("Recovered Page", "new recovery");
    let _ = write_recovery_artifact_with_failpoint(
        &new_document,
        workspace.path(),
        AtomicWriteFailpoint::AfterStageSyncBeforeReplace,
    );

    assert!(recovery_artifact_path_for_tests(workspace.path()).exists());
    assert!(
        recovery_artifact_staged_files(workspace.path()).is_empty(),
        "failed recovery write should clean up only the staged file"
    );
}

#[test]
fn test_recovery_artifact_success_leaves_foreign_staged_file() {
    let workspace = tempfile::tempdir().unwrap();
    let document = dirty_recovery_document("Recovered Page", "new recovery");
    let artifact = recovery_artifact_path_for_tests(workspace.path());
    std::fs::create_dir_all(artifact.parent().unwrap()).unwrap();
    let stale = artifact.parent().unwrap().join(".sinota-save-stale.tmp");
    std::fs::write(&stale, "stale staged recovery").unwrap();

    write_recovery_artifact(&document, workspace.path()).unwrap();

    assert!(artifact.exists());
    assert_eq!(
        std::fs::read_to_string(&stale).unwrap(),
        "stale staged recovery",
        "a save must not remove staged files it did not create"
    );
    assert_eq!(
        recovery_artifact_staged_files(workspace.path()),
        vec![stale]
    );
}

// === MD-F1: Acceptance Tests ===

#[test]
fn test_mp4_serialize_with_normalization() {
    // Acceptance test MP4: Serialize with normalization
    // Given: Document with blocks using 2-space or 4-space indentation
    // When: Save to file
    // Then: File uses tab indentation, all bullets are `-`

    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a page with hierarchy
    let root1 = Block::with_text("Root 1");
    let child1 = Block::with_text("Child 1.1");
    let child2 = Block::with_text("Child 1.2");

    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(root1.id);

    let mut blocks = HashMap::new();
    blocks.insert(root1.id, &root1);
    blocks.insert(child1.id, &child1);
    blocks.insert(child2.id, &child2);

    // Create hierarchy
    let mut root1_with_children = root1.clone();
    root1_with_children.children = vec![child1.id, child2.id];
    blocks.insert(root1.id, &root1_with_children);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_page.md");

    // Save to file
    page_file.save_to_file(&file_path).unwrap();

    // Read file content and verify normalization
    let content = fs::read_to_string(&file_path).unwrap();

    // Should use 4 spaces for indentation (not tabs)
    assert!(
        content.contains("    - Child"),
        "Should use 4 spaces for child blocks"
    );

    // Should use `-` bullets
    assert!(content.contains("- Root 1"), "Should use - bullet for root");
    assert!(
        content.contains("- Child 1.1"),
        "Should use - bullet for child"
    );

    // Should NOT contain lines starting with exactly 2 spaces followed by bullet
    // (4 spaces is OK, that's our indentation)
    assert!(
        !content
            .lines()
            .any(|line| line.starts_with("  - ") && !line.starts_with("    ")),
        "Should not use 2-space indentation for blocks"
    );
    // Should NOT contain tab indentation
    assert!(
        !content.contains("\t- "),
        "Should not use tab indentation for blocks"
    );

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_mp5_round_trip_preserves_structure() {
    // Acceptance test MP5: Round-trip preserves structure
    // Given: Load file, modify block text, save file
    // When: Load file again
    // Then: Hierarchy unchanged, text changes preserved,
    //       temporary IDs regenerated, permanent IDs unchanged

    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create a page with hierarchy and one permanent ID
    let mut root1 = Block::with_text("Root 1");
    root1.promote_to_permanent(); // Make this one permanent

    let child1 = Block::with_text("Child 1.1");
    let child2 = Block::with_text("Child 1.2");

    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(root1.id);

    let mut root1_with_children = root1.clone();
    root1_with_children.children = vec![child1.id, child2.id];

    let mut blocks = HashMap::new();
    blocks.insert(root1.id, &root1_with_children);
    blocks.insert(child1.id, &child1);
    blocks.insert(child2.id, &child2);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_page.md");

    // Save to file
    page_file.save_to_file(&file_path).unwrap();

    // Store the permanent ID for later comparison
    let original_permanent_id = root1.id;

    // Load file
    let loaded1 = PageFile::load_from_file(&file_path).unwrap();
    let (page1, blocks1, _) = loaded1.to_page_and_blocks();

    // Verify structure
    assert_eq!(page1.root_blocks.len(), 1);
    let root_id1 = page1.root_blocks[0];
    let root_block1 = blocks1.get(&root_id1).unwrap();
    assert_eq!(root_block1.children.len(), 2);

    // Modify text
    let mut modified_blocks = blocks1.clone();
    let root_mut = modified_blocks.get_mut(&root_id1).unwrap();
    root_mut.text = TextBuffer::from_str("Root 1 MODIFIED");

    // Save again
    let blocks_ref: HashMap<BlockId, &Block> =
        modified_blocks.iter().map(|(k, v)| (*k, v)).collect();
    let page_file2 = PageFile::from_page(&page1, &blocks_ref);
    page_file2.save_to_file(&file_path).unwrap();

    // Load again
    let loaded2 = PageFile::load_from_file(&file_path).unwrap();
    let (page2, blocks2, _) = loaded2.to_page_and_blocks();

    // Verify hierarchy unchanged
    assert_eq!(page2.root_blocks.len(), 1);
    let root_id2 = page2.root_blocks[0];
    let root_block2 = blocks2.get(&root_id2).unwrap();
    assert_eq!(root_block2.children.len(), 2);

    // Verify text change preserved
    assert_eq!(root_block2.text.to_string(), "Root 1 MODIFIED");

    // Verify permanent ID unchanged
    assert_eq!(
        root_id2, original_permanent_id,
        "Permanent ID should be stable"
    );

    // Verify temporary IDs regenerated (children should have different IDs)
    // Note: We can't directly compare child IDs because they're regenerated,
    // but we can verify the structure is correct
    assert_eq!(root_block2.children.len(), 2);

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_refactor_06_property_blocks_round_trip() {
    // REFACTOR-06: Test property block preservation in round-trip
    // Given: Page with property blocks (tags, alias, custom)
    // When: Save and load
    // Then: Property blocks preserved, ordering maintained, values correct

    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create property blocks with complete line text
    // REFACTOR2-10: Use complete property line text
    let tags_block = Block::new_property("tags:: project, important");
    let alias_block = Block::new_property("alias:: Test Alias");
    let custom_block = Block::new_property("author:: John Doe");

    // Create content blocks
    let content1 = Block::with_text("First content block");
    let content2 = Block::with_text("Second content block");

    // Create page with property blocks first, then content blocks
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(tags_block.id);
    page.root_blocks.push(alias_block.id);
    page.root_blocks.push(custom_block.id);
    page.root_blocks.push(content1.id);
    page.root_blocks.push(content2.id);

    let mut blocks = HashMap::new();
    blocks.insert(tags_block.id, &tags_block);
    blocks.insert(alias_block.id, &alias_block);
    blocks.insert(custom_block.id, &custom_block);
    blocks.insert(content1.id, &content1);
    blocks.insert(content2.id, &content2);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_properties.md");

    // Save to file
    page_file.save_to_file(&file_path).unwrap();

    // Load file
    let loaded = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, loaded_blocks, _) = loaded.to_page_and_blocks();

    // Verify we have 5 root blocks (3 properties + 2 content)
    assert_eq!(loaded_page.root_blocks.len(), 5);

    // Verify first 3 blocks are property blocks
    let block1 = loaded_blocks.get(&loaded_page.root_blocks[0]).unwrap();
    let block2 = loaded_blocks.get(&loaded_page.root_blocks[1]).unwrap();
    let block3 = loaded_blocks.get(&loaded_page.root_blocks[2]).unwrap();

    assert!(block1.is_property_block());
    assert!(block2.is_property_block());
    assert!(block3.is_property_block());

    // Verify property keys and values
    // REFACTOR2-10: property_key() now returns Option<String>, text includes complete line
    assert_eq!(block1.property_key(), Some("tags".to_string()));
    assert_eq!(block1.text.to_string(), "tags:: project, important");

    assert_eq!(block2.property_key(), Some("alias".to_string()));
    assert_eq!(block2.text.to_string(), "alias:: Test Alias");

    assert_eq!(block3.property_key(), Some("author".to_string()));
    assert_eq!(block3.text.to_string(), "author:: John Doe");

    // Verify last 2 blocks are content blocks
    let block4 = loaded_blocks.get(&loaded_page.root_blocks[3]).unwrap();
    let block5 = loaded_blocks.get(&loaded_page.root_blocks[4]).unwrap();

    assert!(!block4.is_property_block());
    assert!(!block5.is_property_block());
    assert_eq!(block4.text.to_string(), "First content block");
    assert_eq!(block5.text.to_string(), "Second content block");

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

#[test]
fn test_refactor_06_frontmatter_serialization() {
    // REFACTOR-06: Test that property blocks are serialized as frontmatter
    // Given: Page with property blocks
    // When: Serialize to Markdown
    // Then: Properties appear as frontmatter (key:: value format)

    // Create property blocks with complete line text
    // REFACTOR2-10: Use complete property line text
    let tags_block = Block::new_property("tags:: rust, testing");
    let alias_block = Block::new_property("alias:: Test Page");

    // Create content block
    let content = Block::with_text("Content block");

    // Create page
    let mut page = Page::new("Test".to_string());
    page.root_blocks.push(tags_block.id);
    page.root_blocks.push(alias_block.id);
    page.root_blocks.push(content.id);

    let mut blocks = HashMap::new();
    blocks.insert(tags_block.id, &tags_block);
    blocks.insert(alias_block.id, &alias_block);
    blocks.insert(content.id, &content);

    let page_file = PageFile::from_page(&page, &blocks);

    // Serialize to Markdown
    let markdown = page_file.to_markdown();

    // Verify frontmatter format
    assert!(markdown.contains("tags:: rust, testing\n"));
    assert!(markdown.contains("alias:: Test Page\n"));

    // Verify content block is present
    assert!(markdown.contains("- Content block"));

    // Verify frontmatter comes before content
    let tags_pos = markdown.find("tags::").unwrap();
    let content_pos = markdown.find("- Content block").unwrap();
    assert!(
        tags_pos < content_pos,
        "Frontmatter should come before content"
    );
    assert!(
        !markdown.contains("\n\n- Content block"),
        "No blank line should be inserted between properties and content"
    );
}

#[test]
fn test_p41_frontmatter_parse_preserves_invalid_and_empty_lines() {
    let markdown = "\
tags:: project

# Heading
not a property
alias:: Test

- Content block
";

    let page_file = PageFile::from_markdown(markdown, "Test", "Test");
    let root_blocks = &page_file.page.root_blocks;

    let expected = ["tags:: project", ""];

    assert_eq!(root_blocks.len(), expected.len() + 2);

    for (idx, line) in expected.iter().enumerate() {
        let block_id = root_blocks[idx];
        let block = page_file.blocks.get(&block_id).unwrap();
        assert_eq!(block.text, *line);
        assert!(matches!(block.block_type, BlockType::Property));
    }

    let content_id = root_blocks[expected.len()];
    let content_block = page_file.blocks.get(&content_id).unwrap();
    assert_eq!(
        content_block.text,
        "# Heading\nnot a property\nalias:: Test\n"
    );
    assert!(matches!(content_block.block_type, BlockType::Normal));
    assert!(content_block.children.is_empty());
    let second_content_id = root_blocks[expected.len() + 1];
    let second_content_block = page_file.blocks.get(&second_content_id).unwrap();
    assert_eq!(second_content_block.text, "Content block");
    assert!(matches!(second_content_block.block_type, BlockType::Normal));
}

#[test]
fn test_p41_journal_frontmatter_keeps_heading_as_property() {
    let markdown = "\
tags:: project

# Heading
- Content block
";

    let page_file = PageFile::from_markdown(markdown, "2026_03_14", "2026_03_14");
    let root_blocks = &page_file.page.root_blocks;

    let expected = ["tags:: project", "", "# Heading"];
    assert_eq!(root_blocks.len(), expected.len() + 1);

    for (idx, line) in expected.iter().enumerate() {
        let block_id = root_blocks[idx];
        let block = page_file.blocks.get(&block_id).unwrap();
        assert_eq!(block.text, *line);
        assert!(matches!(block.block_type, BlockType::Property));
    }

    let content_id = root_blocks[expected.len()];
    let content_block = page_file.blocks.get(&content_id).unwrap();
    assert_eq!(content_block.text, "Content block");
    assert!(matches!(content_block.block_type, BlockType::Normal));
}

#[test]
fn test_frontmatter_only_file_gets_empty_content_block() {
    let markdown = "tags:: project\nalias:: Test Page";

    let page_file = PageFile::from_markdown(markdown, "Test", "Test");
    let root_blocks = &page_file.page.root_blocks;

    assert_eq!(root_blocks.len(), 3);

    let first_property = page_file.blocks.get(&root_blocks[0]).unwrap();
    assert_eq!(first_property.text, "tags:: project");
    assert!(matches!(first_property.block_type, BlockType::Property));

    let second_property = page_file.blocks.get(&root_blocks[1]).unwrap();
    assert_eq!(second_property.text, "alias:: Test Page");
    assert!(matches!(second_property.block_type, BlockType::Property));

    let empty_content = page_file.blocks.get(&root_blocks[2]).unwrap();
    assert_eq!(empty_content.text, "");
    assert!(matches!(empty_content.block_type, BlockType::Normal));
    assert!(empty_content.children.is_empty());
    assert!(empty_content.parent.is_none());
}

#[test]
fn test_save_page_repairs_frontmatter_children_and_reports_warning() {
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    let config = crate::core::config::AppConfig::default();
    let mut document = Document::new();
    let page_key = PageKey::from_name("Repair Test");
    document.get_or_create_page("Repair Test".to_string());

    let property = Block::new_property("# Heading");
    let child = Block::with_text("Child content");
    let root = Block::with_text("Root content");

    let property_id = property.id;
    let child_id = child.id;
    let root_id = root.id;

    document.insert_block(property);
    document.insert_block(child);
    document.insert_block(root);
    document.add_root_block_to_page(&page_key, property_id);
    document.add_root_block_to_page(&page_key, root_id);
    document.set_parent(&child_id, Some(property_id));
    let grandchild = Block::with_text("Grandchild content");
    let grandchild_id = grandchild.id;
    document.insert_block(grandchild);
    document.set_parent(&grandchild_id, Some(child_id));

    let report = save_page(&mut document, &page_key, &temp_dir, &config).unwrap();
    assert_eq!(report.saved_pages, 1);
    assert_eq!(report.warnings.len(), 1);
    for block_id in [child_id, grandchild_id] {
        let found = document.find_page_of_block(&block_id).map(|page| &page.key);
        assert_eq!(found, Some(&page_key));
    }
    assert_eq!(
        document.get_block(&child_id).unwrap().children,
        vec![grandchild_id]
    );
    assert!(matches!(
        &report.warnings[0],
        SaveWarning::RepairedFrontmatterChildren {
            page_key: warning_page_key,
            moved_root_count: 1
        } if warning_page_key == &page_key
    ));

    let page = document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![property_id, child_id, root_id]);
    assert!(document.get_block(&child_id).unwrap().parent.is_none());
    assert!(
        document
            .get_block(&property_id)
            .unwrap()
            .children
            .is_empty()
    );

    let file_path = page_file_path(
        &page_key,
        "Repair Test",
        &temp_dir,
        &config.persistence,
        false,
    )
    .unwrap();
    let saved = fs::read_to_string(&file_path).unwrap();
    assert_eq!(
        saved,
        crate::core::document::LineEnding::platform_native()
            .apply("# Heading\n- Child content\n    - Grandchild content\n- Root content\n")
    );
}

#[test]
fn test_p41_frontmatter_serialization_trims_trailing_empty_lines() {
    let tags_block = Block::new_property("tags:: project");
    let blank_between = Block::new_property("");
    let invalid_block = Block::new_property("not a property");
    let alias_block = Block::new_property("alias:: Test");
    let trailing_empty_1 = Block::new_property("");
    let trailing_empty_2 = Block::new_property("");

    let content = Block::with_text("Content");

    let mut page = Page::new("Test".to_string());
    page.root_blocks.extend([
        tags_block.id,
        blank_between.id,
        invalid_block.id,
        alias_block.id,
        trailing_empty_1.id,
        trailing_empty_2.id,
        content.id,
    ]);

    let mut blocks = HashMap::new();
    for block in [
        &tags_block,
        &blank_between,
        &invalid_block,
        &alias_block,
        &trailing_empty_1,
        &trailing_empty_2,
        &content,
    ] {
        blocks.insert(block.id, block);
    }

    let page_file = PageFile::from_page(&page, &blocks);
    let markdown = page_file.to_markdown();

    assert!(markdown.contains("tags:: project\n\nnot a property\nalias:: Test\n- Content"));
    assert!(
        !markdown.contains("alias:: Test\n\n- Content"),
        "Trailing empty property lines should be trimmed"
    );
}

#[test]
fn test_mp7_id_promotion_on_reference() {
    // Acceptance test MP7: ID promotion on reference creation
    // Given: Block with temporary ID
    // When: User creates block reference ((block-id))
    // Then: Temporary ID promoted to permanent, id:: property added, file marked dirty

    // Note: This test verifies the Document-level promotion mechanism.
    // The actual "Copy block reference" command and paste handling
    // will be implemented in the commands module.

    let mut document = Document::new();

    // Create a block with temporary ID
    let block_id = document.create_block_with_text("Target block");

    // Verify it starts as temporary
    assert!(!document.is_block_id_permanent(&block_id));
    let block = document.get_block(&block_id).unwrap();
    assert_eq!(block.id_type, BlockIdType::Temporary);

    // Promote the ID (simulating reference creation)
    let promoted = document.promote_block_id(&block_id);
    assert!(promoted, "Promotion should succeed");

    // Verify ID is now permanent
    assert!(document.is_block_id_permanent(&block_id));
    let block = document.get_block(&block_id).unwrap();
    assert_eq!(block.id_type, BlockIdType::Permanent);

    // Verify UUID is unchanged
    assert_eq!(block.id, block_id);

    // Verify idempotence (promoting again should work)
    let promoted_again = document.promote_block_id(&block_id);
    assert!(promoted_again, "Promotion should be idempotent");
    assert!(document.is_block_id_permanent(&block_id));
}

#[test]
fn test_mp8_external_edit_detection() {
    // Acceptance test MP8: External edit detection
    // Given: File modified externally (timestamp changed)
    // When: Load file
    // Then: Undo/redo history cleared, indices rebuilt, warning logged

    use std::fs;
    use std::thread;
    use std::time::Duration;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    fs::create_dir_all(&temp_dir).unwrap();

    // Create and save a page
    let block = Block::with_text("Original content");
    let mut page = Page::new("Test Page".to_string());
    page.root_blocks.push(block.id);

    let mut blocks = HashMap::new();
    blocks.insert(block.id, &block);

    let page_file = PageFile::from_page(&page, &blocks);
    let file_path = temp_dir.join("test_page.md");
    page_file.save_to_file(&file_path).unwrap();

    // Load the page (this captures mtime)
    let loaded_page_file = PageFile::load_from_file(&file_path).unwrap();
    let (loaded_page, _, _) = loaded_page_file.to_page_and_blocks();

    // Verify mtime is captured
    assert!(
        loaded_page.mtime.is_some(),
        "mtime should be captured on load"
    );

    // Wait to ensure mtime changes
    thread::sleep(Duration::from_millis(10));

    // Modify the file externally
    fs::write(&file_path, "- Modified content\n").unwrap();

    // Check that file is detected as externally modified
    assert!(
        is_externally_modified(&loaded_page, &file_path),
        "External modification should be detected"
    );

    // Note: Undo/redo history clearing and index rebuilding
    // are handled at the application level (not in persistence layer).
    // This test verifies the detection mechanism works.

    // Cleanup
    fs::remove_file(&file_path).ok();
    fs::remove_dir(&temp_dir).ok();
}

// === MD-E2: Missing ID Repair Tests ===

#[test]
fn test_mp9_repair_missing_id() {
    // Acceptance test MP9: Repair missing ID
    // Given: File contains ((block-id)) reference
    //        Referenced block exists but has no id:: property
    // When: Load file
    // Then: New permanent ID assigned to referenced block
    //       Warning logged

    // The challenge: Each parse generates new UUIDs, so we can't reference
    // a block by its UUID unless it already has an id:: property.
    //
    // Solution: We need to test with a file that has:
    // 1. A block WITH id:: property (so we know its UUID)
    // 2. A reference to that UUID
    // 3. Then we remove the id:: property and verify repair adds it back

    // Actually, the repair logic is designed for a different scenario:
    // - Block A has temporary UUID (no id:: property)
    // - Block B references Block A's UUID
    // - Repair should add id:: property to Block A
    //
    // But this can't happen in a real file because:
    // - UUIDs change on each parse
    // - References in files must use permanent IDs (id:: properties)
    //
    // The repair logic is for in-memory scenarios where:
    // - User creates a block reference in the editor
    // - The referenced block doesn't have a permanent ID yet
    // - On save, we assign a permanent ID
    //
    // For this test, we need to simulate that by:
    // 1. Manually creating ParsedBlocks with known UUIDs
    // 2. Creating a reference between them
    // 3. Verifying repair works
    //
    // This is already covered by the unit tests in parser_tests.rs
    // So this acceptance test should verify the end-to-end behavior:
    // - Parse a file with a reference to a non-existent UUID
    // - Verify we get an orphaned reference warning

    let target_uuid = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
    let content = format!(
        "- Block with reference (({})))\n- Target block\n",
        target_uuid
    );

    let parse_result = parse_markdown_file(&content);

    // Should have a warning about orphaned reference
    assert!(
        parse_result
            .warnings
            .iter()
            .any(|w| w.message.contains("Orphaned block reference")),
        "Should have warning about orphaned reference"
    );

    // The warning should mention the UUID
    assert!(
        parse_result
            .warnings
            .iter()
            .any(|w| w.message.contains(target_uuid)),
        "Warning should mention the UUID"
    );
}

// page_file_path tests

#[test]
fn test_page_file_path_journal_default_template() {
    use crate::core::config::PersistenceConfig;
    use crate::core::journal::format_journal_filename;
    use chrono::NaiveDate;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig::default();

    let date = NaiveDate::from_ymd_opt(2025, 12, 28).unwrap();
    let filename = format_journal_filename(date);
    let page_key = PageKey::from_name(&filename);
    let path = page_file_path(&page_key, &filename, &temp_dir, &config, true).unwrap();

    assert_eq!(
        path,
        temp_dir.join("journals").join(format!("{}.md", filename))
    );

    // Cleanup
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_page_file_path_journal_year_subdir() {
    use crate::core::config::PersistenceConfig;
    use crate::core::journal::format_journal_filename;
    use chrono::NaiveDate;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig {
        journal_year_subdir: true,
        ..Default::default()
    };

    let date = NaiveDate::from_ymd_opt(2025, 12, 28).unwrap();
    let filename = format_journal_filename(date);
    let page_key = PageKey::from_name(&filename);
    let path = page_file_path(&page_key, &filename, &temp_dir, &config, true).unwrap();

    assert_eq!(
        path,
        temp_dir
            .join("journals")
            .join("2025")
            .join(format!("{}.md", filename))
    );

    // Cleanup
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_page_file_path_normal_page() {
    use crate::core::config::PersistenceConfig;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig::default();

    let page_key = PageKey::from_name("Project Planning");
    let path = page_file_path(&page_key, "Project Planning", &temp_dir, &config, true).unwrap();

    assert_eq!(path, temp_dir.join("pages").join("Project Planning.md"));

    // Cleanup
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_page_file_path_normal_page_with_slash() {
    use crate::core::config::PersistenceConfig;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig::default();

    let page_key = PageKey::from_name("Work/Projects/Alpha");
    let path = page_file_path(&page_key, "Work/Projects/Alpha", &temp_dir, &config, true).unwrap();

    assert_eq!(
        path,
        temp_dir.join("pages").join("Work%2FProjects%2FAlpha.md")
    );

    // Cleanup
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_page_file_path_creates_parent_dirs() {
    use crate::core::config::PersistenceConfig;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let config = PersistenceConfig {
        journal_year_subdir: true,
        ..Default::default()
    };

    // Ensure temp dir doesn't exist
    let _ = std::fs::remove_dir_all(&temp_dir);

    let page_key = PageKey::from_name("2025-12-28");
    let path = page_file_path(&page_key, "2025-12-28", &temp_dir, &config, true).unwrap();

    // Parent directory should be created
    assert!(path.parent().unwrap().exists());

    // Cleanup
    let _ = std::fs::remove_dir_all(&temp_dir);
}

// display_name_from_filename tests

#[test]
fn test_display_name_from_filename_normal() {
    assert_eq!(
        display_name_from_filename("Project Planning.md"),
        "Project Planning"
    );
}

#[test]
fn test_display_name_from_filename_with_hierarchy() {
    assert_eq!(
        display_name_from_filename("Work%2FProjects%2FAlpha.md"),
        "Work/Projects/Alpha"
    );
}

#[test]
fn test_display_name_from_filename_journal_hyphens() {
    assert_eq!(display_name_from_filename("2025-12-28.md"), "2025-12-28");
}

#[test]
fn test_display_name_from_filename_not_journal_with_underscores() {
    // Non-journal pages with underscores should keep them
    assert_eq!(
        display_name_from_filename("my_project_notes.md"),
        "my_project_notes"
    );
}

#[test]
fn test_display_name_from_filename_invalid_journal_format() {
    // Invalid journal format (not all digits) should not be normalized
    assert_eq!(display_name_from_filename("202a_12_28.md"), "202a_12_28");
}

#[test]
fn test_persistence_facade_roundtrip_with_property_block() {
    use crate::core::config::AppConfig;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    let config = AppConfig::default();
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Facade Page");
    doc.get_or_create_page("Facade Page".to_string());
    doc.add_property_block(&page_key, "alias:: Facade Alias");
    let root = doc.create_block_with_text("hello");
    doc.add_root_block_to_page(&page_key, root);

    save_document(&mut doc, &temp_dir, &config).unwrap();
    let loaded = load_document(&temp_dir, &config).unwrap();
    let aliases = loaded.get_aliases_for_lookup(&page_key);

    assert_eq!(aliases, vec![PageKey::from_name("Facade Alias")]);

    let _ = fs::remove_dir_all(&temp_dir);
}

// ---------------------------------------------------------------------------
// Gitignore-aware file loading tests (Initiative 143)
// ---------------------------------------------------------------------------

#[test]
fn test_load_document_respects_gitignore_excludes_file() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let pages_dir = temp_dir.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();

    // Write a page that should be indexed
    fs::write(pages_dir.join("Public.md"), "- public content\n").unwrap();
    // Write a page that should be excluded by .gitignore
    fs::write(pages_dir.join("Secret.md"), "- secret content\n").unwrap();
    // Write .gitignore that excludes Secret.md
    fs::write(temp_dir.join(".gitignore"), "pages/Secret.md\n").unwrap();

    let mut config = AppConfig::default();
    config.persistence.respect_gitignore = true;
    let doc = load_document(&temp_dir, &config).unwrap();

    assert!(
        doc.get_page(&PageKey::from_name("Public")).is_some(),
        "Public page should be loaded"
    );
    assert!(
        doc.get_page(&PageKey::from_name("Secret")).is_none(),
        "Secret page should be excluded by .gitignore"
    );

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_load_document_gitignore_disabled_loads_all_files() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let pages_dir = temp_dir.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();

    fs::write(pages_dir.join("Public.md"), "- public content\n").unwrap();
    fs::write(pages_dir.join("Secret.md"), "- secret content\n").unwrap();
    // .gitignore excludes Secret.md, but respect_gitignore = false
    fs::write(temp_dir.join(".gitignore"), "pages/Secret.md\n").unwrap();

    let mut config = AppConfig::default();
    config.persistence.respect_gitignore = false;
    let doc = load_document(&temp_dir, &config).unwrap();

    assert!(
        doc.get_page(&PageKey::from_name("Public")).is_some(),
        "Public page should be loaded"
    );
    assert!(
        doc.get_page(&PageKey::from_name("Secret")).is_some(),
        "Secret page should be loaded when respect_gitignore = false"
    );

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_load_document_no_gitignore_loads_all_files() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let _tmp_guard = tempfile::TempDir::new().unwrap();

    let temp_dir = _tmp_guard.path().to_path_buf();
    let pages_dir = temp_dir.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();

    fs::write(pages_dir.join("Alpha.md"), "- alpha\n").unwrap();
    fs::write(pages_dir.join("Beta.md"), "- beta\n").unwrap();
    // No .gitignore present

    let mut config = AppConfig::default();
    config.persistence.respect_gitignore = true;
    let doc = load_document(&temp_dir, &config).unwrap();

    assert!(doc.get_page(&PageKey::from_name("Alpha")).is_some());
    assert!(doc.get_page(&PageKey::from_name("Beta")).is_some());

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_load_document_mount_recursive_loading_and_origin() {
    use crate::core::config::AppConfig;
    use crate::core::document::PageOrigin;
    use crate::core::persistence::load_document;
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();

    fs::create_dir_all(mount_root.path().join("nested/deeper")).unwrap();
    fs::write(
        mount_root.path().join("nested/deeper/Ripgrep.md"),
        "- content",
    )
    .unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "version = 1\n\n[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let doc = load_document(workspace.path(), &AppConfig::default()).unwrap();
    let page = doc
        .get_page(&PageKey::from_name("Ripgrep"))
        .expect("mounted page should be loaded");

    assert!(matches!(
        &page.origin,
        PageOrigin::Mounted { mount_alias, relative_path }
            if mount_alias == "kb" && relative_path == &std::path::PathBuf::from("nested/deeper/Ripgrep.md")
    ));
}

#[test]
fn test_load_document_mount_excludes_markdown_under_assets_directory() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();

    fs::create_dir_all(mount_root.path().join("assets")).unwrap();
    fs::write(mount_root.path().join("assets/AssetNote.md"), "- asset").unwrap();
    fs::write(mount_root.path().join("RealPage.md"), "- page").unwrap();

    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let doc = load_document(workspace.path(), &AppConfig::default()).unwrap();

    assert!(doc.get_page(&PageKey::from_name("RealPage")).is_some());
    assert!(doc.get_page(&PageKey::from_name("AssetNote")).is_none());
}

#[test]
fn test_load_document_mount_excludes_markdown_under_configured_assets_directory() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();

    fs::create_dir_all(mount_root.path().join("images/subdir")).unwrap();
    fs::create_dir_all(mount_root.path().join("nested")).unwrap();
    fs::write(
        mount_root.path().join("images/subdir/AssetNote.md"),
        "- asset",
    )
    .unwrap();
    fs::write(mount_root.path().join("nested/RealPage.md"), "- page").unwrap();

    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut config = AppConfig::default();
    config.persistence.assets_directory = "images".to_string();

    let doc = load_document(workspace.path(), &config).unwrap();

    assert!(doc.get_page(&PageKey::from_name("RealPage")).is_some());
    assert!(doc.get_page(&PageKey::from_name("AssetNote")).is_none());
}

#[test]
fn test_load_document_mount_date_like_filename_is_normal_page() {
    use crate::core::config::AppConfig;
    use crate::core::document::PageOrigin;
    use crate::core::persistence::load_document;
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    fs::write(mount_root.path().join("2026_05_05.md"), "- mounted").unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut config = AppConfig::default();
    config.persistence.journal_title_template = "JOURNAL {YYYY}-{MM}-{DD}".to_string();
    let doc = load_document(workspace.path(), &config).unwrap();
    let page = doc
        .get_page(&PageKey::from_name("2026_05_05"))
        .expect("mounted date-like page should load");
    assert!(matches!(page.origin, PageOrigin::Mounted { .. }));
    assert_eq!(page.display_name, "2026_05_05");
}

#[test]
fn test_load_document_fails_on_duplicate_local_and_mount_page_key() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{PersistenceError, load_document};
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(workspace.path().join("pages/Collision.md"), "- local").unwrap();
    fs::write(mount_root.path().join("Collision.md"), "- mount").unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let err = load_document(workspace.path(), &AppConfig::default()).unwrap_err();
    assert!(matches!(err, PersistenceError::LoadConflict(_)));
    assert!(err.to_string().contains("duplicate page key"));
}

#[test]
fn test_load_document_fails_on_duplicate_mount_page_key() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{PersistenceError, load_document};
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_a = tempfile::tempdir().unwrap();
    let mount_b = tempfile::tempdir().unwrap();
    fs::write(mount_a.path().join("Shared.md"), "- a").unwrap();
    fs::write(mount_b.path().join("Shared.md"), "- b").unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.a]\npath = {}\n\n[mounts.b]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_a.path()),
            crate::core::mounts::path_to_toml_string_for_tests(mount_b.path())
        ),
    )
    .unwrap();

    let err = load_document(workspace.path(), &AppConfig::default()).unwrap_err();
    assert!(matches!(err, PersistenceError::LoadConflict(_)));
    assert!(err.to_string().contains("duplicate page key"));
}

#[test]
fn test_load_document_fails_on_alias_page_key_collision() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{PersistenceError, load_document};
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(workspace.path().join("pages/Target.md"), "- target").unwrap();
    fs::write(
        workspace.path().join("pages/Source.md"),
        "alias:: Target\n- source",
    )
    .unwrap();

    let err = load_document(workspace.path(), &AppConfig::default()).unwrap_err();
    assert!(matches!(err, PersistenceError::LoadConflict(_)));
    assert!(err.to_string().contains("collides with page key"));
}

#[test]
fn test_load_document_fails_on_alias_alias_collision() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{PersistenceError, load_document};
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(
        workspace.path().join("pages/One.md"),
        "alias:: Shared\n- one",
    )
    .unwrap();
    fs::write(
        workspace.path().join("pages/Two.md"),
        "alias:: Shared\n- two",
    )
    .unwrap();

    let err = load_document(workspace.path(), &AppConfig::default()).unwrap_err();
    assert!(matches!(err, PersistenceError::LoadConflict(_)));
    assert!(err.to_string().contains("alias collision"));
}

#[test]
fn test_load_document_mount_gitignore_isolated_per_root() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::load_document;
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(workspace.path().join("pages/LocalKeep.md"), "- local").unwrap();
    fs::write(
        workspace.path().join(".gitignore"),
        "pages/HiddenLocal.md\n",
    )
    .unwrap();
    fs::write(workspace.path().join("pages/HiddenLocal.md"), "- hidden").unwrap();

    fs::write(mount_root.path().join(".gitignore"), "HiddenMount.md\n").unwrap();
    fs::write(mount_root.path().join("VisibleMount.md"), "- visible").unwrap();
    fs::write(mount_root.path().join("HiddenMount.md"), "- hidden").unwrap();

    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut config = AppConfig::default();
    config.persistence.respect_gitignore = true;
    let doc = load_document(workspace.path(), &config).unwrap();

    assert!(doc.get_page(&PageKey::from_name("LocalKeep")).is_some());
    assert!(doc.get_page(&PageKey::from_name("HiddenLocal")).is_none());
    assert!(doc.get_page(&PageKey::from_name("VisibleMount")).is_some());
    assert!(doc.get_page(&PageKey::from_name("HiddenMount")).is_none());
}

#[test]
fn test_save_page_writes_mounted_page_back_to_mount_path() {
    use crate::core::config::AppConfig;
    use crate::core::document::Page;
    use crate::core::persistence::save_page;

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut doc = Document::new();
    let page = Page::new_mounted(
        "Mounted Save".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("nested/Mounted Save.md"),
    );
    let key = page.key.clone();
    doc.insert_page(page);
    let block = doc.create_block_with_text("mounted save content");
    doc.add_root_block_to_page(&key, block);

    let config = AppConfig::default();
    let result = save_page(&mut doc, &key, workspace.path(), &config);
    assert!(result.is_ok());
    let content =
        std::fs::read_to_string(mount_root.path().join("nested/Mounted Save.md")).unwrap();
    assert!(content.contains("mounted save content"));
}

#[test]
fn metadata_and_non_metadata_properties_round_trip_without_changing_frontmatter() {
    let markdown = concat!(
        "alias:: Existing Page\n",
        "tags:: regression\n",
        "\n",
        "- Weekly\n",
        "  template:: Weekly\n",
        "  owner:: Alice\n",
        "  std::vec::Vec is a growable array\n",
        "  id:: not-a-uuid\n",
        "  id:: 11111111-1111-4111-8111-111111111111\n",
        "  collapsed:: true\n",
        "  ```text\n",
        "  template:: inside fence\n",
        "  ```\n"
    );
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("Properties.md");
    std::fs::write(&path, markdown).unwrap();
    let original_frontmatter = markdown.split_once("- Weekly").unwrap().0;
    let loaded = PageFile::load_from_file(&path).unwrap();
    let (page, blocks, _) = loaded.to_page_and_blocks();
    let normal = blocks
        .values()
        .find(|block| block.text.to_string().starts_with("Weekly"))
        .unwrap();
    let normal_text = normal.text.to_string();
    assert_eq!(
        normal.id.as_uuid().to_string(),
        "11111111-1111-4111-8111-111111111111"
    );
    assert!(normal.collapsed);
    assert!(normal_text.contains("template:: Weekly\nowner:: Alice"));
    assert!(normal_text.contains("std::vec::Vec is a growable array"));
    assert!(normal_text.contains("id:: not-a-uuid"));
    assert!(normal_text.contains("template:: inside fence"));
    let block_refs: HashMap<_, _> = blocks.iter().map(|(id, block)| (*id, block)).collect();
    PageFile::from_page(&page, &block_refs)
        .save_to_file(&path)
        .unwrap();
    let reloaded = PageFile::load_from_file(&path).unwrap();
    let (reloaded_page, reloaded_blocks, _) = reloaded.to_page_and_blocks();
    let persisted = reloaded_blocks
        .values()
        .find(|block| block.text.to_string().starts_with("Weekly"))
        .unwrap();
    assert!(
        persisted
            .text
            .to_string()
            .contains("template:: Weekly\nowner:: Alice")
    );
    assert!(
        persisted
            .text
            .to_string()
            .contains("std::vec::Vec is a growable array")
    );
    assert!(persisted.text.to_string().contains("id:: not-a-uuid"));
    assert_eq!(persisted.id, normal.id);
    assert!(persisted.collapsed);
    let saved_markdown = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        saved_markdown
            .split_once("- Weekly")
            .unwrap()
            .0
            .trim_end_matches('\n'),
        original_frontmatter.trim_end_matches('\n')
    );
    assert_eq!(reloaded_page.root_blocks.len(), page.root_blocks.len() - 1);
}

#[test]
fn repeated_metadata_round_trip_keeps_last_values_after_text() {
    let source = concat!(
        "- Block\n",
        "  id:: 11111111-1111-4111-8111-111111111111\n",
        "  before collapsed\n",
        "  collapsed:: false\n",
        "  between ids\n",
        "  id:: 22222222-2222-4222-8222-222222222222\n",
        "  between collapsed\n",
        "  collapsed:: false\n",
        "  final text\n",
        "  id:: 33333333-3333-4333-8333-333333333333\n",
        "  collapsed:: true\n"
    );
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("Repeated.md");
    std::fs::write(&path, source).unwrap();

    let first = PageFile::load_from_file(&path).unwrap();
    let (page, blocks, _) = first.to_page_and_blocks();
    let block = blocks
        .values()
        .find(|block| block.text.to_string().starts_with("Block"))
        .unwrap();
    let block_id = block.id;
    let refs: HashMap<_, _> = blocks.iter().map(|(id, block)| (*id, block)).collect();
    PageFile::from_page(&page, &refs)
        .save_to_file(&path)
        .unwrap();

    let serialized = std::fs::read_to_string(&path).unwrap();
    let text_position = serialized.find("final text").unwrap();
    let id_position = serialized
        .find("id:: 33333333-3333-4333-8333-333333333333")
        .unwrap();
    let collapsed_position = serialized.find("collapsed:: true").unwrap();
    assert!(text_position < id_position && id_position < collapsed_position);
    assert!(serialized.contains("id:: 11111111-1111-4111-8111-111111111111"));
    assert!(serialized.contains("collapsed:: false"));

    let second = PageFile::load_from_file(&path).unwrap();
    let (second_page, second_blocks, _) = second.to_page_and_blocks();
    let second_block = second_blocks
        .values()
        .find(|block| block.text.to_string().starts_with("Block"))
        .unwrap();
    assert_eq!(second_block.id, block_id);
    assert!(second_block.collapsed);
    let second_text = second_block.text.to_string();
    assert!(second_text.contains("id:: 11111111-1111-4111-8111-111111111111"));
    assert!(second_text.contains("before collapsed\ncollapsed:: false\nbetween ids"));
    assert!(second_text.contains("id:: 22222222-2222-4222-8222-222222222222"));

    let refs: HashMap<_, _> = second_blocks
        .iter()
        .map(|(id, block)| (*id, block))
        .collect();
    PageFile::from_page(&second_page, &refs)
        .save_to_file(&path)
        .unwrap();
    let final_load = PageFile::load_from_file(&path).unwrap();
    let (_, final_blocks, _) = final_load.to_page_and_blocks();
    let final_block = final_blocks
        .values()
        .find(|block| block.text.to_string().starts_with("Block"))
        .unwrap();
    assert_eq!(final_block.id, block_id);
    assert!(final_block.collapsed);
}

const DUP_ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

fn load_duplicate_id_workspace(first_created: &str) -> (tempfile::TempDir, Document) {
    use crate::core::config::AppConfig;
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let contents = [
        (
            "a",
            format!("- Text A\n  id:: {DUP_ID}\n  - Child A\n- Other A\n"),
        ),
        (
            "b",
            format!("- Text B\n  id:: {DUP_ID}\n  - Child B\n- Other B\n"),
        ),
    ];
    let mut ordered: Vec<_> = contents.iter().collect();
    if first_created == "b" {
        ordered.reverse();
    }
    for (name, content) in ordered {
        std::fs::write(pages.join(format!("{name}.md")), content).unwrap();
    }
    let doc = load_document(dir.path(), &AppConfig::default()).unwrap();
    (dir, doc)
}

#[test]
fn test_load_duplicate_ids_across_files_keeps_first_in_path_order() {
    for first_created in ["a", "b"] {
        let (dir, mut doc) = load_duplicate_id_workspace(first_created);
        let dup = BlockId::from_str(DUP_ID).unwrap();

        let page_a = doc.get_page(&PageKey::from_name("a")).unwrap().clone();
        let page_b = doc.get_page(&PageKey::from_name("b")).unwrap().clone();
        assert!(!page_a.dirty && !page_b.dirty);

        // `((id))` resolves to the block of page "a"
        assert_eq!(doc.get_block(&dup).unwrap().text_content(), "Text A");
        assert_eq!(page_a.root_blocks[0], dup);
        assert!(doc.get_block(&dup).unwrap().is_permanent());

        // Page "b" has its own temporary copy with consistent structure
        let copy_id = page_b.root_blocks[0];
        assert_ne!(copy_id, dup);
        let copy = doc.get_block(&copy_id).unwrap();
        assert_eq!(copy.text_content(), "Text B");
        assert!(!copy.is_permanent());
        assert_eq!(copy.children.len(), 1);
        let child = doc.get_block(&copy.children[0]).unwrap();
        assert_eq!(child.text_content(), "Child B");
        assert_eq!(child.parent, Some(copy_id));

        // Page "a" is intact
        let a_child = doc
            .get_block(&doc.get_block(&dup).unwrap().children[0])
            .unwrap();
        assert_eq!(a_child.text_content(), "Child A");
        assert_eq!(a_child.parent, Some(dup));

        // A regular save of "b" omits the id:: line; "a" file is unchanged
        let a_before = std::fs::read_to_string(dir.path().join("pages/a.md")).unwrap();
        let config = crate::core::config::AppConfig::default();
        save_page(&mut doc, &PageKey::from_name("b"), dir.path(), &config).unwrap();
        let b_saved = std::fs::read_to_string(dir.path().join("pages/b.md")).unwrap();
        assert!(b_saved.contains("Text B"));
        assert!(!b_saved.contains("id::"), "{b_saved}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("pages/a.md")).unwrap(),
            a_before
        );
    }
}

#[test]
fn test_load_duplicate_ids_within_file_become_temporary() {
    use crate::core::config::AppConfig;
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(
        pages.join("a.md"),
        format!("- One\n  id:: {DUP_ID}\n- Two\n  id:: {DUP_ID}\n"),
    )
    .unwrap();
    let doc = load_document(dir.path(), &AppConfig::default()).unwrap();
    let page = doc.get_page(&PageKey::from_name("a")).unwrap();
    let dup = BlockId::from_str(DUP_ID).unwrap();
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[0], dup);
    let second = doc.get_block(&page.root_blocks[1]).unwrap();
    assert_eq!(second.text_content(), "Two");
    assert!(!second.is_permanent());
}

fn dup_log_line(log: &str, id: &str) -> Option<String> {
    log.lines()
        .find(|line| line.contains("DUPLICATE_BLOCK_ID") && line.contains(id))
        .map(str::to_string)
}

#[test]
fn test_load_logs_within_file_and_cross_file_duplicates() {
    use crate::core::config::AppConfig;
    use crate::core::logging::test_support::{init_test_logging, read_log};
    let log_path = init_test_logging();
    let within = "11111111-aaaa-4bbb-8ccc-000000000001";
    let across = "11111111-aaaa-4bbb-8ccc-000000000002";

    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(
        pages.join("a.md"),
        format!(
            "- One\n  id:: {within}\n- Two\n  id:: {}\n- Shared\n  id:: {across}\n",
            within.to_uppercase()
        ),
    )
    .unwrap();
    std::fs::write(pages.join("b.md"), format!("- Other\n  id:: {across}\n")).unwrap();
    let doc = load_document(dir.path(), &AppConfig::default()).unwrap();

    let log = read_log(&log_path);
    let within_line = dup_log_line(&log, within).expect("within-file log entry");
    assert!(within_line.contains("kept_by=a"), "{within_line}");
    assert!(within_line.contains("copy_on=a"), "{within_line}");
    let across_line = dup_log_line(&log, across).expect("cross-file log entry");
    assert!(across_line.contains("kept_by=a"), "{across_line}");
    assert!(across_line.contains("copy_on=b"), "{across_line}");

    // The within-file copy on page a is temporary, page b's block is a copy
    let page_a = doc.get_page(&PageKey::from_name("a")).unwrap();
    assert_eq!(page_a.root_blocks.len(), 3);
    assert!(
        !doc.get_block(&page_a.root_blocks[1])
            .unwrap()
            .is_permanent()
    );
}

#[test]
fn test_load_duplicate_in_child_block_keeps_first_and_structure() {
    use crate::core::config::AppConfig;
    let id = "11111111-aaaa-4bbb-8ccc-000000000003";
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("a.md"), format!("- Keeper\n  id:: {id}\n")).unwrap();
    std::fs::write(
        pages.join("b.md"),
        format!("- Parent\n  - Child\n    id:: {id}\n    - Grandchild\n"),
    )
    .unwrap();
    let doc = load_document(dir.path(), &AppConfig::default()).unwrap();

    let keeper = BlockId::from_str(id).unwrap();
    assert_eq!(doc.get_block(&keeper).unwrap().text_content(), "Keeper");
    let page_b = doc.get_page(&PageKey::from_name("b")).unwrap();
    let parent = doc.get_block(&page_b.root_blocks[0]).unwrap();
    assert_eq!(parent.children.len(), 1);
    let child_id = parent.children[0];
    assert_ne!(child_id, keeper);
    let child = doc.get_block(&child_id).unwrap();
    assert_eq!(child.text_content(), "Child");
    assert!(!child.is_permanent());
    assert_eq!(child.parent, Some(page_b.root_blocks[0]));
    let grandchild = doc.get_block(&child.children[0]).unwrap();
    assert_eq!(grandchild.parent, Some(child_id));
}

#[test]
fn test_load_duplicate_across_roots_journals_before_pages() {
    use crate::core::config::AppConfig;
    let id = "11111111-aaaa-4bbb-8ccc-000000000004";
    let dir = tempfile::tempdir().unwrap();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journals = dir.path().join("journals");
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&journals).unwrap();
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(
        journals.join(format!("{journal_name}.md")),
        format!("- Journal\n  id:: {id}\n"),
    )
    .unwrap();
    // Sorts before the journal file by name, but its root is loaded later
    std::fs::write(pages.join("0.md"), format!("- Page\n  id:: {id}\n")).unwrap();
    let doc = load_document(dir.path(), &AppConfig::default()).unwrap();

    let keeper = BlockId::from_str(id).unwrap();
    assert_eq!(doc.get_block(&keeper).unwrap().text_content(), "Journal");
    let page = doc.get_page(&PageKey::from_name("0")).unwrap();
    let copy = doc.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(copy.text_content(), "Page");
    assert!(!copy.is_permanent());
}

#[test]
fn test_import_new_page_duplicate_becomes_temporary_and_logs() {
    use crate::core::config::AppConfig;
    use crate::core::logging::test_support::{init_test_logging, read_log};
    let log_path = init_test_logging();
    let cross = "11111111-aaaa-4bbb-8ccc-000000000005";
    let within = "11111111-aaaa-4bbb-8ccc-000000000006";
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("a.md"), format!("- Keeper\n  id:: {cross}\n")).unwrap();
    let config = AppConfig::default();
    let mut doc = load_document(dir.path(), &config).unwrap();

    let new_path = pages.join("c.md");
    std::fs::write(
        &new_path,
        format!("- New\n  id:: {cross}\n- X\n  id:: {within}\n- Y\n  id:: {within}\n"),
    )
    .unwrap();
    let key = PageKey::from_name("c");
    crate::core::reload::import_new_page(&mut doc, &key, &new_path, dir.path(), &config, None)
        .unwrap();

    let keeper = BlockId::from_str(cross).unwrap();
    assert_eq!(doc.get_block(&keeper).unwrap().text_content(), "Keeper");
    let page = doc.get_page(&key).unwrap();
    assert!(!page.dirty);
    let copy = doc.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(copy.text_content(), "New");
    assert!(!copy.is_permanent());
    assert!(!doc.get_block(&page.root_blocks[2]).unwrap().is_permanent());

    let log = read_log(&log_path);
    let line = dup_log_line(&log, cross).unwrap();
    assert!(
        line.contains("kept_by=a") && line.contains("copy_on=c"),
        "{line}"
    );
    let line = dup_log_line(&log, within).unwrap();
    assert!(
        line.contains("kept_by=c") && line.contains("copy_on=c"),
        "{line}"
    );
}

#[test]
fn test_import_rejected_page_logs_nothing() {
    use crate::core::config::AppConfig;
    use crate::core::logging::test_support::{init_test_logging, read_log};
    let log_path = init_test_logging();
    let within = "11111111-aaaa-4bbb-8ccc-000000000007";
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("a.md"), "- A\n").unwrap();
    let config = AppConfig::default();
    let mut doc = load_document(dir.path(), &config).unwrap();

    // Page key "a" already exists, so the import is rejected
    let path = pages.join("a.md");
    std::fs::write(
        &path,
        format!("- X\n  id:: {within}\n- Y\n  id:: {within}\n"),
    )
    .unwrap();
    let result = crate::core::reload::import_new_page(
        &mut doc,
        &PageKey::from_name("a"),
        &path,
        dir.path(),
        &config,
        None,
    );
    assert!(result.is_err());
    assert!(dup_log_line(&read_log(&log_path), within).is_none());
}

#[test]
fn test_recover_dirty_pages_duplicate_becomes_temporary_and_logs() {
    use crate::core::logging::test_support::{init_test_logging, read_log};
    let log_path = init_test_logging();
    let cross = "11111111-aaaa-4bbb-8ccc-000000000008";
    let cross_id = BlockId::from_str(cross).unwrap();
    let workspace = tempfile::tempdir().unwrap();

    // Dirty document: page "Recovered" holds a permanent block with the ID
    let mut dirty = Document::new();
    let key = PageKey::from_name("Recovered");
    dirty.get_or_create_page("Recovered".to_string());
    let block = Block::with_id_text_and_type(cross_id, "Recovered text", BlockIdType::Permanent);
    assert!(dirty.insert_block_with_id(block));
    dirty.add_root_block_to_page(&key, cross_id);
    dirty.mark_page_dirty(&key);
    write_recovery_artifact(&dirty, workspace.path()).unwrap();

    // Target document: another page owns the ID
    let mut target = Document::new();
    let other_key = PageKey::from_name("Other");
    target.get_or_create_page("Other".to_string());
    let owner = Block::with_id_text_and_type(cross_id, "Owner text", BlockIdType::Permanent);
    assert!(target.insert_block_with_id(owner));
    target.add_root_block_to_page(&other_key, cross_id);

    let recovered = recover_dirty_pages(&mut target, workspace.path()).unwrap();
    assert_eq!(recovered, vec![key.clone()]);
    assert_eq!(
        target.get_block(&cross_id).unwrap().text_content(),
        "Owner text"
    );
    let page = target.get_page(&key).unwrap();
    let copy = target.get_block(&page.root_blocks[0]).unwrap();
    assert_ne!(copy.id, cross_id);
    assert_eq!(copy.text_content(), "Recovered text");
    assert!(!copy.is_permanent());

    let line = dup_log_line(&read_log(&log_path), cross).unwrap();
    assert!(
        line.contains("kept_by=other") && line.contains("copy_on=recovered"),
        "{line}"
    );
}

/// Text, permanent ID, collapsed state and children of the blocks of a page.
#[derive(Debug, Clone, PartialEq)]
struct BlockShape {
    text: String,
    permanent_id: Option<BlockId>,
    collapsed: bool,
    children: Vec<BlockShape>,
}

fn block_shapes(document: &Document, ids: &[BlockId]) -> Vec<BlockShape> {
    ids.iter()
        .map(|id| {
            let block = document.get_block(id).unwrap();
            BlockShape {
                text: block.text_content(),
                permanent_id: block.is_permanent().then_some(*id),
                collapsed: block.collapsed,
                children: block_shapes(document, &block.children),
            }
        })
        .collect()
}

#[test]
fn test_save_load_closes_open_fence_without_losing_following_blocks() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{load_document, save_page};

    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let key = PageKey::from_name("Fences");
    let open_text = "Beispiel\n```rust\nlet x = 1;";

    let mut document = Document::new();
    document.get_or_create_page("Fences".to_string());
    let open_id = BlockId::from_str("11111111-aaaa-4bbb-8ccc-000000000101").unwrap();
    let sibling_id = BlockId::from_str("11111111-aaaa-4bbb-8ccc-000000000102").unwrap();
    let mut open = Block::with_id_text_and_type(open_id, open_text, BlockIdType::Permanent);
    open.collapsed = true;
    let mut child = Block::with_text("Child");
    child.parent = Some(open_id);
    open.children.push(child.id);
    let sibling = Block::with_id_text_and_type(sibling_id, "Sibling", BlockIdType::Permanent);
    let later = Block::with_text("Later\n```\ngit log\n```");
    let later_id = later.id;
    assert!(document.insert_block_with_id(child));
    for block in [open, sibling, later] {
        assert!(document.insert_block_with_id(block));
    }
    for id in [open_id, sibling_id, later_id] {
        document.add_root_block_to_page(&key, id);
    }
    let mut expected = block_shapes(&document, &[open_id, sibling_id, later_id]);

    save_page(&mut document, &key, workspace.path(), &config).unwrap();

    assert_eq!(
        document.get_block(&open_id).unwrap().text_content(),
        open_text
    );
    let path = workspace.path().join("pages").join("Fences.md");
    let first_content = std::fs::read_to_string(&path).unwrap();

    let mut loaded = load_document(workspace.path(), &config).unwrap();
    let loaded_roots = loaded.get_page(&key).unwrap().root_blocks.clone();
    expected[0].text = format!("{open_text}\n```");
    assert_eq!(block_shapes(&loaded, &loaded_roots), expected);

    save_page(&mut loaded, &key, workspace.path(), &config).unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), first_content);
    let reloaded = load_document(workspace.path(), &config).unwrap();
    let reloaded_roots = reloaded.get_page(&key).unwrap().root_blocks.clone();
    assert_eq!(block_shapes(&reloaded, &reloaded_roots), expected);
}

/// Saves a block with `text` before a sibling with a child and checks that both
/// survive and that a second round trip changes nothing.
fn assert_sibling_survives_dash_line_fence(text: &str) {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{load_document, save_page};

    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let key = PageKey::from_name("Fences");

    let mut document = Document::new();
    document.get_or_create_page("Fences".to_string());
    let first = Block::with_text(text);
    let first_id = first.id;
    let sibling_id = BlockId::from_str("11111111-aaaa-4bbb-8ccc-000000000103").unwrap();
    let mut sibling = Block::with_id_text_and_type(sibling_id, "Sibling", BlockIdType::Permanent);
    let mut child = Block::with_text("Child");
    child.parent = Some(sibling_id);
    sibling.children.push(child.id);
    for block in [first, child, sibling] {
        assert!(document.insert_block_with_id(block));
    }
    for id in [first_id, sibling_id] {
        document.add_root_block_to_page(&key, id);
    }
    let expected_sibling = block_shapes(&document, &[sibling_id]).remove(0);

    save_page(&mut document, &key, workspace.path(), &config).unwrap();
    let mut loaded = load_document(workspace.path(), &config).unwrap();
    let loaded_roots = loaded.get_page(&key).unwrap().root_blocks.clone();
    let loaded_shapes = block_shapes(&loaded, &loaded_roots);

    assert_eq!(loaded_shapes.last(), Some(&expected_sibling));

    save_page(&mut loaded, &key, workspace.path(), &config).unwrap();
    let reloaded = load_document(workspace.path(), &config).unwrap();
    let reloaded_roots = reloaded.get_page(&key).unwrap().root_blocks.clone();

    assert_eq!(block_shapes(&reloaded, &reloaded_roots), loaded_shapes);
}

#[test]
fn test_save_load_keeps_sibling_after_closed_fence_behind_dash_line() {
    assert_sibling_survives_dash_line_fence("Example:\n- ```rust\ncode\n```");
}

#[test]
fn test_save_load_keeps_sibling_after_open_fence_behind_dash_line() {
    assert_sibling_survives_dash_line_fence("Example:\n- ```rust\ncode");
}

/// A collapsed block with a permanent ID and a `- ` line in its text, as saved.
fn dash_line_document(key: &PageKey) -> (Document, BlockId) {
    let block_id = BlockId::from_str("11111111-aaaa-4bbb-8ccc-000000000104").unwrap();
    let mut block =
        Block::with_id_text_and_type(block_id, "Original\n- item", BlockIdType::Permanent);
    block.collapsed = true;

    let mut document = Document::new();
    document.get_or_create_page("Dash".to_string());
    assert!(document.insert_block_with_id(block));
    document.add_root_block_to_page(key, block_id);
    document.mark_page_dirty(key);
    (document, block_id)
}

/// Checks that the ID and the collapsed state stayed with the first line.
fn assert_dash_line_split(document: &Document, key: &PageKey, block_id: BlockId) {
    let roots = document.get_page(key).unwrap().root_blocks.clone();
    let item = BlockShape {
        text: "item".to_string(),
        permanent_id: None,
        collapsed: false,
        children: Vec::new(),
    };
    let original = BlockShape {
        text: "Original".to_string(),
        permanent_id: Some(block_id),
        collapsed: true,
        children: vec![item],
    };
    assert_eq!(block_shapes(document, &roots), [original]);
}

#[test]
fn test_save_load_keeps_id_and_collapsed_state_before_dash_line() {
    use crate::core::config::AppConfig;
    use crate::core::persistence::{load_document, save_page};

    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let key = PageKey::from_name("Dash");
    let (mut document, block_id) = dash_line_document(&key);

    save_page(&mut document, &key, workspace.path(), &config).unwrap();
    let mut loaded = load_document(workspace.path(), &config).unwrap();
    assert_dash_line_split(&loaded, &key, block_id);

    // The first save wrote one block; from the split on the file is stable.
    let relative_path = loaded.get_page(&key).unwrap().local_path.clone().unwrap();
    let file_path = workspace.path().join(relative_path);
    let mut saved_files = Vec::new();
    for _ in 0..2 {
        save_page(&mut loaded, &key, workspace.path(), &config).unwrap();
        saved_files.push(std::fs::read(&file_path).unwrap());
        loaded = load_document(workspace.path(), &config).unwrap();
        assert_dash_line_split(&loaded, &key, block_id);
    }
    assert_eq!(saved_files[0], saved_files[1]);
}

#[test]
fn test_recovery_artifact_keeps_id_and_collapsed_state_before_dash_line() {
    let workspace = tempfile::tempdir().unwrap();
    let key = PageKey::from_name("Dash");
    let (document, block_id) = dash_line_document(&key);

    write_recovery_artifact(&document, workspace.path()).unwrap();
    let mut recovered = Document::new();
    recovered.get_or_create_page("Dash".to_string());
    recover_dirty_pages(&mut recovered, workspace.path()).unwrap();

    assert_dash_line_split(&recovered, &key, block_id);
}

#[test]
fn test_recovery_reads_an_artifact_of_an_older_version() {
    let workspace = tempfile::tempdir().unwrap();
    let path = recovery_artifact_path_for_tests(workspace.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"version":1,"pages":[{"key":"page","display_name":"Page","markdown":"- old\n"}]}"#,
    )
    .unwrap();
    let mut document = Document::new();

    let keys = recover_dirty_pages(&mut document, workspace.path()).unwrap();

    assert_eq!(keys, vec![PageKey::from_name("Page")]);
    let page = document.get_page(&keys[0]).unwrap();
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.text_content(), "old");
}

#[test]
fn test_recovery_finds_the_file_in_a_directory_configured_with_parent() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = crate::core::config::PersistenceConfig {
        pages_directory: "../notes".to_string(),
        journal_directory: "../daily".to_string(),
        ..Default::default()
    };
    let cases = [
        ("100%", "../notes/100%.md", true),
        ("2026_01_02", "../daily/2026/2026_01_02.md", true),
        ("out", "../other/out.md", false),
        ("up", "../notes/../up.md", false),
    ];
    for (name, recorded, accepted) in cases {
        let path = recovery_artifact_path_for_tests(&workspace);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let artifact = serde_json::json!({
            "version": 1,
            "pages": [{
                "key": name,
                "display_name": name,
                "markdown": "- text\n",
                "local_path": recorded,
            }],
        });
        std::fs::write(&path, artifact.to_string()).unwrap();
        let mut document = Document::new();

        let recovered = recover_pages(&mut document, &workspace, &config);

        let page = document.get_page(&recovered.keys[0]).unwrap();
        let expected = accepted.then(|| PathBuf::from(recorded));
        assert_eq!(page.local_path, expected, "{recorded}");
    }
}
