//! Another folder at the path of a watched root, as after a drive was connected
//! again. As an unmount does, removing a folder ends its watches.

use std::fs;

use super::*;

/// How long an expected event may take.
const PATIENCE: Duration = Duration::from_secs(20);

/// A workspace with the mounts `kb` and `other` and a configuration directory.
struct Folders {
    _temp: tempfile::TempDir,
    workspace: PathBuf,
    mount: PathBuf,
    other: PathBuf,
    config_path: PathBuf,
    mounts: Vec<WorkspaceMount>,
}

impl Folders {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let folders = Folders {
            _temp: temp,
            workspace: root.join("ws"),
            mount: root.join("kb"),
            other: root.join("other"),
            config_path: root.join("config/config.toml"),
            mounts: ["kb", "other"]
                .map(|alias| WorkspaceMount {
                    alias: alias.to_string(),
                    path: root.join(alias),
                })
                .into(),
        };
        for folder in ["ws/pages", "ws/journals", "kb/sub", "other", "config"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(folders.mount.join("sub/Old.md"), "- old\n").unwrap();
        folders
    }

    fn config(&self) -> FileWatcherConfig<'_> {
        static PERSISTENCE: std::sync::LazyLock<PersistenceConfig> =
            std::sync::LazyLock::new(PersistenceConfig::default);
        FileWatcherConfig {
            workspace_dir: &self.workspace,
            mounts: &self.mounts,
            persistence: &PERSISTENCE,
            config_path: Some(&self.config_path),
            debounce_ms: 10,
        }
    }

    /// A watcher whose checks the test makes itself.
    fn watched(&self) -> (WatchedRoots, Receiver<FileEvent>) {
        let config = self.config();
        let (sender, receiver) = channel();
        let watched = create_watcher_with_debouncing(WatcherDebounceConfig {
            places: PagePlaces::new(config.workspace_dir, config.mounts, config.persistence),
            workspace_dir: self.workspace.clone(),
            mounts: self.mounts.clone(),
            config_path: Some(self.config_path.clone()),
            sender,
            debounce_ms: config.debounce_ms,
        })
        .unwrap();
        (watched, receiver)
    }
}

/// Take events until `expected` arrives.
fn expect(receiver: &Receiver<FileEvent>, expected: &FileEvent) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok(event) if event == *expected => return,
            Ok(_) => {}
            Err(error) => panic!("{expected:?} did not arrive: {error}"),
        }
    }
}

fn modified(path: &Path) -> FileEvent {
    FileEvent::Modified(page_key_of_file(path).unwrap(), path.to_path_buf())
}

/// Write the file and wait until that is reported.
fn assert_reports(receiver: &Receiver<FileEvent>, path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    expect(receiver, &modified(path));
}

fn assert_all_report(folders: &Folders, receiver: &Receiver<FileEvent>, name: &str) {
    for folder in [
        folders.workspace.join("pages"),
        folders.mount.clone(),
        folders.other.clone(),
    ] {
        assert_reports(receiver, &folder.join(name), "- text\n");
    }
    fs::write(&folders.config_path, format!("# {name}\n")).unwrap();
    expect(receiver, &FileEvent::ConfigChanged);
}

#[test]
fn a_folder_which_took_the_place_of_a_root_is_watched_and_reported() {
    for of_workspace in [false, true] {
        let folders = Folders::new();
        let (mut watched, receiver) = folders.watched();
        let (root, pages) = if of_workspace {
            (&folders.workspace, folders.workspace.join("pages"))
        } else {
            (&folders.mount, folders.mount.clone())
        };

        fs::remove_dir_all(root).unwrap();
        assert_eq!(watched.check(), 0, "nothing to watch while it is gone");
        fs::create_dir_all(&pages).unwrap();
        fs::create_dir_all(pages.join("sub")).unwrap();
        // Written before it is watched again: only the folder is reported.
        fs::write(pages.join("Meanwhile.md"), "- meanwhile\n").unwrap();
        // Takes what the removal has reported.
        fs::write(&folders.config_path, "# removed\n").unwrap();
        expect(&receiver, &FileEvent::ConfigChanged);

        assert_eq!(watched.check(), 1);
        expect(&receiver, &FileEvent::FolderChanged(root.clone()));
        assert_reports(&receiver, &pages.join("Meanwhile.md"), "- changed\n");
        assert_reports(&receiver, &pages.join("New.md"), "- new\n");
        if !of_workspace {
            assert_reports(&receiver, &pages.join("sub/Deep.md"), "- deep\n");
        }
        assert_all_report(&folders, &receiver, "Later.md");
        assert_eq!(watched.check(), 0);
    }
}

