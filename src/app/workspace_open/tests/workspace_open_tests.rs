use std::cell::RefCell;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::rc::Rc;

use git2::{Repository, Signature, StashFlags};
use tempfile::TempDir;

use super::super::*;
use crate::app::startup_progress::Progress;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey};
use crate::core::git::GitOperation;
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, write_recovery_artifact};

fn page_text(document: &Document, page_name: &str) -> String {
    let page = document
        .get_page(&PageKey::from_name(page_name))
        .expect("page should be loaded");
    document
        .get_block(&page.root_blocks[0])
        .expect("page root block should be loaded")
        .text_content()
}

fn write_page(workspace: &Path, name: &str, text: &str) {
    let pages_dir = workspace.join("pages");
    fs::create_dir_all(&pages_dir).unwrap();
    fs::write(pages_dir.join(format!("{name}.md")), format!("- {text}\n")).unwrap();
}

fn dirty_document(page_name: &str, text: &str) -> Document {
    let page_key = PageKey::from_name(page_name);
    let mut document = Document::new();
    document.get_or_create_page(page_name.to_string());
    let block_id = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&page_key, block_id));
    document.mark_page_dirty(&page_key);
    document
}

/// The page as loaded from its file, with `text` not saved yet: the recovery
/// artifact of such a page records the file as its base.
fn dirty_loaded_document(workspace: &Path, page_name: &str, text: &str) -> Document {
    let page_key = PageKey::from_name(page_name);
    let mut document = load_document(workspace, &AppConfig::default()).unwrap();
    let block_id = document.get_page(&page_key).unwrap().root_blocks[0];
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, text);
    document.mark_page_dirty(&page_key);
    document
}

fn init_repo(path: &Path, seed_name: &str) -> Repository {
    let repo = Repository::init(path).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Sinota Test").unwrap();
    config
        .set_str("user.email", "sinota-test@example.com")
        .unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    let seed_path = format!("{seed_name}.md");
    fs::write(path.join(&seed_path), "- seed\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(&seed_path)).unwrap();
    index.write().unwrap();
    let signature = Signature::now("Sinota Test", "sinota-test@example.com").unwrap();
    {
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[])
            .unwrap();
    }
    repo
}

fn retain_auto_stash(repo: &mut Repository, name: &str) {
    let workdir = repo.workdir().unwrap().to_path_buf();
    fs::write(workdir.join(name), "retained local mutation\n").unwrap();
    let signature = repo.signature().unwrap();
    repo.stash_save(
        &signature,
        "sinota-auto-stash:workspace-open-test",
        Some(StashFlags::INCLUDE_UNTRACKED),
    )
    .unwrap();
}

fn write_mount_config(workspace: &Path, alias: &str, mount_path: &Path) {
    let mount_config_path = workspace.join(".sinota").join("mounts.toml");
    fs::create_dir_all(mount_config_path.parent().unwrap()).unwrap();
    fs::write(
        mount_config_path,
        format!(
            "version = 1\n[mounts.{alias}]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_path)
        ),
    )
    .unwrap();
}

#[test]
fn production_progress_writer_flushes_before_git_and_document_hooks() {
    struct SharedWriter {
        bytes: Rc<RefCell<Vec<u8>>>,
        events: Rc<RefCell<Vec<&'static str>>>,
    }
    impl Write for SharedWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.borrow_mut().extend_from_slice(bytes);
            self.events.borrow_mut().push("write");
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.events.borrow_mut().push("flush");
            Ok(())
        }
    }

    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path(), "seed");
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let bytes = Rc::new(RefCell::new(Vec::new()));
    let events = Rc::new(RefCell::new(Vec::new()));
    let progress_bytes = Rc::clone(&bytes);
    let progress_events = Rc::clone(&events);
    let git_events = Rc::clone(&events);
    let load_events = Rc::clone(&events);
    prepare_workspace_open_with_hooks(
        workspace.path(),
        &config,
        move |_, _| {
            git_events.borrow_mut().push("git-work");
            StartupGitState::default()
        },
        move |_, _| {
            load_events.borrow_mut().push("document-work");
            Ok(Document::new())
        },
        move |stage| {
            let writer = SharedWriter {
                bytes: Rc::clone(&progress_bytes),
                events: Rc::clone(&progress_events),
            };
            Progress::new(writer, true, "en").before_work(stage, || {});
        },
    )
    .unwrap();

    assert_eq!(&*bytes.borrow(), b"Checking Git...\nLoading document...\n");
    assert_eq!(
        events.borrow().as_slice(),
        [
            "write",
            "write",
            "flush",
            "git-work",
            "write",
            "write",
            "flush",
            "document-work"
        ]
    );
}

