//! Files which swap names or take over the name of a loaded page outside
//! Sinota keep block IDs and aliases (`spec/96-file-reload.md` §3.3).

use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::view_state::ViewTarget;

use super::external_rename_tests::{
    assert_permanent, block_id, drain, named_pages, queue, rename, tick,
};
use super::*;

/// The content of one file: a page with an alias, one block with an ID and a
/// link. The names have different lengths, so that no two files are alike.
#[derive(Clone, Copy)]
pub(super) struct Doc {
    pub(super) id: &'static str,
    pub(super) alias: &'static str,
    pub(super) text: &'static str,
}

pub(super) const ONE: Doc = Doc {
    id: "11111111-1111-4111-8111-111111111111",
    alias: "uno",
    text: "first [[Target]]",
};
pub(super) const TWO: Doc = Doc {
    id: "22222222-2222-4222-8222-222222222222",
    alias: "duo",
    text: "the second [[Target]]",
};
pub(super) const THREE: Doc = Doc {
    id: "33333333-3333-4333-8333-333333333333",
    alias: "tres",
    text: "and then the third [[Target]]",
};

impl Doc {
    pub(super) fn content(&self) -> String {
        format!(
            "alias:: {}\n\n- {}\n  id:: {}\n",
            self.alias, self.text, self.id
        )
    }
}

/// Loaded files, the renames made outside Sinota and the files afterwards.
pub(super) struct Case {
    pub(super) name: &'static str,
    pub(super) folder: &'static str,
    pub(super) before: &'static [(&'static str, Doc)],
    pub(super) renames: &'static [(&'static str, &'static str)],
    pub(super) after: &'static [(&'static str, Doc)],
}

pub(super) const SWAP: Case = Case {
    name: "swap",
    folder: "pages",
    before: &[("A", ONE), ("B", TWO)],
    renames: &[("A", "Tmp"), ("B", "A"), ("Tmp", "B")],
    after: &[("A", TWO), ("B", ONE)],
};
const ROTATION: Case = Case {
    name: "rotation",
    folder: "pages",
    before: &[("A", ONE), ("B", TWO), ("C", THREE)],
    renames: &[("A", "Tmp"), ("B", "A"), ("C", "B"), ("Tmp", "C")],
    after: &[("A", TWO), ("B", THREE), ("C", ONE)],
};
pub(super) const CHAIN: Case = Case {
    name: "chain",
    folder: "pages",
    before: &[("A", ONE), ("B", TWO)],
    renames: &[("B", "C"), ("A", "B")],
    after: &[("B", ONE), ("C", TWO)],
};
const MOUNT_SWAP: Case = Case {
    folder: "kb",
    name: "mount swap",
    ..SWAP
};
const MOUNT_CHAIN: Case = Case {
    folder: "kb",
    name: "mount chain",
    ..CHAIN
};

impl Case {
    fn path(&self, name: &str) -> String {
        format!("{}/{name}.md", self.folder)
    }

    pub(super) fn session(&self) -> Session {
        let files: Vec<(String, String)> = self
            .before
            .iter()
            .map(|(name, doc)| (self.path(name), doc.content()))
            .collect();
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, content)| (path.as_str(), content.as_str()))
            .collect();
        Session::with_files(&files, "a")
    }

    pub(super) fn rename_files(&self, session: &Session) {
        for (from, to) in self.renames {
            rename(session, &self.path(from), &self.path(to));
        }
    }

    /// Every page whose file changed or is gone.
    fn changed(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self
            .before
            .iter()
            .chain(self.after)
            .map(|(name, _)| *name)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// What the watcher reports for one file.
    pub(super) fn report(&self, session: &mut Session, name: &str) {
        let path = self.path(name);
        let kind = if session.root.join(&path).exists() {
            CHANGED
        } else {
            REMOVED
        };
        queue(session, kind, &[&path]);
    }

    pub(super) fn assert_result(&self, session: &mut Session, case: &str) {
        let case = format!("{} {case}", self.name);
        let keys = named_pages(session);
        for (name, doc) in self.after {
            let key = PageKey::from_name(name);
            assert!(keys.contains(&key.as_str().to_string()), "{case}: {keys:?}");
            assert_permanent(session, doc.id, name);
            assert_eq!(
                session.executor.document.get_aliases_for_lookup(&key),
                [PageKey::from_name(doc.alias)],
                "{case}"
            );
            let block = session.executor.document.get_block(&block_id(doc.id));
            assert_eq!(block.unwrap().text_content(), doc.text, "{case}");
        }
        for (name, _) in self.before {
            if !self.after.iter().any(|(after, _)| after == name) {
                assert_eq!(text_of(session, name), None, "{case}: {name}");
            }
        }
        // The link index holds the blocks as they are now.
        let mut links = session
            .link_index
            .borrow()
            .get_page_backlinks(&PageKey::from_name("Target"));
        // Conflict copies hold the links of the unsaved text.
        links.retain(|id| {
            let page = session.executor.document.find_page_of_block(id);
            !page.is_some_and(|page| page.display_name.contains("(conflict "))
        });
        links.sort_by_key(|id| id.as_uuid());
        let mut expected: Vec<_> = self.after.iter().map(|(_, doc)| block_id(doc.id)).collect();
        expected.sort_by_key(|id| id.as_uuid());
        assert_eq!(links, expected, "{case}");

        // A save after an edit writes the `id::` lines.
        for (name, doc) in self.after {
            session.key = PageKey::from_name(name);
            let block = session.executor.document.get_block_mut(&block_id(doc.id));
            block.unwrap().insert_text(0, "edited ");
            session.executor.document.mark_page_dirty(&session.key);
            session.save();
            assert_eq!(
                session.file(&self.path(name)),
                format!(
                    "alias:: {}\n- edited {}\n  id:: {}\n",
                    doc.alias, doc.text, doc.id
                ),
                "{case}"
            );
        }
    }
}

