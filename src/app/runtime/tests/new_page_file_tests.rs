//! A page which was never saved does not replace a file of its name, and no
//! own save costs text (`spec/96-file-reload.md` §4.2 to §4.4). Everything runs
//! through the runtime ticks.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::process_background_tick;
use crate::app::runtime::input_dispatch::commands::dispatch_key_action;
use crate::app::runtime::input_dispatch::dialogs::{
    DialogDispatchContext, dispatch_dialog_key_event_with_keymap,
};
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::save_pipeline::maybe_schedule_autosave;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor, StatusAlertLevel};
use crate::core::config::AppConfig;
use crate::core::document::{BlockId, LineEnding, PageKey, PageOrigin};
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
use crate::core::persistence::save_dirty_pages;
use crate::core::view_mode::ViewMode;
use crate::core::workspace_state::WorkspaceState;
use crate::ui::command_list::CommandListState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::{KeyAction, Keymap};
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

const FOREIGN: &str = "- foreign\n";

struct Fixture {
    workspace: tempfile::TempDir,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
    key: PageKey,
    block: BlockId,
}

impl Fixture {
    /// A new page "Alpha" with `text`, never saved.
    fn new(text: &str) -> Self {
        Self::with_page("Alpha", text)
    }

    fn with_page(name: &str, text: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.editor.auto_save_idle_seconds = 0;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor
            .set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
        let key = executor
            .document
            .get_or_create_page(name.to_string())
            .key
            .clone();
        // The tests compare whole files, also on Windows.
        let page = executor.document.get_page_mut(&key).unwrap();
        page.line_ending = LineEnding::Lf;
        let block = executor.document.create_block_with_text(text);
        assert!(executor.document.add_root_block_to_page(&key, block));
        executor.document.mark_page_dirty(&key);
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
        Fixture {
            workspace,
            config,
            executor,
            runtime_state,
            link_index,
            key,
            block,
        }
    }

    fn path(&self) -> PathBuf {
        self.workspace.path().join("pages/Alpha.md")
    }

    fn write_file(&self, content: &str) {
        fs::create_dir_all(self.path().parent().unwrap()).unwrap();
        fs::write(self.path(), content).unwrap();
    }

    fn file(&self) -> String {
        fs::read_to_string(self.path()).unwrap()
    }

    fn edit(&mut self, text: &str) {
        let block = self.executor.document.get_block_mut(&self.block).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, text);
        self.executor.document.mark_page_dirty(&self.key);
    }

    fn background_tick(&mut self) {
        process_background_tick(
            &mut self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
            &self.link_index,
            None,
        );
    }

    fn persistence_tick(&mut self) {
        process_persistence_tick(
            &self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    /// Wait until the running autosave has been applied.
    fn finish_autosave(&mut self) {
        let start = Instant::now();
        while !self.runtime_state.pending_local_saves.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(2));
            crate::app::runtime::save_pipeline::process_autosave_pipeline(
                &self.config,
                &mut self.executor,
                &mut self.runtime_state,
                None,
            );
        }
    }

    fn autosave(&mut self) {
        self.persistence_tick();
        self.finish_autosave();
    }

    fn modified_event(&mut self) {
        let event = FileEvent::Modified(self.key.as_str().to_string(), self.path());
        self.runtime_state.pending_file_events.push_back(event);
        self.background_tick();
    }

    fn git_command(&mut self) {
        dispatch_key_action(
            KeyAction::Command(Command::GitCommit),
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
            &mut false,
        );
    }

    fn copies(&self) -> Vec<String> {
        fs::read_dir(self.workspace.path().join("pages"))
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("(conflict "))
            .map(|path| fs::read_to_string(path).unwrap())
            .collect()
    }

    fn page_text(&self) -> String {
        let page = self.executor.document.get_page(&self.key).unwrap();
        let block = self.executor.document.get_block(&page.root_blocks[0]);
        block.unwrap().text_content()
    }

    fn dirty(&self) -> bool {
        self.executor.document.get_page(&self.key).unwrap().dirty
    }

    fn warning(&self) -> Option<&str> {
        self.executor
            .status_alert()
            .filter(|alert| alert.level == StatusAlertLevel::Warning)
            .map(|alert| alert.message.as_str())
    }

    fn assert_both_kept(&self, label: &str) {
        assert_eq!(self.file(), FOREIGN, "{label}");
        assert_eq!(self.copies(), ["- local\n"], "{label}");
        assert_eq!(self.page_text(), "foreign", "{label}");
        assert!(!self.dirty(), "{label}");
        let warning = self.warning().expect(label);
        assert!(warning.contains("\"Alpha\""), "{label}: {warning}");
        assert!(warning.contains("Alpha (conflict "), "{label}: {warning}");
    }

    fn assert_loaded_quietly(&self, label: &str) {
        assert_eq!(self.file(), FOREIGN, "{label}");
        assert!(self.copies().is_empty(), "{label}");
        assert_eq!(self.page_text(), "foreign", "{label}");
        assert!(!self.dirty(), "{label}");
        assert_eq!(self.warning(), None, "{label}");
    }
}

