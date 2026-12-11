// Integration tests for file reload functionality (Task 16: FR-C1)
//
// These tests verify that the reload logic integrates correctly with the
// CommandExecutor and LinkIndex, simulating the main loop behavior.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::config::AppConfig;
use sinota::core::cursor::Cursor;
use sinota::core::document::{Document, PageKey};
use sinota::core::file_watcher::{FileEvent, FileWatcher, FileWatcherConfig};
use sinota::core::index::LinkIndex;
use sinota::core::persistence::{WorkspaceGitignore, page_file_path, save_page};
use sinota::core::reload::{handle_deleted_page, reload_page};

fn page_path(temp_dir: &Path, page_key: &PageKey, display_name: &str) -> PathBuf {
    let config = sinota::core::config::AppConfig::default();
    // ensure_dirs = true for test helper (creates directories as needed)
    page_file_path(
        page_key,
        display_name,
        temp_dir,
        &config.persistence,
        true, // ensure_dirs: create directories for test setup
    )
    .unwrap()
}

fn workspace_dirs(workspace_dir: &Path, config: &AppConfig) -> (PathBuf, PathBuf) {
    (
        workspace_dir.join(&config.persistence.pages_directory),
        workspace_dir.join(&config.persistence.journal_directory),
    )
}

fn test_temp_dir(suffix: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sinota_test_reload_integration_{suffix}"));
    fs::create_dir_all(&path).unwrap();
    path
}

fn create_watcher(temp_dir: &Path, config: &AppConfig) -> FileWatcher {
    let (pages_dir, journals_dir) = workspace_dirs(temp_dir, config);
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: temp_dir,
        pages_dir: &pages_dir,
        journals_dir: &journals_dir,
        mounts: &[],
        config_path: None,
        debounce_ms: 100,
        workspace_gitignore: WorkspaceGitignore::load(temp_dir, false),
        respect_gitignore: false,
    })
    .unwrap();
    thread::sleep(Duration::from_millis(100));
    watcher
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

fn rewrite_file_with_new_mtime(path: &Path, content: &str) {
    let before = fs::metadata(path).and_then(|m| m.modified()).ok();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        fs::write(path, content).unwrap();
        let after = fs::metadata(path).and_then(|m| m.modified()).ok();
        if before.is_none() || after.is_none() || after != before {
            break;
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

mod basic_reload_tests;
mod reload_failure_tests;
mod reload_state_consistency_tests;