fn orders(names: &[&'static str]) -> Vec<Vec<&'static str>> {
    if names.len() < 2 {
        return vec![names.to_vec()];
    }
    let mut all = Vec::new();
    for first in names {
        let rest: Vec<_> = names.iter().copied().filter(|name| name != first).collect();
        for mut order in orders(&rest) {
            order.insert(0, first);
            all.push(order);
        }
    }
    all
}

fn check_every_order(case: &Case) {
    for order in orders(&case.changed()) {
        for ticks_between in [false, true] {
            let label = format!("{order:?} ticks: {ticks_between}");
            let mut session = case.session();
            case.rename_files(&session);
            for name in &order {
                case.report(&mut session, name);
                if ticks_between {
                    tick(&mut session);
                }
            }
            drain(&mut session);
            assert!(session.conflict_copy(case.folder).is_none(), "{label}");
            case.assert_result(&mut session, &label);
        }
    }
}

/// The files have changed, but one event arrives much later.
fn check_late_event(case: &Case) {
    for late in case.changed() {
        for order in orders(&case.changed()) {
            if order[order.len() - 1] != late {
                continue;
            }
            let label = format!("{order:?} late: {late}");
            let mut session = case.session();
            case.rename_files(&session);
            for name in &order[..order.len() - 1] {
                case.report(&mut session, name);
            }
            drain(&mut session);
            // Nothing is lost meanwhile: each ID is in memory or in a file
            // whose event is still missing.
            for (name, doc) in case.after {
                let loaded = session
                    .executor
                    .document
                    .get_block(&block_id(doc.id))
                    .is_some_and(|block| block.is_permanent());
                assert!(loaded || *name == late, "{} {label}: {name}", case.name);
            }
            case.report(&mut session, late);
            drain(&mut session);
            case.assert_result(&mut session, &label);
        }
    }
}

#[test]
fn swapped_files_keep_ids_and_aliases_in_every_order() {
    check_every_order(&SWAP);
}

#[test]
fn rotated_files_keep_ids_and_aliases_in_every_order() {
    check_every_order(&ROTATION);
}

#[test]
fn chained_renames_keep_ids_and_aliases_in_every_order() {
    check_every_order(&CHAIN);
}

#[test]
fn mounted_pages_keep_ids_and_aliases() {
    check_every_order(&MOUNT_SWAP);
    check_every_order(&MOUNT_CHAIN);
}

#[test]
fn a_late_event_loses_nothing() {
    for case in [&SWAP, &ROTATION, &CHAIN] {
        check_late_event(case);
    }
}

const RENAMED_ONTO: &[&[(EventKind, usize)]] = &[
    // `0` is the old path, `1` the new one.
    &[(RENAMED, 2)],
    &[(REMOVED, 0), (CHANGED, 1)],
    &[(CHANGED, 1), (REMOVED, 0)],
];

#[test]
fn file_renamed_over_a_loaded_page_takes_it_over() {
    for alias in ["alias:: short\n\n", ""] {
        for events in RENAMED_ONTO {
            for ticks_between in [false, true] {
                let case = format!("{alias:?} {events:?} {ticks_between}");
                let (from, to) = ("pages/Foo.md", "pages/Bar.md");
                let id = ONE.id;
                let foo = format!("{alias}- text of foo\n  id:: {id}\n");
                let files = [(from, foo.as_str()), (to, "- the old bar\n")];
                let mut session = Session::with_files(&files, "bar");
                rename(&session, from, to);
                for (kind, path) in *events {
                    match path {
                        0 => queue(&mut session, *kind, &[from]),
                        1 => queue(&mut session, *kind, &[to]),
                        _ => queue(&mut session, *kind, &[from, to]),
                    }
                    if ticks_between {
                        tick(&mut session);
                    }
                }
                drain(&mut session);

                assert_eq!(text_of(&session, "foo"), None, "{case}");
                assert_permanent(&session, id, "bar");
                let bar = PageKey::from_name("bar");
                let expected: &[PageKey] = if alias.is_empty() {
                    &[]
                } else {
                    &[PageKey::from_name("short")]
                };
                assert_eq!(
                    session.executor.document.get_aliases_for_lookup(&bar),
                    expected,
                    "{case}"
                );
                let block = session.executor.document.get_block(&block_id(id));
                assert_eq!(block.unwrap().text_content(), "text of foo", "{case}");
            }
        }
    }
}

#[test]
fn block_moved_to_another_file_keeps_its_id() {
    let (from, to) = ("pages/From.md", "pages/To.md");
    let id = ONE.id;
    for order in [[from, to], [to, from]] {
        for reported in [2, 1] {
            let case = format!("{order:?} {reported}");
            let source = format!("- keep\n- moved\n  id:: {id}\n");
            let files = [(from, source.as_str()), (to, "- there\n")];
            let mut session = Session::with_files(&files, "from");
            std::fs::write(session.root.join(from), "- keep\n").unwrap();
            let target = format!("- there\n- moved\n  id:: {id}\n");
            std::fs::write(session.root.join(to), target).unwrap();
            // With one event, it is the one of the destination.
            let events: &[&str] = if reported == 2 { &order } else { &[to] };
            for path in events {
                queue(&mut session, CHANGED, &[path]);
            }
            drain(&mut session);

            assert_permanent(&session, id, "to");
            assert_eq!(text_of(&session, "from").as_deref(), Some("keep"), "{case}");
        }
    }
}

/// Edit the block of `doc` without saving.
pub(super) fn edit(session: &mut Session, name: &str, doc: Doc) {
    let block = session.executor.document.get_block_mut(&block_id(doc.id));
    block.unwrap().insert_text(0, "unsaved ");
    let key = PageKey::from_name(name);
    session.executor.document.mark_page_dirty(&key);
}

pub(super) fn conflict_copies(session: &Session, folder: &str) -> Vec<String> {
    std::fs::read_dir(session.root.join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("(conflict "))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

#[test]
fn dirty_pages_keep_their_unsaved_text_in_copies() {
    for case in [&SWAP, &ROTATION, &CHAIN, &MOUNT_SWAP] {
        for order in orders(&case.changed()) {
            let label = format!("{} {order:?}", case.name);
            let mut session = case.session();
            for (name, doc) in case.before {
                edit(&mut session, name, *doc);
            }
            case.rename_files(&session);
            for name in &order {
                case.report(&mut session, name);
            }
            drain(&mut session);

            let copies = conflict_copies(&session, case.folder);
            assert_eq!(copies.len(), case.before.len(), "{label}: {copies:?}");
            for (_, doc) in case.before {
                let unsaved = format!("unsaved {}", doc.text);
                assert!(copies.iter().any(|copy| copy.contains(&unsaved)), "{label}");
            }
            case.assert_result(&mut session, &label);
        }
    }
}

/// Make conflict copies of pages in `pages/` fail. `false` if permissions have
/// no effect.
#[cfg(unix)]
pub(super) fn set_read_only(session: &Session, read_only: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let folder = session.root.join("pages");
    let mode = if read_only { 0o555 } else { 0o755 };
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    if read_only && std::fs::write(folder.join("probe"), "x").is_ok() {
        std::fs::remove_file(folder.join("probe")).unwrap();
        return false;
    }
    true
}

/// Let the retry interval pass.
#[cfg(unix)]
pub(super) fn pass_retry_interval(session: &mut Session) {
    let now = Instant::now();
    let state = &mut session.runtime_state;
    state.copy_retry_at.values_mut().for_each(|at| *at = now);
    state
        .conflict_blocked_pages
        .values_mut()
        .for_each(|at| *at = now);
    state.parked_events.values_mut().for_each(|at| at.1 = now);
}

#[cfg(unix)]
#[test]
fn failing_conflict_copy_replaces_nothing_and_is_retried_later() {
    // The dirty pages, and the only reported file.
    let cases: [(&Case, &[&str], &str); 5] = [
        // The incoming page is clean.
        (&SWAP, &["B"], "A"),
        // It is dirty itself.
        (&SWAP, &["A", "B"], "A"),
        // It is not loaded.
        (&CHAIN, &["B"], "C"),
        // The owner's file is gone.
        (&CHAIN, &["A"], "B"),
        (&CHAIN, &["A", "B"], "C"),
    ];
    for (case, dirty, reported) in cases {
        let label = format!("{} {dirty:?} {reported}", case.name);
        let mut session = case.session();
        for (name, doc) in case.before {
            if dirty.contains(name) {
                edit(&mut session, name, *doc);
            }
        }
        case.rename_files(&session);
        let files = session.page_files();
        let contents: Vec<String> = files.iter().map(|path| session.file(path)).collect();
        if !set_read_only(&session, true) {
            set_read_only(&session, false);
            return;
        }
        case.report(&mut session, reported);
        for _ in 0..6 {
            tick(&mut session);
        }
        // No further attempt before the interval has passed.
        session.runtime_state.flash_message = None;
        for _ in 0..6 {
            tick(&mut session);
        }
        assert_eq!(session.runtime_state.flash_message, None, "{label}");

        for (name, doc) in case.before {
            // A clean page whose file is gone may be removed already.
            if dirty.contains(name) {
                assert_permanent(&session, doc.id, name);
                let block = session.executor.document.get_block(&block_id(doc.id));
                let expected = format!("unsaved {}", doc.text);
                assert_eq!(block.unwrap().text_content(), expected, "{label}");
            }
        }
        assert_eq!(session.page_files(), files, "{label}");
        for (path, content) in files.iter().zip(&contents) {
            assert_eq!(&session.file(path), content, "{label}: {path}");
        }

        set_read_only(&session, false);
        pass_retry_interval(&mut session);
        drain(&mut session);
        for name in case.changed() {
            case.report(&mut session, name);
        }
        drain(&mut session);
        let copies = conflict_copies(&session, case.folder);
        assert_eq!(copies.len(), dirty.len(), "{label}: {copies:?}");
        case.assert_result(&mut session, &label);
    }
}

#[cfg(unix)]
#[test]
fn a_new_page_whose_copy_failed_is_tried_first() {
    let mut session = CHAIN.session();
    edit(&mut session, "A", ONE);
    let new_key = PageKey::from_name("C");
    session
        .executor
        .document
        .get_or_create_page("C".to_string());
    let block = session.executor.document.create_block_with_text("new");
    assert!(
        session
            .executor
            .document
            .add_root_block_to_page(&new_key, block)
    );
    session.executor.document.mark_page_dirty(&new_key);
    // A's file becomes the file of the new page and A gets other content.
    rename(&session, "pages/A.md", "pages/C.md");
    std::fs::write(session.root.join("pages/A.md"), THREE.content()).unwrap();
    session
        .runtime_state
        .copy_retry_at
        .insert(new_key.clone(), Instant::now());
    if !set_read_only(&session, true) {
        set_read_only(&session, false);
        return;
    }

    queue(&mut session, CHANGED, &["pages/C.md"]);
    tick(&mut session);
    set_read_only(&session, false);

    // Only the failing copy was tried.
    let failed: Vec<&PageKey> = session.runtime_state.copy_retry_at.keys().collect();
    assert_eq!(failed, [&new_key]);
}

#[test]
fn a_real_copy_takes_nothing_from_the_page() {
    let (a, b) = ("pages/A.md", "pages/B.md");
    let changed_original = format!("{}- more\n", ONE.content());
    for original in [None, Some(changed_original.as_str()), Some("unreadable")] {
        for alias in [false, true] {
            let case = format!("{original:?} alias: {alias}");
            let files = [(a, ONE.content()), (b, TWO.content())];
            let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
            let mut session = Session::with_files(&files, "a");
            let copy = if alias {
                ONE.content()
            } else {
                format!("- {}\n  id:: {}\n", ONE.text, ONE.id)
            };
            std::fs::write(session.root.join(b), &copy).unwrap();
            match original {
                Some("unreadable") => std::fs::write(session.root.join(a), [0xff]).unwrap(),
                Some(text) => std::fs::write(session.root.join(a), text).unwrap(),
                None => {}
            }

            queue(&mut session, CHANGED, &[b]);
            drain(&mut session);

            assert_permanent(&session, ONE.id, "a");
            assert_eq!(text_of(&session, "a").as_deref(), Some("alias:: uno"));
            let b_text = text_of(&session, "b").unwrap();
            if alias {
                // The duplicate alias rejects the reload.
                assert_eq!(b_text, "alias:: duo", "{case}");
            } else {
                assert_eq!(b_text, ONE.text, "{case}");
            }
        }
    }
}

#[test]
fn undo_and_redo_leave_blocks_on_other_pages_alone() {
    for redo in [false, true] {
        let mut session = SWAP.session();
        let block = block_id(ONE.id);
        session.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, 0),
            char_selection: None,
        });
        let text = "typed ".to_string();
        assert!(
            session
                .executor
                .execute(Command::InsertText { text })
                .success
        );
        if redo {
            assert!(session.executor.execute(Command::Undo).success);
        }
        session.save();
        SWAP.rename_files(&session);
        SWAP.report(&mut session, "A");
        drain(&mut session);
        let page_text = |session: &Session, id: &str| {
            let block = session.executor.document.get_block(&block_id(id));
            block.unwrap().text_content()
        };
        let before = [page_text(&session, ONE.id), page_text(&session, TWO.id)];

        session.executor.execute(Command::Undo);
        session.executor.execute(Command::Redo);
        session.executor.execute(Command::Undo);

        let after = [page_text(&session, ONE.id), page_text(&session, TWO.id)];
        assert_eq!(after, before, "redo: {redo}");
    }
}

