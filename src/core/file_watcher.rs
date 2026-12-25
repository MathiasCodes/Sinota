// File watcher module - OS-native file change detection
//
// Replaces polling-based modification detection with event-driven file watching
// using the `notify` crate. Runs in a background thread to never block the UI.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};

use crate::core::document::PageKey;
use crate::core::mounts::WorkspaceMount;
use crate::core::persistence::{WorkspaceGitignore, display_name_from_filename};
use std::time::{Duration, Instant};

/// File system event for a page
#[derive(Debug, Clone)]
pub enum FileEvent {
    /// Page file was modified (or newly created)
    Modified(String, PathBuf), // (canonical_page_key, absolute_file_path)
    /// Page file was deleted
    Deleted(String), // page key
    /// Global config file changed
    ConfigChanged,
    /// Theme file changed
    ThemeChanged(PathBuf),
}

// `Modified` carries both a page key and a file path. Deduplication preserves
// path identity so same-key events for different paths remain distinct.
impl PartialEq for FileEvent {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (FileEvent::Modified(k1, p1), FileEvent::Modified(k2, p2)) => k1 == k2 && p1 == p2,
            (FileEvent::Deleted(k1), FileEvent::Deleted(k2)) => k1 == k2,
            (FileEvent::ConfigChanged, FileEvent::ConfigChanged) => true,
            (FileEvent::ThemeChanged(p1), FileEvent::ThemeChanged(p2)) => p1 == p2,
            _ => false,
        }
    }
}

impl Eq for FileEvent {}

impl std::hash::Hash for FileEvent {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Hash the discriminant first to avoid cross-variant collisions.
        std::mem::discriminant(self).hash(state);
        match self {
            FileEvent::Modified(key, path) => {
                key.hash(state);
                path.hash(state);
            }
            FileEvent::Deleted(key) => key.hash(state),
            FileEvent::ConfigChanged => {}
            FileEvent::ThemeChanged(path) => path.hash(state),
        }
    }
}

/// File watcher for workspace directory
///
/// Watches the workspace directory recursively but only emits events for
/// `.md` files under the configured pages or journals directories. Runs in a
/// background thread to never block the main event loop.
pub struct FileWatcher {
    /// Receiver for file events from background thread
    receiver: Receiver<FileEvent>,
    /// Join handle for background thread (for graceful shutdown)
    thread_handle: Option<JoinHandle<()>>,
    /// Shutdown signal for the background thread; dropping it also ends the thread
    shutdown_sender: Option<Sender<()>>,
    #[cfg(test)]
    workspace_dir: PathBuf,
}

#[derive(Clone)]
struct MountWatchRoot {
    path: PathBuf,
    gitignore: WorkspaceGitignore,
}

#[derive(Clone)]
struct WatchRoots {
    workspace_dir: PathBuf,
    pages_dir: PathBuf,
    journals_dir: PathBuf,
    workspace_gitignore: WorkspaceGitignore,
    mounts: Vec<MountWatchRoot>,
}

impl FileWatcher {
    /// Create a new file watcher for the given workspace directory
    ///
    /// Spawns a background thread that watches for file changes and sends events
    /// via a channel. The main thread can check for events using `try_recv()`.
    /// Only `.md` files under `pages_dir` or `journals_dir` produce events.
    ///
    /// `debounce_ms`: Debounce time in milliseconds. Multiple events within this
    /// window are batched together and deduplicated.
    ///
    /// Returns `Err` if the watcher cannot be initialized (e.g., platform not supported,
    /// permission denied, etc.).
    pub fn new(config: FileWatcherConfig<'_>) -> Result<Self, String> {
        // Create channel for events from background thread to main thread
        let (sender, receiver) = channel();

        // Clone workspace_dir for the background thread
        let workspace_dir_owned = config.workspace_dir.to_path_buf();
        #[cfg(test)]
        let workspace_dir_for_tests = workspace_dir_owned.clone();
        let pages_dir_owned = config.pages_dir.to_path_buf();
        let journals_dir_owned = config.journals_dir.to_path_buf();
        let mounts_owned = config.mounts.to_vec();
        let config_path_owned = config.config_path.map(Path::to_path_buf);
        let debounce_ms = config.debounce_ms;
        let workspace_gitignore = config.workspace_gitignore;
        let respect_gitignore = config.respect_gitignore;

        let (shutdown_sender, shutdown_receiver) = channel::<()>();

        // Spawn background thread for file watching with debouncing
        let thread_handle = thread::spawn(move || {
            // Create the watcher in the background thread
            let watch_config = WatcherDebounceConfig {
                watch_roots: WatchRoots {
                    workspace_dir: workspace_dir_owned.clone(),
                    pages_dir: pages_dir_owned.clone(),
                    journals_dir: journals_dir_owned.clone(),
                    workspace_gitignore,
                    mounts: mounts_owned
                        .iter()
                        .map(|mount| MountWatchRoot {
                            path: mount.path.clone(),
                            gitignore: WorkspaceGitignore::load(&mount.path, respect_gitignore),
                        })
                        .collect(),
                },
                mounts: mounts_owned,
                config_path: config_path_owned,
                sender,
                debounce_ms,
            };
            match create_watcher_with_debouncing(watch_config) {
                Ok(_watcher) => {
                    // Keep the watcher alive by holding it in scope
                    // The watcher runs in its own internal thread and sends events
                    // Block on a dedicated shutdown channel until a signal arrives
                    // or the sender is dropped. Unlike thread parking, this cannot
                    // be consumed by blocking calls made during watcher setup.
                    let _ = shutdown_receiver.recv();
                    // The watcher is dropped here and the thread exits
                }
                Err(err) => {
                    crate::log_event!(
                        crate::core::logging::LogLevel::Warn,
                        "FILE_WATCHER_START_FAILED",
                        "workspace" => workspace_dir_owned.display(),
                        "error" => err
                    );
                }
            }
        });

        Ok(FileWatcher {
            receiver,
            thread_handle: Some(thread_handle),
            shutdown_sender: Some(shutdown_sender),
            #[cfg(test)]
            workspace_dir: workspace_dir_for_tests,
        })
    }

