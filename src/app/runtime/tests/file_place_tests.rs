//! While Sinota runs, the same files are pages as on startup, also when whole
//! folders change (`spec/95-persistence.md` §2.1, `spec/96-file-reload.md`
//! §4.2).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use notify::EventKind;
use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};

use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::core::reload::ReloadError;

use super::external_rename_tests::{drain, named_pages, queue, rename, tick};
use super::*;

const MOVED_FROM: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::From));
const MOVED_TO: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::To));
const REMOVED_FOLDER: EventKind = EventKind::Remove(RemoveKind::Folder);
const CREATED_FOLDER: EventKind = EventKind::Create(CreateKind::Folder);

fn write(session: &Session, path: &str, content: &str) {
    let path = session.root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// What inotify reports for a renaming inside the watched tree.
fn report_rename(session: &mut Session, from: &str, to: &str) {
    queue(session, MOVED_FROM, &[from]);
    queue(session, MOVED_TO, &[to]);
    queue(session, RENAMED, &[from, to]);
    drain(session);
}

fn assert_no_warning(session: &Session) {
    assert_eq!(session.executor.status_alert().map(|a| &a.message), None);
}

fn first_block(session: &Session) -> BlockId {
    let page = session.executor.document.get_page(&session.key).unwrap();
    page.root_blocks[0]
}

/// Type "edited " before the text of the first block, so that Undo can take it
/// back.
fn type_text(session: &mut Session) {
    let block = first_block(session);
    session.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    let text = "edited ".to_string();
    assert!(
        session
            .executor
            .execute(Command::InsertText { text })
            .success
    );
}

fn assert_undo_restores_text(session: &mut Session) {
    assert!(session.executor.execute(Command::Undo).success);
    assert_eq!(session.page_text(), "text");
}

/// The workspace of a test with a second mount; neither mount becomes empty.
const TWO_MOUNTS: [(&str, &str); 3] = [
    (
        ".sinota/mounts.toml",
        "[mounts.kb]\npath = \"kb\"\n\n[mounts.ext]\npath = \"ext\"\n",
    ),
    ("kb/Keep.md", "- keep\n"),
    ("ext/Other.md", "- other\n"),
];

/// A dirty page of a mount is moved to another place; `ticks` pass between the
/// two events, which inotify otherwise follows with one for both paths.
fn move_to_another_root(from: &str, to: &str, file: &str, ticks: usize) {
    let case = format!("{from} -> {to}, {ticks} ticks apart");
    let old = format!("{from}{file}");
    let new = format!("{to}{file}");
    let mut files = TWO_MOUNTS.to_vec();
    files.push((&old, "- text\n"));
    let name = if file.is_empty() {
        from
    } else {
        file.trim_start_matches('/')
    };
    let stem = Path::new(name).file_stem().unwrap().to_string_lossy();
    let mut session = Session::with_files(&files, &stem.to_lowercase());
    let before = named_pages(&session);
    let block = first_block(&session);
    type_text(&mut session);
    rename(&session, from, to);

    if ticks == 0 {
        report_rename(&mut session, from, to);
    } else {
        queue(&mut session, MOVED_FROM, &[from]);
        for _ in 0..ticks {
            tick(&mut session);
        }
        queue(&mut session, MOVED_TO, &[to]);
        drain(&mut session);
    }

    assert_eq!(named_pages(&session), before, "{case}");
    assert_eq!(first_block(&session), block, "{case}");
    assert_eq!(session.page_text(), "edited text", "{case}");
    assert_no_warning(&session);
    assert_undo_restores_text(&mut session);
    assert!(session.executor.execute(Command::Redo).success, "{case}");
    session.save();
    assert_no_warning(&session);
    assert_eq!(session.file(&new), "- edited text\n", "{case}");
    assert!(!session.root.join(&old).exists(), "{case}");
}

#[test]
fn a_folder_moved_to_another_root_keeps_its_pages() {
    for (from, to, file) in [
        ("kb/old", "ext/new", "/Foo.md"),
        ("kb/old", "journals/old", "/2025_12_20.md"),
        ("kb/old", "kb/new", "/Foo.md"),
    ] {
        // Also after the deletion of the old place has been looked at once.
        for ticks in [0, 1, 2] {
            move_to_another_root(from, to, file, ticks);
        }
    }
}

#[test]
fn a_file_moved_to_another_root_keeps_its_page() {
    for (from, to) in [
        ("kb/Foo.md", "ext/Foo.md"),
        ("kb/2025_12_20.md", "journals/2025_12_20.md"),
        ("kb/Foo.md", "pages/Foo.md"),
    ] {
        move_to_another_root(from, to, "", 0);
    }
}

#[test]
fn a_save_before_the_event_of_a_deleted_folder_does_not_create_it_again() {
    let mut session = Session::with_files(
        &[("kb/sub/Foo.md", "- text\n"), ("kb/Keep.md", "- keep\n")],
        "foo",
    );
    session.edit();
    std::fs::remove_dir_all(session.root.join("kb/sub")).unwrap();

    let config = AppConfig::default();
    maybe_schedule_autosave(
        &config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
    );
    flush_autosave_pipeline(
        &config,
        &mut session.executor,
        &mut session.runtime_state,
        None,
    );
    assert!(!session.root.join("kb/sub").exists());
    drain(&mut session);

    assert_eq!(text_of(&session, "foo"), None);
    assert_eq!(
        session.conflict_copy("kb").as_deref(),
        Some("- edited text\n")
    );
    assert!(!session.root.join("kb/sub").exists());
}

#[test]
fn a_mount_folder_which_vanishes_and_returns_keeps_its_pages() {
    let mut session = Session::new("kb/Foo.md", "foo");
    session.edit();
    let before = named_pages(&session);
    let folder = session.root.join("kb");
    let folder_changed = |session: &mut Session| {
        let event = FileEvent::FolderChanged(folder.clone());
        session.runtime_state.pending_file_events.push_back(event);
        drain(session);
        let config = AppConfig::default();
        maybe_schedule_autosave(
            &config,
            &session.root,
            &mut session.executor,
            &mut session.runtime_state,
        );
        flush_autosave_pipeline(
            &config,
            &mut session.executor,
            &mut session.runtime_state,
            None,
        );
        session.ticks();
        assert_eq!(named_pages(session), before);
        assert_eq!(session.page_text(), "edited text");
    };

    rename(&session, "kb", "away");
    folder_changed(&mut session);

    std::fs::create_dir(&folder).unwrap();
    folder_changed(&mut session);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);

    std::fs::remove_dir(&folder).unwrap();
    rename(&session, "away", "kb");
    folder_changed(&mut session);
    // The saves which failed in between are due again.
    for record in session.runtime_state.save_failures.values_mut() {
        record.retry_at = Instant::now();
    }
    session.ticks();
    if session
        .executor
        .document
        .get_page(&session.key)
        .unwrap()
        .dirty
    {
        session.save();
    }
    assert_eq!(session.file("kb/Foo.md"), "- edited text\n");
}

