//! Unsaved text while the workspace is disconnected or cannot be written
//! (`spec/95-persistence.md` §10.4). Unmounting is simulated by renaming the
//! folder.

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use super::*;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::shutdown::process_shutdown;
use crate::app::workspace_open::{WorkspaceOpenPreparation, prepare_workspace_open};
use crate::core::index::LinkIndex;
use crate::core::persistence::{
    ensure_workspace_dir, recovery_artifact_path_for_tests,
    recovery_fallback_folder_for_tests as fallback_folder,
};

/// A session with the unsaved text "my text" on the page A.
struct Session {
    _temp: tempfile::TempDir,
    workspace: PathBuf,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
}

impl Session {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("ws");
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.git.enabled = false;
        config.editor.auto_save_idle_seconds = 10_000;
        ensure_workspace_dir(&workspace, &config).unwrap();
        for name in ["A", "B", "C"] {
            fs::write(workspace.join(format!("pages/{name}.md")), "- text\n").unwrap();
        }
        let mut session = Self::open(temp, workspace, config);
        session.edit("A", "my ");
        session
    }

    fn open(temp: tempfile::TempDir, workspace: PathBuf, config: AppConfig) -> Self {
        let WorkspaceOpenPreparation {
            document,
            recovery_fallbacks,
            ..
        } = prepare_workspace_open(&workspace, &config).unwrap();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.document = document;
        executor.set_persistence_context(workspace.clone(), config.persistence.clone());
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), &workspace, &executor);
        take_over_fallbacks(&mut executor, &mut runtime_state, recovery_fallbacks);
        Session {
            _temp: temp,
            workspace,
            config,
            executor,
            runtime_state,
        }
    }

    /// Without shutting down, as after a crash.
    fn restart(self) -> Self {
        Self::open(self._temp, self.workspace, self.config)
    }

    fn edit(&mut self, name: &str, text: &str) {
        let key = PageKey::from_name(name);
        let document = &mut self.executor.document;
        let block = document.get_page(&key).unwrap().root_blocks[0];
        document.get_block_mut(&block).unwrap().insert_text(0, text);
        document.mark_page_dirty(&key);
    }

    fn text(&self, name: &str) -> String {
        let document = &self.executor.document;
        let page = document.get_page(&PageKey::from_name(name)).unwrap();
        let block = document.get_block(&page.root_blocks[0]).unwrap();
        block.text_content().to_string()
    }

    /// A tick after the time between two snapshots.
    fn tick(&mut self) {
        if self.executor.document.dirty_page_count() > 0 {
            self.runtime_state.recovery.last_snapshot = None;
        }
        process_persistence_tick(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    fn shut_down(&mut self) -> Option<String> {
        process_shutdown(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
        )
    }

    fn alert(&self) -> Option<String> {
        let alert = self.executor.status_alert()?;
        Some(alert.message.clone())
    }

    fn unplugged(&self) -> PathBuf {
        self.workspace.with_extension("unplugged")
    }

    fn disconnect(&self) {
        fs::rename(&self.workspace, self.unplugged()).unwrap();
        fs::create_dir(&self.workspace).unwrap();
    }

    /// With what an earlier start without the drive has created in the folder.
    #[cfg(unix)]
    fn disconnect_from_used_folder(&self) {
        self.disconnect();
        ensure_workspace_dir(&self.workspace, &self.config).unwrap();
        fs::write(self.workspace.join("journals/2026_01_02.md"), "- day\n").unwrap();
    }

    /// A second Sinota with the same workspace.
    fn another(&self) -> Self {
        let temp = tempfile::tempdir().unwrap();
        Self::open(temp, self.workspace.clone(), self.config.clone())
    }

    fn reconnect(&self) {
        fs::remove_dir_all(&self.workspace).unwrap();
        fs::rename(self.unplugged(), &self.workspace).unwrap();
    }

    fn artifact_in_workspace(&self) -> bool {
        recovery_artifact_path_for_tests(&self.workspace).exists()
    }
}

fn fallbacks() -> Vec<PathBuf> {
    let Ok(files) = fs::read_dir(fallback_folder()) else {
        return Vec::new();
    };
    files.map(|file| file.unwrap().path()).collect()
}

/// Nothing can be written to the state folder.
fn block_fallbacks() {
    fs::write(fallback_folder(), "not a folder").unwrap();
}

fn unblock_fallbacks() {
    fs::remove_file(fallback_folder()).unwrap();
}

#[test]
fn a_disconnected_workspace_is_left_alone_and_its_text_survives_a_crash() {
    for snapshot_before in [false, true] {
        let mut session = Session::new();
        if snapshot_before {
            session.tick();
            assert!(session.artifact_in_workspace());
        }
        session.disconnect();
        session.edit("A", "all ");
        session.tick();
        session.tick();

        assert_eq!(fs::read_dir(&session.workspace).unwrap().count(), 0);
        assert_eq!(fallbacks().len(), 1);
        assert_eq!(session.alert(), None);

        session.reconnect();
        let mut session = session.restart();

        assert_eq!(session.text("A"), "all my text");
        assert_eq!(fallbacks().len(), 1);
        session.tick();
        assert!(session.artifact_in_workspace());
        assert_eq!(fallbacks(), Vec::<PathBuf>::new());
        assert_eq!(session.restart().text("A"), "all my text");
    }
}

/// Without folder identities on Windows. There, a drive letter leaves no folder.
#[cfg(unix)]
#[test]
fn a_used_folder_left_behind_is_not_taken_for_the_workspace() {
    let mut session = Session::new();
    session.disconnect_from_used_folder();

    session.tick();

    assert_eq!(fallbacks().len(), 1);
    assert!(!session.artifact_in_workspace());
    assert!(session.shut_down().is_some());
    assert!(!session.workspace.join("pages/A.md").exists());

    session.reconnect();
    assert_eq!(session.restart().text("A"), "my text");
}

/// One or two journals can be those of a start without the drive.
#[cfg(unix)]
#[test]
fn a_workspace_with_journals_alone_is_recognised_by_three_of_them() {
    for (days, recognised) in [(2, false), (3, true)] {
        let session = Session::new();
        for name in ["A", "B", "C"] {
            fs::remove_file(session.workspace.join(format!("pages/{name}.md"))).unwrap();
        }
        for day in 1..=days {
            let journal = format!("journals/2025_01_0{day}.md");
            fs::write(session.workspace.join(journal), "- day\n").unwrap();
        }
        let session = session.restart();
        let is_disconnected = || {
            let document = &session.executor.document;
            is_workspace_disconnected(document, &session.workspace, &session.config.persistence)
        };
        assert!(!is_disconnected());

        session.disconnect_from_used_folder();

        assert_eq!(is_disconnected(), recognised, "{days} journals");
    }
}

#[test]
fn a_workspace_whose_files_were_deleted_is_still_written() {
    let mut session = Session::new();
    for name in ["A", "B", "C"] {
        fs::remove_file(session.workspace.join(format!("pages/{name}.md"))).unwrap();
    }

    session.tick();

    assert!(session.artifact_in_workspace());
    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
}

/// The other Sinota may still be running and write to its artifact again.
#[test]
fn the_artifact_of_another_session_is_never_written() {
    let mut first = Session::new();
    first.disconnect();
    first.tick();
    let of_first = fallbacks();
    first.reconnect();
    let mut second = first.another();
    assert_eq!(second.text("A"), "my text");
    first.disconnect();
    second.edit("A", "not ");

    second.tick();

    assert_eq!(fallbacks().len(), 1);
    assert_ne!(fallbacks(), of_first);
    first.tick();
    assert_eq!(fallbacks().len(), 2);
}

/// One in the page, the other in a conflict copy.
#[test]
fn different_texts_of_two_sessions_are_both_kept() {
    let mut first = Session::new();
    let mut second = first.another();
    second.edit("A", "other ");
    first.disconnect();
    first.tick();
    second.tick();
    assert_eq!(fallbacks().len(), 2);
    first.reconnect();

    let mut third = first.restart();

    assert_eq!(third.text("A"), "other text");
    let alert = third.alert().unwrap();
    assert!(alert.contains("Two sessions"), "{alert}");
    assert_eq!(third.shut_down(), None);
    assert_eq!(fallbacks().len(), 1);

    let mut fourth = third.restart();
    assert_eq!(fourth.text("A"), "other text");
    fourth.tick();
    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
    let texts: Vec<_> = fs::read_dir(fourth.workspace.join("pages"))
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    assert_eq!(texts.len(), 4);
    assert!(texts.iter().any(|text| text.contains("my text")));
}

#[test]
fn a_workspace_connected_again_takes_over() {
    let mut session = Session::new();
    session.disconnect();
    session.tick();
    assert_eq!(fallbacks().len(), 1);

    session.reconnect();
    session.tick();

    assert!(session.artifact_in_workspace());
    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
}

#[test]
fn nothing_is_left_when_nothing_is_unsaved_any_more() {
    let mut session = Session::new();
    session.tick();
    session.disconnect();
    session.tick();
    session
        .executor
        .document
        .mark_page_clean(&PageKey::from_name("A"));

    session.tick();

    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
    // The older artifact on the drive goes as soon as it can be reached.
    session.reconnect();
    assert!(session.artifact_in_workspace());
    session.tick();
    assert!(!session.artifact_in_workspace());
}

/// The recovered text is in a conflict copy, so no page is unsaved.
#[test]
fn a_fallback_whose_text_is_in_a_conflict_copy_is_removed() {
    let mut session = Session::new();
    session.disconnect();
    session.tick();
    session.reconnect();
    fs::write(session.workspace.join("pages/A.md"), "- external\n").unwrap();
    let mut session = session.restart();
    assert_eq!(session.text("A"), "external");
    assert_eq!(session.executor.document.dirty_page_count(), 0);

    session.tick();

    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
    let files = fs::read_dir(session.workspace.join("pages")).unwrap();
    assert_eq!(files.count(), 4);
}

/// Otherwise every opening would recover it again and write another copy.
#[test]
fn an_artifact_whose_text_is_in_a_conflict_copy_is_removed() {
    let mut session = Session::new();
    session.tick();
    fs::write(session.workspace.join("pages/A.md"), "- external\n").unwrap();
    let mut session = session.restart();
    assert_eq!(session.text("A"), "external");
    assert_eq!(session.executor.document.dirty_page_count(), 0);
    assert!(session.artifact_in_workspace());

    session.tick();

    assert!(!session.artifact_in_workspace());
    let session = session.restart();
    let files = fs::read_dir(session.workspace.join("pages")).unwrap();
    assert_eq!(files.count(), 4);
}

/// The crash comes after the file was written, but before the artifact follows.
#[test]
fn an_own_save_right_before_a_crash_is_no_conflict() {
    let mut session = Session::new();
    session.tick();
    let file = session.workspace.join("pages/A.md");
    let artifact = recovery_artifact_path_for_tests(&session.workspace);
    let content = fs::read(&artifact).unwrap();
    assert_eq!(session.shut_down(), None);
    assert!(fs::read_to_string(&file).unwrap().contains("- my text"));
    fs::create_dir_all(artifact.parent().unwrap()).unwrap();
    fs::write(&artifact, content).unwrap();

    let mut session = session.restart();

    assert_eq!(session.text("A"), "my text");
    assert_eq!(session.alert(), None);
    let files = fs::read_dir(session.workspace.join("pages")).unwrap();
    assert_eq!(files.count(), 3);
    session.edit("A", "all ");
    assert_eq!(session.shut_down(), None);
    assert!(fs::read_to_string(&file).unwrap().contains("- all my text"));
}

/// The name of the copy is too long for a file, that of the page is not.
#[test]
fn an_artifact_stays_while_no_conflict_copy_can_be_written() {
    let name = "x".repeat(230);
    let session = Session::new();
    let file = session.workspace.join(format!("pages/{name}.md"));
    fs::write(&file, "- text\n").unwrap();
    let mut session = session.restart();
    session.edit(&name, "my ");
    session.tick();
    fs::write(&file, "- external\n").unwrap();
    let mut session = session.restart();
    assert_eq!(session.text(&name), "my text");

    session.tick();

    assert!(session.artifact_in_workspace());
    assert_eq!(fs::read_to_string(&file).unwrap(), "- external\n");
    assert_eq!(session.restart().text(&name), "my text");
}

/// The artifact of the first session cannot be read when the second one starts.
/// A folder in its place stands in for a file which another program locks.
#[test]
fn an_artifact_which_cannot_be_read_waits_for_a_later_opening() {
    let mut session = Session::new();
    session.tick();
    let artifact = recovery_artifact_path_for_tests(&session.workspace);
    let content = fs::read(&artifact).unwrap();
    fs::remove_file(&artifact).unwrap();
    fs::create_dir(&artifact).unwrap();

    let mut session = session.restart();
    let alert = session.alert().unwrap();
    assert!(alert.contains(artifact.to_str().unwrap()), "{alert}");
    assert_eq!(session.text("A"), "text");

    // Its own text goes elsewhere, and saving everything removes only that.
    session.edit("B", "new ");
    session.tick();
    assert_eq!(fallbacks().len(), 1);
    assert_eq!(session.shut_down(), None);
    assert_eq!(fallbacks(), Vec::<PathBuf>::new());

    fs::remove_dir(&artifact).unwrap();
    fs::write(&artifact, content).unwrap();
    let session = session.restart();
    assert_eq!(session.text("A"), "my text");
    assert_eq!(session.text("B"), "new text");
}

/// The page was changed and saved while the artifact could not be read.
#[test]
fn an_artifact_read_late_does_not_replace_newer_text() {
    let mut session = Session::new();
    session.tick();
    let artifact = recovery_artifact_path_for_tests(&session.workspace);
    let content = fs::read(&artifact).unwrap();
    fs::remove_file(&artifact).unwrap();
    fs::create_dir(&artifact).unwrap();
    let mut session = session.restart();
    session.edit("A", "newer ");
    assert_eq!(session.shut_down(), None);
    fs::remove_dir(&artifact).unwrap();
    fs::write(&artifact, content).unwrap();

    let session = session.restart();

    assert_eq!(session.text("A"), "newer text");
    let copies: Vec<_> = fs::read_dir(session.workspace.join("pages"))
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("(conflict "))
        .collect();
    assert_eq!(copies.len(), 1);
    assert!(
        fs::read_to_string(&copies[0])
            .unwrap()
            .contains("- my text")
    );
}

