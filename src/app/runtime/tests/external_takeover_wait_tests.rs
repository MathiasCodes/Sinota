//! Changed files which have to wait, or are rejected, before they replace pages
//! which hold their block IDs or aliases (`spec/96-file-reload.md` §3.3).

use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::core::persistence::page_file_path_for_page;
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};

use super::external_rename_tests::{assert_permanent, block_id, drain, queue, rename, tick};
use super::external_takeover_tests::{ONE, SWAP, TWO, conflict_copies, edit, pass_retry_interval};
use super::*;

const X: &str = "99999999-9999-4999-8999-999999999999";

fn write(session: &Session, path: &str, content: &str) {
    std::fs::write(session.root.join(path), content).unwrap();
}

fn changed(session: &mut Session, path: &str) {
    queue(session, CHANGED, &[path]);
    drain(session);
}

/// Let the retry interval pass and process what waited for it.
fn retry(session: &mut Session) {
    pass_retry_interval(session);
    tick(session);
    drain(session);
}

fn page_of(session: &Session, id: &str) -> Option<String> {
    let document = &session.executor.document;
    document
        .find_page_of_block(&block_id(id))
        .map(|page| page.key.as_str().to_string())
}

/// `x` moves from `a` to `b`, and `a` gets the alias of `c`, which rejects the
/// reload of both.
#[test]
fn rejected_group_is_retried_until_it_can_be_loaded() {
    for new_file in [false, true] {
        for alias_of_b in [false, true] {
            // An alias on a new file rejects its import after `a` is reloaded.
            if alias_of_b && !new_file {
                continue;
            }
            let case = format!("new: {new_file}, rejected import: {alias_of_b}");
            let (a, b, c) = ("pages/A.md", "pages/B.md", "pages/C.md");
            let source = format!("- keep\n- moved\n  id:: {X}\n");
            let mut files = vec![(a, source.as_str()), (c, "alias:: z\n\n- c\n")];
            if !new_file {
                files.push((b, "- b\n"));
            }
            let mut session = Session::with_files(&files, "a");
            let target = format!("- moved\n  id:: {X}\n");
            if alias_of_b {
                write(&session, a, "- keep\n");
                write(&session, b, &format!("alias:: z\n\n{target}"));
            } else {
                write(&session, a, "alias:: z\n\n- keep\n");
                write(&session, b, &target);
            }

            changed(&mut session, b);

            assert!(session.runtime_state.flash_message.is_some(), "{case}");
            if !alias_of_b {
                assert_permanent(&session, X, "a");
            }
            if new_file {
                assert_eq!(text_of(&session, "b"), None, "{case}");
            } else {
                assert_eq!(text_of(&session, "b").as_deref(), Some("b"), "{case}");
            }
            // The warning is shown once.
            session.runtime_state.flash_message = None;
            retry(&mut session);
            retry(&mut session);
            assert_eq!(session.runtime_state.flash_message, None, "{case}");

            // The user removes the alias which rejected the files.
            if alias_of_b {
                write(&session, c, "- c\n");
                changed(&mut session, c);
            } else {
                write(&session, a, "- keep\n");
                changed(&mut session, a);
            }
            retry(&mut session);

            assert_permanent(&session, X, "b");
            assert!(session.runtime_state.parked_events.is_empty(), "{case}");
        }
    }
}

/// The incoming page `p` in `pages` and its owner `o` in `kb`, swapped.
fn swapped_across_folders() -> Session {
    let (p, o) = ("pages/P.md", "kb/O.md");
    let files = [(p, ONE.content()), (o, TWO.content())];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let session = Session::with_files(&files, "p");
    write(&session, p, &TWO.content());
    write(&session, o, &ONE.content());
    session
}

