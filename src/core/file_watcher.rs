// File watcher module - OS-native file change detection
//
// Replaces polling-based modification detection with event-driven file watching
// using the `notify` crate. Runs in a background thread to never block the UI.

use notify::event::{ModifyKind, RemoveKind};
use notify::{ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use crate::core::config::PersistenceConfig;
use crate::core::document::{LoadedWorkspace, PageKey};
use crate::core::mounts::WorkspaceMount;
use crate::core::persistence::{PagePlaces, display_name_from_filename, is_staged_save_file};
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "file_watcher_reconnect_tests.rs"]
mod reconnect_tests;

#[path = "file_watcher_tree.rs"]
mod tree;

/// How often the watcher looks for another folder at the path of a root.
const ROOT_CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// How long the end of the thread of the watcher is waited for. It can hang in
/// the file system, for example on a network drive which does not answer.
const SHUTDOWN_PATIENCE: Duration = Duration::from_millis(500);

/// File system event for a page
#[derive(Debug, Clone)]
pub enum FileEvent {
    /// Page file was modified (or newly created)
    Modified(String, PathBuf), // (canonical_page_key, absolute_file_path)
    /// Page file was deleted
    Deleted(String), // page key
    /// A folder was created, removed or renamed. The path may also be that of
    /// a file which is gone: the platform does not always tell them apart.
    FolderChanged(PathBuf),
    /// The `.gitignore` of this folder, the workspace or a mount, was changed.
    IgnoreRulesChanged(PathBuf),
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
            (FileEvent::FolderChanged(p1), FileEvent::FolderChanged(p2)) => p1 == p2,
            (FileEvent::IgnoreRulesChanged(p1), FileEvent::IgnoreRulesChanged(p2)) => p1 == p2,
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
            FileEvent::FolderChanged(path)
            | FileEvent::IgnoreRulesChanged(path)
            | FileEvent::ThemeChanged(path) => path.hash(state),
        }
    }
}

/// File watcher for workspace directory
///
/// Watches the workspace directory and the mounts recursively but only emits
/// events for the files which loading would read, for folders which may hold
/// such files, and for a changed `.gitignore`. Files excluded only by a changed
/// one are still reported, because they can belong to loaded pages. Runs in a
/// background thread to never block the main event loop. If another folder is
/// at the path of the workspace or of a mount, for example as its drive was
/// connected again, that one is watched and reported as changed.
pub struct FileWatcher {
    /// Receiver for file events from background thread
    receiver: Receiver<FileEvent>,
    /// Join handle for background thread (for graceful shutdown)
    thread_handle: Option<JoinHandle<()>>,
    /// Shutdown signal for the background thread; dropping it also ends the thread
    shutdown_sender: Option<Sender<()>>,
    /// Disconnected once the background thread has ended.
    ended_receiver: Receiver<()>,
    #[cfg(test)]
    workspace_dir: PathBuf,
}

impl FileWatcher {
    /// Create a new file watcher for the given workspace directory
    ///
    /// Spawns a background thread that watches for file changes and sends events
    /// via a channel. The main thread can check for events using `try_recv()`.
    ///
    /// `debounce_ms`: Debounce time in milliseconds. Multiple events within this
    /// window are batched together and deduplicated.
    ///
    /// Returns `Err` if the watcher cannot be initialized (e.g., platform not supported,
    /// permission denied, etc.).
    pub fn new(config: FileWatcherConfig<'_>) -> Result<Self, String> {
        Self::with_check_interval(config, ROOT_CHECK_INTERVAL)
    }

