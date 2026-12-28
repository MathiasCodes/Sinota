//! Pages which cannot be saved (`spec/96-file-reload.md` §4.4): autosave, the
//! save before a Git command and shutdown.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::*;
use crate::app::runtime::background_tick::process_background_tick;
use crate::app::runtime::input_dispatch::commands::dispatch_key_action;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::save_alert::alert_frame_drawn;
use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::app::runtime::shutdown::process_shutdown;
use crate::core::commands::Command;
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
use crate::core::persistence::{
    load_document, recover_dirty_pages, recovery_artifact_path_for_tests,
};
use crate::ui::command_list::CommandListState;
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::{KeyAction, Keymap};
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

#[path = "save_failure_sync_tests.rs"]
mod sync_tests;

/// Loaded pages "Good", "Bad" (a folder takes the place of its file, so writing
/// fails) and "Worse" (its mount is gone, so preparing fails), all unsaved.
struct Fixture {
    workspace: tempfile::TempDir,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
}

const GOOD: &str = "Good";
const BAD: &str = "Bad";
const WORSE: &str = "Worse";

impl Fixture {
    fn new() -> Self {
        let mut fixture = Self::load(&[GOOD, BAD, WORSE]);
        for name in [GOOD, BAD, WORSE] {
            fixture.edit(name, "edited");
        }
        fixture.block_file(BAD);
        fixture.remove_mount_of(WORSE);
        fixture
    }

    fn load(names: &[&str]) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        fs::create_dir_all(workspace.path().join("pages")).unwrap();
        for name in names {
            let path = workspace.path().join("pages").join(format!("{name}.md"));
            fs::write(path, format!("- {name}\n")).unwrap();
        }
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.editor.auto_save_idle_seconds = 0;
        config.git.auto_commit_push_on_autosave = true;
        let document = load_document(workspace.path(), &config).unwrap();
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = document;
        executor
            .set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
        Fixture {
            workspace,
            config,
            executor,
            runtime_state,
            link_index,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.workspace
            .path()
            .join("pages")
            .join(format!("{name}.md"))
    }

    /// Put a folder in place of the file of a page without a known file.
    fn block_file(&mut self, name: &str) {
        let page = self.executor.document.get_page_mut(&key(name)).unwrap();
        page.file_signature = None;
        page.last_local_save_signature = None;
        page.mtime = None;
        fs::remove_file(self.path(name)).unwrap();
        fs::create_dir(self.path(name)).unwrap();
    }

    fn remove_mount_of(&mut self, name: &str) {
        let page = self.executor.document.get_page_mut(&key(name)).unwrap();
        page.origin = crate::core::document::PageOrigin::Mounted {
            mount_alias: "gone".to_string(),
            relative_path: format!("{name}.md").into(),
        };
    }

    fn restore_mount_of(&mut self, name: &str) {
        let page = self.executor.document.get_page_mut(&key(name)).unwrap();
        page.origin = crate::core::document::PageOrigin::LocalNormal;
    }

    fn edit(&mut self, name: &str, text: &str) {
        let block = self
            .executor
            .document
            .get_page(&key(name))
            .unwrap()
            .root_blocks[0];
        let block = self.executor.document.get_block_mut(&block).unwrap();
        block.insert_text(0, &format!("{text} "));
        self.executor.document.mark_page_dirty(&key(name));
        self.runtime_state.last_change_time = Some(Instant::now());
    }

