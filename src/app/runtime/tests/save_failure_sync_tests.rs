//! When pages which cannot be saved hold back the Git sync, and what shutdown
//! keeps of them.

use super::*;
use crate::app::runtime::conflict_resolution::write_copy_or_block;
use crate::app::runtime::save_alert::show_notice;
use crate::core::commands::StatusAlertLevel;
use crate::core::git::GitWorker;

/// "Good" and "Bad", both unsaved; preparing "Bad" fails.
fn good_and_bad() -> Fixture {
    let mut fixture = Fixture::load(&[GOOD, BAD]);
    fixture.edit(GOOD, "edited");
    fixture.edit(BAD, "edited");
    fixture.remove_mount_of(BAD);
    fixture
}

fn tick(fixture: &mut Fixture) {
    process_background_tick(
        &mut fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        &fixture.link_index,
        None,
    );
}

/// Save "Good" again while "Bad" waits, and tell whether a sync was requested.
fn save_good_again(fixture: &mut Fixture) -> bool {
    fixture.runtime_state.pending_autosave_git_sync = false;
    fixture.edit(GOOD, "again");
    fixture.autosave();
    assert!(!fixture.dirty(GOOD));
    fixture.runtime_state.pending_autosave_git_sync
}

#[test]
fn page_edited_during_the_save_of_another_and_failing_does_not_drop_the_sync() {
    let mut fixture = Fixture::load(&[GOOD, BAD]);
    fixture.edit(GOOD, "edited");
    maybe_schedule_autosave(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );
    fixture.edit(BAD, "edited");
    fixture.remove_mount_of(BAD);
    flush_autosave_pipeline(
        &fixture.config,
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );
    assert!(!fixture.runtime_state.pending_autosave_git_sync);

    fixture.autosave();

    assert!(fixture.runtime_state.pending_autosave_git_sync);
    // Requested once.
    fixture.runtime_state.pending_autosave_git_sync = false;
    fixture.retry_now();
    fixture.autosave();
    assert!(!fixture.runtime_state.pending_autosave_git_sync);
}

#[test]
fn conflict_of_a_failed_page_found_by_the_watcher_holds_back_the_sync() {
    let mut fixture = good_and_bad();
    fixture.autosave();
    assert!(fixture.runtime_state.pending_autosave_git_sync);

    // A folder in place of the file: the state on disk cannot be read.
    fixture.restore_mount_of(BAD);
    fs::remove_file(fixture.path(BAD)).unwrap();
    fs::create_dir(fixture.path(BAD)).unwrap();
    let event = FileEvent::Modified(key(BAD).as_str().to_string(), fixture.path(BAD));
    fixture.runtime_state.pending_file_events.push_back(event);
    tick(&mut fixture);
    assert!(
        fixture
            .runtime_state
            .conflict_blocked_pages
            .contains_key(&key(BAD))
    );

    assert!(!save_good_again(&mut fixture));
}

#[test]
fn deletion_of_a_failed_page_waiting_for_confirmation_holds_back_the_sync() {
    let mut fixture = good_and_bad();
    fixture.autosave();

    fixture.restore_mount_of(BAD);
    fs::remove_file(fixture.path(BAD)).unwrap();
    let event = FileEvent::Deleted(key(BAD).as_str().to_string());
    fixture.runtime_state.pending_file_events.push_back(event);

    assert!(!save_good_again(&mut fixture));
}

#[test]
fn waiting_change_of_a_failed_page_holds_back_the_sync_until_handled() {
    let mut fixture = good_and_bad();
    fixture.autosave();

    fixture.restore_mount_of(BAD);
    fs::write(fixture.path(BAD), "- external\n").unwrap();
    let event = FileEvent::Modified(key(BAD).as_str().to_string(), fixture.path(BAD));
    fixture.runtime_state.pending_file_events.push_back(event);

    assert!(!save_good_again(&mut fixture));
    assert!(fixture.dirty(BAD));

    tick(&mut fixture);
    assert!(!fixture.dirty(BAD));
    // A running Git batch keeps the request pending.
    git2::Repository::init(fixture.workspace.path()).unwrap();
    let worker = GitWorker::new(fixture.workspace.path().to_path_buf(), 3600).unwrap();
    worker
        .get_running_flag()
        .store(true, std::sync::atomic::Ordering::SeqCst);
    process_persistence_tick(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        Some(&worker),
    );
    let requested = fixture.runtime_state.pending_autosave_git_sync;
    worker.shutdown();

    assert!(requested);
}