    fn with_check_interval(
        config: FileWatcherConfig<'_>,
        check_interval: Duration,
    ) -> Result<Self, String> {
        // Create channel for events from background thread to main thread
        let (sender, receiver) = channel();

        // Clone workspace_dir for the background thread
        let workspace_dir_owned = config.workspace_dir.to_path_buf();
        #[cfg(test)]
        let workspace_dir_for_tests = workspace_dir_owned.clone();
        let places = PagePlaces::new(config.workspace_dir, config.mounts, config.persistence);
        let mounts_owned = config.mounts.to_vec();
        let config_path_owned = config.config_path.map(Path::to_path_buf);
        let debounce_ms = config.debounce_ms;

        let (shutdown_sender, shutdown_receiver) = channel::<()>();
        let (ended_sender, ended_receiver) = channel::<()>();

        // Spawn background thread for file watching with debouncing
        let thread_handle = thread::spawn(move || {
            let _ended = ended_sender;
            // Create the watcher in the background thread
            let watch_config = WatcherDebounceConfig {
                places,
                workspace_dir: workspace_dir_owned,
                mounts: mounts_owned,
                config_path: config_path_owned,
                sender,
                debounce_ms,
            };
            let mut watched = create_watcher_with_debouncing(watch_config);
            // The watcher runs in its own internal thread and sends events.
            // Wait on a dedicated shutdown channel until a signal arrives
            // or the sender is dropped. Unlike thread parking, this cannot
            // be consumed by blocking calls made during watcher setup.
            while shutdown_receiver.recv_timeout(check_interval) == Err(RecvTimeoutError::Timeout) {
                watched.check();
            }
            // The watcher is dropped here and the thread exits
        });

        Ok(FileWatcher {
            receiver,
            thread_handle: Some(thread_handle),
            shutdown_sender: Some(shutdown_sender),
            ended_receiver,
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
    /// Signals the background thread and waits for it to exit, as dropping the
    /// watcher does. This should be called before the application exits.
    pub fn shutdown(self) {
        drop(self);
    }
}

impl Drop for FileWatcher {
    /// A thread which does not end in time is left behind. What it still
    /// reports goes nowhere, as the receiver is dropped.
    fn drop(&mut self) {
        self.shutdown_sender.take();
        if self.ended_receiver.recv_timeout(SHUTDOWN_PATIENCE) != Err(RecvTimeoutError::Timeout)
            && let Some(handle) = self.thread_handle.take()
        {
            let _ = handle.join();
        }
    }
}

pub struct FileWatcherConfig<'a> {
    pub workspace_dir: &'a Path,
    pub mounts: &'a [WorkspaceMount],
    pub persistence: &'a PersistenceConfig,
    pub config_path: Option<&'a Path>,
    pub debounce_ms: u64,
}

/// Create and configure the notify watcher with debouncing
struct WatcherDebounceConfig {
    places: PagePlaces,
    workspace_dir: PathBuf,
    mounts: Vec<WorkspaceMount>,
    config_path: Option<PathBuf>,
    sender: Sender<FileEvent>,
    debounce_ms: u64,
}

fn create_watcher_with_debouncing(config: WatcherDebounceConfig) -> WatchedRoots {
    // Create internal channel for raw events from notify
    let (raw_sender, raw_receiver) = channel::<FileEvent>();

    let WatcherDebounceConfig {
        places,
        workspace_dir,
        mounts,
        config_path,
        sender,
        debounce_ms,
    } = config;
    let places = Arc::new(Mutex::new(places));
    // The workspace and then the mounts, each with a watcher of its own.
    let folders = std::iter::once(&workspace_dir).chain(mounts.iter().map(|mount| &mount.path));
    let mut roots = Vec::new();
    for path in folders {
        let mut root = WatchedRoot {
            path: path.clone(),
            watcher: None,
            folder_id: None,
            lost: false,
            failure_logged: false,
        };
        // Read before watching: a folder which takes its place meanwhile differs.
        let folder_id = LoadedWorkspace::folder_id_of(path);
        match watch_root(&places, config_path.as_deref(), &raw_sender, path) {
            Ok(watcher) => {
                root.watcher = Some(watcher);
                root.folder_id = folder_id;
            }
            Err(error) => root.failed(&error, folder_id),
        }
        roots.push(root);
    }

    let config_watcher = watch_config_root(&places, config_path.as_deref(), &raw_sender);

    // Spawn debouncing thread
    thread::spawn(move || {
        debounce_events(raw_receiver, sender, debounce_ms);
    });

    WatchedRoots {
        roots,
        config_watcher,
        config_path,
        places,
        sender: raw_sender,
    }
}

/// A watcher of `root` and all below it which can be read.
fn watch_root(
    places: &Arc<Mutex<PagePlaces>>,
    config_path: Option<&Path>,
    sender: &Sender<FileEvent>,
    root: &Path,
) -> notify::Result<RecommendedWatcher> {
    // Set once the folders have to be watched one by one.
    let in_parts = Arc::new(AtomicBool::new(false));
    let parts_of = (root.to_path_buf(), Arc::clone(&in_parts));
    let mut watcher = new_watcher(places, config_path, sender, Some(parts_of))?;
    let left_out = tree::watch_tree(root, &mut |folder| {
        watcher
            .watch(folder, RecursiveMode::Recursive)
            .inspect_err(|_| in_parts.store(true, Ordering::Relaxed))
    })?;
    for (folder, error) in left_out {
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "FILE_WATCHER_FOLDER_SKIPPED",
            "folder" => folder.display(),
            "error" => error
        );
    }
    Ok(watcher)
}

/// A watcher, which watches nothing yet, with its event handler. `parts_of` is
/// its root and whether the folders of that are watched one by one.
fn new_watcher(
    places: &Arc<Mutex<PagePlaces>>,
    config_path: Option<&Path>,
    sender: &Sender<FileEvent>,
    parts_of: Option<(PathBuf, Arc<AtomicBool>)>,
) -> notify::Result<RecommendedWatcher> {
    let places = Arc::clone(places);
    let config_path = config_path.map(Path::to_path_buf);
    let sender = sender.clone();
    RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            if let Ok(mut event) = res {
                if let Some((root, in_parts)) = &parts_of
                    && in_parts.load(Ordering::Relaxed)
                    // Only the paths of these are used.
                    && matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    )
                {
                    for path in &mut event.paths {
                        *path = tree::without_link_loops(root, path);
                    }
                }
                handle_event(
                    &mut places.lock().unwrap_or_else(PoisonError::into_inner),
                    config_path.as_deref(),
                    event,
                    &sender,
                );
            }
        },
        notify::Config::default(),
    )
}

