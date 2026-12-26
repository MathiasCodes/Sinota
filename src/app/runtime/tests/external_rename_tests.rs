//! A page file renamed outside Sinota: the old page is removed and the new one
//! keeps the block IDs and aliases of the file (`spec/96-file-reload.md` §4.2).

use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::save_pipeline::flush_autosave_pipeline;
use crate::core::commands::Command;
use crate::core::document::BlockId;
use crate::core::view_state::ViewTarget;

use super::*;

const MOVED_FROM: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::From));
const MOVED_TO: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::To));

const ID: &str = "11111111-1111-4111-8111-111111111111";

/// A page with an alias and a block with a permanent ID.
fn content() -> String {
    format!("alias:: short\n\n- text\n  id:: {ID}\n")
}

pub(super) fn block_id(id: &str) -> BlockId {
    BlockId::from_uuid(uuid::Uuid::parse_str(id).unwrap())
}

/// Put what the watcher reports for an event on `paths` into the queue.
pub(super) fn queue(session: &mut Session, kind: EventKind, paths: &[&str]) {
    let event = Event {
        kind,
        paths: paths.iter().map(|path| session.root.join(path)).collect(),
        attrs: Default::default(),
    };
    let mounts = load_workspace_mounts(&session.root).unwrap();
    let events = events_for_tests(&session.root, &mounts, event);
    session.runtime_state.pending_file_events.extend(events);
}

pub(super) fn tick(session: &mut Session) {
    process_background_tick(
        &mut session.config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
        &session.link_index,
        None,
    );
}

/// Tick until no event is waiting. None may circulate forever.
pub(super) fn drain(session: &mut Session) {
    for _ in 0..20 {
        tick(session);
        if session.runtime_state.pending_file_events.is_empty() {
            return;
        }
    }
    panic!(
        "events keep waiting: {:?}",
        session.runtime_state.pending_file_events
    );
}

pub(super) fn rename(session: &Session, from: &str, to: &str) {
    std::fs::create_dir_all(session.root.join(to).parent().unwrap()).unwrap();
    std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();
}

/// The loaded pages without today's journal, which opens when the shown page
/// is removed.
pub(super) fn named_pages(session: &Session) -> Vec<String> {
    let today = chrono::Local::now().format("%Y_%m_%d").to_string();
    let mut keys = keys(session);
    keys.retain(|key| *key != today);
    keys
}

/// What saving `content()` writes after the edit.
fn edited_content() -> String {
    format!("alias:: short\n- edited text\n  id:: {ID}\n")
}

/// Edit the block with the ID `ID` on the page `key` and save.
fn edit_and_save(session: &mut Session, key: &str) {
    session.key = PageKey::from_name(key);
    session
        .executor
        .document
        .get_block_mut(&block_id(ID))
        .unwrap()
        .insert_text(0, "edited ");
    session.executor.document.mark_page_dirty(&session.key);
    session.save();
}

/// The block `id` is permanent and on the page `key`.
pub(super) fn assert_permanent(session: &Session, id: &str, key: &str) {
    let id = block_id(id);
    let block = session.executor.document.get_block(&id);
    assert!(block.is_some_and(|block| block.is_permanent()), "{key}");
    let page = session.executor.document.find_page_of_block(&id).unwrap();
    assert_eq!(page.key, PageKey::from_name(key));
}

#[derive(Clone, Copy, Debug)]
enum Report {
    /// One event with both paths.
    Both,
    /// One event for each path.
    Separate,
    /// One event for each path, with a tick between them.
    Apart,
}

fn report_rename(session: &mut Session, report: Report, from: &str, to: &str) {
    match report {
        Report::Both => queue(session, RENAMED, &[from, to]),
        Report::Separate => {
            queue(session, MOVED_FROM, &[from]);
            queue(session, MOVED_TO, &[to]);
        }
        Report::Apart => {
            queue(session, MOVED_FROM, &[from]);
            tick(session);
            queue(session, MOVED_TO, &[to]);
        }
    }
    drain(session);
}