#[test]
fn shutdown_keeps_only_the_failed_page_next_to_conflicted_and_copied_ones() {
    const CHANGED: &str = "Changed";
    const COPIED: &str = "Copied";
    let mut fixture = Fixture::load(&[BAD, CHANGED, COPIED]);
    for name in [BAD, CHANGED, COPIED] {
        fixture.edit(name, "edited");
    }
    fixture.remove_mount_of(BAD);
    fs::write(fixture.path(CHANGED), "- external\n").unwrap();
    fs::write(fixture.path(COPIED), "- external\n").unwrap();
    // The copy of "Copied" exists, its reload has not happened yet.
    write_copy_or_block(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        &fixture.link_index,
        &key(COPIED),
    )
    .unwrap();

    process_shutdown(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );

    fixture.restore_mount_of(BAD);
    let mut document = load_document(fixture.workspace.path(), &fixture.config).unwrap();
    let recovered = recover_dirty_pages(&mut document, fixture.workspace.path()).unwrap();
    assert_eq!(recovered, [key(BAD)]);
}

#[test]
fn sync_starts_once_a_conflict_of_the_same_autosave_is_resolved() {
    const CHANGED: &str = "Changed";
    let mut fixture = Fixture::load(&[GOOD, CHANGED]);
    fixture.edit(GOOD, "edited");
    fixture.edit(CHANGED, "edited");
    fs::write(fixture.path(CHANGED), "- external\n").unwrap();
    fixture.autosave();
    assert!(!fixture.runtime_state.pending_autosave_git_sync);

    tick(&mut fixture);
    assert!(!fixture.dirty(CHANGED));
    // A running Git batch keeps the request pending.
    git2::Repository::init(fixture.workspace.path()).unwrap();
    let worker = GitWorker::new(fixture.workspace.path().to_path_buf(), 3600).unwrap();
    worker
        .get_running_flag()
        .store(true, std::sync::atomic::Ordering::SeqCst);
    process_persistence_tick(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        Some(&worker),
    );
    let requested = fixture.runtime_state.pending_autosave_git_sync;
    worker.shutdown();

    assert!(requested);
}

/// The status alert after a notice which follows the failure of "Bad" and
/// `settle`, with no frame drawn in between.
fn alert_after_a_failure(settle: impl Fn(&mut Fixture)) -> String {
    let mut fixture = good_and_bad();
    fixture.autosave();
    settle(&mut fixture);
    show_notice(
        &mut fixture.executor,
        &mut fixture.runtime_state,
        StatusAlertLevel::Warning,
        "notice".to_string(),
    );
    fixture.executor.status_alert().unwrap().message.clone()
}

#[test]
fn a_page_settled_before_its_alert_was_drawn_is_not_reported_again() {
    let saved = alert_after_a_failure(|fixture| {
        fixture.executor.document.mark_page_clean(&key(BAD));
    });
    let conflicted = alert_after_a_failure(|fixture| {
        register_save_conflict(
            &mut fixture.runtime_state,
            &key(BAD),
            crate::core::persistence::SaveConflictKind::Modified,
        );
    });

    assert_eq!(saved, "notice");
    assert_eq!(conflicted, "notice");
}

#[test]
fn dismissing_clears_the_alerts_not_drawn_yet() {
    let alert = alert_after_a_failure(|fixture| fixture.dispatch(Command::DismissAlerts));

    assert_eq!(alert, "notice");
}

#[test]
fn alert_names_page_and_cause_in_german() {
    assert_eq!(
        rust_i18n::t!(
            "persistence.alert.save_failed",
            locale = "de",
            page = "Bad",
            error = "Ursache"
        ),
        "\"Bad\" konnte nicht gespeichert werden (Ursache)."
    );
    assert_eq!(
        rust_i18n::t!(
            "persistence.alert.save_failed_several",
            locale = "de",
            page = "Bad",
            error = "Ursache",
            count = 2
        ),
        "\"Bad\" konnte nicht gespeichert werden (Ursache). Weitere nicht gespeicherte Seiten: 2."
    );
}
