use std::fs;
use std::path::Path;

use git2::{Repository, Signature, StashFlags};

use super::super::*;
use super::SwitchContext;
use crate::core::document::{Document, PageKey};
use crate::core::file_watcher::{FileEvent, FileWatcher, FileWatcherConfig};
use crate::core::persistence::{WorkspaceGitignore, write_recovery_artifact};

fn init_repo(path: &Path) -> Repository {
    let repo = Repository::init(path).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Sinota Test").unwrap();
    config
        .set_str("user.email", "sinota-test@example.com")
        .unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    fs::write(path.join("seed.md"), "seed\n").unwrap();
    commit_all(&repo, "seed");
    repo
}

fn commit_all(repo: &Repository, message: &str) {
    let mut index = repo.index().unwrap();
    index
        .add_all(["."].iter(), git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = Signature::now("Sinota Test", "sinota-test@example.com").unwrap();
    let parents = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let parent_refs = parents.iter().collect::<Vec<_>>();
    repo.commit(
        Some("HEAD"),
        &signature,
        &signature,
        message,
        &tree,
        &parent_refs,
    )
    .unwrap();
}

fn configure_local_upstream(repo: &Repository, remote_dir: &Path) {
    let remote = Repository::init_bare(remote_dir).unwrap();
    repo.remote("origin", &remote_dir.to_string_lossy())
        .unwrap();
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    repo.find_remote("origin")
        .unwrap()
        .push(&[&refspec], None)
        .unwrap();
    remote
        .reference_symbolic(
            "HEAD",
            &format!("refs/heads/{branch}"),
            true,
            "test default branch",
        )
        .unwrap();
    let mut config = repo.config().unwrap();
    config
        .set_str(&format!("branch.{branch}.remote"), "origin")
        .unwrap();
    config
        .set_str(
            &format!("branch.{branch}.merge"),
            &format!("refs/heads/{branch}"),
        )
        .unwrap();
}

fn page_text(document: &Document, page_name: &str) -> String {
    let page = document.get_page(&PageKey::from_name(page_name)).unwrap();
    document
        .get_block(&page.root_blocks[0])
        .unwrap()
        .text_content()
}

fn retain_auto_stash(repo: &mut Repository) {
    fs::write(repo.workdir().unwrap().join("retained.md"), "retained\n").unwrap();
    let signature = repo.signature().unwrap();
    repo.stash_save(
        &signature,
        "sinota-auto-stash:workspace-switch-test",
        Some(StashFlags::INCLUDE_UNTRACKED),
    )
    .unwrap();
}

#[test]
fn workspace_switch_loads_target_content_pulled_before_document_creation() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let remote = tempfile::tempdir().unwrap();
    let target_repo = init_repo(target.path());
    configure_local_upstream(&target_repo, remote.path());
    let updater_dir = tempfile::tempdir().unwrap();
    let updater = Repository::clone(remote.path().to_str().unwrap(), updater_dir.path()).unwrap();
    let mut updater_config = updater.config().unwrap();
    updater_config.set_str("user.name", "Sinota Test").unwrap();
    updater_config
        .set_str("user.email", "sinota-test@example.com")
        .unwrap();
    fs::create_dir_all(updater_dir.path().join("pages")).unwrap();
    fs::write(
        updater_dir.path().join("pages/Target.md"),
        "- pulled target\n",
    )
    .unwrap();
    commit_all(&updater, "add target page");
    let branch = updater.head().unwrap().shorthand().unwrap().to_string();
    updater
        .find_remote("origin")
        .unwrap()
        .push(&[&format!("refs/heads/{branch}:refs/heads/{branch}")], None)
        .unwrap();

    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = true;
    let mut context = SwitchContext::new(source.path(), config);
    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert_eq!(
        page_text(&context.executor.document, "Target"),
        "pulled target"
    );
}

#[test]
fn workspace_switch_loads_the_final_target_disk_state_after_startup_git_failure() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    init_repo(target.path());
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(
        target.path().join("pages/Target.md"),
        "- final target state\n",
    )
    .unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = true;
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert_eq!(
        page_text(&context.executor.document, "Target"),
        "final target state"
    );
    assert!(context.git_worker.is_some());
}

#[test]
fn workspace_switch_keeps_source_active_when_target_mount_validation_fails() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    init_repo(source.path());
    fs::create_dir_all(target.path().join(".sinota")).unwrap();
    fs::write(
        target.path().join(".sinota/mounts.toml"),
        "version = invalid\n",
    )
    .unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let mut context = SwitchContext::new(source.path(), config);
    context.git_worker = GitWorker::new(
        source.path().to_path_buf(),
        context.config.git.poll_interval_seconds,
    )
    .ok();
    let source_page = context
        .executor
        .document
        .get_or_create_page("Source".to_string())
        .key
        .clone();

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, source.path());
    assert!(context.executor.document.get_page(&source_page).is_some());
    assert!(context.git_worker.is_some());
    assert!(context.runtime_state.flash_message.is_some());
    context.git_worker.take().unwrap().shutdown();
}