type Detect = fn(&mut Fixture);

fn detections() -> [(&'static str, Detect); 3] {
    [
        ("autosave", |fixture| {
            fixture.autosave();
            fixture.background_tick();
        }),
        ("event", Fixture::modified_event),
        ("git command", |fixture| {
            fixture.git_command();
            fixture.background_tick();
        }),
    ]
}

#[test]
fn new_page_with_text_keeps_the_file_and_its_own_text() {
    for (label, detect) in detections() {
        let mut fixture = Fixture::new("local");
        fixture.write_file(FOREIGN);

        detect(&mut fixture);

        fixture.assert_both_kept(label);
    }
}

#[test]
fn new_page_without_text_loads_the_file() {
    for text in ["", "  "] {
        for (label, detect) in detections() {
            let mut fixture = Fixture::new(text);
            fixture.write_file(FOREIGN);

            detect(&mut fixture);

            fixture.assert_loaded_quietly(&format!("{label} {text:?}"));
        }
    }
}

#[test]
fn file_holding_the_page_is_its_base() {
    for (label, detect) in detections() {
        let mut fixture = Fixture::new("local");
        fixture.write_file("- local\n");

        detect(&mut fixture);
        fixture.edit("later");
        fixture.autosave();
        fixture.background_tick();

        assert_eq!(fixture.file(), "- later\n", "{label}");
        assert!(fixture.copies().is_empty(), "{label}");
        assert_eq!(fixture.warning(), None, "{label}");
        assert!(!fixture.dirty(), "{label}");
    }
}

#[test]
fn event_for_a_file_holding_the_page_sets_the_base_before_a_later_edit() {
    let mut fixture = Fixture::new("local");
    fixture.write_file("- local\n");

    fixture.modified_event();
    fixture.edit("later");
    fixture.autosave();

    assert_eq!(fixture.file(), "- later\n");
    assert!(fixture.copies().is_empty());
}

#[test]
fn first_save_of_a_page_without_a_file_writes_it() {
    let mut fixture = Fixture::new("local");
    fixture.autosave();
    assert_eq!(fixture.file(), "- local\n");
    assert!(!fixture.dirty());

    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let name = crate::core::journal::format_journal_filename(date);
    let mut journal = Fixture::with_page(&name, "local");
    journal.autosave();
    let file = journal.workspace.path().join(format!("journals/{name}.md"));
    assert_eq!(fs::read_to_string(file).unwrap(), "- local\n");

    let mount = tempfile::tempdir().unwrap();
    let mut mounted = Fixture::new("local");
    let mounts = mounted.workspace.path().join(".sinota/mounts.toml");
    fs::create_dir_all(mounts.parent().unwrap()).unwrap();
    let path = crate::core::mounts::path_to_toml_string_for_tests(mount.path());
    fs::write(mounts, format!("[mounts.kb]\npath = {path}\n")).unwrap();
    let key = mounted.key.clone();
    mounted.executor.document.get_page_mut(&key).unwrap().origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "new/Alpha.md".into(),
    };
    mounted.autosave();
    assert!(
        mounted.runtime_state.save_failures.is_empty(),
        "{:?}",
        mounted.runtime_state.save_failures
    );
    let file = mount.path().join("new/Alpha.md");
    assert_eq!(fs::read_to_string(file).unwrap(), "- local\n");
}

#[test]
fn restored_older_content_is_not_overwritten_before_its_event() {
    let mut fixture = Fixture::new("first");
    fixture.autosave();
    fixture.edit("second");
    save_dirty_pages(
        &mut fixture.executor.document,
        fixture.workspace.path(),
        &fixture.config,
    )
    .unwrap();

    fixture.write_file("- first\n");
    fixture.edit("third");
    fixture.autosave();

    assert_eq!(fixture.file(), "- first\n");
    fixture.background_tick();
    assert_eq!(fixture.copies(), ["- third\n"]);
}