/// A watcher of the folder of the configuration file, if that can be watched.
fn watch_config_root(
    places: &Arc<Mutex<PagePlaces>>,
    config_path: Option<&Path>,
    sender: &Sender<FileEvent>,
) -> Option<RecommendedWatcher> {
    let config_root = config_path.and_then(config_watch_root)?;
    let mut watcher = new_watcher(places, config_path, sender, None).ok()?;
    watcher
        .watch(&config_root, RecursiveMode::NonRecursive)
        .ok()?;
    Some(watcher)
}

/// The running watchers. If folders lie in each other, or a link leads from one
/// into another, a change is reported more than once.
struct WatchedRoots {
    /// The workspace and the mounts.
    roots: Vec<WatchedRoot>,
    config_watcher: Option<RecommendedWatcher>,
    config_path: Option<PathBuf>,
    /// Shared with the event handlers of the watchers.
    places: Arc<Mutex<PagePlaces>>,
    sender: Sender<FileEvent>,
}

struct WatchedRoot {
    path: PathBuf,
    /// `None` if it has never been watched or the watches have run out.
    watcher: Option<RecommendedWatcher>,
    /// Which folder is watched, or was too large to be watched, see
    /// [`LoadedWorkspace::folder_id_of`].
    folder_id: Option<(u64, u64)>,
    /// It was missing at an earlier check, or watching it has failed.
    lost: bool,
    failure_logged: bool,
}

impl WatchedRoot {
    /// The next check tries again. If the system has no watches left, that is
    /// done once more if this frees former watches of the root. Otherwise only
    /// another folder than `folder_id` is tried.
    fn failed(&mut self, error: &notify::Error, folder_id: Option<(u64, u64)>) {
        let no_watches_left = matches!(error.kind, ErrorKind::MaxFilesWatch);
        if no_watches_left {
            // Frees what has been watched for the other roots.
            self.lost = self.watcher.take().is_some();
            self.folder_id = folder_id;
        } else {
            self.lost = true;
        }
        // The lack of watches is named even after another cause.
        if !std::mem::replace(&mut self.failure_logged, true) || no_watches_left {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "FILE_WATCHER_WATCH_FAILED",
                "folder" => self.path.display(),
                "error" => error
            );
        }
    }
}