fn mounted_path(session: &Session) -> PathBuf {
    let page = session.executor.document.get_page(&session.key).unwrap();
    match &page.origin {
        PageOrigin::Mounted { relative_path, .. } => Path::new("kb").join(relative_path),
        _ => page.local_path.clone().unwrap(),
    }
}

/// Report a renaming in case which has been done, and check the page.
fn follow_renaming_in_case(mut session: Session, from: &str, to: &str, new: &str) {
    report_rename(&mut session, from, to);

    assert_eq!(mounted_path(&session), Path::new(new), "{from}");
    assert_no_warning(&session);
    // A late event under the old spelling changes nothing.
    queue(&mut session, CHANGED, &[from]);
    drain(&mut session);
    assert_eq!(mounted_path(&session), Path::new(new), "{from}");
    assert_no_warning(&session);
}

const RENAMINGS_IN_CASE: [(&str, &str, &str, &str); 3] = [
    // What is renamed, to what, and the file of the page before and after.
    ("kb/old", "kb/Old", "kb/old/Foo.md", "kb/Old/Foo.md"),
    ("kb/Foo.md", "kb/foo.md", "kb/Foo.md", "kb/foo.md"),
    (
        "pages/Foo.md",
        "pages/foo.md",
        "pages/Foo.md",
        "pages/foo.md",
    ),
];

