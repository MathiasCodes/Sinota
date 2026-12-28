//! Pages which are dirty when a workspace is opened are saved by autosave
//! without an edit (`spec/95-persistence.md` §10.4).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::super::*;
use super::SwitchContext;
use crate::app::runtime::background_tick::process_background_tick;
use crate::app::runtime::command_execution::integrate_follow_up_command;
use crate::app::runtime::conflict_resolution::show_resolved_conflicts;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::save_pipeline::flush_autosave_pipeline;
use crate::app::workspace_open::prepare_workspace_open;
use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{PageKey, PageOrigin};
use crate::core::persistence::{
    load_document, recovery_artifact_path_for_tests, write_recovery_artifact,
};

pub(super) const IDLE: u64 = 30;

fn key() -> PageKey {
    PageKey::from_name("Page")
}

pub(super) fn config() -> AppConfig {
    let mut config = AppConfig::default();
    config.editor.auto_save_idle_seconds = IDLE;
    config
}

fn file(workspace: &Path) -> String {
    fs::read_to_string(workspace.join("pages/Page.md")).unwrap()
}

fn workspace_with_page() -> tempfile::TempDir {
    let workspace = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(workspace.path().join("pages/Page.md"), "- base\n").unwrap();
    workspace
}

/// A workspace left with an unsaved "my " in front of "base".
fn crashed_workspace() -> tempfile::TempDir {
    let workspace = workspace_with_page();
    let mut document = load_document(workspace.path(), &config()).unwrap();
    let block = document.get_page(&key()).unwrap().root_blocks[0];
    document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "my ");
    document.mark_page_dirty(&key());
    write_recovery_artifact(&document, workspace.path()).unwrap();
    workspace
}

/// Open the workspace as a start does.
pub(super) fn start(workspace: &Path) -> SwitchContext {
    start_with(workspace, config())
}

pub(super) fn start_with(workspace: &Path, config: AppConfig) -> SwitchContext {
    let mut context = SwitchContext::new(workspace, config);
    let preparation = prepare_workspace_open(workspace, &context.config).unwrap();
    context.executor.document = preparation.document;
    context
        .executor
        .set_persistence_context(workspace.to_path_buf(), context.config.persistence.clone());
    show_resolved_conflicts(
        &context.config,
        workspace,
        &mut context.executor,
        &mut context.runtime_state,
        preparation.recovered_conflicts,
    );
    context
}

pub(super) fn tick(context: &mut SwitchContext) {
    process_persistence_tick(
        &context.config,
        &context.workspace_dir,
        &mut context.executor,
        &mut context.runtime_state,
        None,
    );
}

/// Wait for a save started by the last tick.
fn finish_save(context: &mut SwitchContext) {
    flush_autosave_pipeline(
        &context.config,
        &mut context.executor,
        &mut context.runtime_state,
        None,
    );
}

/// Let `seconds` of the running idle time pass, then tick and save.
pub(super) fn wait(context: &mut SwitchContext, seconds: u64) {
    if let Some(time) = context.runtime_state.last_change_time.as_mut() {
        *time = time.checked_sub(Duration::from_secs(seconds)).unwrap();
    }
    tick(context);
    finish_save(context);
    tick(context);
}

fn dirty(context: &SwitchContext) -> bool {
    context.executor.document.get_page(&key()).unwrap().dirty
}

fn assert_saved_after_the_idle_time(context: &mut SwitchContext) {
    let workspace = context.workspace_dir.clone();
    tick(context);
    wait(context, IDLE - 1);
    assert_eq!(file(&workspace), "- base\n");

    wait(context, 2);

    assert_eq!(file(&workspace), "- my base\n");
    assert!(!dirty(context));
    assert!(!recovery_artifact_path_for_tests(&workspace).exists());
}

#[test]
fn page_recovered_at_start_is_saved_after_the_idle_time() {
    let workspace = crashed_workspace();

    assert_saved_after_the_idle_time(&mut start(workspace.path()));
}