#[test]
fn renamed_clean_page_is_replaced_and_keeps_ids_and_alias() {
    for (from, to, old, new) in [
        ("pages/Foo.md", "pages/Bar.md", "foo", "bar"),
        ("kb/Foo.md", "kb/Bar.md", "foo", "bar"),
        (
            "pages/Work%2FAlpha.md",
            "pages/Work%2FBeta.md",
            "work/alpha",
            "work/beta",
        ),
    ] {
        for report in [Report::Both, Report::Separate, Report::Apart] {
            let case = format!("{from} {report:?}");
            let mut session = Session::with_files(&[(from, &content())], old);
            let mut expected = named_pages(&session);
            expected.retain(|key| key != old);
            expected.push(new.to_string());
            expected.sort();
            rename(&session, from, to);

            report_rename(&mut session, report, from, to);

            assert_eq!(named_pages(&session), expected, "{case}");
            assert_permanent(&session, ID, new);
            let new_key = PageKey::from_name(new);
            assert_eq!(
                session.executor.document.get_aliases_for_lookup(&new_key),
                [PageKey::from_name("short")],
                "{case}"
            );

            edit_and_save(&mut session, new);

            assert!(!session.root.join(from).exists(), "{case}");
            assert_eq!(session.file(to), edited_content(), "{case}");
        }
    }
}

#[test]
fn renamed_dirty_page_keeps_the_unsaved_text_in_a_copy() {
    let (from, to) = ("pages/Foo.md", "pages/Bar.md");
    for report in [Report::Both, Report::Separate, Report::Apart] {
        let mut session = Session::with_files(&[(from, &content())], "foo");
        session
            .executor
            .document
            .get_block_mut(&block_id(ID))
            .unwrap()
            .insert_text(0, "unsaved ");
        session.executor.document.mark_page_dirty(&session.key);
        rename(&session, from, to);

        report_rename(&mut session, report, from, to);

        let copy = session.conflict_copy("pages").unwrap();
        assert!(copy.contains("unsaved text"), "{report:?}: {copy}");
        assert_eq!(text_of(&session, "foo"), None, "{report:?}");
        assert_permanent(&session, ID, "bar");
        let block = session.executor.document.get_block(&block_id(ID)).unwrap();
        assert_eq!(block.text_content(), "text", "{report:?}");
        assert_eq!(session.file(to), content(), "{report:?}");
    }
}

#[test]
fn page_moved_to_a_place_which_is_not_scanned_is_removed() {
    let (from, to) = ("pages/Foo.md", "archive/Foo.md");
    let mut session = Session::new(from, "foo");
    rename(&session, from, to);

    report_rename(&mut session, Report::Both, from, to);

    assert_eq!(text_of(&session, "foo"), None);
    assert_eq!(session.file(to), "- text\n");
}

#[test]
fn renaming_the_open_page_acts_like_a_deletion() {
    let (from, to) = ("pages/Foo.md", "pages/Bar.md");
    let open = |session: &mut Session| {
        let command = Command::OpenPageByName {
            query: "Foo".to_string(),
        };
        assert!(session.executor.execute(command).success);
    };
    let mut deleted = Session::new(from, "foo");
    open(&mut deleted);
    std::fs::remove_file(deleted.root.join(from)).unwrap();
    report(&mut deleted, REMOVED, &[from]);
    let mut renamed = Session::new(from, "foo");
    open(&mut renamed);
    rename(&renamed, from, to);

    report_rename(&mut renamed, Report::Both, from, to);

    let target = renamed.executor.current_view_target();
    assert_eq!(target, deleted.executor.current_view_target());
    assert_ne!(target, ViewTarget::SinglePage(PageKey::from_name("foo")));
    assert_ne!(target, ViewTarget::SinglePage(PageKey::from_name("bar")));
}

