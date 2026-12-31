//! Watcher events for files with encoded names reach the page loaded from that
//! file (`spec/96-file-reload.md` §3.1). The events come from the watcher's own
//! path conversion.

use std::time::{Duration, Instant};

use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::{Event, EventKind};

use crate::app::runtime::save_pipeline::{maybe_schedule_autosave, process_autosave_pipeline};
use crate::core::file_watcher::{FileWatcher, FileWatcherConfig, events_for_tests};
use crate::core::mounts::load_workspace_mounts;

use super::*;

#[path = "copied_file_ids_tests.rs"]
mod copied_file_ids_tests;

#[path = "external_rename_tests.rs"]
mod external_rename_tests;

#[path = "external_takeover_tests.rs"]
mod external_takeover_tests;

#[path = "external_takeover_wait_tests.rs"]
mod external_takeover_wait_tests;

#[path = "reloaded_history_tests.rs"]
mod reloaded_history_tests;

#[path = "unloadable_conflict_tests.rs"]
mod unloadable_conflict_tests;

#[path = "changed_gitignore_tests.rs"]
mod changed_gitignore_tests;

#[path = "file_place_tests.rs"]
mod file_place_tests;

#[cfg(unix)]
#[path = "unreadable_file_tests.rs"]
mod unreadable_file_tests;

#[path = "equal_size_time_tests.rs"]
mod equal_size_time_tests;

const CHANGED: EventKind = EventKind::Modify(ModifyKind::Any);
const CREATED: EventKind = EventKind::Create(CreateKind::File);
const REMOVED: EventKind = EventKind::Remove(RemoveKind::File);
const RENAMED: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::Both));

/// Process what the watcher reports for an event on `paths`.
fn report(session: &mut Session, kind: EventKind, paths: &[&str]) {
    let event = Event {
        kind,
        paths: paths.iter().map(|path| session.root.join(path)).collect(),
        attrs: Default::default(),
    };
    let mounts = load_workspace_mounts(&session.root).unwrap();
    let events = events_for_tests(&session.root, &mounts, event);
    session.runtime_state.pending_file_events.extend(events);
    session.ticks();
}

fn keys(session: &Session) -> Vec<String> {
    let mut keys: Vec<String> = session
        .executor
        .document
        .pages()
        .map(|page| page.key.as_str().to_string())
        .collect();
    keys.sort();
    keys
}

fn text_of(session: &Session, key: &str) -> Option<String> {
    let page = session
        .executor
        .document
        .get_page(&PageKey::from_name(key))?;
    let block = session.executor.document.get_block(&page.root_blocks[0]);
    Some(block.unwrap().text_content())
}

#[test]
fn outside_change_reloads_the_page_of_the_file() {
    for (path, key) in [
        ("pages/Work%2FAlpha.md", "work/alpha"),
        ("pages/Work%2fAlpha.md", "work/alpha"),
        ("kb/Work%2FAlpha.md", "work/alpha"),
        ("pages/100%25 Done.md", "100% done"),
    ] {
        let mut session = Session::new(path, key);
        let before = keys(&session);
        std::fs::write(session.root.join(path), "- other\n").unwrap();

        report(&mut session, CHANGED, &[path]);

        assert_eq!(keys(&session), before, "{path}");
        assert_eq!(session.page_text(), "other", "{path}");
    }
}

#[test]
fn new_file_is_imported_under_its_decoded_name() {
    for path in ["pages/Work%2FNew.md", "kb/Work%2FNew.md"] {
        let mut session = Session::new("pages/Foo.md", "Foo");
        let mut expected = keys(&session);
        expected.push("work/new".to_string());
        expected.sort();
        std::fs::write(session.root.join(path), "- new\n").unwrap();

        report(&mut session, CREATED, &[path]);

        assert_eq!(keys(&session), expected, "{path}");
        let key = PageKey::from_name("work/new");
        let page = session.executor.document.get_page(&key).unwrap();
        assert_eq!(page.display_name, "Work/New", "{path}");
    }
}

#[test]
fn deleted_file_removes_the_page_and_keeps_unsaved_text() {
    let path = "pages/Work%2FAlpha.md";
    for dirty in [false, true] {
        let mut session = Session::new(path, "work/alpha");
        if dirty {
            session.edit();
        }
        std::fs::remove_file(session.root.join(path)).unwrap();

        report(&mut session, REMOVED, &[path]);

        assert_eq!(text_of(&session, "work/alpha"), None, "dirty: {dirty}");
        assert_eq!(
            session.conflict_copy("pages").as_deref(),
            dirty.then_some("- edited text\n"),
            "dirty: {dirty}"
        );
    }
}

