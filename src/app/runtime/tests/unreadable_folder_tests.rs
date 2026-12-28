//! Opening a workspace with folders which cannot be read
//! (`spec/95-persistence.md` §2.1).

#![cfg(unix)]

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use crate::app::runtime::background_tick::process_background_tick;
use crate::app::runtime::conflict_resolution::show_resolved_conflicts;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::recovery_store::take_over_fallbacks;
use crate::app::runtime::save_alert::ALERT_SEPARATOR;
use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::app::runtime::shutdown::process_shutdown;
use crate::app::runtime::state::AppRuntimeState;
use crate::app::workspace_open::{WorkspaceOpenPreparation, prepare_workspace_open};
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::permission_test_support::Unreadable;
use crate::core::persistence::recovery_artifact_path_for_tests;

/// A workspace `ws` with the mount `kb` on the folder `drive` beside it.
struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    config: AppConfig,
}

/// One start of Sinota.
struct Session {
    workspace: PathBuf,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
}

impl Fixture {
    fn new(folders: &[&str]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let root = fs::canonicalize(temp.path()).unwrap();
        for folder in ["ws/journals", "ws/pages", "ws/.sinota", "drive"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for folder in folders {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(
            root.join("ws/.sinota/mounts.toml"),
            "[mounts.kb]\npath = \"../drive\"\n",
        )
        .unwrap();
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.git.enabled = false;
        // Only `Session::autosave` saves.
        config.editor.auto_save_idle_seconds = 10_000;
        Self {
            _temp: temp,
            root,
            config,
        }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn lock(&self, path: &str) -> Option<Unreadable> {
        Unreadable::new(self.path(path))
    }

    /// Open the workspace as a start does.
    fn start(&self) -> Session {
        self.start_with_alert(None)
    }

    /// [`start`](Self::start) after another part of the opening has set `alert`.
    fn start_with_alert(&self, alert: Option<&str>) -> Session {
        let workspace = self.path("ws");
        let WorkspaceOpenPreparation {
            document,
            recovery_fallbacks,
            recovered_conflicts,
            ..
        } = prepare_workspace_open(&workspace, &self.config).unwrap();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.document = document;
        executor.set_persistence_context(workspace.clone(), self.config.persistence.clone());
        let mut runtime_state = AppRuntimeState::new(
            &self.config,
            self.config.visual.clone(),
            &workspace,
            &executor,
        );
        if let Some(alert) = alert {
            executor.set_status_error(alert.to_string());
        }
        show_resolved_conflicts(
            &self.config,
            &workspace,
            &mut executor,
            &mut runtime_state,
            recovered_conflicts,
        );
        take_over_fallbacks(&mut executor, &mut runtime_state, recovery_fallbacks);
        Session {
            workspace,
            config: self.config.clone(),
            executor,
            runtime_state,
        }
    }
}

impl Session {
    fn alert(&self) -> Option<String> {
        let alert = self.executor.status_alert()?;
        Some(alert.message.clone())
    }

    fn text(&self, name: &str) -> String {
        let document = &self.executor.document;
        let page = document.get_page(&PageKey::from_name(name)).unwrap();
        let block = document.get_block(&page.root_blocks[0]).unwrap();
        block.text_content().to_string()
    }

    /// Change the page and store its text, as a tick does.
    fn edit_and_store(&mut self, name: &str) {
        let key = PageKey::from_name(name);
        let document = &mut self.executor.document;
        let block = document.get_page(&key).unwrap().root_blocks[0];
        let block = document.get_block_mut(&block).unwrap();
        block.insert_text(0, "my ");
        document.mark_page_dirty(&key);
        self.runtime_state.recovery.last_snapshot = None;
        process_persistence_tick(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    fn autosave(&mut self) {
        self.config.editor.auto_save_idle_seconds = 0;
        self.runtime_state.last_change_time = Some(Instant::now());
        maybe_schedule_autosave(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
        );
        flush_autosave_pipeline(
            &self.config,
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
        // A file which cannot be read is reported by the next tick.
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index
            .borrow_mut()
            .rebuild_from_document(&self.executor.document);
        process_background_tick(
            &mut self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
            &link_index,
            None,
        );
    }

    fn shut_down(&mut self) {
        process_shutdown(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
        );
    }
}

fn warning(folders: &[&Path]) -> String {
    let named = folders
        .iter()
        .take(3)
        .map(|folder| folder.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    match folders.len().saturating_sub(3) {
        0 => rust_i18n::t!("persistence.alert.unreadable_folders", folders = named),
        count => rust_i18n::t!(
            "persistence.alert.unreadable_folders_more",
            folders = named,
            count = count
        ),
    }
    .to_string()
}

#[test]
fn a_start_names_one_unreadable_folder() {
    let fixture = Fixture::new(&["drive/locked"]);
    let Some(_locked) = fixture.lock("drive/locked") else {
        return;
    };

    let session = fixture.start();

    let expected = warning(&[&fixture.path("drive/locked")]);
    assert_eq!(session.alert(), Some(expected));
}

#[test]
fn a_start_names_three_of_five_unreadable_folders() {
    let folders = ["drive/a", "drive/b", "drive/c", "drive/d", "drive/e"];
    let fixture = Fixture::new(&folders);
    let locks: Vec<_> = folders.iter().map(|folder| fixture.lock(folder)).collect();
    if locks.iter().any(Option::is_none) {
        return;
    }

    let alert = fixture.start().alert().unwrap();

    let paths: Vec<_> = folders.iter().map(|folder| fixture.path(folder)).collect();
    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    assert_eq!(alert, warning(&paths));
    assert!(!alert.contains(paths[3].to_str().unwrap()), "{alert}");
}

#[test]
fn a_start_says_nothing_about_lost_and_found() {
    let fixture = Fixture::new(&["drive/lost+found"]);
    let Some(_locked) = fixture.lock("drive/lost+found") else {
        return;
    };

    assert_eq!(fixture.start().alert(), None);
}

#[test]
fn an_alert_of_the_opening_stays_beside_the_warning() {
    let fixture = Fixture::new(&["drive/locked"]);
    let Some(_locked) = fixture.lock("drive/locked") else {
        return;
    };

    let alert = fixture
        .start_with_alert(Some("Git conflict"))
        .alert()
        .unwrap();

    assert!(alert.contains("Git conflict"), "{alert}");
    assert!(
        alert.contains(&warning(&[&fixture.path("drive/locked")])),
        "{alert}"
    );
}

#[test]
fn an_alert_of_the_opening_stays_beside_a_resolved_conflict() {
    let fixture = Fixture::new(&["drive/locked"]);
    let page = fixture.path("ws/pages/Page.md");
    fs::write(&page, "- text\n").unwrap();
    fixture.start().edit_and_store("Page");
    fs::write(&page, "- other text\n").unwrap();
    let Some(_locked) = fixture.lock("drive/locked") else {
        return;
    };

    let alert = fixture
        .start_with_alert(Some("Git conflict"))
        .alert()
        .unwrap();

    // The alert, the conflict and the folder warning.
    assert_eq!(alert.split(ALERT_SEPARATOR).count(), 3, "{alert}");
    assert!(alert.starts_with("Git conflict"), "{alert}");
}

/// Unsaved text of `name` in `file` survives a crash, after which its `folder`
/// cannot be read.
fn text_in_an_unreadable_folder_is_kept(folder: &str, file: &str, name: &str) {
    let fixture = Fixture::new(&[folder]);
    let file = fixture.path(file);
    fs::write(&file, "- text\n").unwrap();
    fixture.start().edit_and_store(name);
    let artifact = recovery_artifact_path_for_tests(&fixture.path("ws"));
    assert!(artifact.exists());
    let Some(locked) = fixture.lock(folder) else {
        return;
    };

    let mut session = fixture.start();
    assert_eq!(session.text(name), "my text");
    session.autosave();
    let alert = session.alert().unwrap();
    let failed = rust_i18n::t!(
        "persistence.alert.save_failed",
        page = session
            .executor
            .document
            .get_page(&PageKey::from_name(name))
            .unwrap()
            .display_name
            .as_str(),
        error = std::io::Error::from_raw_os_error(13).to_string()
    );
    assert!(alert.contains(failed.as_ref()), "{alert}");
    session.shut_down();
    assert!(artifact.exists());
    drop(locked);
    assert_eq!(fs::read_to_string(&file).unwrap(), "- text\n");

    let mut session = fixture.start();
    assert_eq!(session.text(name), "my text");
    session.autosave();
    assert_eq!(fs::read_to_string(&file).unwrap(), "- my text\n");
}

#[test]
fn unsaved_text_of_a_mounted_page_in_an_unreadable_folder_is_kept() {
    text_in_an_unreadable_folder_is_kept("drive/sub", "drive/sub/Page.md", "Page");
}

#[test]
fn unsaved_text_of_a_journal_in_an_unreadable_folder_is_kept() {
    text_in_an_unreadable_folder_is_kept(
        "ws/journals/2025",
        "ws/journals/2025/2025_01_01.md",
        "2025_01_01",
    );
}