#[test]
fn typing_during_an_autosave_is_saved_without_a_copy() {
    let mut fixture = Fixture::new("first");
    let schedule = |fixture: &mut Fixture| {
        maybe_schedule_autosave(
            &fixture.config,
            fixture.workspace.path(),
            &mut fixture.executor,
            &mut fixture.runtime_state,
        );
    };
    schedule(&mut fixture);
    fixture.edit("second");
    schedule(&mut fixture);
    fixture.finish_autosave();
    assert_eq!(fixture.file(), "- first\n");
    assert!(fixture.dirty());

    fixture.autosave();
    fixture.background_tick();

    assert_eq!(fixture.file(), "- second\n");
    assert!(!fixture.dirty());
    assert!(fixture.copies().is_empty());
    assert_eq!(fixture.warning(), None);
}

#[test]
fn file_replaced_before_the_completion_is_loaded_without_a_copy() {
    let mut fixture = Fixture::new("first");
    fixture.autosave();
    fixture.edit("second");
    maybe_schedule_autosave(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );
    let start = Instant::now();
    while fixture.file() != "- second\n" {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    }
    // Another program replaces the file before the completion is applied.
    fixture.write_file(FOREIGN);
    fixture.modified_event();
    assert_eq!(fixture.page_text(), "second");
    fixture.finish_autosave();
    fixture.background_tick();
    assert_eq!(fixture.page_text(), "foreign");
    assert!(fixture.copies().is_empty());

    // The reload has replaced the blocks of the page.
    fixture.block = fixture
        .executor
        .document
        .get_page(&fixture.key)
        .unwrap()
        .root_blocks[0];
    fixture.edit("third");
    fixture.autosave();
    fixture.background_tick();

    assert_eq!(fixture.file(), "- third\n");
    assert!(fixture.copies().is_empty());
    assert!(!fixture.dirty());
}

#[test]
fn deleting_a_new_page_waits_for_its_first_autosave() {
    let mut fixture = Fixture::new("local");
    fixture.config.persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    fixture.executor.set_persistence_context(
        fixture.workspace.path().to_path_buf(),
        fixture.config.persistence.clone(),
    );
    fixture.executor.view_mode = ViewMode::single_page(fixture.key.clone());
    maybe_schedule_autosave(
        &fixture.config,
        fixture.workspace.path(),
        &mut fixture.executor,
        &mut fixture.runtime_state,
    );

    let workspace_dir = fixture.workspace.path().to_path_buf();
    let mut delete_page_dialog = DeletePageDialogState::new();
    delete_page_dialog.open("Alpha".to_string(), false);
    let mut context = DialogDispatchContext {
        executor: &mut fixture.executor,
        config: &fixture.config,
        runtime_state: &mut fixture.runtime_state,
        workspace_state: &mut WorkspaceState::default(),
        quick_open: &mut QuickOpenState::new(20),
        workspace_dir: &workspace_dir,
        workspace_state_path: &workspace_dir.join("workspaces.toml"),
        rename_page_dialog: &mut RenamePageDialogState::new(),
        delete_page_dialog: &mut delete_page_dialog,
        move_page_dialog: &mut MovePageToWorkspaceDialogState::new(),
        workspace_switcher: &mut WorkspaceSwitcherState::new(),
        pending_workspace_switch: &mut None,
        should_quit: &mut false,
    };
    assert!(dispatch_dialog_key_event_with_keymap(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &Keymap::arrow_first(),
        &mut context,
    ));
    // The deletion has waited for the autosave; without that it races with it.
    assert!(fixture.runtime_state.pending_local_saves.is_empty());
    fixture.finish_autosave();
    fixture.autosave();
    fixture.background_tick();

    assert!(!fixture.path().exists());
    assert!(fixture.executor.document.get_page(&fixture.key).is_none());
}

#[test]
fn deletion_event_leaves_a_never_saved_page() {
    for dirty in [true, false] {
        let mut fixture = Fixture::new("local");
        if !dirty {
            fixture.executor.document.mark_page_clean(&fixture.key);
        }
        let event = FileEvent::Deleted(fixture.key.as_str().to_string());
        fixture.runtime_state.pending_file_events.push_back(event);

        for _ in 0..3 {
            fixture.background_tick();
        }

        assert_eq!(fixture.page_text(), "local", "dirty: {dirty}");
        assert_eq!(fixture.dirty(), dirty);
        assert!(fixture.runtime_state.pending_file_events.is_empty());
        assert!(fixture.copies().is_empty(), "dirty: {dirty}");
    }
}