    #[cfg(test)]
    pub(crate) fn workspace_dir_for_tests(&self) -> &Path {
        &self.workspace_dir
    }

    /// Try to receive a file event (non-blocking)
    ///
    /// Returns `Some(event)` if an event is available, `None` if no events are pending.
    pub fn try_recv(&self) -> Option<FileEvent> {
        match self.receiver.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                // Channel disconnected (watcher dropped)
                // This should not happen in normal operation
                None
            }
        }
    }

    /// Shutdown the file watcher gracefully
    ///
    /// Signals the background thread and waits for it to exit.
    /// This should be called before the application exits.
    pub fn shutdown(mut self) {
        if let Some(sender) = self.shutdown_sender.take() {
            // A send error means the thread already exited; nothing to signal.
            let _ = sender.send(());
        }
        if let Some(handle) = self.thread_handle.take() {
            // Wait for the thread to finish
            let _ = handle.join();
        }
    }
}

pub struct FileWatcherConfig<'a> {
    pub workspace_dir: &'a Path,
    pub pages_dir: &'a Path,
    pub journals_dir: &'a Path,
    pub mounts: &'a [WorkspaceMount],
    pub config_path: Option<&'a Path>,
    pub debounce_ms: u64,
    pub workspace_gitignore: WorkspaceGitignore,
    pub respect_gitignore: bool,
}

/// Create and configure the notify watcher with debouncing
struct WatcherDebounceConfig {
    watch_roots: WatchRoots,
    mounts: Vec<WorkspaceMount>,
    config_path: Option<PathBuf>,
    sender: Sender<FileEvent>,
    debounce_ms: u64,
}

fn create_watcher_with_debouncing(
    config: WatcherDebounceConfig,
) -> Result<RecommendedWatcher, String> {
    // Create internal channel for raw events from notify
    let (raw_sender, raw_receiver) = channel::<FileEvent>();

    let WatcherDebounceConfig {
        watch_roots,
        mounts,
        config_path,
        sender,
        debounce_ms,
    } = config;
    let workspace_dir = watch_roots.workspace_dir.clone();
    let event_config_path = config_path.clone();

    // Create watcher with event handler that sends to internal channel
    let mut watcher = RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                handle_event(
                    &watch_roots,
                    event_config_path.as_deref(),
                    event,
                    &raw_sender,
                );
            }
        },
        notify::Config::default(),
    )
    .map_err(|e| format!("Failed to create file watcher: {}", e))?;

    // Watch the workspace directory recursively
    watcher
        .watch(&workspace_dir, RecursiveMode::Recursive)
        .map_err(|e| {
            format!(
                "Failed to watch directory '{}': {}",
                workspace_dir.display(),
                e
            )
        })?;

    for mount in &mounts {
        watcher
            .watch(&mount.path, RecursiveMode::Recursive)
            .map_err(|e| {
                format!(
                    "Failed to watch mount directory '{}': {}",
                    mount.path.display(),
                    e
                )
            })?;
    }

    if let Some(config_path) = config_path.as_deref()
        && let Some(config_watch_root) = config_watch_root(config_path)
    {
        let _ = watcher.watch(&config_watch_root, RecursiveMode::NonRecursive);
    }

    // Spawn debouncing thread
    thread::spawn(move || {
        debounce_events(raw_receiver, sender, debounce_ms);
    });

    Ok(watcher)
}