#[test]
fn startup_git_batch_completes_before_the_single_document_load() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path(), "seed");
    let workspace_path = workspace.path().to_path_buf();
    let git_workspace_path = workspace_path.clone();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let events = Rc::new(RefCell::new(Vec::new()));
    let git_events = Rc::clone(&events);
    let load_events = Rc::clone(&events);
    let stage_events = Rc::clone(&events);
    let preparation = prepare_workspace_open_with_hooks(
        &workspace_path,
        &config,
        move |_, _| {
            git_events.borrow_mut().push("git operation");
            write_page(&git_workspace_path, "Alpha", "final Git state");
            StartupGitState::default()
        },
        move |path, app_config| {
            load_events.borrow_mut().push("load");
            load_document(path, app_config)
        },
        move |stage| {
            stage_events.borrow_mut().push(match stage {
                crate::app::startup_progress::Stage::Git => "Git stage",
                crate::app::startup_progress::Stage::Document => "Document stage",
                _ => "unexpected stage",
            })
        },
    )
    .unwrap();

    assert_eq!(
        events.borrow().as_slice(),
        ["Git stage", "git operation", "Document stage", "load"]
    );
    assert_eq!(page_text(&preparation.document, "Alpha"), "final Git state");
}

#[test]
fn enabled_git_without_repository_skips_git_progress() {
    let workspace = TempDir::new().unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let events = Rc::new(RefCell::new(Vec::new()));
    let git_events = Rc::clone(&events);
    let load_events = Rc::clone(&events);
    let stage_events = Rc::clone(&events);
    prepare_workspace_open_with_hooks(
        workspace.path(),
        &config,
        move |_, _| {
            git_events.borrow_mut().push("git operation");
            StartupGitState::default()
        },
        move |_, _| {
            load_events.borrow_mut().push("load");
            Ok(Document::new())
        },
        move |stage| {
            stage_events.borrow_mut().push(match stage {
                crate::app::startup_progress::Stage::Git => "Git stage",
                crate::app::startup_progress::Stage::Document => "Document stage",
                _ => "unexpected stage",
            })
        },
    )
    .unwrap();
    assert_eq!(
        events.borrow().as_slice(),
        ["git operation", "Document stage", "load"]
    );
}

#[test]
fn disabled_git_emits_only_document_stage_and_loads_once() {
    let workspace = TempDir::new().unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = false;
    let stages = Rc::new(RefCell::new(Vec::new()));
    let stage_calls = Rc::clone(&stages);
    prepare_workspace_open_with_hooks(
        workspace.path(),
        &config,
        |_, _| panic!("disabled Git must not run"),
        |_, _| Ok(Document::new()),
        move |stage| stage_calls.borrow_mut().push(stage),
    )
    .unwrap();
    assert_eq!(
        stages.borrow().as_slice(),
        [crate::app::startup_progress::Stage::Document]
    );
}

/// The file is not loaded any more and lies below a configured folder, where the
/// name of a new page would be written in another way.
#[test]
fn recovery_keeps_the_file_in_a_configured_folder() {
    let workspace = TempDir::new().unwrap();
    let mut config = AppConfig::default();
    config.persistence.pages_directory = "notes".to_string();
    let file = workspace.path().join("notes/100%.md");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "- text\n").unwrap();
    let page_key = PageKey::from_name("100%");
    let mut document = load_document(workspace.path(), &config).unwrap();
    document.mark_page_dirty(&page_key);
    write_recovery_artifact(&document, workspace.path()).unwrap();
    fs::write(workspace.path().join(".gitignore"), "*.md\n").unwrap();

    let preparation = prepare_workspace_open_with(
        workspace.path(),
        &config,
        |_, _| StartupGitState::default(),
        load_document,
    )
    .unwrap();

    assert!(preparation.recovered_conflicts.is_empty());
    let page = preparation.document.get_page(&page_key).unwrap();
    assert!(page.dirty);
    assert_eq!(page.local_path.as_deref(), Some(Path::new("notes/100%.md")));
}

#[test]
fn recovery_overlays_the_post_git_base_document_and_remains_dirty() {
    let workspace = TempDir::new().unwrap();
    // The edit rests on the state which startup Git restores below.
    write_page(workspace.path(), "Alpha", "final Git state");
    let recovery = dirty_loaded_document(workspace.path(), "Alpha", "unsaved ");
    write_page(workspace.path(), "Alpha", "old disk state");
    assert_eq!(
        write_recovery_artifact(&recovery, workspace.path()).unwrap(),
        1
    );

    let mut config = AppConfig::default();
    config.git.enabled = true;
    let preparation = prepare_workspace_open_with(
        workspace.path(),
        &config,
        |_, _| {
            write_page(workspace.path(), "Alpha", "final Git state");
            StartupGitState::default()
        },
        load_document,
    )
    .unwrap();

    let page_key = PageKey::from_name("Alpha");
    assert_eq!(
        page_text(&preparation.document, "Alpha"),
        "unsaved final Git state"
    );
    assert!(preparation.document.get_page(&page_key).unwrap().dirty);
    assert_eq!(
        fs::read_to_string(workspace.path().join("pages/Alpha.md")).unwrap(),
        "- final Git state\n"
    );
}