#[test]
fn a_damaged_artifact_is_named_and_survives_the_next_one() {
    let mut session = Session::new();
    session.tick();
    let artifact = recovery_artifact_path_for_tests(&session.workspace);
    fs::write(&artifact, "{ \"damaged").unwrap();

    let mut session = session.restart();
    let alert = session.alert().unwrap();
    session.edit("B", "new ");
    session.tick();
    assert!(session.artifact_in_workspace());
    assert_eq!(session.shut_down(), None);

    let kept: Vec<_> = fs::read_dir(artifact.parent().unwrap())
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "{ \"damaged");
    assert!(alert.contains(kept[0].to_str().unwrap()), "{alert}");
    assert_eq!(session.restart().alert(), None);
}

#[test]
fn a_workspace_which_cannot_be_written_uses_the_state_folder() {
    let mut session = Session::new();
    let folder = recovery_artifact_path_for_tests(&session.workspace);
    let folder = folder.parent().unwrap();
    let _ = fs::remove_dir_all(folder);
    fs::write(folder, "not a folder").unwrap();

    session.tick();

    assert_eq!(fallbacks().len(), 1);
    assert_eq!(session.alert(), None);
    let mut session = session.restart();
    assert_eq!(session.text("A"), "my text");
    session.tick();
    assert_eq!(fallbacks().len(), 1);
    assert_eq!(session.restart().text("A"), "my text");
}

