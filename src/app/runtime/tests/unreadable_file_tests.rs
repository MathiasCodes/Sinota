//! A file which exists but cannot be read is neither forgotten nor kept from
//! the user (`spec/96-file-reload.md` §4.1 and §4.3).

use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

use crate::app::runtime::save_alert::alert_frame_drawn;
use crate::app::runtime::save_pipeline::flush_autosave_pipeline;

use super::external_rename_tests::{drain, queue};
use super::*;

fn set_mode(session: &Session, path: &str, mode: u32) {
    let permissions = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(session.root.join(path), permissions).unwrap();
}

/// Whether the file could be made unreadable. Root ignores the mode.
fn lock(session: &Session, path: &str) -> bool {
    set_mode(session, path, 0o000);
    std::fs::read(session.root.join(path)).is_err()
}

fn unlock(session: &Session, path: &str) {
    set_mode(session, path, 0o600);
}

/// Let every waiting retry be due.
fn retry_now(session: &mut Session) {
    let now = Instant::now();
    let runtime_state = &mut session.runtime_state;
    for (_, retry_at) in runtime_state.parked_events.values_mut() {
        *retry_at = now;
    }
    for retry_at in runtime_state.conflict_blocked_pages.values_mut() {
        *retry_at = now;
    }
    for record in runtime_state.save_failures.values_mut() {
        record.retry_at = now;
    }
}

fn autosave(session: &mut Session) {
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
}

fn alert(session: &Session) -> Option<String> {
    session
        .executor
        .status_alert()
        .map(|alert| alert.message.clone())
}

/// Draw the alert and dismiss it.
fn see_alert(session: &mut Session) {
    let message = alert(session);
    alert_frame_drawn(&mut session.runtime_state, message.as_deref(), usize::MAX);
    session.executor.clear_status_alert();
}

#[test]
fn a_change_of_an_unreadable_file_is_applied_once_it_can_be_read() {
    let path = "pages/Foo.md";
    let mut session = Session::new(path, "foo");
    std::fs::write(session.root.join(path), "- other\n").unwrap();
    if !lock(&session, path) {
        return;
    }

    queue(&mut session, CHANGED, &[path]);
    drain(&mut session);
    retry_now(&mut session);
    drain(&mut session);
    assert_eq!(session.page_text(), "text");

    unlock(&session, path);
    retry_now(&mut session);
    drain(&mut session);

    assert_eq!(session.page_text(), "other");
}

#[test]
fn an_unreadable_file_which_vanishes_removes_its_page() {
    let path = "pages/Foo.md";
    let mut session = Session::new(path, "foo");
    if !lock(&session, path) {
        return;
    }
    queue(&mut session, CHANGED, &[path]);
    drain(&mut session);

    std::fs::remove_file(session.root.join(path)).unwrap();
    retry_now(&mut session);
    drain(&mut session);

    assert_eq!(text_of(&session, "foo"), None);
}

#[test]
fn a_new_unreadable_file_is_loaded_once_it_can_be_read() {
    let path = "pages/New.md";
    let mut session = Session::new("pages/Foo.md", "foo");
    std::fs::write(session.root.join(path), "- new\n").unwrap();
    if !lock(&session, path) {
        return;
    }
    queue(&mut session, CREATED, &[path]);
    drain(&mut session);
    assert_eq!(text_of(&session, "new"), None);

    unlock(&session, path);
    retry_now(&mut session);
    drain(&mut session);

    assert_eq!(text_of(&session, "new").as_deref(), Some("new"));
}

/// Locking the folder lets not even the metadata be read.
#[test]
fn a_change_in_a_locked_folder_is_applied_once_it_can_be_read() {
    for (path, key) in [("pages/Foo.md", "foo"), ("pages/New.md", "new")] {
        let mut session = Session::new("pages/Foo.md", "foo");
        std::fs::write(session.root.join(path), "- other\n").unwrap();
        let locked = lock(&session, "pages");

        if locked {
            queue(&mut session, CHANGED, &[path]);
            drain(&mut session);
        }
        set_mode(&session, "pages", 0o700);
        if !locked {
            return;
        }
        retry_now(&mut session);
        drain(&mut session);

        assert_eq!(text_of(&session, key).as_deref(), Some("other"), "{path}");
    }
}

#[test]
fn a_duplicate_which_was_unreadable_once_is_not_retried_for_ever() {
    let path = "pages/New.md";
    let mut session = Session::new("pages/Foo.md", "foo");
    std::fs::write(session.root.join(path), "alias:: foo\n\n- new\n").unwrap();
    if !lock(&session, path) {
        return;
    }
    queue(&mut session, CREATED, &[path]);
    drain(&mut session);

    unlock(&session, path);
    retry_now(&mut session);
    drain(&mut session);

    let message = alert(&session).expect("the duplicate is rejected");
    assert!(message.contains("Import rejected"), "{message}");
    assert!(session.runtime_state.parked_events.is_empty());
    assert!(session.runtime_state.rejected_takeovers.is_empty());
}

#[test]
fn a_file_locked_and_readable_in_turn_is_named_once() {
    let path = "pages/Foo.md";
    let mut session = Session::new(path, "foo");
    session.edit();
    if !lock(&session, path) {
        return;
    }
    autosave(&mut session);
    drain(&mut session);
    assert!(alert(&session).is_some());
    see_alert(&mut session);

    for _ in 0..3 {
        unlock(&session, path);
        retry_now(&mut session);
        drain(&mut session);
        lock(&session, path);
        autosave(&mut session);
        drain(&mut session);
        assert_eq!(alert(&session), None);
    }

    unlock(&session, path);
    retry_now(&mut session);
    drain(&mut session);
    autosave(&mut session);
    assert_eq!(session.file(path), "- edited text\n");
}

#[test]
fn an_unreadable_file_of_a_dirty_page_is_named_once_until_it_is_saved() {
    let path = "pages/Foo.md";
    // Found by the autosave or by the watcher.
    for by_event in [false, true] {
        for external in [None, Some("- other\n")] {
            let case = format!("by_event: {by_event}, {external:?}");
            let mut session = Session::new(path, "foo");
            session.edit();
            if let Some(content) = external {
                std::fs::write(session.root.join(path), content).unwrap();
            }
            if !lock(&session, path) {
                return;
            }

            if by_event {
                queue(&mut session, CHANGED, &[path]);
            } else {
                autosave(&mut session);
            }
            drain(&mut session);
            let message = alert(&session).unwrap_or_else(|| panic!("no alert: {case}"));
            assert!(message.contains("\"Foo\""), "{message}");
            see_alert(&mut session);

            for _ in 0..3 {
                retry_now(&mut session);
                queue(&mut session, CHANGED, &[path]);
                drain(&mut session);
                autosave(&mut session);
                assert_eq!(alert(&session), None, "{case}");
            }

            unlock(&session, path);
            retry_now(&mut session);
            drain(&mut session);
            autosave(&mut session);

            let page = session.executor.document.get_page(&session.key).unwrap();
            assert!(!page.dirty, "{case}");
            if let Some(content) = external {
                assert_eq!(session.file(path), content, "{case}");
                assert_eq!(session.page_text(), "other", "{case}");
                assert_eq!(
                    session.conflict_copy("pages").as_deref(),
                    Some("- edited text\n"),
                    "{case}"
                );
            } else {
                assert_eq!(session.file(path), "- edited text\n", "{case}");
                assert_eq!(session.conflict_copy("pages"), None, "{case}");
            }
        }
    }
}