/// Without a check while the folder was missing, only device and inode tell.
#[cfg(unix)]
#[test]
fn another_folder_at_the_path_of_a_root_is_told_by_its_inode() {
    let folders = Folders::new();
    let (mut watched, receiver) = folders.watched();
    let away = folders.mount.with_extension("away");
    fs::rename(&folders.mount, &away).unwrap();
    fs::create_dir(&folders.mount).unwrap();

    assert_eq!(watched.check(), 1);

    expect(&receiver, &FileEvent::FolderChanged(folders.mount.clone()));
    // The folder moved away is no longer watched under the path of the root.
    fs::write(away.join("Away.md"), "- away\n").unwrap();
    let path = folders.mount.join("Here.md");
    fs::write(&path, "- here\n").unwrap();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = receiver.recv_timeout(left).unwrap();
        assert_ne!(event, modified(&folders.mount.join("Away.md")));
        if event == modified(&path) {
            break;
        }
    }
}

#[test]
fn nothing_is_watched_or_reported_if_nothing_changes() {
    let folders = Folders::new();
    let (mut watched, receiver) = folders.watched();

    assert_eq!(watched.check(), 0);
    assert_eq!(watched.check(), 0);

    // The first event is that of the first change.
    let path = folders.mount.join("First.md");
    fs::write(&path, "- first\n").unwrap();
    assert_eq!(receiver.recv_timeout(PATIENCE).unwrap(), modified(&path));
}

/// `mv ws ws.old`, a new `ws`, `rm -rf ws.old`, with a mount and the
/// configuration directory inside the workspace and a link to another mount.
#[test]
fn deleting_the_renamed_former_folder_leaves_the_new_watches() {
    let mut folders = Folders::new();
    folders.config_path = folders.workspace.join("settings/config.toml");
    let inner = folders.workspace.join("inner");
    folders.mounts[1].path = inner.clone();
    folders.other = inner.clone();
    let make = || {
        for folder in ["pages", "journals", "inner", "settings", "gone"] {
            fs::create_dir_all(folders.workspace.join(folder)).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&folders.mount, folders.workspace.join("linked")).unwrap();
    };
    make();
    let (mut watched, receiver) = folders.watched();
    // A deleted subfolder leaves a stale entry in `notify`.
    fs::remove_dir(folders.workspace.join("gone")).unwrap();
    fs::write(&folders.config_path, "# removed\n").unwrap();
    expect(&receiver, &FileEvent::ConfigChanged);

    let former = folders.workspace.with_extension("old");
    fs::rename(&folders.workspace, &former).unwrap();
    assert_eq!(watched.check(), 0);
    make();
    // The workspace and the mount inside it.
    assert_eq!(watched.check(), 2);
    fs::remove_dir_all(&former).unwrap();

    assert_all_report(&folders, &receiver, "Later.md");
    assert_reports(&receiver, &folders.mount.join("Kb.md"), "- kb\n");
}

/// All events until none has arrived for a while.
fn until_quiet(receiver: &Receiver<FileEvent>) -> Vec<FileEvent> {
    std::iter::from_fn(|| receiver.recv_timeout(Duration::from_secs(1)).ok()).collect()
}

#[test]
fn folders_in_each_other_report_a_change_once() {
    let mut folders = Folders::new();
    let inner = folders.workspace.join("inner");
    folders.mounts[1].path = inner.clone();
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("Gone.md"), "- gone\n").unwrap();
    let watcher = {
        let config = FileWatcherConfig {
            // Long enough to join what the two watchers report.
            debounce_ms: 200,
            ..folders.config()
        };
        let (sender, receiver) = channel();
        let watched = create_watcher_with_debouncing(WatcherDebounceConfig {
            places: PagePlaces::new(config.workspace_dir, config.mounts, config.persistence),
            workspace_dir: folders.workspace.clone(),
            mounts: folders.mounts.clone(),
            config_path: Some(folders.config_path.clone()),
            sender,
            debounce_ms: config.debounce_ms,
        })
        .unwrap();
        (watched, receiver)
    };
    let (_watched, receiver) = watcher;

    fs::remove_file(inner.join("Gone.md")).unwrap();
    let deleted = FileEvent::Deleted("gone".to_string());
    assert_eq!(until_quiet(&receiver), [deleted]);

    fs::write(inner.join(".gitignore"), "Ignored.md\n").unwrap();
    let changed = FileEvent::IgnoreRulesChanged(inner.clone());
    assert_eq!(until_quiet(&receiver), [changed]);
}

/// The permission to read a folder, taken away until this is dropped.
#[cfg(unix)]
struct Unreadable(PathBuf);