#[cfg(unix)]
#[test]
fn failing_copy_of_the_owner_writes_no_copy_of_the_incoming_page() {
    use std::os::unix::fs::PermissionsExt;
    let mut session = swapped_across_folders();
    edit(&mut session, "p", ONE);
    edit(&mut session, "o", TWO);
    let kb = session.root.join("kb");
    std::fs::set_permissions(&kb, std::fs::Permissions::from_mode(0o555)).unwrap();
    let writable = std::fs::write(kb.join("probe"), "x").is_ok();
    if !writable {
        changed(&mut session, "pages/P.md");
        for _ in 0..3 {
            edit(&mut session, "p", ONE);
            retry(&mut session);
        }
        assert_eq!(conflict_copies(&session, "pages"), Vec::<String>::new());
    }
    std::fs::set_permissions(&kb, std::fs::Permissions::from_mode(0o755)).unwrap();
    if writable {
        return;
    }

    retry(&mut session);

    assert_permanent(&session, ONE.id, "o");
    assert_permanent(&session, TWO.id, "p");
    assert_eq!(conflict_copies(&session, "pages").len(), 1);
    assert_eq!(conflict_copies(&session, "kb").len(), 1);
}

#[test]
fn owner_with_a_save_in_flight_is_waited_for() {
    let mut session = swapped_across_folders();
    edit(&mut session, "o", TWO);
    maybe_schedule_autosave(
        &AppConfig::default(),
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
    );
    queue(&mut session, CHANGED, &["pages/P.md"]);
    for _ in 0..3 {
        edit(&mut session, "p", ONE);
        tick(&mut session);
    }
    assert_permanent(&session, ONE.id, "p");
    assert_permanent(&session, TWO.id, "o");
    assert_eq!(conflict_copies(&session, "pages"), Vec::<String>::new());

    flush_autosave_pipeline(
        &AppConfig::default(),
        &mut session.executor,
        &mut session.runtime_state,
        None,
    );
    tick(&mut session);
    drain(&mut session);

    assert_permanent(&session, ONE.id, "o");
    assert_permanent(&session, TWO.id, "p");
    assert_eq!(conflict_copies(&session, "pages").len(), 1);
    assert_eq!(conflict_copies(&session, "kb").len(), 1);
    assert_eq!(session.file("kb/O.md"), ONE.content());
}

#[test]
fn edits_while_a_deletion_is_confirmed_give_one_copy() {
    let mut session = SWAP.session();
    // `a` takes over the name of `b`.
    rename(&session, "pages/A.md", "pages/B.md");
    queue(&mut session, CHANGED, &["pages/B.md"]);
    edit(&mut session, "b", TWO);
    tick(&mut session);
    edit(&mut session, "b", TWO);
    drain(&mut session);

    assert_permanent(&session, ONE.id, "b");
    let copies = conflict_copies(&session, "pages");
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(copies[0].contains("unsaved unsaved "), "{copies:?}");
}

#[test]
fn owner_which_was_never_saved_keeps_its_id() {
    let mut session = SWAP.session();
    let a = PageKey::from_name("a");
    let page = session.executor.document.get_page_mut(&a);
    page.unwrap().file_signature = None;
    std::fs::remove_file(session.root.join("pages/A.md")).unwrap();
    write(
        &session,
        "pages/B.md",
        &format!("- copy\n  id:: {}\n", ONE.id),
    );

    changed(&mut session, "pages/B.md");

    assert_permanent(&session, ONE.id, "a");
    assert_eq!(text_of(&session, "b").as_deref(), Some("copy"));
}

#[test]
fn owner_saved_just_before_the_event_is_compared_with_its_save() {
    for swap in [false, true] {
        let mut session = SWAP.session();
        session.key = PageKey::from_name("a");
        edit(&mut session, "a", ONE);
        session.save();
        if swap {
            SWAP.rename_files(&session);
        } else {
            // A real copy of the saved file.
            let saved = session.file("pages/A.md");
            write(&session, "pages/B.md", &saved);
        }

        changed(&mut session, "pages/B.md");

        let expected = if swap { ("b", "a") } else { ("a", "b") };
        assert_eq!(page_of(&session, ONE.id).as_deref(), Some(expected.0));
        if swap {
            assert_permanent(&session, TWO.id, expected.1);
        }
    }
}