#[test]
fn renamed_file_is_loaded_under_its_decoded_name() {
    let (from, to) = ("pages/Work%2FAlpha.md", "pages/Work%2FBeta.md");
    let mut session = Session::new(from, "work/alpha");
    std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();

    report(&mut session, RENAMED, &[from, to]);

    assert_eq!(text_of(&session, "work/beta").as_deref(), Some("text"));
    assert_eq!(text_of(&session, "work/alpha"), None);
    let keys = keys(&session);
    assert!(keys.iter().all(|key| !key.contains('%')), "{keys:?}");
}

#[test]
fn page_with_an_encoded_name_moved_into_a_mount_is_saved_there() {
    let (from, to) = ("pages/Work%2FAlpha.md", "kb/Work%2FAlpha.md");
    for dirty in [false, true] {
        let mut session = Session::new(from, "work/alpha");
        let before = keys(&session);
        if dirty {
            session.edit();
        }
        std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();

        report(&mut session, RENAMED, &[from, to]);
        if !dirty {
            session.edit();
        }
        session.save();

        assert_eq!(keys(&session), before, "dirty: {dirty}");
        assert_eq!(session.page_files(), [to], "dirty: {dirty}");
        assert_eq!(session.file(to), "- edited text\n", "dirty: {dirty}");
    }
}

#[test]
fn event_for_an_own_save_changes_nothing() {
    for path in ["pages/Work%2FAlpha.md", "kb/Work%2FAlpha.md"] {
        let mut session = Session::new(path, "work/alpha");
        let before = keys(&session);
        session.edit();
        session.save();

        report(&mut session, RENAMED, &[path]);

        assert_eq!(keys(&session), before, "{path}");
        assert_eq!(session.page_text(), "edited text", "{path}");
        assert_eq!(session.file(path), "- edited text\n", "{path}");
    }
}

#[test]
fn literal_percent_name_and_hierarchical_name_keep_their_own_events() {
    let slash = "pages/Work%2FAlpha.md";
    let literal = "pages/Work%252FAlpha.md";
    let files = [(slash, "- slash\n"), (literal, "- literal\n")];
    let mut session = Session::with_files(&files, "work/alpha");
    let before = keys(&session);

    for (path, key, other) in [
        (slash, "work/alpha", "work%2falpha"),
        (literal, "work%2falpha", "work/alpha"),
    ] {
        let other_text = text_of(&session, other);
        std::fs::write(session.root.join(path), "- changed\n").unwrap();
        report(&mut session, CHANGED, &[path]);

        assert_eq!(keys(&session), before, "{path}");
        assert_eq!(text_of(&session, key).as_deref(), Some("changed"), "{path}");
        assert_eq!(text_of(&session, other), other_text, "{path}");
    }

    std::fs::remove_file(session.root.join(literal)).unwrap();
    report(&mut session, REMOVED, &[literal]);

    assert_eq!(text_of(&session, "work%2falpha"), None);
    assert_eq!(text_of(&session, "work/alpha").as_deref(), Some("changed"));
}

/// Watch the workspace and wait until the watcher reports changes.
fn watch(session: &mut Session) {
    let root = session.root.clone();
    let watcher = FileWatcher::new(FileWatcherConfig {
        workspace_dir: &root,
        mounts: &load_workspace_mounts(&root).unwrap(),
        persistence: &session.config.persistence,
        config_path: None,
        debounce_ms: 20,
    })
    .unwrap();
    // The watcher starts in the background.
    let probe = root.join("pages/Probe.md");
    let deadline = Instant::now() + Duration::from_secs(10);
    while watcher.try_recv().is_none() {
        assert!(Instant::now() < deadline, "the watcher reports nothing");
        std::fs::write(&probe, "- probe\n").unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::remove_file(&probe).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    while watcher.try_recv().is_some() {}
    session.runtime_state.file_watcher = Some(watcher);
}

/// The real watcher reports an autosave while the page is open.
#[test]
fn watched_autosave_creates_no_second_page() {
    for path in ["pages/Work%2FAlpha.md", "kb/Work%2FAlpha.md"] {
        let mut session = Session::new(path, "work/alpha");
        let before = keys(&session);
        watch(&mut session);
        session.edit();
        let config = AppConfig::default();
        maybe_schedule_autosave(
            &config,
            &session.root,
            &mut session.executor,
            &mut session.runtime_state,
        );

        let mut events_processed = false;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            process_autosave_pipeline(
                &config,
                &mut session.executor,
                &mut session.runtime_state,
                None,
            );
            events_processed |= process_background_tick(
                &mut session.config,
                &session.root,
                &mut session.executor,
                &mut session.runtime_state,
                &session.link_index,
                None,
            )
            .file_events_processed;
            std::thread::sleep(Duration::from_millis(10));
        }

        assert!(events_processed, "{path}: the save was not reported");
        assert_eq!(keys(&session), before, "{path}");
        assert_eq!(session.page_text(), "edited text", "{path}");
        assert_eq!(session.file(path), "- edited text\n", "{path}");
        let page = session.executor.document.get_page(&session.key).unwrap();
        assert!(!page.dirty, "{path}");
    }
}