#[test]
fn a_renaming_in_case_is_followed() {
    for (from, to, old, new) in RENAMINGS_IN_CASE {
        let session = Session::new(old, "foo");
        // Only where the file system ignores case and names the file as it is
        // spelled on disk, which FAT under Linux does not.
        let found = session.root.join(to).canonicalize();
        if !found.is_ok_and(|found| found.ends_with(from)) {
            return;
        }
        std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();

        follow_renaming_in_case(session, from, to, new);
    }
}

/// The content is the same, so the file is not loaded again.
#[test]
fn a_page_takes_the_name_of_its_moved_file() {
    let day = "2025_12_20";
    for (from, to, key, name) in [
        ("pages/Foo.md", "pages/FOO.md", "foo", "FOO"),
        ("kb/Foo.md", "kb/FOO.md", "foo", "FOO"),
        ("pages/Foo.md", "kb/FOO.md", "foo", "FOO"),
        (
            "kb/2025_12_20.md",
            "journals/2025_12_20.md",
            day,
            "2025-12-20",
        ),
        ("journals/2025_12_20.md", "kb/2025_12_20.md", day, day),
    ] {
        for dirty in [false, true] {
            let mut files = TWO_MOUNTS.to_vec();
            files.push((from, "- text\n"));
            let mut session = Session::with_files(&files, key);
            if dirty {
                type_text(&mut session);
            }
            rename(&session, from, to);
            let block = first_block(&session);
            let inactive = &mut session.runtime_state.reference_pane_render.viewport;
            inactive.set_focus(block);
            inactive.cache_neighborhood(&session.key, vec![block]);
            assert!(inactive.has_cached_neighborhood());

            report_rename(&mut session, from, to);

            let inactive = &session.runtime_state.reference_pane_render.viewport;
            assert!(!inactive.has_cached_neighborhood());
            let page = session.executor.document.get_page(&session.key).unwrap();
            assert_eq!(page.display_name, name, "{from} -> {to}, dirty: {dirty}");
            assert_eq!(page.dirty, dirty);
            let index = session.link_index.borrow();
            assert_eq!(
                index.pages_by_prefix(key),
                [(session.key.clone(), name.to_string())]
            );
            drop(index);
            assert_no_warning(&session);
            if dirty {
                session.save();
                assert_eq!(session.file(to), "- edited text\n");
                assert_undo_restores_text(&mut session);
            }
        }
    }
}

#[test]
fn a_file_changed_to_the_unsaved_text_is_no_conflict() {
    let mut session = Session::new("pages/Foo.md", "foo");
    type_text(&mut session);
    write(&session, "pages/Foo.md", "- edited text\n");

    queue(&mut session, CHANGED, &["pages/Foo.md"]);
    drain(&mut session);

    assert_no_warning(&session);
    assert_eq!(named_pages(&session), ["foo"]);
    session.save();
    assert_eq!(session.file("pages/Foo.md"), "- edited text\n");
    assert_undo_restores_text(&mut session);
}

/// The new file holds what a save of the old one would write, but only loading
/// it brings the new name.
#[test]
fn a_file_written_anew_under_another_spelling_is_loaded() {
    let (from, to) = ("pages/Foo.md", "pages/FOO.md");
    let mut session = Session::new(from, "foo");
    std::fs::remove_file(session.root.join(from)).unwrap();
    write(&session, to, "- text\n");
    let file = std::fs::File::options()
        .write(true)
        .open(session.root.join(to))
        .unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(10);
    file.set_modified(later).unwrap();

    report_rename(&mut session, from, to);

    let page = session.executor.document.get_page(&session.key).unwrap();
    assert_eq!(page.display_name, "FOO");
    assert_no_warning(&session);
}

#[test]
fn the_events_of_an_own_renaming_in_case_change_nothing() {
    let (from, to) = ("pages/Foo.md", "pages/FOO.md");
    let mut session = Session::new(from, "foo");
    type_text(&mut session);
    let command = Command::ConfirmRenamePage {
        new_name: "FOO".to_string(),
    };
    assert!(session.executor.execute(command).success);

    // Unsaved, then saved.
    for dirty_pages in [1, 0] {
        assert_eq!(session.executor.document.dirty_page_count(), dirty_pages);
        report_rename(&mut session, from, to);

        assert_eq!(mounted_path(&session), Path::new(to));
        assert_eq!(session.page_text(), "edited text");
        assert_no_warning(&session);
        let files = std::fs::read_dir(session.root.join("pages")).unwrap();
        let names: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
        assert_eq!(names, ["FOO.md"]);
        session.save();
    }
}