impl WatchedRoots {
    /// Watch every root anew at whose path another folder is than the watched
    /// one, and then report it as changed, so that no change is missed. The
    /// kernel ends the watches of a drive which is unmounted without an event.
    /// Returns how many roots have been watched anew.
    ///
    /// Only the watcher of such a root is replaced, so that a failure affects
    /// no other one. Removing single watches instead is not reliable: `notify`
    /// 6.1.1 keeps those of a renamed folder under the path of the root, and
    /// deleting that folder would end the new ones.
    fn check(&mut self) -> usize {
        let mut watched_anew = 0;
        for root in &mut self.roots {
            if !root.path.is_dir() {
                root.lost = true;
                continue;
            }
            let folder_id = LoadedWorkspace::folder_id_of(&root.path);
            if !root.lost && root.folder_id == folder_id {
                continue;
            }
            let config_path = self.config_path.as_deref();
            match watch_root(&self.places, config_path, &self.sender, &root.path) {
                // Drops the former watcher.
                Ok(watcher) => root.watcher = Some(watcher),
                Err(error) => {
                    root.failed(&error, folder_id);
                    continue;
                }
            }
            root.folder_id = folder_id;
            root.lost = false;
            root.failure_logged = false;
            watched_anew += 1;
            // The rules of the new folder apply next to the former ones.
            self.places
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .widen_gitignore(&root.path.join(".gitignore"));
            let _ = self
                .sender
                .send(FileEvent::FolderChanged(root.path.clone()));
        }
        // The folder of the configuration can lie in a replaced root.
        if watched_anew > 0
            && let Some(watcher) =
                watch_config_root(&self.places, self.config_path.as_deref(), &self.sender)
        {
            self.config_watcher = Some(watcher);
        }
        watched_anew
    }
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
    places: &mut PagePlaces,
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

    if matches!(
        event.kind,
        EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
    ) {
        for path in &event.paths {
            if places.widen_gitignore(path)
                && let Some(folder) = path.parent()
            {
                let _ = sender.send(FileEvent::IgnoreRulesChanged(folder.to_path_buf()));
            }
        }
    }

    match event.kind {
        EventKind::Modify(_) | EventKind::Create(_) => {
            // Only creation and renaming change what a folder holds. Windows
            // also reports a folder for every file written in it.
            let renamed = matches!(event.kind, EventKind::Modify(ModifyKind::Name(_)));
            let changes_folders = renamed || matches!(event.kind, EventKind::Create(_));
            for path in event.paths {
                if is_unreported(places, &path) {
                    continue;
                }
                let is_folder = path.is_dir();
                // What is gone after a renaming may have been a folder.
                if changes_folders
                    && ((is_folder && !places.lies_in_ignored_folder(&path))
                        || (renamed && !path.exists()))
                    && places.concerns_folder(&path)
                {
                    let _ = sender.send(FileEvent::FolderChanged(path.clone()));
                }
                if !is_folder
                    && places.page_origin(&path).is_some()
                    && let Some(page_key) = page_key_of_file(&path)
                {
                    let _ = sender.send(FileEvent::Modified(page_key, path));
                }
            }
        }
        EventKind::Remove(kind) => {
            for path in event.paths {
                if is_unreported(places, &path) {
                    continue;
                }
                if kind != RemoveKind::File && places.concerns_folder(&path) {
                    let _ = sender.send(FileEvent::FolderChanged(path.clone()));
                }
                if places.origin_by_place(&path).is_some()
                    && let Some(page_key) = page_key_of_file(&path)
                {
                    let _ = sender.send(FileEvent::Deleted(page_key));
                }
            }
        }
        _ => {
            // Ignore other events (access etc.)
        }
    }
}