#[cfg(unix)]
impl Unreadable {
    fn set(folder: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// `None` if the folder can be read all the same, as by root.
    fn new(folder: PathBuf) -> Option<Self> {
        Self::set(&folder, 0o000);
        let guard = Self(folder);
        fs::read_dir(&guard.0).is_err().then_some(guard)
    }
}

#[cfg(unix)]
impl Drop for Unreadable {
    fn drop(&mut self) {
        Self::set(&self.0, 0o700);
    }
}

#[cfg(unix)]
#[test]
fn a_root_which_cannot_be_watched_does_not_affect_the_others() {
    let folders = Folders::new();
    for folder in ["first", "second"] {
        fs::create_dir(folders.other.join(folder)).unwrap();
    }
    let (mut watched, receiver) = folders.watched();
    let locked = folders.other.join("locked");
    fs::create_dir(&locked).unwrap();
    let Some(_locked) = Unreadable::new(locked) else {
        return;
    };
    let replace = |name: &str| {
        fs::rename(&folders.mount, folders.mount.with_extension(name)).unwrap();
        fs::create_dir(&folders.mount).unwrap();
    };
    let assert_others_report = |name: &str| {
        for folder in ["", "first", "second"] {
            assert_reports(
                &receiver,
                &folders.other.join(folder).join(name),
                "- text\n",
            );
        }
        assert_reports(&receiver, &folders.mount.join(name), "- text\n");
    };

    replace("first");
    assert_eq!(watched.check(), 1);
    assert_eq!(watched.check(), 0);
    assert_others_report("One.md");

    // Now the replaced root cannot be watched: only that one fails.
    replace("second");
    fs::create_dir(folders.mount.join("locked")).unwrap();
    let in_mount = Unreadable::new(folders.mount.join("locked")).unwrap();
    for _ in 0..2 {
        assert_eq!(watched.check(), 0);
    }
    assert_reports(&receiver, &folders.other.join("first/Two.md"), "- two\n");
    assert_reports(
        &receiver,
        &folders.workspace.join("pages/Two.md"),
        "- two\n",
    );

    drop(in_mount);
    assert_eq!(watched.check(), 1);
    assert_others_report("Three.md");
}

/// A stand-in for a thread which hangs in the file system.
#[test]
fn a_hanging_thread_is_left_behind_and_reports_nothing() {
    for shut_down in [false, true] {
        let (events, receiver) = channel();
        let (shutdown_sender, _shutdown_receiver) = channel();
        let (ended_sender, ended_receiver) = channel::<()>();
        let (release, hang) = channel::<()>();
        let (sent, result) = channel();
        let thread_handle = thread::spawn(move || {
            let _ended = ended_sender;
            let _ = hang.recv();
            let _ = sent.send(events.send(FileEvent::ConfigChanged).is_err());
        });
        let watcher = FileWatcher {
            receiver,
            thread_handle: Some(thread_handle),
            shutdown_sender: Some(shutdown_sender),
            ended_receiver,
            workspace_dir: PathBuf::new(),
        };

        let began = Instant::now();
        if shut_down {
            watcher.shutdown();
        } else {
            drop(watcher);
        }

        assert!(began.elapsed() < PATIENCE);
        release.send(()).unwrap();
        assert!(result.recv_timeout(PATIENCE).unwrap(), "still received");
    }
}

#[test]
fn the_thread_of_the_watcher_checks_the_roots() {
    let folders = Folders::new();
    let watcher =
        FileWatcher::with_check_interval(folders.config(), Duration::from_millis(20)).unwrap();
    // Wait until the watcher is set up.
    let probe = folders.other.join("Probe.md");
    let deadline = Instant::now() + PATIENCE;
    let mut content = String::new();
    while watcher
        .receiver
        .recv_timeout(Duration::from_millis(100))
        .is_err()
    {
        assert!(Instant::now() < deadline, "the watcher did not start");
        content.push_str("- probe\n");
        fs::write(&probe, &content).unwrap();
    }

    let away = folders.mount.with_extension("away");
    fs::rename(&folders.mount, &away).unwrap();
    // Windows tells only by the folder having been missing at a check.
    if cfg!(windows) {
        thread::sleep(Duration::from_millis(500));
    }
    fs::create_dir(&folders.mount).unwrap();

    // Written again until the new folder is watched.
    let path = folders.mount.join("New.md");
    let expected = modified(&path);
    let deadline = Instant::now() + PATIENCE;
    let mut content = String::new();
    loop {
        assert!(Instant::now() < deadline, "{expected:?} did not arrive");
        content.push_str("- new\n");
        fs::write(&path, &content).unwrap();
        let wait = Duration::from_millis(100);
        if std::iter::from_fn(|| watcher.receiver.recv_timeout(wait).ok())
            .any(|event| event == expected)
        {
            break;
        }
    }
    watcher.shutdown();
}

#[test]
fn shutdown_and_drop_do_not_wait_for_the_next_check() {
    let folders = Folders::new();
    let hour = Duration::from_secs(3600);
    let start = || FileWatcher::with_check_interval(folders.config(), hour).unwrap();
    let began = Instant::now();

    start().shutdown();
    let mut dropped = start();
    let handle = dropped.thread_handle.take().unwrap();
    drop(dropped);
    handle.join().unwrap();

    assert!(began.elapsed() < PATIENCE);
}