#[test]
fn briefly_missing_file_keeps_the_page_loaded() {
    let path = "pages/Foo.md";
    for dirty in [false, true] {
        for restored in ["- text\n", "- other\n"] {
            let case = format!("dirty: {dirty}, restored: {restored:?}");
            let mut session = Session::new(path, "foo");
            if dirty {
                session.edit();
            }
            std::fs::remove_file(session.root.join(path)).unwrap();

            // Two reports of the same file must not confirm each other.
            queue(&mut session, CHANGED, &[path]);
            queue(&mut session, CHANGED, &[path]);
            tick(&mut session);
            tick(&mut session);
            assert!(text_of(&session, "foo").is_some(), "{case}");

            std::fs::write(session.root.join(path), restored).unwrap();
            queue(&mut session, CREATED, &[path]);
            drain(&mut session);

            let changed = restored != "- text\n";
            let expected = match (changed, dirty) {
                (true, _) => "other",
                (false, true) => "edited text",
                (false, false) => "text",
            };
            assert_eq!(session.page_text(), expected, "{case}");
            assert_eq!(
                session.conflict_copy("pages").is_some(),
                changed && dirty,
                "{case}"
            );
        }
    }
}

#[test]
fn page_moved_under_the_same_key_continues_with_the_file() {
    for (from, to, key) in [
        ("pages/Foo.md", "kb/Foo.md", "foo"),
        ("pages/Foo.md", "pages/foo.md", "foo"),
        (
            "journals/2026_03_04.md",
            "journals/2026/2026_03_04.md",
            "2026_03_04",
        ),
    ] {
        for report in [Report::Both, Report::Separate] {
            let case = format!("{from} -> {to} {report:?}");
            let mut session = Session::with_files(&[(from, &content())], key);
            let before = keys(&session);
            rename(&session, from, to);

            report_rename(&mut session, report, from, to);

            assert_eq!(keys(&session), before, "{case}");
            assert_permanent(&session, ID, key);
            edit_and_save(&mut session, key);
            assert_eq!(session.page_files(), [to], "{case}");
        }
    }
}

#[test]
fn page_which_was_never_saved_is_not_removed() {
    let path = "pages/Foo.md";
    for dirty in [false, true] {
        let mut session = Session::new(path, "foo");
        if dirty {
            session.edit();
        }
        let page = session.executor.document.get_page_mut(&session.key);
        page.unwrap().file_signature = None;
        std::fs::remove_file(session.root.join(path)).unwrap();

        queue(&mut session, CHANGED, &[path]);
        drain(&mut session);

        assert!(text_of(&session, "foo").is_some(), "dirty: {dirty}");
    }
}

#[test]
fn swapped_names_show_the_files_on_disk() {
    let files = [("pages/A.md", "- first\n"), ("pages/B.md", "- second\n")];
    let mut session = Session::with_files(&files, "a");
    let before = keys(&session);
    rename(&session, "pages/A.md", "pages/A.tmp");
    rename(&session, "pages/B.md", "pages/A.md");
    rename(&session, "pages/A.tmp", "pages/B.md");

    queue(&mut session, MOVED_FROM, &["pages/A.md"]);
    queue(&mut session, RENAMED, &["pages/B.md", "pages/A.md"]);
    queue(&mut session, MOVED_TO, &["pages/B.md"]);
    drain(&mut session);

    assert_eq!(keys(&session), before);
    assert_eq!(text_of(&session, "a").as_deref(), Some("second"));
    assert_eq!(text_of(&session, "b").as_deref(), Some("first"));
}

#[test]
fn renaming_more_files_than_one_tick_handles_loads_all_of_them() {
    let ids: Vec<String> = (0..10)
        .map(|n| format!("11111111-1111-4111-8111-{n:012}"))
        .collect();
    let files: Vec<(String, String)> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let path = format!("pages/Old{n}.md");
            (path, format!("- text {n}\n  id:: {id}\n"))
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    let mut session = Session::with_files(&files, "old0");
    let mut expected = named_pages(&session);
    expected.retain(|key| !key.starts_with("old"));
    expected.extend((0..10).map(|n| format!("new{n}")));
    expected.sort();

    for n in 0..10 {
        let (from, to) = (format!("pages/Old{n}.md"), format!("pages/New{n}.md"));
        rename(&session, &from, &to);
        queue(&mut session, RENAMED, &[&from, &to]);
    }
    drain(&mut session);

    assert_eq!(named_pages(&session), expected);
    for (n, id) in ids.iter().enumerate() {
        assert_permanent(&session, id, &format!("new{n}"));
    }
}

