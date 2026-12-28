//! Recovered pages whose files took block IDs from each other while Sinota was
//! not running (`spec/96-file-reload.md` §3.3).

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use tempfile::TempDir;

use super::super::*;
use crate::app::runtime::input_dispatch::commands::dispatch_key_action;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::recovery_store::take_over_fallbacks;
use crate::app::runtime::save_pipeline::{SavePipeline, maybe_schedule_autosave};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::document::{Block, BlockId, BlockIdType, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::{
    PageFile, recovery_artifact_path_for_tests, recovery_fallback_folder_for_tests,
    write_recovery_artifact,
};

const ID_A: &str = "11111111-1111-4111-8111-111111111111";
const ID_B: &str = "22222222-2222-4222-8222-222222222222";
const ID_C: &str = "33333333-3333-4333-8333-333333333333";

fn page_path(workspace: &Path, name: &str) -> PathBuf {
    workspace.join("pages").join(format!("{name}.md"))
}

fn write_page(workspace: &Path, name: &str, text: &str, id: &str) {
    fs::create_dir_all(workspace.join("pages")).unwrap();
    fs::write(
        page_path(workspace, name),
        format!("- {text}\n  id:: {id}\n"),
    )
    .unwrap();
}

fn rename_page(workspace: &Path, from: &str, to: &str) {
    fs::rename(page_path(workspace, from), page_path(workspace, to)).unwrap();
}

/// Give each of the pages `names` unsaved text and write the recovery artifact,
/// which lists them in this order. A page without a file is a new one.
fn leave_unsaved(workspace: &Path, names: &[&str]) {
    let mut document = load_document(workspace, &AppConfig::default()).unwrap();
    for name in names {
        let page_key = PageKey::from_name(name);
        if document.get_page(&page_key).is_none() {
            document.get_or_create_page((*name).to_string());
            let block_id = document.create_block_with_text("new");
            assert!(document.add_root_block_to_page(&page_key, block_id));
        }
        let block_id = document.get_page(&page_key).unwrap().root_blocks[0];
        let block = document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "unsaved ");
        document.mark_page_dirty(&page_key);
    }
    write_artifact_in_order(&document, workspace, names);
}

/// Write the recovery artifact of the pages `names`, which lists them in this
/// order.
fn write_artifact_in_order(document: &Document, workspace: &Path, names: &[&str]) {
    assert_eq!(
        write_recovery_artifact(document, workspace).unwrap(),
        names.len()
    );

    let path = recovery_artifact_path_for_tests(workspace);
    let mut artifact: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    artifact["pages"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(|page| {
            let key = PageKey::from_name(page["key"].as_str().unwrap());
            names
                .iter()
                .position(|name| PageKey::from_name(name) == key)
        });
    fs::write(&path, serde_json::to_vec(&artifact).unwrap()).unwrap();
}

fn open(workspace: &Path) -> WorkspaceOpenPreparation {
    prepare_workspace_open(workspace, &AppConfig::default()).unwrap()
}

fn assert_permanent_block(document: &Document, name: &str, id: &str, text: &str) {
    let page = document.get_page(&PageKey::from_name(name)).unwrap();
    assert!(!page.dirty, "{name} should be clean");
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.id, BlockId::from_str(id).unwrap(), "ID on {name}");
    assert_eq!(block.id_type, BlockIdType::Permanent);
    assert_eq!(block.text_content(), text);
}

/// One warning and one copy with the unsaved text for each of `names`.
fn assert_copies(preparation: &WorkspaceOpenPreparation, names_and_texts: &[(&str, &str)]) {
    let conflicts = &preparation.recovered_conflicts;
    assert_eq!(conflicts.len(), names_and_texts.len());
    for (conflict, (name, text)) in conflicts.iter().zip(names_and_texts) {
        assert_eq!(conflict.page_name, *name);
        assert!(conflict.copy.display_name.starts_with(name));
        let copy = fs::read_to_string(&conflict.copy.path).unwrap();
        assert_eq!(copy, format!("- {text}\n"));
    }
}