#[test]
fn page_recovered_by_a_switch_is_saved_after_the_idle_time() {
    let source = tempfile::tempdir().unwrap();
    let target = crashed_workspace();
    let mut context = SwitchContext::new(source.path(), config());
    context.switch_to(target.path());
    assert_eq!(context.workspace_dir, target.path());

    assert_saved_after_the_idle_time(&mut context);
}

#[test]
fn edit_restarts_the_idle_time_of_a_recovered_page() {
    let workspace = crashed_workspace();
    let mut context = start(workspace.path());
    tick(&mut context);
    wait(&mut context, 20);
    let open = Command::OpenPageByName {
        query: "Page".into(),
    };
    assert!(context.executor.execute(open).success);
    let block = context
        .executor
        .document
        .get_page(&key())
        .unwrap()
        .root_blocks[0];
    context.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    let insert = Command::InsertText {
        text: "now ".into(),
    };
    integrate_follow_up_command(&insert, &mut context.executor, &mut context.runtime_state);

    wait(&mut context, 20);
    assert_eq!(file(workspace.path()), "- base\n");

    wait(&mut context, IDLE - 19);
    assert_eq!(file(workspace.path()), "- now my base\n");
}

fn assert_both_versions_kept(workspace: &Path) {
    assert_eq!(file(workspace), "- external\n");
    let copies: Vec<String> = fs::read_dir(workspace.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("conflict"))
        .map(|path| fs::read_to_string(path).unwrap())
        .collect();
    assert_eq!(copies, ["- my base\n"]);
}

#[test]
fn recovered_page_whose_file_changed_before_opening_is_not_overwritten() {
    let workspace = crashed_workspace();
    fs::write(workspace.path().join("pages/Page.md"), "- external\n").unwrap();
    let mut context = start(workspace.path());

    tick(&mut context);
    wait(&mut context, IDLE + 1);

    assert_both_versions_kept(workspace.path());
}

#[test]
fn recovered_page_whose_file_changes_before_the_autosave_is_not_overwritten() {
    let workspace = crashed_workspace();
    let mut context = start(workspace.path());
    tick(&mut context);
    fs::write(workspace.path().join("pages/Page.md"), "- external\n").unwrap();

    wait(&mut context, IDLE + 1);
    process_background_tick(
        &mut context.config,
        &context.workspace_dir,
        &mut context.executor,
        &mut context.runtime_state,
        &context.link_index,
        None,
    );
    wait(&mut context, IDLE + 1);

    assert_both_versions_kept(workspace.path());
}

#[test]
fn recovered_page_which_cannot_be_saved_is_reported_and_retried() {
    let workspace = crashed_workspace();
    let mut context = start(workspace.path());
    let page = context.executor.document.get_page_mut(&key()).unwrap();
    page.origin = PageOrigin::Mounted {
        mount_alias: "gone".to_string(),
        relative_path: "Page.md".into(),
    };
    tick(&mut context);

    wait(&mut context, IDLE + 1);

    let alert = &context.executor.status_alert().unwrap().message;
    assert!(alert.contains("Could not save \"Page\""), "{alert}");

    context
        .executor
        .document
        .get_page_mut(&key())
        .unwrap()
        .origin = PageOrigin::LocalNormal;
    for record in context.runtime_state.save_failures.values_mut() {
        record.retry_at = Instant::now();
    }
    tick(&mut context);
    finish_save(&mut context);

    assert_eq!(file(workspace.path()), "- my base\n");
}

#[test]
fn recovered_page_blocked_by_a_conflict_is_not_written() {
    let workspace = crashed_workspace();
    let mut context = start(workspace.path());
    context
        .runtime_state
        .conflict_blocked_pages
        .insert(key(), Instant::now());
    tick(&mut context);

    wait(&mut context, IDLE + 1);
    tick(&mut context);

    assert!(context.runtime_state.pending_local_saves.is_empty());
    assert!(dirty(&context));
    assert_eq!(file(workspace.path()), "- base\n");
}