/// Debounce and batch file events
///
/// Collects events within a time window and deduplicates them before sending.
fn debounce_events(raw_receiver: Receiver<FileEvent>, sender: Sender<FileEvent>, debounce_ms: u64) {
    let debounce_duration = Duration::from_millis(debounce_ms);
    let mut pending_event_set: HashSet<FileEvent> = HashSet::new();
    let mut pending_event_order: Vec<FileEvent> = Vec::new();
    let mut last_event_time: Option<Instant> = None;

    loop {
        // Try to receive an event (with timeout)
        match raw_receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(event) => {
                // Deduplicate while preserving first-seen order inside the debounce window.
                if pending_event_set.insert(event.clone()) {
                    pending_event_order.push(event);
                }
                last_event_time = Some(Instant::now());
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Check if we should flush pending events
                if let Some(last_time) = last_event_time
                    && !pending_event_order.is_empty()
                    && Instant::now().duration_since(last_time) >= debounce_duration
                {
                    // Flush deduplicated events in deterministic first-seen order.
                    for event in pending_event_order.drain(..) {
                        let _ = sender.send(event);
                    }
                    pending_event_set.clear();
                    last_event_time = None;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // Channel disconnected, exit thread
                break;
            }
        }
    }
}

/// Handle a file system event
fn handle_event(
    watch_roots: &WatchRoots,
    config_path: Option<&Path>,
    event: Event,
    sender: &Sender<FileEvent>,
) {
    if matches!(
        event.kind,
        EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
    ) && let Some(config_path) = config_path
    {
        for path in &event.paths {
            if is_config_path(config_path, path) {
                let _ = sender.send(FileEvent::ConfigChanged);
            } else if is_theme_candidate_path(config_path, path) {
                let _ = sender.send(FileEvent::ThemeChanged(path.to_path_buf()));
            }
        }
    }

    match event.kind {
        EventKind::Modify(_) | EventKind::Create(_) => {
            for path in event.paths {
                if !should_process_markdown_event_path(watch_roots, &path) {
                    continue;
                }
                if let Some(page_key) = path_to_page_key(watch_roots, &path) {
                    let _ = sender.send(FileEvent::Modified(page_key, path));
                }
            }
        }
        EventKind::Remove(_) => {
            // File was deleted
            for path in event.paths {
                if !is_supported_markdown_root_path(watch_roots, &path) {
                    continue;
                }
                if let Some(page_key) = path_to_page_key(watch_roots, &path) {
                    let _ = sender.send(FileEvent::Deleted(page_key));
                }
            }
        }
        _ => {
            // Ignore other events (create, access, etc.)
        }
    }
}

fn should_process_markdown_event_path(watch_roots: &WatchRoots, path: &Path) -> bool {
    if path.starts_with(&watch_roots.pages_dir) || path.starts_with(&watch_roots.journals_dir) {
        return !watch_roots.workspace_gitignore.is_ignored(path, false);
    }

    if let Some(mount) = watch_roots
        .mounts
        .iter()
        .find(|mount| path.starts_with(&mount.path))
    {
        return !mount.gitignore.is_ignored(path, false);
    }

    false
}

fn is_supported_markdown_root_path(watch_roots: &WatchRoots, path: &Path) -> bool {
    path.starts_with(&watch_roots.pages_dir)
        || path.starts_with(&watch_roots.journals_dir)
        || watch_roots
            .mounts
            .iter()
            .any(|mount| path.starts_with(&mount.path))
}

fn is_config_path(config_path: &Path, event_path: &Path) -> bool {
    same_config_file_identity(config_path, event_path)
}

fn is_theme_candidate_path(config_path: &Path, event_path: &Path) -> bool {
    if same_config_file_identity(config_path, event_path) {
        return false;
    }

    // Canonicalize both paths to resolve symlinks before comparing parents
    // This handles cases where config_path is a symlink and the theme file
    // is in the same directory as the symlink target
    let normalized_config = normalize_watch_path(config_path);
    let normalized_event = normalize_watch_path(event_path);

    normalized_event
        .parent()
        .zip(normalized_config.parent())
        .map(|(event_parent, config_parent)| {
            os_str_eq_for_watch(config_parent.as_os_str(), event_parent.as_os_str())
                && event_path.extension().is_some_and(|ext| ext == "toml")
                && event_path.file_name().is_some()
        })
        .unwrap_or(false)
}