/// Paths which change no page: what Git keeps inside a mount, and the staged
/// file of an atomic save.
fn is_unreported(places: &PagePlaces, path: &Path) -> bool {
    places.lies_in_mount_git_folder(path) || is_staged_save_file(path)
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

        let stripped =
            crate::core::verbatim_path::strip_verbatim_prefix(&base_path.to_string_lossy());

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

/// The page key of a page file.
///
/// Returns `None` if the path is not a `.md` file or cannot be converted.
pub(crate) fn page_key_of_file(path: &Path) -> Option<String> {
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
    let persistence = PersistenceConfig {
        respect_gitignore: false,
        ..Default::default()
    };
    let mut places = PagePlaces::new(workspace_dir, mounts, &persistence);
    let (sender, receiver) = channel();
    handle_event(&mut places, None, event, &sender);
    receiver.try_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn workspace() -> PathBuf {
        PathBuf::from("/home/user/sinota/data")
    }

    fn pages_dir() -> PathBuf {
        workspace().join("pages")
    }

    fn journals_dir() -> PathBuf {
        workspace().join("journals")
    }

    fn mount_dir() -> PathBuf {
        PathBuf::from("/home/user/knowledge")
    }

    /// The places of a workspace with a mount.
    fn places_with_mount() -> PagePlaces {
        let mount = WorkspaceMount {
            alias: "kb".to_string(),
            path: mount_dir(),
        };
        PagePlaces::new(&workspace(), &[mount], &PersistenceConfig::default())
    }

    fn reported(places: &PagePlaces, kind: EventKind, paths: &[PathBuf]) -> Vec<FileEvent> {
        let event = Event {
            kind,
            paths: paths.to_vec(),
            attrs: Default::default(),
        };
        reported_by(&mut places.clone(), event)
    }

    fn reported_by(places: &mut PagePlaces, event: Event) -> Vec<FileEvent> {
        let (sender, receiver) = channel();
        handle_event(places, None, event, &sender);
        receiver.try_iter().collect()
    }

    #[test]
    fn test_page_key_of_file_valid_md_file() {
        let result = page_key_of_file(&pages_dir().join("test.md"));
        // Returns canonicalized filename (lowercase)
        assert_eq!(result, Some("test".to_string()));
    }

    #[test]
    fn test_page_key_of_file_journal_file() {
        let result = page_key_of_file(&journals_dir().join("2026-01-26.md"));
        // Returns canonicalized filename (already lowercase)
        assert_eq!(result, Some("2026-01-26".to_string()));
    }

    #[test]
    fn test_page_key_of_file_non_md_file() {
        assert_eq!(page_key_of_file(&pages_dir().join("test.txt")), None);
    }

    #[test]
    fn test_page_key_of_file_canonicalization() {
        let result = page_key_of_file(&pages_dir().join("Test File.md"));
        // PageKey::from_name() canonicalizes: lowercase + collapse whitespace
        assert_eq!(result, Some("test file".to_string()));
    }

    #[test]
    fn events_are_reported_only_for_files_which_loading_reads() {
        let places = places_with_mount();
        let loaded = [
            workspace().join("README.md"),
            pages_dir().join("Page.md"),
            journals_dir().join("2026_01_26.md"),
            journals_dir().join("2026/2026_01_26.md"),
            mount_dir().join("sub/Note.md"),
        ];
        let skipped = [
            workspace().join("tmp/orphan.md"),
            pages_dir().join("sub/nested.md"),
            journals_dir().join("notes.md"),
            journals_dir().join("2026-01-26.md"),
            mount_dir().join("assets/Note.md"),
            pages_dir().join("noext"),
        ];
        for (paths, expected) in [(&loaded[..], 1), (&skipped[..], 0)] {
            for path in paths {
                for kind in [
                    EventKind::Create(notify::event::CreateKind::File),
                    EventKind::Modify(ModifyKind::Any),
                    EventKind::Remove(RemoveKind::File),
                ] {
                    let events = reported(&places, kind, std::slice::from_ref(path));
                    assert_eq!(events.len(), expected, "{kind:?} {}", path.display());
                }
            }
        }
    }

    #[test]
    fn folder_events_are_reported_for_creation_removal_and_renaming() {
        use notify::event::{CreateKind, RenameMode};

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        for folder in [
            "journals/2026",
            "pages/sub",
            "kb/sub",
            "kb/assets",
            ".git",
            ".sinota",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let mount = WorkspaceMount {
            alias: "kb".to_string(),
            path: root.join("kb"),
        };
        let places = PagePlaces::new(root, &[mount], &PersistenceConfig::default());
        let changing = [
            EventKind::Create(CreateKind::Folder),
            EventKind::Create(CreateKind::Any),
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
        ];
        for folder in ["journals", "journals/2026", "pages", "kb", "kb/sub"] {
            let path = root.join(folder);
            for kind in changing {
                assert_eq!(
                    reported(&places, kind, std::slice::from_ref(&path)),
                    vec![FileEvent::FolderChanged(path.clone())],
                    "{kind:?} {folder}"
                );
            }
            // Windows reports this for every file written in the folder.
            let written = EventKind::Modify(ModifyKind::Any);
            assert_eq!(reported(&places, written, &[path]), [], "{folder}");
        }
        for folder in ["pages/sub", "kb/assets", ".git", ".sinota"] {
            for kind in changing {
                assert_eq!(
                    reported(&places, kind, &[root.join(folder)]),
                    [],
                    "{kind:?} {folder}"
                );
            }
        }
        // Gone, so the kind of the event or a renaming is all that is known.
        let gone = root.join("kb/gone");
        for kind in [
            EventKind::Modify(ModifyKind::Name(RenameMode::From)),
            EventKind::Remove(RemoveKind::Folder),
            EventKind::Remove(RemoveKind::Any),
        ] {
            assert_eq!(
                reported(&places, kind, std::slice::from_ref(&gone)),
                vec![FileEvent::FolderChanged(gone.clone())],
                "{kind:?}"
            );
        }
        let removed_file = EventKind::Remove(RemoveKind::File);
        assert_eq!(reported(&places, removed_file, &[gone]), []);
    }

    #[test]
    fn ignored_folders_git_folders_and_staged_files_are_not_reported() {
        use notify::event::{CreateKind, RenameMode};

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
        for folder in ["journals/ignored", "kb/.git/refs"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("kb/.git/refs/InGit.md"), "- git\n").unwrap();
        let mount = WorkspaceMount {
            alias: "kb".to_string(),
            path: root.join("kb"),
        };
        let places = PagePlaces::new(root, &[mount], &PersistenceConfig::default());
        let created = EventKind::Create(CreateKind::Folder);
        let renamed_from = EventKind::Modify(ModifyKind::Name(RenameMode::From));
        let removed = EventKind::Remove(RemoveKind::Folder);

        let ignored = root.join("journals/ignored");
        assert_eq!(
            reported(&places, created, std::slice::from_ref(&ignored)),
            []
        );
        // What it held before it was ignored is still removed with it.
        for kind in [renamed_from, removed] {
            let gone = root.join("journals/gone/ignored");
            assert_eq!(
                reported(&places, kind, std::slice::from_ref(&gone)),
                vec![FileEvent::FolderChanged(gone.clone())],
                "{kind:?}"
            );
        }

        for path in ["kb/.git", "kb/.git/refs", "kb/.git/refs/InGit.md"] {
            for kind in [created, renamed_from, removed] {
                assert_eq!(
                    reported(&places, kind, &[root.join(path)]),
                    [],
                    "{kind:?} {path}"
                );
            }
        }
        // The staged file of an atomic save is renamed onto the page.
        for folder in ["kb", "journals"] {
            let staged = root.join(folder).join(".sinota-save-Page-0123.tmp");
            for kind in [renamed_from, removed] {
                assert_eq!(
                    reported(&places, kind, std::slice::from_ref(&staged)),
                    [],
                    "{kind:?} {folder}"
                );
            }
        }
    }

    #[test]
    fn a_changed_gitignore_is_reported_and_former_rules_still_count() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("kb")).unwrap();
        let mount = WorkspaceMount {
            alias: "kb".to_string(),
            path: root.join("kb"),
        };
        for folder in [root.to_path_buf(), root.join("kb/")] {
            let page = |name: &str| match folder == root {
                true => folder.join("pages").join(name),
                false => folder.join(name),
            };
            let ignore_file = folder.join(".gitignore");
            std::fs::write(&ignore_file, "Old.md\nBoth.md\n").unwrap();
            let config = PersistenceConfig::default();
            let mut places = PagePlaces::new(root, std::slice::from_ref(&mount), &config);
            let mut report = |kind, path: &Path| {
                let event = Event {
                    kind,
                    paths: vec![path.to_path_buf()],
                    attrs: Default::default(),
                };
                reported_by(&mut places, event)
            };
            let written = EventKind::Modify(ModifyKind::Any);
            assert_eq!(report(written, &ignore_file), []);
            assert_eq!(report(written, &page("Old.md")), []);

            std::fs::write(&ignore_file, "Both.md\nNew.md\n").unwrap();
            let changed = [FileEvent::IgnoreRulesChanged(folder.components().collect())];
            assert_eq!(report(written, &ignore_file), changed);
            assert_eq!(report(written, &ignore_file), []);
            // A page may have been loaded from "New.md" before.
            for name in ["Old.md", "New.md"] {
                assert_eq!(report(written, &page(name)).len(), 1, "{name}");
            }
            assert_eq!(report(written, &page("Both.md")), []);

            std::fs::remove_file(&ignore_file).unwrap();
            let removed = EventKind::Remove(RemoveKind::File);
            assert_eq!(report(removed, &ignore_file), changed);
            assert_eq!(report(written, &page("Both.md")).len(), 1);
        }
    }

    #[test]
    fn a_gitignore_of_another_folder_or_without_effect_is_not_reported() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        for (folder, respect_gitignore) in [("pages", true), ("", false)] {
            let config = PersistenceConfig {
                respect_gitignore,
                ..Default::default()
            };
            let places = PagePlaces::new(root, &[], &config);
            let ignore_file = root.join(folder).join(".gitignore");
            std::fs::write(&ignore_file, "*.md\n").unwrap();
            let written = EventKind::Modify(ModifyKind::Any);
            assert_eq!(reported(&places, written, &[ignore_file]), [], "{folder}");
        }
    }

    #[test]
    fn test_try_recv_empty() {
        // Create a temporary directory for testing
        let _tmp_guard = tempfile::TempDir::new().unwrap();
        let temp_dir = _tmp_guard.path().to_path_buf();
        std::fs::create_dir_all(&temp_dir).unwrap();

        std::fs::create_dir_all(temp_dir.join("pages")).unwrap();
        std::fs::create_dir_all(temp_dir.join("journals")).unwrap();

        let watcher = FileWatcher::new(FileWatcherConfig {
            workspace_dir: &temp_dir,
            mounts: &[],
            persistence: &PersistenceConfig::default(),
            config_path: None,
            debounce_ms: 100,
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
        FileWatcher::new(FileWatcherConfig {
            workspace_dir: workspace,
            mounts: &[],
            persistence: &PersistenceConfig::default(),
            config_path: None,
            debounce_ms: 10,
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
        let result = FileWatcher::new(FileWatcherConfig {
            workspace_dir: &workspace,
            mounts: &[],
            persistence: &PersistenceConfig::default(),
            config_path: None,
            debounce_ms: 100,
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
    fn test_page_key_of_file_empty_filename() {
        // Empty filename should return None
        assert_eq!(page_key_of_file(&pages_dir().join(".md")), None);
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
        let created_path = pages_dir().join("Created Page.md");

        assert_eq!(
            reported(
                &places_with_mount(),
                EventKind::Create(notify::event::CreateKind::File),
                std::slice::from_ref(&created_path),
            ),
            vec![FileEvent::Modified(
                "created page".to_string(),
                created_path
            )]
        );
    }

    #[test]
    fn test_page_key_of_file_decodes_the_file_name_like_loading() {
        for (path, key) in [
            (pages_dir().join("Work%2FAlpha.md"), "work/alpha"),
            (pages_dir().join("Work%2fAlpha.md"), "work/alpha"),
            (pages_dir().join("100%25 Done.md"), "100% done"),
            (pages_dir().join("Work%252FAlpha.md"), "work%2falpha"),
            (pages_dir().join("Notes.md.md"), "notes.md"),
            (journals_dir().join("2026_01_26.md"), "2026_01_26"),
            (mount_dir().join("sub/Work%2FAlpha.md"), "work/alpha"),
        ] {
            assert_eq!(
                page_key_of_file(&path).as_deref(),
                Some(key),
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn test_handle_event_reports_decoded_keys_for_every_event_kind() {
        use notify::event::{CreateKind, RenameMode};

        let places = places_with_mount();
        let alpha = pages_dir().join("Work%2FAlpha.md");
        let beta = mount_dir().join("Work%2FBeta.md");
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
                // `beta` is gone, so it may have been a folder.
                vec![
                    modified_alpha,
                    FileEvent::FolderChanged(beta.clone()),
                    modified_beta,
                ],
            ),
            (
                EventKind::Remove(RemoveKind::File),
                vec![alpha.clone()],
                vec![FileEvent::Deleted("work/alpha".to_string())],
            ),
        ] {
            assert_eq!(reported(&places, kind, &paths), expected, "{kind:?}");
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