#[test]
fn quitting_without_unsaved_text_needs_no_state_folder() {
    let mut session = Session::new();
    session.tick();
    session.disconnect();
    block_fallbacks();
    let key = PageKey::from_name("A");
    session.executor.document.mark_page_clean(&key);

    assert_eq!(session.shut_down(), None);
}

#[test]
fn text_which_can_be_stored_nowhere_is_reported_until_it_can() {
    let mut session = Session::new();
    session.disconnect();
    block_fallbacks();

    session.tick();
    let alert = session.alert().unwrap();
    assert!(alert.contains("for recovery"), "{alert}");
    session.executor.clear_status_alert();
    session.tick();
    assert_eq!(session.alert(), None);

    unblock_fallbacks();
    session.tick();
    assert_eq!(fallbacks().len(), 1);
    fs::remove_dir_all(fallback_folder()).unwrap();
    block_fallbacks();
    session.runtime_state.unseen_alert = Default::default();
    session.tick();
    assert!(session.alert().is_some());
}

#[test]
fn quitting_tells_where_the_text_is() {
    let mut session = Session::new();
    session.disconnect();

    let message = session.shut_down().unwrap();

    let [path] = &fallbacks()[..] else {
        panic!("one artifact expected");
    };
    assert!(message.contains(&path.display().to_string()), "{message}");
    assert_eq!(fs::read_dir(&session.workspace).unwrap().count(), 0);

    session.reconnect();
    let mut session = session.restart();
    assert_eq!(session.text("A"), "my text");
    assert_eq!(session.shut_down(), None);
    assert_eq!(fallbacks(), Vec::<PathBuf>::new());
    assert!(!session.artifact_in_workspace());
    let file = fs::read_to_string(session.workspace.join("pages/A.md")).unwrap();
    assert_eq!(file, "- my text\n");
}

#[test]
fn quitting_tells_that_text_may_be_lost() {
    let mut session = Session::new();
    session.disconnect();
    block_fallbacks();

    let message = session.shut_down().unwrap();

    assert!(message.contains("may be lost"), "{message}");
}

#[test]
fn opening_without_the_drive_names_the_text_and_keeps_it() {
    let mut session = Session::new();
    session.disconnect();
    session.tick();
    let kept = fallbacks();

    let mut session = session.restart();

    let alert = session.alert().unwrap();
    assert!(alert.contains(&kept[0].display().to_string()), "{alert}");
    session.tick();
    assert_eq!(session.shut_down(), None);
    assert_eq!(fallbacks(), kept);

    session.reconnect();
    assert_eq!(session.restart().text("A"), "my text");
}