fn same_config_file_identity(config_path: &Path, event_path: &Path) -> bool {
    same_watch_path_identity(config_path, event_path)
}

/// Compare filesystem paths using watcher-compatible identity semantics.
pub(crate) fn same_watch_path_identity(left: &Path, right: &Path) -> bool {
    let normalized_left = normalize_watch_path(left);
    let normalized_right = normalize_watch_path(right);
    os_str_eq_for_watch(normalized_left.as_os_str(), normalized_right.as_os_str())
}

#[cfg(windows)]
fn os_str_eq_for_watch(left: &std::ffi::OsStr, right: &std::ffi::OsStr) -> bool {
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

#[cfg(not(windows))]
fn os_str_eq_for_watch(left: &std::ffi::OsStr, right: &std::ffi::OsStr) -> bool {
    left == right
}

fn normalize_watch_path(path: &Path) -> PathBuf {
    // First try to canonicalize to resolve symlinks
    // This is critical for cases where config.toml is a symlink:
    // - The watcher stores the symlink path (e.g., ~/.config/sinota/config.toml)
    // - inotify/notify delivers the resolved path (e.g., ~/Dotfiles/.../config.toml)
    // Without canonicalization, these paths won't match and events are missed.
    // Missing files cannot be canonicalized, so resolve their existing parent
    // and rejoin the leaf. This also aligns Windows short and verbatim paths.
    let base_path = path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute()
            && let (Some(parent), Some(file_name)) = (path.parent(), path.file_name())
            && let Ok(canonical_parent) = parent.canonicalize()
        {
            return canonical_parent.join(file_name);
        }

        path.to_path_buf()
    });

    #[cfg(windows)]
    {
        use std::path::MAIN_SEPARATOR_STR;

        let raw = base_path.to_string_lossy();
        let stripped = raw
            .strip_prefix(r"\\?\UNC\")
            .map(|rest| format!(r"\\{}", rest))
            .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_string))
            .unwrap_or_else(|| raw.to_string());

        let normalized = PathBuf::from(stripped.replace('/', MAIN_SEPARATOR_STR));
        normalize_path_components(&normalized)
    }

    #[cfg(not(windows))]
    {
        normalize_path_components(&base_path)
    }
}

fn normalize_path_components(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn config_watch_root(config_path: &Path) -> Option<PathBuf> {
    // If config_path is a symlink, we need to watch the directory containing
    // the actual file, not the directory containing the symlink.
    // Otherwise inotify will report events for the resolved path, which won't
    // match the symlink path's parent directory.
    if config_path.exists() {
        config_path
            .canonicalize()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| config_path.parent().map(Path::to_path_buf))
    } else {
        config_path.parent().map(Path::to_path_buf)
    }
}

/// Convert a file path to a page key
///
/// Returns `None` if the path is not a `.md` file or cannot be converted.
fn path_to_page_key(watch_roots: &WatchRoots, path: &Path) -> Option<String> {
    if !is_supported_markdown_root_path(watch_roots, path) {
        return None;
    }

    // Only process .md files
    if path.extension()? != "md" {
        return None;
    }

    // Derive the key as loading does: decoded name, then canonical form
    let display_name = display_name_from_filename(path.file_name()?.to_str()?);
    let page_key = PageKey::from_name(&display_name);

    Some(page_key.as_str().to_string())
}

