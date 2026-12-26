// Integration tests for file watching functionality (PERF-5d, PERF-6)
//
// These tests verify that the FileWatcher correctly detects filesystem changes
// using OS-native file watching (notify crate) and runs in a background thread.

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use sinota::core::config::PersistenceConfig;
use sinota::core::file_watcher::{FileEvent, FileWatcher, FileWatcherConfig};

struct WorkspacePaths {
    root: PathBuf,
    pages: PathBuf,
}

/// Helper to create a temporary test directory
fn create_workspace(test_name: &str) -> WorkspacePaths {
    let temp_dir = std::env::temp_dir().join(format!("sinota_test_filewatcher_{}", test_name));
    // Clean up if exists from previous run
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let pages = temp_dir.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::create_dir_all(temp_dir.join("journals")).unwrap();
    WorkspacePaths {
        root: temp_dir,
        pages,
    }
}

fn wait_for_event_matching(
    watcher: &FileWatcher,
    timeout: Duration,
    mut matcher: impl FnMut(&FileEvent) -> bool,
) -> Option<FileEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            if matcher(&event) {
                return Some(event);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    None
}

fn assert_no_events_for(watcher: &FileWatcher, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(event) = watcher.try_recv() {
            panic!("unexpected event: {event:?}");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn test_file_modification_detection() {
    let workspace = create_workspace("modification");

    // Create initial file
    let file_path = workspace.pages.join("test-page.md");
    fs::write(&file_path, "# Initial content\n").unwrap();

    // Wait a moment to ensure file is written
    thread::sleep(Duration::from_millis(50));

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Modify the file
    fs::write(&file_path, "# Modified content\n").unwrap();

    // Check for modification event
    let event = wait_for_event_matching(
        &watcher,
        Duration::from_secs(2),
        |event| matches!(event, FileEvent::Modified(page_key, _) if page_key == "test-page"),
    );
    assert!(event.is_some(), "Expected modification event");

    match event.unwrap() {
        FileEvent::Modified(page_key, _) => {
            assert_eq!(page_key, "test-page", "Expected page key 'test-page'");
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

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_file_deletion_detection() {
    let workspace = create_workspace("deletion");

    // Create initial file
    let file_path = workspace.pages.join("delete-me.md");
    fs::write(&file_path, "# Content to delete\n").unwrap();

    // Wait a moment to ensure file is written
    thread::sleep(Duration::from_millis(50));

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Delete the file
    fs::remove_file(&file_path).unwrap();

    // Check for deletion event
    let event = wait_for_event_matching(
        &watcher,
        Duration::from_secs(2),
        |event| matches!(event, FileEvent::Deleted(page_key) if page_key == "delete-me"),
    );
    assert!(event.is_some(), "Expected deletion event");

    match event.unwrap() {
        FileEvent::Deleted(page_key) => {
            assert_eq!(page_key, "delete-me", "Expected page key 'delete-me'");
        }
        FileEvent::Modified(..) => {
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

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_multiple_rapid_changes() {
    let workspace = create_workspace("rapid_changes");

    // Create file watcher first (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Create multiple files rapidly
    let file1 = workspace.pages.join("file1.md");
    let file2 = workspace.pages.join("file2.md");
    let file3 = workspace.pages.join("file3.md");

    fs::write(&file1, "# File 1\n").unwrap();
    fs::write(&file2, "# File 2\n").unwrap();
    fs::write(&file3, "# File 3\n").unwrap();

    // Collect events without consuming a separate "first" event beforehand.
    // Keep draining briefly after first receipt so coalesced batches are observed.
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut first_seen_at = None;
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            events.push(event);
            if first_seen_at.is_none() {
                first_seen_at = Some(Instant::now());
            }
        }
        if let Some(seen_at) = first_seen_at
            && Instant::now().duration_since(seen_at) >= Duration::from_millis(150)
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    // We should have received events for all three files
    // Note: The exact number varies with event coalescing and debounce windows
    assert!(!events.is_empty(), "Expected at least one event");

    // Verify all events are modifications
    for event in &events {
        match event {
            FileEvent::Modified(..) => {}
            FileEvent::Deleted(_) => {
                panic!("Expected only Modified events, got Deleted");
            }
            FileEvent::ConfigChanged => {
                panic!("Expected only Modified events, got ConfigChanged");
            }
            FileEvent::FolderChanged(_)
            | FileEvent::IgnoreRulesChanged(_)
            | FileEvent::ThemeChanged(_) => {
                panic!("Expected only Modified events, got ThemeChanged");
            }
        }
    }

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_non_markdown_files_ignored() {
    let workspace = create_workspace("non_markdown");

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Create non-markdown files
    let txt_file = workspace.pages.join("test.txt");
    let json_file = workspace.pages.join("config.json");

    fs::write(&txt_file, "Plain text content\n").unwrap();
    fs::write(&json_file, "{\"key\": \"value\"}\n").unwrap();

    // Check that no events were generated in a bounded window
    assert_no_events_for(&watcher, Duration::from_millis(400));

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_atomic_replace_style_rename_ignores_temp_file_and_reports_final_markdown_path() {
    let workspace = create_workspace("atomic_replace_rename");

    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    thread::sleep(Duration::from_millis(100));

    let staged_path = workspace
        .pages
        .join(".sinota-save-atomic-page-0123abcd.tmp");
    let final_path = workspace.pages.join("atomic-page.md");

    fs::write(&staged_path, "# staged\n").unwrap();
    assert_no_events_for(&watcher, Duration::from_millis(400));

    fs::rename(&staged_path, &final_path).unwrap();
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            events.push(event);
        }
        if events.iter().any(
            |event| matches!(event, FileEvent::Modified(page_key, _) if page_key == "atomic-page"),
        ) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    assert!(
        events.iter().any(
            |event| matches!(event, FileEvent::Modified(page_key, _) if page_key == "atomic-page")
        ),
        "final markdown rename should be treated as a page content change"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, FileEvent::Modified(page_key, _) if page_key.contains("sinota-save"))),
        "staging temp paths must never appear as page keys"
    );

    watcher.shutdown();
    fs::remove_dir_all(&workspace.root).unwrap();
}

// === PERF-6 Threading Tests ===

#[test]
fn test_graceful_shutdown() {
    let workspace = create_workspace("shutdown");

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Create a file to generate an event
    let file_path = workspace.pages.join("test.md");
    fs::write(&file_path, "# Test content\n").unwrap();

    // Verify event was received
    let event = wait_for_event_matching(
        &watcher,
        Duration::from_secs(2),
        |event| matches!(event, FileEvent::Modified(page_key, _) if page_key == "test"),
    );
    assert!(event.is_some(), "Expected modification event");

    // Shutdown the watcher (should unpark and join the thread)
    watcher.shutdown();

    // If we reach here, shutdown was successful
    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_background_thread_does_not_block() {
    let workspace = create_workspace("non_blocking");

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Main thread should not be blocked
    // We can immediately check for events (should be none)
    let event = watcher.try_recv();
    assert!(event.is_none(), "Expected no events initially");

    // Create a file
    let file_path = workspace.pages.join("test.md");
    fs::write(&file_path, "# Test content\n").unwrap();

    // Main thread is still not blocked
    // We can do other work here
    thread::sleep(Duration::from_millis(10));

    // Now we should have an event
    let event = wait_for_event_matching(
        &watcher,
        Duration::from_secs(2),
        |event| matches!(event, FileEvent::Modified(page_key, _) if page_key == "test"),
    );
    assert!(event.is_some(), "Expected modification event");

    // Shutdown
    watcher.shutdown();

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_multiple_events_from_background_thread() {
    let workspace = create_workspace("multiple_events");

    // Create file watcher (spawns background thread)
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Create multiple files
    for i in 1..=5 {
        let file_path = workspace.pages.join(format!("file{}.md", i));
        fs::write(&file_path, format!("# File {}\n", i)).unwrap();
    }

    // Collect events without consuming a separate "first" event beforehand.
    // Keep draining briefly after first receipt so coalesced batches are observed.
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut first_seen_at = None;
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            events.push(event);
            if first_seen_at.is_none() {
                first_seen_at = Some(Instant::now());
            }
        }
        if let Some(seen_at) = first_seen_at
            && Instant::now().duration_since(seen_at) >= Duration::from_millis(150)
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    // We should have received events for all files
    assert!(!events.is_empty(), "Expected at least one event");

    // Shutdown
    watcher.shutdown();

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_rapid_writes_to_one_file_report_only_modified_events() {
    let workspace = create_workspace("debouncing");

    // Create file watcher with 100ms debounce
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 100,
    })
    .unwrap();

    // Wait for background thread to initialize watcher
    thread::sleep(Duration::from_millis(100));

    // Create a file and modify it multiple times rapidly
    let file_path = workspace.pages.join("test.md");
    fs::write(&file_path, "# Version 1\n").unwrap();
    thread::sleep(Duration::from_millis(10));
    fs::write(&file_path, "# Version 2\n").unwrap();
    thread::sleep(Duration::from_millis(10));
    fs::write(&file_path, "# Version 3\n").unwrap();
    thread::sleep(Duration::from_millis(10));
    fs::write(&file_path, "# Version 4\n").unwrap();

    // The exact event count is deliberately not asserted: on a loaded machine
    // the writes can fall into two debounce windows and yield two events.
    // In-window deduplication is covered deterministically by the unit test
    // `test_debounce_events_preserves_first_seen_order_while_deduplicating`.
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut first_seen_at = None;
    while Instant::now() < deadline {
        while let Some(event) = watcher.try_recv() {
            events.push(event);
            if first_seen_at.is_none() {
                first_seen_at = Some(Instant::now());
            }
        }
        if let Some(seen_at) = first_seen_at
            && Instant::now().duration_since(seen_at) >= Duration::from_millis(300)
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    assert!(!events.is_empty(), "Expected at least one event");
    let expected_path = fs::canonicalize(&file_path).unwrap();
    for event in &events {
        match event {
            FileEvent::Modified(page_key, path) => {
                assert_eq!(page_key, "test", "Expected page key 'test'");
                assert_eq!(
                    fs::canonicalize(path).unwrap(),
                    expected_path,
                    "Expected the path of test.md"
                );
            }
            other => panic!("Expected only Modified events, got {other:?}"),
        }
    }

    // Shutdown
    watcher.shutdown();

    // Clean up
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_theme_file_change_detection() {
    let workspace = create_workspace("theme_change");
    let theme_path = workspace.root.join("theme.toml");
    fs::write(&theme_path, "[visual]\nselection_bg = [1, 2, 3]\n").unwrap();

    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: Some(&workspace.root.join("config.toml")),
        debounce_ms: 100,
    })
    .unwrap();

    thread::sleep(Duration::from_millis(100));

    fs::write(&theme_path, "[visual]\nselection_bg = [4, 5, 6]\n").unwrap();
    let event = wait_for_event_matching(&watcher, Duration::from_secs(2), |event| {
        matches!(event, FileEvent::ThemeChanged(_))
    });
    let event_path = match event {
        Some(FileEvent::ThemeChanged(path)) => path,
        other => panic!("expected theme change event, got {other:?}"),
    };
    assert_eq!(
        fs::canonicalize(event_path).unwrap(),
        fs::canonicalize(&theme_path).unwrap(),
        "theme event must report the changed theme file"
    );

    watcher.shutdown();
    fs::remove_dir_all(&workspace.root).unwrap();
}

#[test]
fn test_config_file_change_detection() {
    let workspace = create_workspace("config_change");
    let config_path = workspace.root.join("config.toml");
    fs::write(&config_path, "[theme]\nfile = \"theme.toml\"\n").unwrap();

    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: Some(&config_path),
        debounce_ms: 100,
    })
    .unwrap();

    thread::sleep(Duration::from_millis(100));

    fs::write(&config_path, "[theme]\nfile = \"theme.orange.toml\"\n").unwrap();
    let event = wait_for_event_matching(&watcher, Duration::from_secs(2), |event| {
        matches!(event, FileEvent::ConfigChanged)
    });
    assert!(matches!(event, Some(FileEvent::ConfigChanged)));

    watcher.shutdown();
    fs::remove_dir_all(&workspace.root).unwrap();
}

/// Also when the file is replaced by a renaming, as Git and editors do.
#[test]
fn test_changed_gitignore_is_reported() {
    let workspace = create_workspace("gitignore");
    let ignore_file = workspace.root.join(".gitignore");
    fs::write(&ignore_file, "Hidden.md\n").unwrap();
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &workspace.root,
        mounts: &[],
        persistence: &PersistenceConfig::default(),
        config_path: None,
        debounce_ms: 50,
    })
    .unwrap();
    thread::sleep(Duration::from_millis(100));

    let is_change =
        |event: &FileEvent| *event == FileEvent::IgnoreRulesChanged(workspace.root.clone());
    fs::write(&ignore_file, "Other.md\n").unwrap();
    assert!(wait_for_event_matching(&watcher, Duration::from_secs(5), is_change).is_some());

    let staged = workspace.root.join("staged");
    fs::write(&staged, "").unwrap();
    fs::rename(&staged, &ignore_file).unwrap();
    assert!(wait_for_event_matching(&watcher, Duration::from_secs(5), is_change).is_some());

    fs::write(workspace.pages.join("Hidden.md"), "- text\n").unwrap();
    let hidden = wait_for_event_matching(
        &watcher,
        Duration::from_secs(5),
        |event| matches!(event, FileEvent::Modified(key, _) if key == "hidden"),
    );
    assert!(hidden.is_some());

    watcher.shutdown();
    let _ = fs::remove_dir_all(&workspace.root);
}