#[test]
fn swapped_files_keep_their_block_ids() {
    for order in [["A", "B"], ["B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        leave_unsaved(root, &order);
        rename_page(root, "A", "tmp");
        rename_page(root, "B", "A");
        rename_page(root, "tmp", "B");

        let preparation = open(root);

        assert_permanent_block(&preparation.document, "A", ID_B, "b");
        assert_permanent_block(&preparation.document, "B", ID_A, "a");
        let text = |name: &str| {
            if name == "A" {
                "unsaved a"
            } else {
                "unsaved b"
            }
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn rotated_files_keep_their_block_ids() {
    for order in [["A", "B", "C"], ["C", "B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        write_page(root, "C", "c", ID_C);
        leave_unsaved(root, &order);
        rename_page(root, "A", "tmp");
        rename_page(root, "B", "A");
        rename_page(root, "C", "B");
        rename_page(root, "tmp", "C");

        let preparation = open(root);

        assert_permanent_block(&preparation.document, "A", ID_B, "b");
        assert_permanent_block(&preparation.document, "B", ID_C, "c");
        assert_permanent_block(&preparation.document, "C", ID_A, "a");
        let text = |name: &str| match name {
            "A" => "unsaved a",
            "B" => "unsaved b",
            _ => "unsaved c",
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn chain_of_renamed_files_keeps_the_block_ids() {
    for order in [["A", "B"], ["B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        leave_unsaved(root, &order);
        rename_page(root, "B", "C");
        rename_page(root, "A", "B");

        let preparation = open(root);

        let document = &preparation.document;
        assert!(document.get_page(&PageKey::from_name("A")).is_none());
        assert_permanent_block(document, "B", ID_A, "a");
        assert_permanent_block(document, "C", ID_B, "b");
        let text = |name: &str| {
            if name == "A" {
                "unsaved a"
            } else {
                "unsaved b"
            }
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn page_whose_copy_cannot_be_written_does_not_keep_others_from_loading() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    // The name of the copy is too long for the file system.
    let long = "L".repeat(240);
    write_page(root, "A", "a", ID_A);
    write_page(root, "B", "b", ID_B);
    write_page(root, &long, "c", ID_C);
    leave_unsaved(root, &[&long, "A", "B"]);
    rename_page(root, "A", "tmp");
    rename_page(root, "B", "A");
    rename_page(root, "tmp", "B");
    write_page(root, &long, "changed", ID_C);

    let preparation = open(root);

    let document = &preparation.document;
    assert_permanent_block(document, "A", ID_B, "b");
    assert_permanent_block(document, "B", ID_A, "a");
    assert_copies(&preparation, &[("A", "unsaved a"), ("B", "unsaved b")]);
    let page = document.get_page(&PageKey::from_name(&long)).unwrap();
    assert!(page.dirty);
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.text_content(), "unsaved c");
}

#[test]
fn copy_among_recovered_pages_gets_its_id_once_the_other_page_is_loaded() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    // The name of the copy is too long for the file system.
    let long = "L".repeat(240);
    write_page(root, &long, "a", ID_A);
    write_page(root, "B", "b", ID_B);
    leave_unsaved(root, &["B", &long]);
    rename_page(root, &long, "tmp");
    rename_page(root, "B", &long);
    rename_page(root, "tmp", "B");
    let config = AppConfig::default();
    let mut document = open(root).document;
    let copy = document
        .get_page(&PageKey::from_name("B"))
        .unwrap()
        .root_blocks[0];
    assert!(!document.get_block(&copy).unwrap().is_permanent());

    let key = PageKey::from_name(&long);
    crate::core::reload::reload_page(&mut document, &key, root, None, &config).unwrap();
    document.mark_page_clean(&key);
    crate::core::persistence::return_released_block_ids(&mut document, root, &config.persistence);

    assert_permanent_block(&document, &long, ID_B, "b");
    assert_permanent_block(&document, "B", ID_A, "a");
}

#[test]
fn page_with_rejected_file_does_not_keep_others_from_loading() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    write_page(root, "A", "a", ID_A);
    write_page(root, "B", "b", ID_B);
    write_page(root, "C", "c", ID_C);
    // `Draft` exists only in the artifact, so only the reload of `C` finds that
    // the alias is taken.
    leave_unsaved(root, &["C", "A", "B", "Draft"]);
    rename_page(root, "A", "tmp");
    rename_page(root, "B", "A");
    rename_page(root, "tmp", "B");
    fs::write(page_path(root, "C"), "alias:: Draft\n\n- changed\n").unwrap();

    let preparation = open(root);

    let document = &preparation.document;
    assert_permanent_block(document, "A", ID_B, "b");
    assert_permanent_block(document, "B", ID_A, "a");
    assert_copies(&preparation, &[("A", "unsaved a"), ("B", "unsaved b")]);
    // `C` keeps its unsaved text: no copy, and its file is left alone.
    let c = document.get_page(&PageKey::from_name("C")).unwrap();
    assert!(c.dirty);
    let block = document.get_block(&c.root_blocks[0]).unwrap();
    assert_eq!(block.text_content(), "unsaved c");
    assert_eq!(
        fs::read_to_string(page_path(root, "C")).unwrap(),
        "alias:: Draft\n\n- changed\n"
    );
    // The three files and the copies of `A` and `B`.
    assert_eq!(fs::read_dir(root.join("pages")).unwrap().count(), 5);
}

#[test]
fn block_moved_between_unsaved_pages_keeps_its_id() {
    for order in [["A", "B"], ["B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        fs::create_dir_all(root.join("pages")).unwrap();
        let a = format!("- moved\n  id:: {ID_A}\n- stays\n");
        fs::write(page_path(root, "A"), a).unwrap();
        fs::write(page_path(root, "B"), "- text\n").unwrap();
        let mut document = load_document(root, &AppConfig::default()).unwrap();
        let moved = BlockId::from_str(ID_A).unwrap();
        let (from, to) = (PageKey::from_name("A"), PageKey::from_name("B"));
        assert!(document.remove_root_block_from_page(&from, &moved));
        assert!(document.add_root_block_to_page(&to, moved));
        document.mark_page_dirty(&from);
        document.mark_page_dirty(&to);
        write_artifact_in_order(&document, root, &order);

        let document = open(root).document;

        let block = document.get_block(&moved);
        assert!(block.is_some_and(Block::is_permanent), "{order:?}");
        assert_eq!(document.find_page_of_block(&moved).unwrap().key, to);
        assert!(document.get_page(&to).unwrap().dirty, "{order:?}");
    }
}

/// A running Sinota whose workspace has the page "Page" with the text "base".
struct Session {
    workspace: TempDir,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
}

impl Session {
    fn new() -> Self {
        let workspace = TempDir::new().unwrap();
        fs::create_dir_all(workspace.path().join("pages")).unwrap();
        fs::write(page_path(workspace.path(), "Page"), "- base\n").unwrap();
        Self::start(workspace)
    }

    fn start(workspace: TempDir) -> Self {
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        // No autosave on its own: the tests start it.
        config.editor.auto_save_idle_seconds = 10_000;
        let preparation = open(workspace.path());
        assert!(preparation.recovered_conflicts.is_empty());
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.document = preparation.document;
        executor.set_persistence_context(workspace.path().into(), config.persistence.clone());
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
        take_over_fallbacks(
            &mut executor,
            &mut runtime_state,
            preparation.recovery_fallbacks,
        );
        Self {
            workspace,
            config,
            executor,
            runtime_state,
        }
    }

    fn edit(&mut self, text: &str) {
        let key = PageKey::from_name("Page");
        let document = &mut self.executor.document;
        let block = document.get_page(&key).unwrap().root_blocks[0];
        document.get_block_mut(&block).unwrap().insert_text(0, text);
        document.mark_page_dirty(&key);
    }

    /// A tick which writes the artifact.
    fn tick(&mut self) {
        self.runtime_state.recovery.last_snapshot = None;
        process_persistence_tick(
            &self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    /// Start an autosave. Its completion reaches nobody; dropping the returned
    /// pipeline waits until the file is written.
    fn autosave(&mut self) -> SavePipeline {
        maybe_schedule_autosave(
            &self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
        );
        std::mem::replace(&mut self.runtime_state.save_pipeline, SavePipeline::new())
    }

    fn git_command(&mut self) {
        let mut should_render = false;
        dispatch_key_action(
            crate::ui::tui::KeyAction::Command(Command::GitCommit),
            &mut crate::ui::tui::Keymap::arrow_first(),
            &mut self.executor,
            &mut self.runtime_state,
            &mut crate::ui::quick_open::QuickOpenState::new(20),
            &mut crate::ui::command_list::CommandListState::new(),
            &mut crate::ui::workspace_switcher::WorkspaceSwitcherState::new(),
            &mut crate::ui::page_lifecycle_dialog::RenamePageDialogState::new(),
            &mut crate::ui::page_lifecycle_dialog::DeletePageDialogState::new(),
            &mut crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new(),
            &[],
            self.workspace.path(),
            &self.config,
            None,
            80,
            &mut should_render,
        );
    }

    fn artifact(&self) -> String {
        fs::read_to_string(recovery_artifact_path_for_tests(self.workspace.path())).unwrap()
    }

    /// Another program changes the file if `external`. Then start again without
    /// shutting down and check that the text `unsaved` is in the page, or in a
    /// conflict copy after that change.
    fn crash_and_check(self, external: bool, unsaved: &str) {
        let workspace = self.workspace;
        let file = page_path(workspace.path(), "Page");
        if external {
            fs::write(&file, "- external\n").unwrap();
        }

        let preparation = open(workspace.path());

        if external {
            assert_copies(&preparation, &[("Page", unsaved)]);
        } else {
            assert!(preparation.recovered_conflicts.is_empty(), "{unsaved}");
            let document = &preparation.document;
            let page = document.get_page(&PageKey::from_name("Page")).unwrap();
            let block = document.get_block(&page.root_blocks[0]).unwrap();
            assert_eq!(block.text_content(), unsaved);
            assert_eq!(
                fs::read_dir(workspace.path().join("pages"))
                    .unwrap()
                    .count(),
                1
            );
        }
    }
}

#[test]
fn autosave_of_newer_text_than_the_artifact_is_no_conflict_after_a_crash() {
    for external in [false, true] {
        let mut session = Session::new();
        session.edit("one ");
        session.tick();
        session.edit("two ");

        drop(session.autosave());

        let saved = fs::read_to_string(page_path(session.workspace.path(), "Page")).unwrap();
        assert_eq!(saved, "- two one base\n");
        session.crash_and_check(external, "two one base");
    }
}

#[test]
fn text_typed_during_an_autosave_is_recovered_into_the_saved_page() {
    for external in [false, true] {
        let mut session = Session::new();
        session.edit("one ");
        session.tick();
        let running = session.autosave();
        session.edit("two ");
        session.tick();

        drop(running);

        let saved = fs::read_to_string(page_path(session.workspace.path(), "Page")).unwrap();
        assert_eq!(saved, "- one base\n");
        session.crash_and_check(external, "two one base");
    }
}

#[test]
fn new_page_edited_during_its_first_autosave_is_recovered_into_its_file() {
    let mut session = Session::new();
    let key = PageKey::from_name("New");
    let document = &mut session.executor.document;
    document.get_or_create_page("New".to_string());
    let block = document.create_block_with_text("one");
    assert!(document.add_root_block_to_page(&key, block));
    document.mark_page_dirty(&key);
    session.tick();
    let running = session.autosave();
    session
        .executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "two ");
    session.executor.document.mark_page_dirty(&key);
    session.tick();
    drop(running);

    let preparation = open(session.workspace.path());

    assert!(preparation.recovered_conflicts.is_empty());
    let page = preparation.document.get_page(&key).unwrap();
    let block = preparation.document.get_block(&page.root_blocks[0]);
    assert_eq!(block.unwrap().text_content(), "two one");
}

#[test]
fn save_before_a_git_command_is_no_conflict_after_a_crash() {
    for external in [false, true] {
        let mut session = Session::new();
        session.edit("one ");
        session.tick();
        session.edit("two ");

        session.git_command();

        session.crash_and_check(external, "two one base");
    }
}

#[test]
fn artifact_is_written_before_a_save_only_if_it_lacks_the_text() {
    let mut session = Session::new();
    session.edit("one ");
    session.tick();
    let written = session.artifact();

    drop(session.autosave());

    assert_eq!(session.artifact(), written);

    session.edit("two ");
    drop(session.autosave());

    assert!(session.artifact().contains("two one base"));
}

/// Texts which are rendered differently once their rendering has been parsed: a
/// continuation line with trailing whitespace, one of only whitespace and one
/// which starts with `- `.
const UNSTABLE_TEXTS: [&str; 3] = ["first\nsecond   ", "first\n   \nthird", "first\n- second"];

fn replace_text(session: &mut Session, text: &str) {
    let key = PageKey::from_name("Page");
    let document = &mut session.executor.document;
    let block = document.get_page(&key).unwrap().root_blocks[0];
    let block = document.get_block_mut(&block).unwrap();
    block.delete_text(0, block.text_len_bytes());
    block.insert_text(0, text);
    document.mark_page_dirty(&key);
}

fn rendered(document: &Document) -> String {
    let page = document.get_page(&PageKey::from_name("Page")).unwrap();
    PageFile::from_page_in_document(page, document).to_file_content()
}

/// Another program changes the file if `external`. Then start again without
/// shutting down: the page is what loading the saved file gives, or there is a
/// conflict after that change.
fn crash_after_save(workspace: &Path, external: bool) {
    let saved = load_document(workspace, &AppConfig::default()).unwrap();
    if external {
        fs::write(page_path(workspace, "Page"), "- external\n").unwrap();
    }

    let preparation = open(workspace);

    assert_eq!(preparation.recovered_conflicts.len(), usize::from(external));
    if !external {
        assert_eq!(rendered(&preparation.document), rendered(&saved));
    }
}

#[test]
fn save_of_the_stored_text_is_no_conflict_after_a_crash() {
    for content in ["- base\n", "- base\r\n"] {
        for text in UNSTABLE_TEXTS {
            for external in [false, true] {
                let workspace = TempDir::new().unwrap();
                fs::create_dir_all(workspace.path().join("pages")).unwrap();
                fs::write(page_path(workspace.path(), "Page"), content).unwrap();
                let mut session = Session::start(workspace);
                replace_text(&mut session, text);
                session.tick();
                let written = session.artifact();

                drop(session.autosave());

                assert_eq!(session.artifact(), written);
                let file = page_path(session.workspace.path(), "Page");
                let saved = fs::read_to_string(file).unwrap();
                assert_eq!(saved.contains("\r\n"), content.contains('\r'));
                crash_after_save(session.workspace.path(), external);
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn save_without_a_storable_artifact_is_no_conflict_after_a_crash() {
    use std::os::unix::fs::PermissionsExt;

    for external in [false, true] {
        let mut session = Session::new();
        replace_text(&mut session, UNSTABLE_TEXTS[0]);
        session.tick();
        // A new session does not know what the artifact holds, so it tries to
        // store the same text again. Recovery parses that text, so it is typed
        // once more.
        let mut session = Session::start(session.workspace);
        replace_text(&mut session, UNSTABLE_TEXTS[0]);
        let artifact = recovery_artifact_path_for_tests(session.workspace.path());
        let folder = artifact.parent().unwrap().to_path_buf();
        let permissions = |mode| fs::Permissions::from_mode(mode);
        fs::set_permissions(&folder, permissions(0o500)).unwrap();
        let fallbacks = recovery_fallback_folder_for_tests();
        fs::write(&fallbacks, "not a folder").unwrap();
        let written = session.artifact();

        drop(session.autosave());

        fs::set_permissions(&folder, permissions(0o700)).unwrap();
        fs::remove_file(&fallbacks).unwrap();
        assert!(session.executor.status_alert().is_some());
        assert_eq!(session.artifact(), written);
        crash_after_save(session.workspace.path(), external);
    }
}