/// The page events the watcher reports for `event`, so that tests of their
/// handling use its conversion from paths to page keys.
#[cfg(test)]
pub(crate) fn events_for_tests(
    workspace_dir: &Path,
    mounts: &[WorkspaceMount],
    event: Event,
) -> Vec<FileEvent> {
    let watch_roots = WatchRoots {
        workspace_dir: workspace_dir.to_path_buf(),
        pages_dir: workspace_dir.join("pages"),
        journals_dir: workspace_dir.join("journals"),
        workspace_gitignore: WorkspaceGitignore::load(workspace_dir, false),
        mounts: mounts
            .iter()
            .map(|mount| MountWatchRoot {
                path: mount.path.clone(),
                gitignore: WorkspaceGitignore::load(&mount.path, false),
            })
            .collect(),
    };
    let (sender, receiver) = channel();
    handle_event(&watch_roots, None, event, &sender);
    receiver.try_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_path_to_page_key_valid_md_file() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join("test.md");
        let result = path_to_page_key(&watch_roots, &path);
        // Returns canonicalized filename (lowercase)
        assert_eq!(result, Some("test".to_string()));
    }

    #[test]
    fn test_path_to_page_key_journal_file() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.journals_dir.join("2026-01-26.md");
        let result = path_to_page_key(&watch_roots, &path);
        // Returns canonicalized filename (already lowercase)
        assert_eq!(result, Some("2026-01-26".to_string()));
    }

    #[test]
    fn test_path_to_page_key_non_md_file() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join("test.txt");
        let result = path_to_page_key(&watch_roots, &path);
        assert_eq!(result, None);
    }

    #[test]
    fn test_path_to_page_key_canonicalization() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join("Test File.md");
        let result = path_to_page_key(&watch_roots, &path);
        // PageKey::from_name() canonicalizes: lowercase + collapse whitespace
        assert_eq!(result, Some("test file".to_string()));
    }

    #[test]
    fn test_try_recv_empty() {
        // Create a temporary directory for testing
        let _tmp_guard = tempfile::TempDir::new().unwrap();
        let temp_dir = _tmp_guard.path().to_path_buf();
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pages_dir = temp_dir.join("pages");
        let journals_dir = temp_dir.join("journals");
        std::fs::create_dir_all(&pages_dir).unwrap();
        std::fs::create_dir_all(&journals_dir).unwrap();

        let gitignore = WorkspaceGitignore::load(&temp_dir, false);
        let watcher = FileWatcher::new(FileWatcherConfig {
            workspace_dir: &temp_dir,
            pages_dir: &pages_dir,
            journals_dir: &journals_dir,
            mounts: &[],
            config_path: None,
            debounce_ms: 100,
            workspace_gitignore: gitignore,
            respect_gitignore: false,
        })
        .unwrap();
        // No events should be available
        assert_eq!(watcher.try_recv(), None);

        // Cleanup
        std::fs::remove_dir_all(&temp_dir).ok();
    }

    fn run_with_timeout(name: &'static str, work: impl FnOnce() + Send + 'static) {
        let (done_sender, done_receiver) = channel::<()>();
        thread::spawn(move || {
            work();
            let _ = done_sender.send(());
        });
        assert!(
            done_receiver
                .recv_timeout(std::time::Duration::from_secs(60))
                .is_ok(),
            "{name} did not finish in time"
        );
    }

    fn spawn_test_watcher(workspace: &Path) -> FileWatcher {
        let pages_dir = workspace.join("pages");
        let journals_dir = workspace.join("journals");
        FileWatcher::new(FileWatcherConfig {
            workspace_dir: workspace,
            pages_dir: &pages_dir,
            journals_dir: &journals_dir,
            mounts: &[],
            config_path: None,
            debounce_ms: 10,
            workspace_gitignore: WorkspaceGitignore::load(workspace, false),
            respect_gitignore: false,
        })
        .unwrap()
    }

    #[test]
    fn test_shutdown_immediately_after_creation_never_hangs() {
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace = temp_dir.path().to_path_buf();
        run_with_timeout("immediate shutdown loop", move || {
            for _ in 0..200 {
                spawn_test_watcher(&workspace).shutdown();
            }
        });
    }

    #[test]
    fn test_shutdown_with_failed_watcher_creation_returns() {
        run_with_timeout("failed-creation shutdown", || {
            spawn_test_watcher(Path::new("/this/path/does/not/exist/at/all")).shutdown();
        });
    }

    #[test]
    fn test_drop_without_shutdown_never_hangs() {
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace = temp_dir.path().to_path_buf();
        run_with_timeout("drop loop", move || {
            for _ in 0..200 {
                let mut watcher = spawn_test_watcher(&workspace);
                let handle = watcher.thread_handle.take().unwrap();
                // Dropping the watcher drops the shutdown sender, which must end the thread.
                drop(watcher);
                handle.join().unwrap();
            }
        });
    }

    #[test]
    fn test_file_watcher_creation_invalid_path() {
        // With background threading, FileWatcher::new() always succeeds
        // The error is logged in the background thread
        let workspace = PathBuf::from("/this/path/does/not/exist/at/all");
        let pages_dir = workspace.join("pages");
        let journals_dir = workspace.join("journals");
        let gitignore = WorkspaceGitignore::load(&workspace, false);
        let result = FileWatcher::new(FileWatcherConfig {
            workspace_dir: &workspace,
            pages_dir: &pages_dir,
            journals_dir: &journals_dir,
            mounts: &[],
            config_path: None,
            debounce_ms: 100,
            workspace_gitignore: gitignore,
            respect_gitignore: false,
        });
        assert!(
            result.is_ok(),
            "FileWatcher::new() should succeed even with invalid path"
        );

        // The watcher won't send any events because the background thread failed
        let watcher = result.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));

        // No events should be received
        assert!(
            watcher.try_recv().is_none(),
            "No events expected from failed watcher"
        );
    }

    #[test]
    fn test_path_to_page_key_ignores_other_directories() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = workspace.join("tmp").join("orphan.md");
        let result = path_to_page_key(&watch_roots, &path);
        assert_eq!(result, None);
    }

    #[test]
    fn test_path_to_page_key_nested_pages() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join("subdir").join("nested.md");
        let result = path_to_page_key(&watch_roots, &path);
        // Should work for nested files
        assert_eq!(result, Some("nested".to_string()));
    }

    #[test]
    fn test_path_to_page_key_no_extension() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join("noext");
        let result = path_to_page_key(&watch_roots, &path);
        assert_eq!(result, None);
    }

    #[test]
    fn test_path_to_page_key_empty_filename() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let path = watch_roots.pages_dir.join(".md");
        let result = path_to_page_key(&watch_roots, &path);
        // Empty filename should return None
        assert_eq!(result, None);
    }

    #[test]
    fn test_file_event_equality() {
        let path = PathBuf::from("/tmp/test.md");
        let event1 = FileEvent::Modified("test".to_string(), path.clone());
        let event2 = FileEvent::Modified("test".to_string(), path.clone());
        let event3 = FileEvent::Modified("other".to_string(), path.clone());
        let event4 = FileEvent::Deleted("test".to_string());
        let event5 = FileEvent::ConfigChanged;
        let event6 = FileEvent::ThemeChanged(PathBuf::from("/tmp/theme.toml"));

        assert_eq!(event1, event2);
        assert_ne!(event1, event3);
        assert_ne!(event1, event4);
        assert_ne!(event5, event6);
    }

    #[test]
    fn test_modified_events_with_same_key_but_different_paths_are_not_equal() {
        let event_a = FileEvent::Modified("foo".to_string(), PathBuf::from("/pages/Foo.md"));
        let event_b = FileEvent::Modified("foo".to_string(), PathBuf::from("/pages/foo.md"));
        assert_ne!(event_a, event_b);

        // Different page keys are still distinct events.
        let event_c = FileEvent::Modified("bar".to_string(), PathBuf::from("/pages/Foo.md"));
        assert_ne!(event_a, event_c);
    }

    #[test]
    fn test_file_event_hash() {
        use std::collections::HashSet;

        let path = PathBuf::from("/tmp/test.md");
        let mut set = HashSet::new();
        set.insert(FileEvent::Modified("test".to_string(), path.clone()));
        set.insert(FileEvent::Modified("test".to_string(), path.clone())); // Duplicate
        set.insert(FileEvent::Deleted("test".to_string()));
        set.insert(FileEvent::ConfigChanged);

        // Should have 3 unique events (Modified, Deleted, ConfigChanged)
        assert_eq!(set.len(), 3);
    }

    #[test]
    fn test_debounce_events_preserves_first_seen_order_while_deduplicating() {
        use std::sync::mpsc::channel;
        use std::thread;
        use std::time::Duration;

        let (raw_sender, raw_receiver) = channel();
        let (out_sender, out_receiver) = channel();

        let worker = thread::spawn(move || {
            debounce_events(raw_receiver, out_sender, 5);
        });

        raw_sender
            .send(FileEvent::Modified(
                "alpha".to_string(),
                PathBuf::from("/tmp/a.md"),
            ))
            .unwrap();
        raw_sender
            .send(FileEvent::Modified(
                "beta".to_string(),
                PathBuf::from("/tmp/b.md"),
            ))
            .unwrap();
        // Duplicate must be ignored without changing order.
        raw_sender
            .send(FileEvent::Modified(
                "alpha".to_string(),
                PathBuf::from("/tmp/a.md"),
            ))
            .unwrap();
        raw_sender
            .send(FileEvent::Deleted("gamma".to_string()))
            .unwrap();

        // Wait for the flush with a generous deadline; only then disconnect,
        // because pending events are dropped on shutdown.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut flushed = Vec::new();
        while flushed.len() < 3 {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            match out_receiver.recv_timeout(remaining) {
                Ok(event) => flushed.push(event),
                Err(_) => break,
            }
        }

        // The duplicate must not be delivered later.
        if let Ok(extra) = out_receiver.recv_timeout(Duration::from_millis(100)) {
            flushed.push(extra);
        }

        drop(raw_sender);
        worker.join().unwrap();

        assert_eq!(
            flushed,
            vec![
                FileEvent::Modified("alpha".to_string(), PathBuf::from("/tmp/a.md")),
                FileEvent::Modified("beta".to_string(), PathBuf::from("/tmp/b.md")),
                FileEvent::Deleted("gamma".to_string()),
            ]
        );
    }

    #[test]
    fn test_handle_event_treats_create_as_modified_page_change() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: Vec::new(),
        };
        let created_path = watch_roots.pages_dir.join("Created Page.md");
        let (sender, receiver) = channel();

        handle_event(
            &watch_roots,
            None,
            Event {
                kind: EventKind::Create(notify::event::CreateKind::File),
                paths: vec![created_path.clone()],
                attrs: Default::default(),
            },
            &sender,
        );

        assert_eq!(
            receiver.try_recv().ok(),
            Some(FileEvent::Modified(
                "created page".to_string(),
                created_path
            ))
        );
    }

    #[test]
    fn test_path_to_page_key_mounted_markdown_file() {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let mount_path = PathBuf::from("/home/user/knowledge");
        let watch_roots = WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: vec![MountWatchRoot {
                path: mount_path.clone(),
                gitignore: WorkspaceGitignore::load(&mount_path, false),
            }],
        };
        let path = mount_path.join("nested/Mounted Note.md");
        let result = path_to_page_key(&watch_roots, &path);
        assert_eq!(result, Some("mounted note".to_string()));
    }

    fn roots_with_mount() -> WatchRoots {
        let workspace = PathBuf::from("/home/user/sinota/data");
        let mount_path = PathBuf::from("/home/user/knowledge");
        WatchRoots {
            workspace_dir: workspace.clone(),
            pages_dir: workspace.join("pages"),
            journals_dir: workspace.join("journals"),
            workspace_gitignore: WorkspaceGitignore::load(&workspace, false),
            mounts: vec![MountWatchRoot {
                path: mount_path.clone(),
                gitignore: WorkspaceGitignore::load(&mount_path, false),
            }],
        }
    }

    #[test]
    fn test_path_to_page_key_decodes_the_file_name_like_loading() {
        let roots = roots_with_mount();
        for (path, key) in [
            (roots.pages_dir.join("Work%2FAlpha.md"), "work/alpha"),
            (roots.pages_dir.join("Work%2fAlpha.md"), "work/alpha"),
            (roots.pages_dir.join("100%25 Done.md"), "100% done"),
            (roots.pages_dir.join("Work%252FAlpha.md"), "work%2falpha"),
            (roots.pages_dir.join("Notes.md.md"), "notes.md"),
            (roots.journals_dir.join("2026_01_26.md"), "2026_01_26"),
            (
                roots.mounts[0].path.join("sub/Work%2FAlpha.md"),
                "work/alpha",
            ),
        ] {
            assert_eq!(
                path_to_page_key(&roots, &path).as_deref(),
                Some(key),
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn test_handle_event_reports_decoded_keys_for_every_event_kind() {
        use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};

        let roots = roots_with_mount();
        let alpha = roots.pages_dir.join("Work%2FAlpha.md");
        let beta = roots.mounts[0].path.join("Work%2FBeta.md");
        let modified_alpha = FileEvent::Modified("work/alpha".to_string(), alpha.clone());
        let modified_beta = FileEvent::Modified("work/beta".to_string(), beta.clone());
        for (kind, paths, expected) in [
            (
                EventKind::Create(CreateKind::File),
                vec![alpha.clone()],
                vec![modified_alpha.clone()],
            ),
            (
                EventKind::Modify(ModifyKind::Any),
                vec![alpha.clone()],
                vec![modified_alpha.clone()],
            ),
            (
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                vec![alpha.clone(), beta.clone()],
                vec![modified_alpha, modified_beta],
            ),
            (
                EventKind::Remove(RemoveKind::File),
                vec![alpha.clone()],
                vec![FileEvent::Deleted("work/alpha".to_string())],
            ),
        ] {
            let (sender, receiver) = channel();
            let event = Event {
                kind,
                paths,
                attrs: Default::default(),
            };
            handle_event(&roots, None, event, &sender);

            assert_eq!(
                receiver.try_iter().collect::<Vec<_>>(),
                expected,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn test_config_watch_root_uses_parent_for_missing_config_file() {
        let config_path = PathBuf::from("/home/user/.config/sinota/config.toml");
        assert_eq!(
            config_watch_root(&config_path),
            Some(PathBuf::from("/home/user/.config/sinota"))
        );
    }

    #[test]
    fn test_is_config_path_matches_exact_config_file() {
        let config_path = PathBuf::from("/home/user/.config/sinota/config.toml");
        assert!(is_config_path(&config_path, &config_path));
        assert!(!is_config_path(
            &config_path,
            &PathBuf::from("/home/user/.config/sinota/other.toml")
        ));
    }

    #[test]
    fn test_same_watch_path_identity_matches_raw_and_canonical_existing_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        let nested_dir = temp_dir.path().join("nested");
        std::fs::create_dir(&nested_dir).unwrap();

        let theme_path = temp_dir.path().join("theme.toml");
        std::fs::write(&theme_path, "[visual]\n").unwrap();
        let raw_path = nested_dir.join("..").join("theme.toml");
        let canonical_path = theme_path.canonicalize().unwrap();

        assert_ne!(raw_path, canonical_path, "test paths must differ lexically");
        assert!(same_watch_path_identity(&raw_path, &canonical_path));
    }

    #[test]
    fn test_missing_config_matches_canonical_parent_and_theme_sibling() {
        let temp_dir = tempfile::tempdir().unwrap();
        let nested_dir = temp_dir.path().join("nested");
        std::fs::create_dir(&nested_dir).unwrap();

        let raw_parent = nested_dir.join("..");
        let raw_config = raw_parent.join("config.toml");
        let canonical_parent = temp_dir.path().canonicalize().unwrap();
        let canonical_config = canonical_parent.join("config.toml");
        let canonical_theme = canonical_parent.join("theme.toml");
        std::fs::write(&canonical_theme, "[visual]\n").unwrap();

        assert!(!raw_config.exists());
        assert!(same_watch_path_identity(&raw_config, &canonical_config));
        assert!(is_theme_candidate_path(&raw_config, &canonical_theme));
    }

    #[test]
    fn test_is_theme_candidate_path_excludes_config_file_even_when_event_path_differs() {
        let config_path = PathBuf::from("/home/user/.config/sinota/config.toml");
        let equivalent_event_path = PathBuf::from("/home/user/.config/sinota/./config.toml");

        assert!(is_config_path(&config_path, &equivalent_event_path));
        assert!(!is_theme_candidate_path(
            &config_path,
            &equivalent_event_path
        ));
    }

    #[cfg(windows)]
    #[test]
    fn test_is_config_path_matches_windows_verbatim_prefix_variant() {
        let config_path = PathBuf::from(r"C:\Users\tester\AppData\Roaming\sinota\config.toml");
        let event_path = PathBuf::from(r"\\?\C:\Users\tester\AppData\Roaming\sinota\config.toml");

        assert!(is_config_path(&config_path, &event_path));
        assert!(!is_theme_candidate_path(&config_path, &event_path));
    }

    #[test]
    fn test_is_theme_candidate_path_matches_other_toml_in_same_dir() {
        let config_path = PathBuf::from("/home/user/.config/sinota/config.toml");
        assert!(is_theme_candidate_path(
            &config_path,
            &PathBuf::from("/home/user/.config/sinota/theme.orange.toml")
        ));
        assert!(!is_theme_candidate_path(
            &config_path,
            &PathBuf::from("/home/user/.config/sinota/config.toml")
        ));
        assert!(!is_theme_candidate_path(
            &config_path,
            &PathBuf::from("/home/user/.config/sinota/theme.txt")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn test_symlinked_config_path_matches_resolved_event_path() {
        // This test verifies that config file detection works when:
        // - config_path is a symlink (e.g., ~/.config/sinota/config.toml)
        // - inotify delivers events with the resolved path (e.g., ~/Dotfiles/.../config.toml)
        //
        // We simulate this by creating a real symlink in a temp directory.
        use std::fs;
        use std::os::unix::fs::symlink;

        let _tmp_guard = tempfile::TempDir::new().unwrap();

        let temp_dir = _tmp_guard.path().to_path_buf();
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let target_dir = temp_dir.join("target");
        fs::create_dir_all(&target_dir).unwrap();
        let target_config = target_dir.join("config.toml");
        let target_theme = target_dir.join("theme.toml");
        fs::write(&target_config, "[theme]\nfile = \"theme.toml\"\n").unwrap();
        fs::write(&target_theme, "[visual]\n").unwrap();

        let link_dir = temp_dir.join("link");
        fs::create_dir_all(&link_dir).unwrap();
        let symlink_config = link_dir.join("config.toml");
        symlink(&target_config, &symlink_config).unwrap();

        // The symlink path and the resolved target path should both match as config
        assert!(
            is_config_path(&symlink_config, &target_config),
            "Symlink config path should match resolved target path"
        );
        assert!(
            is_config_path(&target_config, &symlink_config),
            "Resolved target path should match symlink config path"
        );

        // Theme file in target dir should be detected as theme candidate for symlinked config
        assert!(
            is_theme_candidate_path(&symlink_config, &target_theme),
            "Theme in target dir should be candidate for symlinked config"
        );

        // Cleanup
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