/// The mount point of an unmounted drive is left empty.
#[test]
fn recovered_page_of_a_disconnected_mount_stays_dirty_and_is_not_written() {
    let workspace = tempfile::tempdir().unwrap();
    let drive = tempfile::tempdir().unwrap();
    // Mount paths are compared as resolved.
    let folder = fs::canonicalize(drive.path()).unwrap();
    fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(&folder)
        ),
    )
    .unwrap();
    fs::write(folder.join("Page.md"), "- base\n").unwrap();
    let mut document = load_document(workspace.path(), &config()).unwrap();
    let block = document.get_page(&key()).unwrap().root_blocks[0];
    document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "my ");
    document.mark_page_dirty(&key());
    write_recovery_artifact(&document, workspace.path()).unwrap();
    fs::remove_file(folder.join("Page.md")).unwrap();

    let mut context = start(workspace.path());
    tick(&mut context);
    wait(&mut context, IDLE + 1);

    let document = &context.executor.document;
    let block = document.get_page(&key()).unwrap().root_blocks[0];
    assert_eq!(
        document.get_block(&block).unwrap().text_content(),
        "my base"
    );
    assert!(dirty(&context));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn idle_timer_stays_off_without_dirty_pages() {
    let workspace = workspace_with_page();
    let mut context = start(workspace.path());

    tick(&mut context);

    assert!(context.runtime_state.last_change_time.is_none());
}

#[test]
fn journal_page_whose_first_save_failed_is_saved_after_the_idle_time() {
    let workspace = workspace_with_page();
    let mut context = start(workspace.path());
    let journals = workspace.path().join("journals");
    fs::write(&journals, "not a directory").unwrap();
    crate::app::bootstrap::initialize_startup_mode(
        &mut context.executor,
        workspace.path(),
        &context.config,
    );
    assert_eq!(context.executor.document.dirty_page_count(), 1);
    fs::remove_file(&journals).unwrap();
    tick(&mut context);

    wait(&mut context, IDLE + 1);

    assert_eq!(context.executor.document.dirty_page_count(), 0);
    assert_eq!(fs::read_dir(&journals).unwrap().count(), 1);
}

/// The switch saves "Page" and is then aborted by another page, so the artifact
/// from before the save stays.
#[test]
fn save_before_a_switch_is_no_conflict_after_a_crash() {
    for external in [false, true] {
        let workspace = workspace_with_page();
        let target = tempfile::tempdir().unwrap();
        fs::write(workspace.path().join("pages/Bad.md"), "- bad\n").unwrap();
        let mut context = start(workspace.path());
        let bad = PageKey::from_name("Bad");
        let edit = |context: &mut SwitchContext, key: &PageKey, text: &str| {
            let document = &mut context.executor.document;
            let block = document.get_page(key).unwrap().root_blocks[0];
            document.get_block_mut(&block).unwrap().insert_text(0, text);
            document.mark_page_dirty(key);
        };
        edit(&mut context, &key(), "one ");
        edit(&mut context, &bad, "my ");
        context.executor.document.get_page_mut(&bad).unwrap().origin = PageOrigin::Mounted {
            mount_alias: "gone".to_string(),
            relative_path: "Bad.md".into(),
        };
        tick(&mut context);
        edit(&mut context, &key(), "two ");

        context.switch_to(target.path());

        assert_eq!(context.workspace_dir, workspace.path());
        assert_eq!(file(workspace.path()), "- two one base\n");
        drop(context);
        if external {
            fs::write(workspace.path().join("pages/Page.md"), "- external\n").unwrap();
        }

        let preparation = prepare_workspace_open(workspace.path(), &config()).unwrap();

        assert_eq!(preparation.recovered_conflicts.len(), usize::from(external));
        if !external {
            let page = preparation.document.get_page(&key()).unwrap();
            let block = preparation.document.get_block(&page.root_blocks[0]);
            assert_eq!(block.unwrap().text_content(), "two one base");
        }
    }
}