/// A link under the old name stands in for a file system which ignores case.
#[cfg(unix)]
#[test]
fn a_renaming_in_case_is_followed_through_a_link() {
    for (from, to, old, new) in RENAMINGS_IN_CASE {
        let session = Session::new(old, "foo");
        std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();
        std::os::unix::fs::symlink(session.root.join(to), session.root.join(from)).unwrap();

        follow_renaming_in_case(session, from, to, new);
    }
}

/// The wait after a failed reload ends with such a renaming, but only once.
#[cfg(unix)]
#[test]
fn a_renaming_in_case_during_a_retry_backoff_is_followed_through_a_link() {
    for (from, to, old, new) in RENAMINGS_IN_CASE {
        for valid in [true, false] {
            let mut session = Session::new(old, "foo");
            // Several failures, so that the backoff outlasts the test.
            for _ in 0..5 {
                let retry = &mut session.runtime_state.retry_manager;
                retry.record_failure(&session.key, "unreadable".to_string());
            }
            std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();
            std::os::unix::fs::symlink(session.root.join(to), session.root.join(from)).unwrap();
            if !valid {
                std::fs::write(session.root.join(new), [0xffu8, 0xfe]).unwrap();
            }

            report_rename(&mut session, from, to);

            let failures = |session: &Session| {
                let retry = &session.runtime_state.retry_manager;
                retry.retry_count(&session.key)
            };
            assert_eq!(mounted_path(&session), Path::new(new), "{from} {valid}");
            assert_eq!(failures(&session), u32::from(!valid), "{from}");
            for late in [new, old] {
                queue(&mut session, CHANGED, &[late]);
                drain(&mut session);
            }
            assert_eq!(mounted_path(&session), Path::new(new), "{from} {valid}");
            assert_eq!(failures(&session), u32::from(!valid), "{from}");
        }
    }
}

#[test]
fn a_folder_replaced_by_a_file_removes_its_pages() {
    let mut session = Session::with_files(
        &[
            ("kb/sub/Foo.md", "- text\n"),
            ("kb/sub/deep/Bar.md", "- bar\n"),
            ("kb/Keep.md", "- keep\n"),
        ],
        "foo",
    );
    std::fs::remove_dir_all(session.root.join("kb/sub")).unwrap();
    write(&session, "kb/sub", "a file");

    queue(&mut session, CHANGED, &["kb/sub/Foo.md"]);
    drain(&mut session);
    assert!(session.runtime_state.parked_events.is_empty());

    queue(&mut session, REMOVED_FOLDER, &["kb/sub"]);
    drain(&mut session);

    assert_eq!(named_pages(&session), ["keep"]);
    assert!(session.runtime_state.parked_events.is_empty());
    assert!(session.runtime_state.pending_delete_checks.is_empty());
    assert_no_warning(&session);
}

/// The file cannot be locked between the look at it and the reload, so the
/// failure of the reload is handed in.
#[test]
fn a_reload_which_finds_the_file_locked_is_tried_again() {
    let mut session = Session::new("pages/Foo.md", "foo");
    let failure = crate::app::runtime::background_tick::ReloadFailure {
        page_key: &session.key,
        event_file_path: &session.root.join("pages/Foo.md"),
        copies: &[],
        suppress_duplicate_flash: false,
        with_others: false,
    };
    let error = ReloadError::Io(std::io::ErrorKind::PermissionDenied.into());

    crate::app::runtime::background_tick::handle_reload_failure(
        failure,
        &error,
        &mut session.executor,
        &mut session.runtime_state,
    );

    let parked = &session.runtime_state.parked_events;
    assert!(parked.contains_key(&session.key));
    let retries = &session.runtime_state.retry_manager;
    assert_eq!(retries.retry_count(&session.key), 0);
    assert!(session.runtime_state.pending_file_events.is_empty());
}

