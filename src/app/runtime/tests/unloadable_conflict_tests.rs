//! Conflicts whose file cannot be loaded: no copy and one error until it can
//! (`spec/96-file-reload.md` §4.3).

use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::save_alert::alert_frame_drawn;
use crate::app::runtime::shutdown::process_shutdown;
use crate::core::persistence::recovery_artifact_path_for_tests;

use super::external_rename_tests::{assert_permanent, drain, queue, tick};
use super::external_takeover_tests::{conflict_copies, pass_retry_interval};
use super::*;

const X: &str = "99999999-9999-4999-8999-999999999999";
const A: &str = "pages/A.md";
const B: &str = "pages/B.md";
const INVALID: &[u8] = &[0xff, 0xfe];
const TAKEN_ALIAS: &[u8] = b"alias:: z\n\n- external\n";

fn changed(session: &mut Session, path: &str, content: &[u8]) {
    std::fs::write(session.root.join(path), content).unwrap();
    queue(session, CHANGED, &[path]);
    drain(session);
}

fn retry(session: &mut Session) {
    pass_retry_interval(session);
    tick(session);
    drain(session);
}

/// Put `text` in front of the last block of the page and keep it unsaved.
fn edit(session: &mut Session, name: &str, text: &str) {
    let key = PageKey::from_name(name);
    let document = &mut session.executor.document;
    let id = *document.get_page(&key).unwrap().root_blocks.last().unwrap();
    document.get_block_mut(&id).unwrap().insert_text(0, text);
    document.mark_page_dirty(&key);
}

/// Draw a frame with the status alert and return what a later alert says.
fn draw(session: &mut Session) -> Option<String> {
    let message = session.executor.status_alert().unwrap().message.clone();
    alert_frame_drawn(&mut session.runtime_state, Some(&message), usize::MAX);
    session.runtime_state.flash_message = None;
    for _ in 0..3 {
        retry(session);
    }
    session.runtime_state.flash_message.clone()
}

fn is_dirty(session: &Session, name: &str) -> bool {
    let key = PageKey::from_name(name);
    session.executor.document.get_page(&key).unwrap().dirty
}

fn two_pages() -> Session {
    Session::with_files(&[(A, "- a\n"), (B, "alias:: z\n\n- b\n")], "a")
}

#[test]
fn an_unloadable_file_gets_one_copy_once_it_can_be_loaded() {
    for (first, second) in [(INVALID, TAKEN_ALIAS), (TAKEN_ALIAS, INVALID)] {
        let mut session = two_pages();
        edit(&mut session, "a", "one ");
        changed(&mut session, A, first);

        for text in ["two ", "three ", "four "] {
            edit(&mut session, "a", text);
            retry(&mut session);
        }
        assert_eq!(
            conflict_copies(&session, "pages"),
            Vec::<String>::new(),
            "{first:?}"
        );
        assert!(is_dirty(&session, "a"));
        assert_eq!(std::fs::read(session.root.join(A)).unwrap(), first);
        process_persistence_tick(
            &session.config,
            &session.root,
            &mut session.executor,
            &mut session.runtime_state,
            None,
        );
        let artifact =
            std::fs::read_to_string(recovery_artifact_path_for_tests(&session.root)).unwrap();
        assert!(artifact.contains("four three two one a"), "{artifact}");

        // Shown again until a frame has drawn it, then once per cause.
        session.runtime_state.flash_message = None;
        retry(&mut session);
        let shown = session.runtime_state.flash_message.clone().unwrap();
        assert!(shown.contains("\"A\""), "{shown}");
        assert_eq!(draw(&mut session), None, "{first:?}");

        std::fs::write(session.root.join(A), second).unwrap();
        retry(&mut session);
        let other = session.runtime_state.flash_message.clone().unwrap();
        assert_ne!(other, shown);
        assert_eq!(draw(&mut session), None, "{second:?}");

        changed(&mut session, A, b"- external\n");
        retry(&mut session);
        assert_eq!(
            conflict_copies(&session, "pages"),
            ["- four three two one a\n"]
        );
        assert!(!is_dirty(&session, "a"));
        let message = &session.executor.status_alert().unwrap().message;
        assert!(message.contains("\"A\""), "{message}");
        assert!(message.contains("A (conflict "), "{message}");

        // A new conflict after the resolved one is reported again.
        edit(&mut session, "a", "again ");
        session.runtime_state.flash_message = None;
        changed(&mut session, A, first);
        retry(&mut session);
        assert!(session.runtime_state.flash_message.is_some(), "{first:?}");
    }
}