#[test]
fn failed_startup_batch_retains_the_stash_and_loads_the_final_disk_snapshot() {
    let workspace = TempDir::new().unwrap();
    let workspace_path = workspace.path().to_path_buf();
    let git_workspace_path = workspace_path.clone();
    let mut repo = init_repo(&workspace_path, "seed");
    let mut config = AppConfig::default();
    config.git.enabled = true;

    let preparation = prepare_workspace_open_with(
        &workspace_path,
        &config,
        move |_, _| {
            write_page(
                &git_workspace_path,
                "Journal",
                "dirty local state before failed restoration",
            );
            retain_auto_stash(&mut repo, "pages/Journal.md");
            write_page(
                &git_workspace_path,
                "Journal",
                "final disk state after failed Git",
            );
            StartupGitState {
                pull_failed: true,
                ..StartupGitState::default()
            }
        },
        load_document,
    )
    .unwrap();

    assert!(preparation.git_startup_state.pull_failed);
    assert_eq!(
        fs::read_to_string(workspace_path.join("pages/Journal.md")).unwrap(),
        "- final disk state after failed Git\n"
    );
    assert_eq!(
        page_text(&preparation.document, "Journal"),
        "final disk state after failed Git"
    );
    assert_eq!(
        preparation
            .retained_stash_recovery_report
            .as_ref()
            .expect("failed restoration stash should be reported")
            .stashes()
            .len(),
        1
    );
}

#[test]
fn mount_only_workspace_startup_pull_failure_retains_mount_alias() {
    let workspace = TempDir::new().unwrap();
    let mount = TempDir::new().unwrap();
    init_repo(mount.path(), "mount-seed");
    write_mount_config(workspace.path(), "kb", mount.path());
    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = true;

    let preparation = prepare_workspace_open(workspace.path(), &config).unwrap();

    assert!(preparation.git_startup_state.pull_failed);
    assert_eq!(preparation.git_startup_state.operation_errors.len(), 1);
    let error = &preparation.git_startup_state.operation_errors[0];
    assert_eq!(error.operation, GitOperation::StartupPull);
    assert_eq!(error.root_alias, "kb");
}

#[test]
fn local_workspace_startup_pull_without_upstream_retains_local_alias() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path(), "local-seed");
    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = true;

    let preparation = prepare_workspace_open(workspace.path(), &config).unwrap();

    assert!(preparation.git_startup_state.pull_failed);
    assert_eq!(preparation.git_startup_state.operation_errors.len(), 1);
    let error = &preparation.git_startup_state.operation_errors[0];
    assert_eq!(error.operation, GitOperation::StartupPull);
    assert_eq!(error.root_alias, "local");
}

#[test]
fn retained_auto_stashes_from_multiple_roots_share_one_recovery_alert() {
    let workspace = TempDir::new().unwrap();
    let mount = TempDir::new().unwrap();
    let mut local_repo = init_repo(workspace.path(), "local-seed");
    let mut mount_repo = init_repo(mount.path(), "mount-seed");
    retain_auto_stash(&mut local_repo, "local-retained.md");
    retain_auto_stash(&mut mount_repo, "mount-retained.md");
    write_mount_config(workspace.path(), "kb", mount.path());

    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = false;
    let preparation = prepare_workspace_open(workspace.path(), &config).unwrap();
    let report = preparation
        .retained_stash_recovery_report
        .as_ref()
        .expect("retained stashes should create a report");
    assert_eq!(report.stashes().len(), 2);

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    surface_retained_stash_recovery_report(&mut executor, Some(report));
    let alert = executor
        .status_alert()
        .expect("aggregate alert should be set");
    assert!(alert.message.contains("local"));
    assert!(alert.message.contains("kb"));
    let local_repository_root = fs::canonicalize(workspace.path()).unwrap();
    let mount_repository_root = fs::canonicalize(mount.path()).unwrap();
    assert!(
        alert
            .message
            .contains(&local_repository_root.display().to_string())
    );
    assert!(
        alert
            .message
            .contains(&mount_repository_root.display().to_string())
    );
    assert!(alert.message.contains("external Git tooling"));
}

#[test]
fn retained_stash_recovery_report_preserves_existing_conflict_alert() {
    let workspace = TempDir::new().unwrap();
    let mut repository = init_repo(workspace.path(), "local-seed");
    retain_auto_stash(&mut repository, "retained-local.md");

    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = false;
    let preparation = prepare_workspace_open(workspace.path(), &config).unwrap();
    let report = preparation
        .retained_stash_recovery_report
        .as_ref()
        .expect("retained stash should create a recovery report");

    let existing_conflict_alert = "Git conflict: rebase in progress".to_string();
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_status_error(existing_conflict_alert);
    let existing_conflict_alert = executor
        .status_alert()
        .cloned()
        .expect("conflict alert should be set");
    surface_retained_stash_recovery_report(&mut executor, Some(report));

    assert_eq!(
        executor.status_alert(),
        Some(&existing_conflict_alert),
        "retained-stash recovery must not replace the conflict alert"
    );
}