#[test]
fn a_folder_reported_in_another_case_removes_its_pages() {
    let mut session = Session::with_files(
        &[("kb/sub/Foo.md", "- text\n"), ("kb/Keep.md", "- keep\n")],
        "foo",
    );
    std::fs::remove_dir_all(session.root.join("kb/sub")).unwrap();

    queue(&mut session, REMOVED_FOLDER, &["kb/SUB"]);
    drain(&mut session);

    assert_eq!(text_of(&session, "foo"), None);
}

#[test]
fn changes_in_the_workspace_root_are_applied_like_in_pages() {
    let mut session = Session::new("README.md", "readme");

    write(&session, "README.md", "- other\n");
    queue(&mut session, CHANGED, &["README.md"]);
    drain(&mut session);
    assert_eq!(text_of(&session, "readme").as_deref(), Some("other"));

    write(&session, "New.md", "- new\n");
    queue(&mut session, CREATED, &["New.md"]);
    drain(&mut session);
    assert_eq!(text_of(&session, "new").as_deref(), Some("new"));

    std::fs::remove_file(session.root.join("New.md")).unwrap();
    queue(&mut session, REMOVED, &["New.md"]);
    drain(&mut session);
    assert_eq!(text_of(&session, "new"), None);

    session.edit();
    std::fs::remove_file(session.root.join("README.md")).unwrap();
    queue(&mut session, REMOVED, &["README.md"]);
    drain(&mut session);
    assert_eq!(text_of(&session, "readme"), None);
    assert_eq!(
        session.conflict_copy("pages").as_deref(),
        Some("- edited other\n")
    );
}

#[test]
fn new_files_outside_the_scanned_places_are_not_loaded() {
    for path in ["pages/sub/New.md", "journals/New.md", "kb/assets/New.md"] {
        let mut session = Session::new("pages/Foo.md", "foo");
        let before = named_pages(&session);
        write(&session, path, "- new\n");

        queue(&mut session, CREATED, &[path]);
        drain(&mut session);

        assert_eq!(named_pages(&session), before, "{path}");
        assert_no_warning(&session);
    }
}

#[test]
fn a_page_moved_outside_the_scanned_places_is_removed() {
    for (from, to, key, copies) in [
        ("pages/Foo.md", "pages/sub/Foo.md", "foo", "pages"),
        (
            "journals/2026_01_02.md",
            "journals/notes.md",
            "2026_01_02",
            "pages",
        ),
        ("kb/Foo.md", "kb/assets/Foo.md", "foo", "kb"),
    ] {
        for dirty in [false, true] {
            let case = format!("{from} -> {to}, dirty: {dirty}");
            let mut session = Session::new(from, key);
            if dirty {
                session.edit();
            }
            rename(&session, from, to);

            report_rename(&mut session, from, to);

            assert_eq!(text_of(&session, key), None, "{case}");
            assert_eq!(
                session.conflict_copy(copies).as_deref(),
                dirty.then_some("- edited text\n"),
                "{case}"
            );
        }
    }
}

#[test]
fn a_renamed_folder_keeps_its_pages_which_are_saved_there() {
    for (from, to, files) in [
        ("kb/old", "kb/new", &["Foo.md", "deep/Bar.md"][..]),
        (
            "journals/2025",
            "journals/old",
            &["2025_12_20.md", "2025_12_21.md"],
        ),
    ] {
        for dirty in [false, true] {
            let case = format!("{from} -> {to}, dirty: {dirty}");
            let paths: Vec<String> = files.iter().map(|file| format!("{from}/{file}")).collect();
            let contents: Vec<(&str, &str)> = paths
                .iter()
                .map(|path| (path.as_str(), "- text\n"))
                .collect();
            let key = files[0].trim_end_matches(".md").to_lowercase();
            let mut session = Session::with_files(&contents, &key);
            let before = named_pages(&session);
            let block = first_block(&session);
            if dirty {
                type_text(&mut session);
            }
            rename(&session, from, to);

            report_rename(&mut session, from, to);

            assert_eq!(named_pages(&session), before, "{case}");
            assert_eq!(first_block(&session), block, "{case}");
            assert_no_warning(&session);
            if dirty {
                assert_undo_restores_text(&mut session);
                assert!(session.executor.execute(Command::Redo).success, "{case}");
            } else {
                type_text(&mut session);
            }
            session.save();
            let mut expected: Vec<String> =
                files.iter().map(|file| format!("{to}/{file}")).collect();
            expected.sort();
            assert_eq!(session.page_files(), expected, "{case}");
            assert_eq!(
                session.file(&format!("{to}/{}", files[0])),
                "- edited text\n",
                "{case}"
            );
        }
    }
}