#[test]
fn pages_replaced_with_a_rejected_file_get_no_copy() {
    let dirty_sets: [&[&str]; 3] = [&["a"], &["b"], &["a", "b"]];
    for dirty in dirty_sets {
        let source = format!("- keep\n- moved\n  id:: {X}\n");
        let files = [
            (A, source.as_str()),
            ("pages/C.md", "alias:: z\n\n- c\n"),
            (B, "- b\n"),
        ];
        let mut session = Session::with_files(&files, "a");
        for name in dirty {
            edit(&mut session, name, "unsaved ");
        }
        let rejected = "alias:: z\n\n- keep\n";
        let target = format!("- moved\n  id:: {X}\n");
        std::fs::write(session.root.join(A), rejected).unwrap();
        changed(&mut session, B, target.as_bytes());
        for _ in 0..3 {
            retry(&mut session);
        }

        assert_eq!(
            conflict_copies(&session, "pages"),
            Vec::<String>::new(),
            "{dirty:?}"
        );
        for name in dirty {
            assert!(is_dirty(&session, name), "{dirty:?}");
        }
        assert_eq!(
            std::fs::read_to_string(session.root.join(A)).unwrap(),
            rejected
        );
        assert_eq!(
            std::fs::read_to_string(session.root.join(B)).unwrap(),
            target
        );
        assert_eq!(draw(&mut session), None, "{dirty:?}");

        changed(&mut session, A, b"- keep\n");
        retry(&mut session);
        retry(&mut session);

        let copies = conflict_copies(&session, "pages");
        assert_eq!(copies.len(), dirty.len(), "{dirty:?}: {copies:?}");
        assert_permanent(&session, X, "b");
        for name in dirty {
            assert!(!is_dirty(&session, name), "{dirty:?}");
        }
    }
}

#[test]
fn quitting_writes_a_copy_although_the_file_cannot_be_loaded() {
    let mut session = two_pages();
    edit(&mut session, "a", "unsaved ");
    changed(&mut session, A, INVALID);

    process_shutdown(
        &session.config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
    );

    assert_eq!(conflict_copies(&session, "pages"), ["- unsaved a\n"]);
    assert_eq!(std::fs::read(session.root.join(A)).unwrap(), INVALID);
}

const C: &str = "pages/C.md";
const Y: &str = "88888888-8888-4888-8888-888888888888";
const A_NOT_LOADABLE: &str = "\"A\" changed on disk, but the file cannot be loaded";

/// Whether the alert which waits for a frame says that A cannot be loaded.
fn says_a_not_loadable(session: &Session) -> bool {
    let message = session.runtime_state.flash_message.as_deref();
    message.is_some_and(|message| message.contains(A_NOT_LOADABLE))
}

/// Write the new files of A and B and report them in the order `paths`, one
/// per tick. Returns after each tick whether A was said not to be loadable.
fn change_both(session: &mut Session, a: &str, b: &str, paths: [&str; 2]) -> [bool; 2] {
    std::fs::write(session.root.join(A), a).unwrap();
    std::fs::write(session.root.join(B), b).unwrap();
    paths.map(|path| {
        queue(session, CHANGED, &[path]);
        tick(session);
        says_a_not_loadable(session)
    })
}

#[test]
fn a_loadable_page_is_not_reported_with_the_rejected_file_which_took_from_it() {
    for paths in [[A, B], [B, A]] {
        let source = format!("- keep\n- moved\n  id:: {X}\n");
        let files = [
            (A, source.as_str()),
            (C, "alias:: z\n\n- c\n"),
            (B, "- b\n"),
        ];
        let mut session = Session::with_files(&files, "a");
        edit(&mut session, "a", "unsaved ");
        let target = format!("alias:: z\n\n- moved\n  id:: {X}\n");

        let said = change_both(&mut session, "- keep\n", &target, paths);

        assert_eq!(said, [false, false], "{paths:?}");
        if paths == [B, A] {
            // A has been decided by the later event, or is still blocked.
            let key = PageKey::from_name("a");
            assert!(
                !is_dirty(&session, "a")
                    || session
                        .runtime_state
                        .conflict_blocked_pages
                        .contains_key(&key)
            );
        }
        for _ in 0..3 {
            retry(&mut session);
            assert!(!says_a_not_loadable(&session), "{paths:?}");
        }
        assert_eq!(
            conflict_copies(&session, "pages"),
            ["- keep\n- unsaved moved\n"],
            "{paths:?}"
        );
        assert!(!is_dirty(&session, "a"), "{paths:?}");
        let document = &session.executor.document;
        let page = document.get_page(&PageKey::from_name("a")).unwrap();
        assert_eq!(page.root_blocks.len(), 1, "{paths:?}");
    }
}