    fn autosave(&mut self) {
        maybe_schedule_autosave(
            &self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
        );
        flush_autosave_pipeline(
            &self.config,
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    /// Let the next attempt of every failed page be due.
    fn retry_now(&mut self) {
        for record in self.runtime_state.save_failures.values_mut() {
            record.retry_at = Instant::now();
        }
    }

    fn git_command(&mut self) {
        self.dispatch(Command::GitCommit);
    }

    fn dispatch(&mut self, command: Command) {
        let mut should_render = false;
        dispatch_key_action(
            KeyAction::Command(command),
            &mut Keymap::arrow_first(),
            &mut self.executor,
            &mut self.runtime_state,
            &mut QuickOpenState::new(20),
            &mut CommandListState::new(),
            &mut WorkspaceSwitcherState::new(),
            &mut RenamePageDialogState::new(),
            &mut DeletePageDialogState::new(),
            &mut MovePageToWorkspaceDialogState::new(),
            &[],
            self.workspace.path(),
            &self.config,
            None,
            80,
            &mut should_render,
        );
    }

    fn dirty(&self, name: &str) -> bool {
        self.executor.document.get_page(&key(name)).unwrap().dirty
    }

    fn saved(&self, name: &str) -> bool {
        !self.dirty(name)
            && fs::read_to_string(self.path(name)).is_ok_and(|content| content.contains("edited"))
    }

    /// The alert of a frame drawn now, unless it has been drawn before.
    fn take_alert(&mut self) -> Option<String> {
        let status = self.executor.status_alert().map(|a| a.message.as_str());
        alert_frame_drawn(&mut self.runtime_state, status, usize::MAX);
        self.runtime_state.flash_message.take()
    }
}

fn key(name: &str) -> PageKey {
    PageKey::from_name(name)
}

/// The alert of one autosave for "Bad" and "Worse".
fn both_failed(message: &str) -> bool {
    message.contains("\"Bad\"") && message.contains(": 1.")
}

#[test]
fn autosave_writes_the_other_pages_and_retries_the_failed_ones() {
    let mut fixture = Fixture::new();

    fixture.autosave();

    assert!(fixture.saved(GOOD));
    assert!(fixture.dirty(BAD) && fixture.dirty(WORSE));
    assert!(fixture.runtime_state.last_change_time.is_some());
    assert!(fixture.runtime_state.pending_local_saves.is_empty());
    let alert = fixture.take_alert().unwrap();
    assert!(both_failed(&alert), "{alert}");
    let status = fixture.executor.status_alert().unwrap();
    assert!(format!("{status:?}").contains("Bad"), "{status:?}");
    let retry_at = fixture.runtime_state.save_failures.clone();
    assert_eq!(retry_at.len(), 2);

    // Neither a tick nor an edit attempts the failed pages before their time.
    fixture.autosave();
    fixture.edit(BAD, "again");
    fixture.edit(GOOD, "again");
    fixture.autosave();
    assert!(fixture.saved(GOOD));
    assert!(
        fs::read_to_string(fixture.path(GOOD))
            .unwrap()
            .contains("again")
    );
    assert_eq!(fixture.runtime_state.save_failures, retry_at);
    assert_eq!(fixture.take_alert(), None);

    // A due attempt which fails again is not announced again.
    fixture.retry_now();
    fixture.autosave();
    assert!(fixture.dirty(BAD) && fixture.dirty(WORSE));
    assert_eq!(fixture.take_alert(), None);

    // Writable again: saved without a further edit.
    fs::remove_dir(fixture.path(BAD)).unwrap();
    fixture.restore_mount_of(WORSE);
    fixture.retry_now();
    let start = Instant::now();
    while fixture.dirty(BAD) || fixture.dirty(WORSE) {
        assert!(start.elapsed() < Duration::from_secs(10));
        process_persistence_tick(
            &fixture.config,
            fixture.workspace.path(),
            &mut fixture.executor,
            &mut fixture.runtime_state,
            None,
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fixture.saved(BAD) && fixture.saved(WORSE));
    assert!(fixture.runtime_state.save_failures.is_empty());

    // A later failure is announced again.
    fixture.edit(BAD, "later");
    fixture.block_file(BAD);
    fixture.autosave();
    assert!(fixture.take_alert().unwrap().contains("\"Bad\""));
}

#[test]
fn request_prepared_during_a_failing_save_does_not_retry_at_once() {
    let mut fixture = Fixture::new();
    for _ in 0..2 {
        maybe_schedule_autosave(
            &fixture.config,
            fixture.workspace.path(),
            &mut fixture.executor,
            &mut fixture.runtime_state,
        );
    }
    let start = Instant::now();
    while fixture.runtime_state.save_failures.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(10));
        process_autosave_pipeline(
            &fixture.config,
            &mut fixture.executor,
            &mut fixture.runtime_state,
            None,
        );
    }
    let retry_at = fixture.runtime_state.save_failures.clone();
    flush_autosave_pipeline(
        &fixture.config,
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );
    assert_eq!(fixture.runtime_state.save_failures, retry_at);
}

#[test]
fn failed_page_does_not_hold_back_the_git_sync() {
    let mut fixture = Fixture::new();
    fixture.autosave();
    assert!(fixture.runtime_state.pending_autosave_git_sync);

    // Nothing is saved: no sync.
    fixture.runtime_state.pending_autosave_git_sync = false;
    fixture.retry_now();
    fixture.autosave();
    assert!(!fixture.runtime_state.pending_autosave_git_sync);

    // Another page is saved while the failed ones wait.
    fixture.edit(GOOD, "again");
    fixture.autosave();
    assert!(fixture.runtime_state.pending_autosave_git_sync);
}

#[test]
fn git_command_saves_the_other_pages_and_autosave_goes_on_retrying() {
    let mut fixture = Fixture::new();

    fixture.git_command();

    assert!(fixture.saved(GOOD));
    assert!(fixture.dirty(BAD) && fixture.dirty(WORSE));
    let alert = fixture.take_alert().unwrap();
    assert!(both_failed(&alert), "{alert}");

    // The user asks again, so the failure is shown again.
    fixture.git_command();
    assert!(fixture.take_alert().is_some());

    fs::remove_dir(fixture.path(BAD)).unwrap();
    fixture.restore_mount_of(WORSE);
    fixture.retry_now();
    // Without an edit: the persistence tick runs the retry.
    process_persistence_tick(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );
    flush_autosave_pipeline(
        &fixture.config,
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );
    assert!(fixture.saved(BAD) && fixture.saved(WORSE));
}

#[test]
fn shutdown_keeps_exactly_the_unsaved_pages_for_recovery() {
    let mut fixture = Fixture::new();

    process_shutdown(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );

    assert!(fixture.saved(GOOD));
    assert!(fixture.dirty(BAD) && fixture.dirty(WORSE));
    // Restart, with the causes gone.
    fs::remove_dir(fixture.path(BAD)).unwrap();
    let mut document = load_document(fixture.workspace.path(), &fixture.config).unwrap();
    let mut recovered = recover_dirty_pages(&mut document, fixture.workspace.path()).unwrap();
    recovered.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(recovered, [key(BAD), key(WORSE)]);
    for name in [BAD, WORSE] {
        let page = document.get_page(&key(name)).unwrap();
        assert!(page.dirty);
        let text = document
            .get_block(&page.root_blocks[0])
            .unwrap()
            .text_content()
            .to_string();
        assert_eq!(text, format!("edited {name}"));
    }
}

#[test]
fn shutdown_without_a_failure_removes_the_recovery_artifact() {
    let mut fixture = Fixture::load(&[GOOD]);
    fixture.edit(GOOD, "edited");

    process_shutdown(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );

    assert!(!recovery_artifact_path_for_tests(fixture.workspace.path()).exists());
}

#[cfg(unix)]
#[test]
fn external_change_to_a_failed_page_is_noticed() {
    use std::os::unix::fs::PermissionsExt;

    let mut fixture = Fixture::load(&[GOOD]);
    let pages = fixture.workspace.path().join("pages");
    let set_mode = |mode| fs::set_permissions(&pages, fs::Permissions::from_mode(mode)).unwrap();
    fixture.edit(GOOD, "edited");
    set_mode(0o555);
    // Privileged users write regardless.
    if fs::write(pages.join("probe"), "x").is_ok() {
        set_mode(0o755);
        return;
    }

    fixture.autosave();
    set_mode(0o755);
    assert!(fixture.dirty(GOOD));
    assert!(fixture.runtime_state.pending_local_saves.is_empty());

    fs::write(fixture.path(GOOD), "- external\n").unwrap();
    fixture
        .runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key(GOOD).as_str().to_string(),
            fixture.path(GOOD),
        ));
    process_background_tick(
        &mut fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        &fixture.link_index,
        None,
    );

    assert!(!fixture.dirty(GOOD));
    assert!(fixture.take_alert().unwrap().contains("(conflict "));
    process_persistence_tick(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );
}

#[test]
fn failures_of_removed_and_conflicted_pages_are_forgotten() {
    let mut fixture = Fixture::new();
    fixture.autosave();

    register_save_conflict(
        &mut fixture.runtime_state,
        &key(BAD),
        crate::core::persistence::SaveConflictKind::Modified,
    );
    fixture.executor.document.mark_page_clean(&key(WORSE));
    process_autosave_pipeline(
        &fixture.config,
        &mut fixture.executor,
        &mut fixture.runtime_state,
        None,
    );

    assert!(fixture.runtime_state.save_failures.is_empty());
}