#[test]
fn the_cursor_stays_on_the_shown_page() {
    for reported in ["A", "B"] {
        let mut session = SWAP.session();
        assert!(
            session
                .executor
                .execute(Command::OpenPageByName {
                    query: "A".to_string(),
                })
                .success
        );
        session.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block_id(ONE.id), 0),
            char_selection: None,
        });
        SWAP.rename_files(&session);
        SWAP.report(&mut session, reported);
        drain(&mut session);

        let a = PageKey::from_name("a");
        assert_eq!(
            session.executor.current_view_target(),
            ViewTarget::SinglePage(a.clone())
        );
        let EditorMode::Edit { cursor, .. } = session.executor.editor_mode() else {
            panic!("edit mode expected");
        };
        let page = session
            .executor
            .document
            .find_page_of_block(&cursor.block_id);
        assert_eq!(page.unwrap().key, a, "{reported}");
    }
}

#[test]
fn rotating_more_files_than_one_tick_handles_keeps_every_id() {
    const COUNT: usize = 11;
    let id = |n: usize| format!("11111111-1111-4111-8111-{n:012}");
    let files: Vec<(String, String)> = (0..COUNT)
        .map(|n| {
            let path = format!("pages/P{n}.md");
            (path, format!("- text {n}\n  id:: {}\n", id(n)))
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    let mut session = Session::with_files(&files, "p0");
    rename(&session, "pages/P0.md", "pages/Tmp");
    for n in 1..COUNT {
        rename(
            &session,
            &format!("pages/P{n}.md"),
            &format!("pages/P{}.md", n - 1),
        );
    }
    rename(&session, "pages/Tmp", &format!("pages/P{}.md", COUNT - 1));

    for n in 0..COUNT {
        queue(&mut session, CHANGED, &[&format!("pages/P{n}.md")]);
    }
    drain(&mut session);

    for n in 0..COUNT {
        assert_permanent(&session, &id((n + 1) % COUNT), &format!("p{n}"));
    }
}

/// The real watcher reports two files which swap their names.
#[test]
fn watched_swap_keeps_ids_and_aliases() {
    let mut session = SWAP.session();
    watch(&mut session);
    SWAP.rename_files(&session);

    let start = Instant::now();
    while text_of(&session, "b").as_deref() != Some("alias:: uno")
        || text_of(&session, "a").as_deref() != Some("alias:: duo")
        || !session.runtime_state.pending_file_events.is_empty()
    {
        assert!(start.elapsed() < Duration::from_secs(10));
        tick(&mut session);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Later events of the same renames change nothing.
    for _ in 0..30 {
        tick(&mut session);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_permanent(&session, ONE.id, "b");
    assert_permanent(&session, TWO.id, "a");
}