#[test]
fn a_page_which_cannot_be_loaded_without_a_rejected_one_is_reported() {
    for paths in [[A, B], [B, A]] {
        let a = format!("- keep\n- moved\n  id:: {X}\n");
        let b = format!("- b\n- other\n  id:: {Y}\n");
        let files = [(A, a.as_str()), (C, "alias:: z\n\n- c\n"), (B, b.as_str())];
        let mut session = Session::with_files(&files, "a");
        edit(&mut session, "a", "unsaved ");
        let new_a = format!("- keep\n- other\n  id:: {Y}\n");
        let new_b = format!("alias:: z\n\n- moved\n  id:: {X}\n");

        change_both(&mut session, &new_a, &new_b, paths);
        retry(&mut session);
        retry(&mut session);

        assert!(says_a_not_loadable(&session), "{paths:?}");
        let message = session.runtime_state.flash_message.clone().unwrap();
        assert!(message.contains("\"B\": "), "{message}");
        assert_eq!(conflict_copies(&session, "pages"), Vec::<String>::new());
        assert!(is_dirty(&session, "a"), "{paths:?}");
        let key = PageKey::from_name("a");
        assert!(
            session
                .runtime_state
                .conflict_blocked_pages
                .contains_key(&key)
        );
    }
}

#[test]
fn an_error_which_no_frame_has_drawn_ends_with_its_conflict() {
    // Loaded with a copy, or the file is as before again.
    for resolution in [b"- external\n".as_slice(), b"- a\n"] {
        let mut session = two_pages();
        edit(&mut session, "a", "one ");
        changed(&mut session, A, INVALID);
        assert!(says_a_not_loadable(&session));

        changed(&mut session, A, resolution);
        retry(&mut session);

        assert!(!says_a_not_loadable(&session), "{resolution:?}");
        let alert = session.executor.status_alert();
        assert!(
            alert.is_none_or(|alert| !alert.message.contains(A_NOT_LOADABLE)),
            "{resolution:?}"
        );
        // A frame records nothing for the conflict which is over.
        if let Some(message) = alert.map(|alert| alert.message.clone()) {
            alert_frame_drawn(&mut session.runtime_state, Some(&message), usize::MAX);
        }
        assert!(session.runtime_state.announced_conflicts.is_empty());

        edit(&mut session, "a", "two ");
        changed(&mut session, A, INVALID);
        retry(&mut session);
        assert!(says_a_not_loadable(&session), "{resolution:?}");
    }
}

#[test]
fn a_rejected_file_of_a_new_page_without_text_is_reported_once() {
    let mut session = two_pages();
    let key = PageKey::from_name("a");
    std::fs::remove_file(session.root.join(A)).unwrap();
    let document = &mut session.executor.document;
    let block = document.get_page(&key).unwrap().root_blocks[0];
    document.get_block_mut(&block).unwrap().delete_text(0, 1);
    document.get_page_mut(&key).unwrap().file_signature = None;
    document.mark_page_dirty(&key);

    changed(&mut session, A, TAKEN_ALIAS);
    assert!(session.runtime_state.flash_message.is_some());

    session.runtime_state.flash_message = None;
    session.executor.clear_status_alert();
    for _ in 0..3 {
        session.runtime_state.retry_manager = crate::core::reload::RetryManager::new();
        session
            .runtime_state
            .conflict_blocked_pages
            .insert(key.clone(), std::time::Instant::now());
        retry(&mut session);
    }
    assert_eq!(session.runtime_state.flash_message, None);
    assert!(session.executor.status_alert().is_none());
}