#[test]
fn rename_while_a_save_is_pending_replaces_the_page() {
    let (from, to) = ("pages/Foo.md", "pages/Bar.md");
    for conflict in [false, true] {
        for report in [Report::Both, Report::Separate, Report::Apart] {
            let case = format!("conflict: {conflict} {report:?}");
            let mut session = Session::with_files(&[(from, &content())], "foo");
            let block = session.executor.document.get_block_mut(&block_id(ID));
            block.unwrap().insert_text(0, "edited ");
            session.executor.document.mark_page_dirty(&session.key);
            if conflict {
                rename(&session, from, to);
            }
            maybe_schedule_autosave(
                &AppConfig::default(),
                &session.root,
                &mut session.executor,
                &mut session.runtime_state,
            );
            if !conflict {
                let start = Instant::now();
                while session.file(from) != edited_content() {
                    assert!(start.elapsed() < Duration::from_secs(10), "{case}");
                    std::thread::sleep(Duration::from_millis(10));
                }
                rename(&session, from, to);
            }
            match report {
                Report::Both => queue(&mut session, RENAMED, &[from, to]),
                Report::Separate => {
                    queue(&mut session, MOVED_FROM, &[from]);
                    queue(&mut session, MOVED_TO, &[to]);
                }
                Report::Apart => {
                    queue(&mut session, MOVED_FROM, &[from]);
                    tick(&mut session);
                    queue(&mut session, MOVED_TO, &[to]);
                }
            }
            // The completion is not applied yet.
            for _ in 0..5 {
                tick(&mut session);
            }
            assert!(text_of(&session, "foo").is_some(), "{case}");
            assert_eq!(text_of(&session, "bar"), None, "{case}");

            flush_autosave_pipeline(
                &AppConfig::default(),
                &mut session.executor,
                &mut session.runtime_state,
                None,
            );
            drain(&mut session);

            assert_eq!(text_of(&session, "foo"), None, "{case}");
            assert_permanent(&session, ID, "bar");
            let bar = PageKey::from_name("bar");
            assert_eq!(
                session.executor.document.get_aliases_for_lookup(&bar),
                [PageKey::from_name("short")],
                "{case}"
            );
            let copy = session.conflict_copy("pages");
            assert_eq!(copy.is_some(), conflict, "{case}");
            if let Some(copy) = copy {
                assert!(copy.contains("edited text"), "{case}: {copy}");
                assert_eq!(session.file(to), content(), "{case}");
                edit_and_save(&mut session, "bar");
                assert_eq!(session.file(to), edited_content(), "{case}");
            } else {
                assert_eq!(session.file(to), edited_content(), "{case}");
            }
        }
    }
}

#[test]
fn file_back_one_tick_after_a_save_conflict_keeps_the_page() {
    let path = "pages/Foo.md";
    for restored in ["- text\n", "- other\n"] {
        let mut session = Session::new(path, "foo");
        session.edit();
        std::fs::remove_file(session.root.join(path)).unwrap();
        maybe_schedule_autosave(
            &AppConfig::default(),
            &session.root,
            &mut session.executor,
            &mut session.runtime_state,
        );
        queue(&mut session, CHANGED, &[path]);
        for _ in 0..3 {
            tick(&mut session);
        }
        flush_autosave_pipeline(
            &AppConfig::default(),
            &mut session.executor,
            &mut session.runtime_state,
            None,
        );
        tick(&mut session);
        assert!(text_of(&session, "foo").is_some(), "{restored:?}");

        std::fs::write(session.root.join(path), restored).unwrap();
        queue(&mut session, CREATED, &[path]);
        drain(&mut session);

        let changed = restored != "- text\n";
        let expected = if changed { "other" } else { "edited text" };
        assert_eq!(session.page_text(), expected, "{restored:?}");
        assert_eq!(
            session.conflict_copy("pages").is_some(),
            changed,
            "{restored:?}"
        );
    }
}