#[test]
fn dirty_owner_moved_to_another_folder_continues_without_a_copy() {
    let mut session = SWAP.session();
    edit(&mut session, "a", ONE);
    rename(&session, "pages/A.md", "kb/A.md");
    write(&session, "pages/B.md", &ONE.content());

    queue(&mut session, CHANGED, &["pages/B.md"]);
    queue(&mut session, CHANGED, &["kb/A.md"]);
    drain(&mut session);

    assert_eq!(conflict_copies(&session, "pages"), Vec::<String>::new());
    assert_eq!(conflict_copies(&session, "kb"), Vec::<String>::new());
    assert_permanent(&session, ONE.id, "a");
    let block = session.executor.document.get_block(&block_id(ONE.id));
    let unsaved = format!("unsaved {}", ONE.text);
    assert_eq!(block.unwrap().text_content(), unsaved);
}

#[test]
fn unavailable_mount_does_not_count_as_a_deleted_file() {
    for claim in [
        format!("- new\n  id:: {X}\n"),
        "alias:: k\n\n- new\n".into(),
    ] {
        let owner = format!("- there\n  id:: {X}\n");
        let files = [("kb/K.md", owner.as_str()), ("pages/A.md", "- a\n")];
        let mut session = Session::with_files(&files, "a");
        let page = session
            .executor
            .document
            .get_page(&PageKey::from_name("k"))
            .unwrap();
        let path = page_file_path_for_page(page, &session.root, &session.config.persistence, false);
        assert!(path.unwrap().exists());
        // The drive with the mount is disconnected.
        std::fs::rename(session.root.join("kb"), session.root.join("gone")).unwrap();
        write(&session, "pages/N.md", &claim);

        // The mount configuration cannot be loaded for the watcher's own
        // conversion any more.
        let path = session.root.join("pages/N.md");
        session
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified("n".to_string(), path));
        drain(&mut session);

        assert_permanent(&session, X, "k");
    }
}

const ROOT: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const CHILD: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

fn tree() -> String {
    format!("- root\n  id:: {ROOT}\n    - child number one\n      id:: {CHILD}\n")
}

/// `a` with the excerpt of `ROOT` open and the cursor on `CHILD`, and `b`.
fn excerpt_session(b: &str) -> Session {
    let tree = tree();
    let files = [("pages/A.md", tree.as_str()), ("pages/B.md", b)];
    let mut session = Session::with_files(&files, "a");
    let open = Command::OpenPageByName { query: "A".into() };
    assert!(session.executor.execute(open).success);
    session.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id(ROOT)),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(session.executor.execute(Command::OpenBlockExcerpt).success);
    session.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id(CHILD), 0),
        char_selection: None,
    });
    session
}

fn assert_excerpt(session: &Session, page: &str, cursor: BlockId, case: &str) {
    let expected = ViewMode::BlockExcerpt {
        source_page: PageKey::from_name(page),
        root_block_id: block_id(ROOT),
    };
    assert_eq!(session.executor.view_mode, expected, "{case}");
    let EditorMode::Edit { cursor: found, .. } = session.executor.editor_mode() else {
        panic!("edit mode expected: {case}");
    };
    assert_eq!(found.block_id, cursor, "{case}");
}

/// Finding 3a: the excerpt moves to `b` with the swap of both files.
#[test]
fn excerpt_cursor_stays_under_the_root_which_moves() {
    for b in ["- other\n", "- child number one\n"] {
        let mut session = excerpt_session(b);
        write(&session, "pages/A.md", b);
        write(&session, "pages/B.md", &tree());

        changed(&mut session, "pages/B.md");

        assert_excerpt(&session, "b", block_id(CHILD), b);
    }
}

#[test]
fn excerpt_cursor_goes_to_the_root_if_its_block_left_it() {
    let mut session = excerpt_session("- other\n");
    // The child moves out, a block with its text stays.
    let child = format!("- child number one\n  id:: {CHILD}\n");
    write(&session, "pages/A.md", "- child number one\n");
    write(
        &session,
        "pages/B.md",
        &format!("- root\n  id:: {ROOT}\n{child}"),
    );

    changed(&mut session, "pages/B.md");

    assert_excerpt(&session, "b", block_id(ROOT), "left the root");
}