/// More files than one tick processes.
#[test]
fn a_renamed_folder_with_many_pages_keeps_all_of_them() {
    let paths: Vec<String> = (0..20).map(|n| format!("kb/old/P{n}.md")).collect();
    let contents: Vec<(&str, &str)> = paths
        .iter()
        .map(|path| (path.as_str(), "- text\n"))
        .collect();
    let mut session = Session::with_files(&contents, "p0");
    let before = named_pages(&session);
    session.edit();
    rename(&session, "kb/old", "kb/new");

    report_rename(&mut session, "kb/old", "kb/new");

    assert_eq!(named_pages(&session), before);
    assert_no_warning(&session);
    assert_eq!(session.conflict_copy("kb/new"), None);
    session.save();
    assert_eq!(session.file("kb/new/P0.md"), "- edited text\n");
}

#[test]
fn a_folder_moved_out_removes_its_pages_and_one_moved_in_adds_them() {
    for place in ["kb/sub", "journals/2025"] {
        let file = format!("{place}/2025_12_20.md");
        let mut session =
            Session::with_files(&[(&file, "- text\n"), ("kb/Keep.md", "- keep\n")], "keep");
        let with_page = named_pages(&session);

        rename(&session, place, "away");
        queue(&mut session, MOVED_FROM, &[place]);
        drain(&mut session);

        assert_eq!(named_pages(&session), ["keep"], "{place}");

        rename(&session, "away", place);
        queue(&mut session, MOVED_TO, &[place]);
        drain(&mut session);

        assert_eq!(named_pages(&session), with_page, "{place}");
        assert_no_warning(&session);
    }
}

#[test]
fn folder_events_which_change_no_page_show_no_warning() {
    let mut session = Session::with_files(
        &[
            ("journals/2025/2025_12_20.md", "- journal\n"),
            ("pages/Foo.md", "- text\n"),
            ("kb/sub/Bar.md", "- bar\n"),
        ],
        "foo",
    );
    session.edit();
    let before = named_pages(&session);

    for folder in ["journals", "journals/2025", "pages", "kb", "kb/sub"] {
        queue(&mut session, CREATED_FOLDER, &[folder]);
        drain(&mut session);
    }

    assert_eq!(named_pages(&session), before);
    assert_eq!(session.page_text(), "edited text");
    assert_no_warning(&session);
}

#[test]
fn a_dirty_page_of_a_deleted_mount_folder_is_copied_to_the_mount_root() {
    let mut session = Session::with_files(
        &[("kb/sub/Foo.md", "- text\n"), ("kb/Keep.md", "- keep\n")],
        "foo",
    );
    session.edit();
    std::fs::remove_dir_all(session.root.join("kb/sub")).unwrap();

    queue(&mut session, REMOVED_FOLDER, &["kb/sub"]);
    drain(&mut session);

    assert_eq!(text_of(&session, "foo"), None);
    assert_eq!(
        session.conflict_copy("kb").as_deref(),
        Some("- edited text\n")
    );
    assert!(!session.root.join("kb/sub").exists());
}

#[test]
fn the_watcher_reports_a_renamed_folder() {
    let mut session = Session::with_files(&[("kb/old/Foo.md", "- text\n")], "foo");
    watch(&mut session);
    rename(&session, "kb/old", "kb/new");

    let moved = |session: &Session| {
        let page = session.executor.document.get_page(&session.key).unwrap();
        matches!(&page.origin, PageOrigin::Mounted { relative_path, .. }
            if relative_path == std::path::Path::new("new/Foo.md"))
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !moved(&session) {
        assert!(Instant::now() < deadline, "the page is not moved");
        std::thread::sleep(Duration::from_millis(50));
        session.ticks();
    }

    session.edit();
    session.save();
    assert_eq!(session.page_files(), ["kb/new/Foo.md"]);
}