/// The list of mounts remembered from the first open must not hide that a
/// folder is missing (`spec/147-mountable-markdown-directories.md` §3).
#[test]
fn workspace_with_a_missing_mount_folder_cannot_be_opened_again() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("kb");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Page.md"), "- base\n").unwrap();
    fs::create_dir_all(first.path().join(".sinota")).unwrap();
    fs::write(
        first.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(&folder)
        ),
    )
    .unwrap();
    let mut context = SwitchContext::new(second.path(), AppConfig::default());
    context.switch_to(first.path());
    assert_eq!(context.workspace_dir, first.path());
    context.switch_to(second.path());
    fs::remove_dir_all(&folder).unwrap();

    context.switch_to(first.path());

    assert_eq!(context.workspace_dir, second.path());
    let message = context.runtime_state.flash_message.clone().unwrap();
    assert!(message.contains("points to missing path"), "{message}");
    assert!(prepare_workspace_open(first.path(), &context.config).is_err());
    assert!(!folder.exists());
}

#[test]
fn workspace_switch_reports_retained_stashes_until_a_later_open_after_removal() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut target_repo = init_repo(target.path());
    retain_auto_stash(&mut target_repo);
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());
    assert!(
        context
            .executor
            .status_alert()
            .is_some_and(|alert| alert.message.contains("retained auto-stash"))
    );

    target_repo.stash_drop(0).unwrap();
    context.switch_to(source.path());
    context.switch_to(target.path());

    assert!(context.executor.status_alert().is_none());
}

#[test]
fn workspace_switch_keeps_retained_stash_alert_when_startup_error_update_is_consumed() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut target_repo = init_repo(target.path());
    retain_auto_stash(&mut target_repo);
    let mut config = AppConfig::default();
    config.git.enabled = true;
    config.git.auto_pull_on_load = true;
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());

    let retained_alert = context
        .executor
        .status_alert()
        .expect("retained-stash alert should be installed during the switch")
        .message
        .clone();
    assert!(retained_alert.contains("retained auto-stash"));
    let worker = context
        .git_worker
        .as_ref()
        .expect("startup failure target should retain a Git worker");
    let mut updates_consumed = 0;
    for _ in 0..4 {
        let result = crate::app::runtime::background_tick::process_background_tick(
            &mut context.config,
            &context.workspace_dir,
            &mut context.executor,
            &mut context.runtime_state,
            &context.link_index,
            Some(worker),
        );
        updates_consumed += usize::from(result.git_status_updated);
        assert_eq!(
            context.executor.status_alert().map(|alert| &alert.message),
            Some(&retained_alert),
            "queued startup errors must not replace actionable recovery guidance"
        );
    }
    assert!(
        updates_consumed >= 2,
        "offline status and queued startup error updates should be consumed"
    );
}

#[test]
fn workspace_switch_replaces_source_watcher_after_target_preparation() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    fs::create_dir_all(source.path().join("pages")).unwrap();
    fs::create_dir_all(source.path().join("journals")).unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(
        source.path().join("pages/Shared.md"),
        "- source event content\n",
    )
    .unwrap();
    fs::write(
        target.path().join("pages/Shared.md"),
        "- prepared target content\n",
    )
    .unwrap();

    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    context.config.reload.enabled = true;
    context.config.reload.debounce_ms = 10;
    context.runtime_state.file_watcher = Some(
        FileWatcher::new(FileWatcherConfig {
            workspace_dir: source.path(),
            pages_dir: &source.path().join("pages"),
            journals_dir: &source.path().join("journals"),
            mounts: &[],
            config_path: None,
            debounce_ms: context.config.reload.debounce_ms,
            workspace_gitignore: WorkspaceGitignore::load(source.path(), false),
            respect_gitignore: false,
        })
        .unwrap(),
    );
    // Model an event already delivered by the source watcher without relying on
    // platform-specific notification latency.
    context
        .runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            "shared".to_string(),
            source.path().join("pages/Shared.md"),
        ));

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert_eq!(
        page_text(&context.executor.document, "Shared"),
        "prepared target content"
    );
    assert_eq!(
        context
            .runtime_state
            .file_watcher
            .as_ref()
            .expect("target watcher should be installed after target preparation")
            .workspace_dir_for_tests(),
        target.path(),
        "active watcher should watch the target workspace"
    );
    assert!(context.runtime_state.pending_file_events.is_empty());

    crate::app::runtime::background_tick::process_background_tick(
        &mut context.config,
        &context.workspace_dir,
        &mut context.executor,
        &mut context.runtime_state,
        &context.link_index,
        None,
    );
    assert_eq!(
        page_text(&context.executor.document, "Shared"),
        "prepared target content",
        "a source watcher event must not reload the active target document"
    );
}

#[test]
fn workspace_switch_applies_recovery_after_the_target_base_snapshot() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(target.path().join("pages/Alpha.md"), "- disk state\n").unwrap();
    let key = PageKey::from_name("Alpha");
    // Loaded first, so that the artifact records the file as the base.
    let mut recovery =
        crate::core::persistence::load_document(target.path(), &AppConfig::default()).unwrap();
    let block = recovery.get_page(&key).unwrap().root_blocks[0];
    recovery
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "recovered ");
    recovery.mark_page_dirty(&key);
    write_recovery_artifact(&recovery, target.path()).unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());

    context.switch_to(target.path());

    assert_eq!(
        page_text(&context.executor.document, "Alpha"),
        "recovered disk state"
    );
    assert!(context.executor.document.get_page(&key).unwrap().dirty);
    assert_eq!(
        fs::read_to_string(target.path().join("pages/Alpha.md")).unwrap(),
        "- disk state\n"
    );
}
