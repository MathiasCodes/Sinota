use git2::{Repository, Signature};
use std::fs;
use std::path::Path;
use std::time::Duration;
use tempfile::TempDir;

use crate::core::git::discover_retained_sinota_auto_stashes;

use super::commands::{pull_rebase_with_autostash, run_git_cli};
use super::repository::GitRoot;
use super::stash::{
    AUTO_STASH_MARKER, create_scoped_auto_stash, discover_retained_auto_stashes, restore_auto_stash,
};

fn create_test_repo() -> (TempDir, Repository) {
    let temp_dir = TempDir::new().unwrap();
    let repo = Repository::init(temp_dir.path()).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test User").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    (temp_dir, repo)
}

fn commit_all(repo: &Repository, message: &str) {
    let mut index = repo.index().unwrap();
    index
        .add_all(["."].iter(), git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree_id = index.write_tree().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let signature = Signature::now("Test User", "test@example.com").unwrap();
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let parents: Vec<_> = parent.as_ref().into_iter().collect();
    repo.commit(
        Some("HEAD"),
        &signature,
        &signature,
        message,
        &tree,
        &parents,
    )
    .unwrap();
}

fn create_stash(repo: &mut Repository, path: &Path, contents: &str, message: &str) {
    fs::write(path, contents).unwrap();
    let signature = Signature::now("Test User", "test@example.com").unwrap();
    repo.stash_save(&signature, message, None).unwrap();
}

fn stash_messages(repo: &mut Repository) -> Vec<String> {
    let mut messages = Vec::new();
    repo.stash_foreach(|_, message, _| {
        messages.push(message.to_string());
        true
    })
    .unwrap();
    messages
}

fn root(repo: &Repository, alias: &str, content_root_path: &Path) -> GitRoot {
    GitRoot {
        alias: alias.to_string(),
        content_root_path: content_root_path.to_path_buf(),
        repository_root_path: repo.workdir().unwrap().to_path_buf(),
    }
}

fn configure_local_upstream(repo: &Repository, remote_dir: &Path) {
    Repository::init_bare(remote_dir).unwrap();
    repo.remote("origin", &remote_dir.to_string_lossy())
        .unwrap();
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    repo.find_remote("origin")
        .unwrap()
        .push(&[&refspec], None)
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

#[test]
fn retained_stash_discovery_filters_markers_without_repository_side_effects() {
    let (_temp_dir, mut repo) = create_test_repo();
    let note = repo.workdir().unwrap().join("note.md");
    fs::write(&note, "base\n").unwrap();
    commit_all(&repo, "Initial");

    create_stash(&mut repo, &note, "ordinary\n", "ordinary user stash");
    create_stash(
        &mut repo,
        &note,
        "retained\n",
        "sinota-auto-stash:previous-operation",
    );
    let messages_before = stash_messages(&mut repo);
    let head_before = repo.head().unwrap().target();
    let note_before = fs::read_to_string(&note).unwrap();

    let retained = discover_retained_sinota_auto_stashes(repo.workdir().unwrap());

    assert_eq!(retained.len(), 1);
    assert_eq!(retained[0].alias, "local");
    assert_eq!(
        retained[0].repository_path,
        fs::canonicalize(repo.workdir().unwrap()).unwrap()
    );
    assert!(retained[0].stash_message.contains(AUTO_STASH_MARKER));
    assert!(retained[0].manual_recovery_required);
    assert_eq!(stash_messages(&mut repo), messages_before);
    assert_eq!(repo.head().unwrap().target(), head_before);
    assert_eq!(fs::read_to_string(&note).unwrap(), note_before);
}

#[test]
fn retained_stash_discovery_reports_multiple_roots_without_side_effects() {
    let (_local_temp_dir, mut local_repo) = create_test_repo();
    let (_mount_temp_dir, mut mount_repo) = create_test_repo();
    let local_note = local_repo.workdir().unwrap().join("local.md");
    let mount_note = mount_repo.workdir().unwrap().join("mount.md");
    fs::write(&local_note, "local base\n").unwrap();
    fs::write(&mount_note, "mount base\n").unwrap();
    commit_all(&local_repo, "Initial local");
    commit_all(&mount_repo, "Initial mount");

    create_stash(
        &mut local_repo,
        &local_note,
        "local retained\n",
        "sinota-auto-stash:local-operation",
    );
    create_stash(
        &mut mount_repo,
        &mount_note,
        "mount retained\n",
        "sinota-auto-stash:mount-operation",
    );
    let local_messages_before = stash_messages(&mut local_repo);
    let mount_messages_before = stash_messages(&mut mount_repo);
    let local_head_before = local_repo.head().unwrap().target();
    let mount_head_before = mount_repo.head().unwrap().target();
    let local_workdir = local_repo.workdir().unwrap().to_path_buf();
    let mount_workdir = mount_repo.workdir().unwrap().to_path_buf();

    let retained = discover_retained_auto_stashes(&[
        root(&local_repo, "local", &local_workdir),
        root(&mount_repo, "kb", &mount_workdir),
    ]);

    assert_eq!(retained.len(), 2);
    assert_eq!(retained[0].alias, "local");
    assert_eq!(retained[0].repository_path, local_workdir);
    assert_eq!(retained[1].alias, "kb");
    assert_eq!(retained[1].repository_path, mount_workdir);
    assert!(retained.iter().all(|stash| stash.manual_recovery_required));
    assert_eq!(stash_messages(&mut local_repo), local_messages_before);
    assert_eq!(stash_messages(&mut mount_repo), mount_messages_before);
    assert_eq!(local_repo.head().unwrap().target(), local_head_before);
    assert_eq!(mount_repo.head().unwrap().target(), mount_head_before);
    assert_eq!(fs::read_to_string(&local_note).unwrap(), "local base\n");
    assert_eq!(fs::read_to_string(&mount_note).unwrap(), "mount base\n");
}

#[test]
fn operation_restores_only_its_new_auto_stash_and_preserves_existing_stashes() {
    let (_temp_dir, mut repo) = create_test_repo();
    let note = repo.workdir().unwrap().join("note.md");
    fs::write(&note, "base\n").unwrap();
    commit_all(&repo, "Initial");

    create_stash(&mut repo, &note, "ordinary\n", "ordinary user stash");
    create_stash(
        &mut repo,
        &note,
        "retained\n",
        "sinota-auto-stash:previous-operation",
    );
    let mut messages_before = stash_messages(&mut repo);
    let new_note = repo.workdir().unwrap().join("new-note.md");
    fs::write(&new_note, "new local note\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let operation_stash =
        create_scoped_auto_stash(&mut repo, &repo_path, &workdir, Duration::from_secs(10)).unwrap();
    assert!(!new_note.exists());
    create_stash(
        &mut repo,
        &note,
        "later ordinary\n",
        "later ordinary user stash",
    );
    let later_message = stash_messages(&mut repo).into_iter().next().unwrap();
    messages_before.insert(0, later_message);

    restore_auto_stash(&mut repo, &operation_stash, Duration::from_secs(10)).unwrap();

    assert_eq!(fs::read_to_string(&new_note).unwrap(), "new local note\n");
    assert_eq!(stash_messages(&mut repo), messages_before);
}

#[test]
fn pull_rebase_restores_only_its_own_auto_stash_with_a_local_upstream() {
    let (_temp_dir, mut repo) = create_test_repo();
    let note = repo.workdir().unwrap().join("note.md");
    fs::write(&note, "base\n").unwrap();
    commit_all(&repo, "Initial");
    let remote = TempDir::new().unwrap();
    configure_local_upstream(&repo, remote.path());

    create_stash(&mut repo, &note, "ordinary\n", "ordinary user stash");
    create_stash(
        &mut repo,
        &note,
        "retained\n",
        "sinota-auto-stash:previous-operation",
    );
    let messages_before = stash_messages(&mut repo);
    let new_note = repo.workdir().unwrap().join("new-note.md");
    fs::write(&new_note, "new local note\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let workdir = repo.workdir().unwrap().to_path_buf();

    pull_rebase_with_autostash(&repo_path, &workdir, 10).unwrap();

    assert_eq!(fs::read_to_string(&new_note).unwrap(), "new local note\n");
    assert_eq!(stash_messages(&mut repo), messages_before);
}

#[test]
fn pull_rebase_with_tracked_dirty_journal_refreshes_after_auto_stash() {
    let (_temp_dir, repo) = create_test_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let journal = workdir.join("journals/2026_09_15.md");
    fs::create_dir_all(journal.parent().unwrap()).unwrap();
    fs::write(&journal, "# Journal\n\n- base\n").unwrap();
    commit_all(&repo, "Initial journal");

    let remote = TempDir::new().unwrap();
    configure_local_upstream(&repo, remote.path());

    let upstream_workdir = TempDir::new().unwrap();
    let upstream_repo =
        Repository::clone(&remote.path().to_string_lossy(), upstream_workdir.path()).unwrap();
    fs::write(
        upstream_workdir.path().join("upstream.md"),
        "upstream change\n",
    )
    .unwrap();
    commit_all(&upstream_repo, "Upstream change");
    let branch = upstream_repo
        .head()
        .unwrap()
        .shorthand()
        .unwrap()
        .to_string();
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    upstream_repo
        .find_remote("origin")
        .unwrap()
        .push(&[&refspec], None)
        .unwrap();

    fs::write(workdir.join("local.md"), "local commit\n").unwrap();
    commit_all(&repo, "Local change");
    fs::write(&journal, "# Journal\n\n- base\n- local edit\n").unwrap();
    let repo_path = repo.path().to_path_buf();

    pull_rebase_with_autostash(&repo_path, &workdir, 10).unwrap();

    assert_eq!(
        fs::read_to_string(&journal).unwrap(),
        "# Journal\n\n- base\n- local edit\n"
    );
    assert_eq!(
        fs::read_to_string(workdir.join("upstream.md")).unwrap(),
        "upstream change\n"
    );
    assert!(stash_messages(&mut Repository::open(&repo_path).unwrap()).is_empty());
}

#[test]
fn scoped_auto_stash_restores_untracked_files_without_touching_outside_scope() {
    let (_temp_dir, mut repo) = create_test_repo();
    let content_root = repo.workdir().unwrap().join("notes");
    fs::create_dir_all(&content_root).unwrap();
    fs::write(content_root.join("tracked.md"), "base\n").unwrap();
    commit_all(&repo, "Initial");

    let in_scope = content_root.join("in-scope.md");
    let out_of_scope = repo.workdir().unwrap().join("outside.md");
    fs::write(&in_scope, "in scope\n").unwrap();
    fs::write(&out_of_scope, "outside scope\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let operation_stash = create_scoped_auto_stash(
        &mut repo,
        &repo_path,
        &content_root,
        Duration::from_secs(10),
    )
    .unwrap();

    assert!(!in_scope.exists());
    assert_eq!(
        fs::read_to_string(&out_of_scope).unwrap(),
        "outside scope\n"
    );
    restore_auto_stash(&mut repo, &operation_stash, Duration::from_secs(10)).unwrap();
    assert_eq!(fs::read_to_string(&in_scope).unwrap(), "in scope\n");
    assert_eq!(
        fs::read_to_string(&out_of_scope).unwrap(),
        "outside scope\n"
    );
}

#[test]
fn failed_auto_stash_restoration_retains_manual_recovery_stash() {
    let (_temp_dir, mut repo) = create_test_repo();
    let note = repo.workdir().unwrap().join("note.md");
    fs::write(&note, "base\n").unwrap();
    commit_all(&repo, "Initial");

    fs::write(&note, "stashed local change\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let operation_stash =
        create_scoped_auto_stash(&mut repo, &repo_path, &workdir, Duration::from_secs(10)).unwrap();
    fs::write(&note, "conflicting working tree change\n").unwrap();

    let error =
        restore_auto_stash(&mut repo, &operation_stash, Duration::from_secs(10)).unwrap_err();
    assert!(error.message.contains("manual recovery"));

    let retained = discover_retained_auto_stashes(&[root(&repo, "local", &workdir)]);
    assert_eq!(retained.len(), 1);
    assert!(retained[0].manual_recovery_required);
    assert!(retained[0].stash_message.contains(AUTO_STASH_MARKER));
}

#[test]
fn stash_restoration_conflict_retains_stash_for_manual_recovery() {
    let (_temp_dir, mut repo) = create_test_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let conflict_note = workdir.join("conflict.md");
    fs::write(&conflict_note, "base\n").unwrap();
    commit_all(&repo, "Initial");

    fs::write(&conflict_note, "stashed local change\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let operation_stash =
        create_scoped_auto_stash(&mut repo, &repo_path, &workdir, Duration::from_secs(10)).unwrap();

    fs::write(&conflict_note, "current committed change\n").unwrap();
    commit_all(&repo, "Current change");

    let error =
        restore_auto_stash(&mut repo, &operation_stash, Duration::from_secs(10)).unwrap_err();

    assert!(
        error.message.contains("produced index conflicts"),
        "{}",
        error.message
    );
    assert!(error.message.contains("manual recovery"));
    assert!(repo.index().unwrap().has_conflicts());
    let retained = discover_retained_auto_stashes(&[root(&repo, "local", &workdir)]);
    assert_eq!(retained.len(), 1);
    assert!(retained[0].manual_recovery_required);
    assert!(retained[0].stash_message.contains(AUTO_STASH_MARKER));
}

#[test]
fn tracked_crlf_autocrlf_auto_stash_restores_and_removes_operation_stash() {
    let (_temp_dir, mut repo) = create_test_repo();
    repo.config()
        .unwrap()
        .set_bool("core.autocrlf", true)
        .unwrap();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let note = workdir.join("note.md");
    let timeout = Duration::from_secs(10);
    fs::write(&note, b"base\r\n").unwrap();
    run_git_cli(&workdir, &["add", "note.md"], timeout).unwrap();
    run_git_cli(&workdir, &["commit", "-m", "Initial"], timeout).unwrap();

    {
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        let tree = head.tree().unwrap();
        let blob = repo
            .find_blob(tree.get_path(Path::new("note.md")).unwrap().id())
            .unwrap();
        assert_eq!(blob.content(), b"base\n");
    }

    fs::write(&note, b"base\r\nlocal change\r\n").unwrap();
    let repo_path = repo.path().to_path_buf();
    let operation_stash =
        create_scoped_auto_stash(&mut repo, &repo_path, &workdir, timeout).unwrap();
    assert_eq!(fs::read(&note).unwrap(), b"base\r\n");

    restore_auto_stash(&mut repo, &operation_stash, timeout).unwrap();

    assert_eq!(fs::read(&note).unwrap(), b"base\r\nlocal change\r\n");
    assert!(stash_messages(&mut repo).is_empty());
}