#[test]
fn page_moved_under_the_same_key_during_a_retry_backoff_stays_loaded() {
    for (from, to, key) in [
        ("pages/Foo.md", "kb/Foo.md", "foo"),
        ("pages/Foo.md", "pages/foo.md", "foo"),
        (
            "journals/2026_03_04.md",
            "journals/2026/2026_03_04.md",
            "2026_03_04",
        ),
    ] {
        // `None`: the move is reported as a removal and a creation.
        for report in [Some(Report::Both), Some(Report::Separate), None] {
            let case = format!("{from} -> {to} {report:?}");
            let mut session = Session::with_files(&[(from, &content())], key);
            let before = keys(&session);
            // Several failures, so that the backoff outlasts the test.
            for _ in 0..5 {
                let retry = &mut session.runtime_state.retry_manager;
                retry.record_failure(&session.key, "unreadable".to_string());
            }
            rename(&session, from, to);

            if let Some(report) = report {
                report_rename(&mut session, report, from, to);
            } else {
                queue(&mut session, REMOVED, &[from]);
                queue(&mut session, CREATED, &[to]);
                drain(&mut session);
            }

            assert_eq!(keys(&session), before, "{case}");
            assert_permanent(&session, ID, key);
            edit_and_save(&mut session, key);
            assert_eq!(session.page_files(), [to], "{case}");
            assert!(session.file(to).contains("- edited text"), "{case}");
        }
    }
}

/// A workspace in which the dirty page `foo` is preceded in every autosave by a
/// page which cannot be written.
fn session_with_failing_save() -> Session {
    let other = "pages/Other.md";
    // The order of the pages in a save differs from document to document, and a
    // failure must not keep the pages after it waiting.
    loop {
        let files = [("pages/Foo.md", content()), (other, "- other\n".into())];
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        let mut session = Session::with_files(&files, "foo");
        let block = session.executor.document.get_block_mut(&block_id(ID));
        block.unwrap().insert_text(0, "unsaved ");
        session.executor.document.mark_page_dirty(&session.key);
        let other_key = PageKey::from_name("other");
        session.executor.document.mark_page_dirty(&other_key);
        if session.executor.document.get_dirty_pages()[0].key != other_key {
            continue;
        }
        // A folder in place of the file of a page without a known file.
        let page = session.executor.document.get_page_mut(&other_key);
        page.unwrap().file_signature = None;
        std::fs::remove_file(session.root.join(other)).unwrap();
        std::fs::create_dir(session.root.join(other)).unwrap();
        return session;
    }
}

#[test]
fn failing_autosave_of_another_page_does_not_keep_the_renamed_page() {
    let (from, to) = ("pages/Foo.md", "pages/Bar.md");
    let mut session = session_with_failing_save();
    session.config.editor.auto_save_idle_seconds = 0;
    session.runtime_state.last_change_time = Some(Instant::now());
    rename(&session, from, to);
    queue(&mut session, RENAMED, &[from, to]);

    let start = Instant::now();
    while text_of(&session, "foo").is_some()
        || text_of(&session, "bar").is_none()
        || !session.runtime_state.pending_file_events.is_empty()
    {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "events keep waiting: {:?}",
            session.runtime_state.pending_file_events
        );
        process_persistence_tick(
            &session.config,
            &session.root,
            &mut session.executor,
            &mut session.runtime_state,
            None,
        );
        tick(&mut session);
        std::thread::sleep(Duration::from_millis(10));
    }

    let copy = session.conflict_copy("pages").unwrap();
    assert!(copy.contains("unsaved text"), "{copy}");
    assert_permanent(&session, ID, "bar");
    assert_eq!(session.file(to), content());
}

/// The real watcher reports a rename outside Sinota.
#[test]
fn watched_rename_replaces_the_page() {
    for (from, to) in [("pages/Foo.md", "pages/Bar.md"), ("kb/Foo.md", "kb/Bar.md")] {
        let mut session = Session::with_files(&[(from, &content())], "foo");
        watch(&mut session);
        rename(&session, from, to);

        let start = Instant::now();
        while text_of(&session, "foo").is_some() || text_of(&session, "bar").is_none() {
            assert!(start.elapsed() < Duration::from_secs(10), "{from}");
            tick(&mut session);
            std::thread::sleep(Duration::from_millis(10));
        }

        assert_permanent(&session, ID, "bar");
        edit_and_save(&mut session, "bar");
        assert_eq!(session.file(to), edited_content(), "{from}");
    }
}