/// Finding 3b: the root moves into a file which is not loaded yet.
#[test]
fn excerpt_follows_its_root_into_a_new_file() {
    let mut session = excerpt_session("- other\n");
    write(&session, "pages/A.md", "- child number one\n");
    write(&session, "pages/C.md", &tree());

    changed(&mut session, "pages/C.md");

    assert_excerpt(&session, "c", block_id(CHILD), "new file");
}

/// The source file is replaced before the root's new page is loaded, so the
/// selection is lost in between.
#[test]
fn excerpt_selects_its_root_if_the_source_file_is_reported_first() {
    for destination in ["pages/B.md", "pages/C.md"] {
        for edit in [true, false] {
            let case = format!("{destination}, edit: {edit}");
            let mut session = excerpt_session("- other\n");
            if !edit {
                assert!(
                    session
                        .executor
                        .execute(Command::EnterSelectionMode)
                        .success
                );
            }
            write(&session, "pages/A.md", "- child number one\n");
            write(&session, destination, &tree());

            queue(&mut session, CHANGED, &["pages/A.md"]);
            queue(&mut session, CHANGED, &[destination]);
            drain(&mut session);

            let page = if destination == "pages/B.md" {
                "b"
            } else {
                "c"
            };
            let expected = ViewMode::BlockExcerpt {
                source_page: PageKey::from_name(page),
                root_block_id: block_id(ROOT),
            };
            assert_eq!(session.executor.view_mode, expected, "{case}");
            let selected = session.executor.editor_mode().selected_block();
            assert_eq!(selected, Some(block_id(ROOT)), "{case}");
        }
    }
}

#[test]
fn excerpt_in_the_inactive_pane_follows_its_root() {
    for new_file in [false, true] {
        let case = format!("new file: {new_file}");
        let mut session = SWAP.session();
        let tree = tree();
        write(&session, "pages/A.md", &tree);
        changed(&mut session, "pages/A.md");
        let target = ViewTarget::BlockExcerpt {
            source_page: PageKey::from_name("a"),
            root_block_id: block_id(ROOT),
        };
        let selected = EditorMode::Select {
            selected_block: Some(block_id(CHILD)),
            multi_block_selection: None,
            table_row_selection: None,
        };
        let state = ViewState::new(selected, 0, None);
        session
            .executor
            .pane_state
            .set_reference(PaneViewState::new(target, state));
        // An inactive pane holds no cursor.
        let pane = session.executor.pane_state.pane(PaneId::Reference).unwrap();
        assert_eq!(pane.state.editor_mode.selected_block(), None);

        let destination = if new_file { "pages/C.md" } else { "pages/B.md" };
        write(&session, "pages/A.md", "- other\n");
        write(&session, destination, &tree);
        changed(&mut session, destination);

        let pane = session.executor.pane_state.pane(PaneId::Reference).unwrap();
        let expected = ViewTarget::BlockExcerpt {
            source_page: PageKey::from_name(if new_file { "c" } else { "b" }),
            root_block_id: block_id(ROOT),
        };
        assert_eq!(pane.target, expected, "{case}");
    }
}

/// `b` takes `x` from `a` and has the alias of `c`; it is deleted and created
/// again before the retry.
#[test]
fn rejected_file_which_is_created_again_is_reported_again() {
    let source = format!("- keep\n- moved\n  id:: {X}\n");
    let files = [
        ("pages/A.md", source.as_str()),
        ("pages/C.md", "alias:: z\n\n- c\n"),
    ];
    let mut session = Session::with_files(&files, "a");
    let target = format!("alias:: z\n\n- moved\n  id:: {X}\n");
    write(&session, "pages/A.md", "- keep\n");
    write(&session, "pages/B.md", &target);
    changed(&mut session, "pages/B.md");
    assert!(session.runtime_state.flash_message.is_some());
    session.runtime_state.flash_message = None;

    std::fs::remove_file(session.root.join("pages/B.md")).unwrap();
    queue(
        &mut session,
        EventKind::Remove(RemoveKind::File),
        &["pages/B.md"],
    );
    drain(&mut session);
    write(&session, "pages/B.md", &target);
    changed(&mut session, "pages/B.md");

    assert!(session.runtime_state.flash_message.is_some());
}
