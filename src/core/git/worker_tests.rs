// Tests for Git worker
//
// These tests verify the background worker functionality for Git status polling.

use super::GitStatus;
use super::worker::*;
use git2::{Repository, Signature};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn create_test_repo() -> (TempDir, Repository) {
    let temp_dir = TempDir::new().unwrap();
    let repo = Repository::init(temp_dir.path()).unwrap();

    // Configure user for commits
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test User").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();

    (temp_dir, repo)
}

fn create_initial_commit(repo: &Repository) {
    // Create a file
    let file_path = repo.workdir().unwrap().join("test.txt");
    fs::write(&file_path, "initial content").unwrap();

    // Stage and commit
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("test.txt")).unwrap();
    index.write().unwrap();

    let tree_id = index.write_tree().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let sig = Signature::now("Test User", "test@example.com").unwrap();

    repo.commit(Some("HEAD"), &sig, &sig, "Initial commit", &tree, &[])
        .unwrap();
}

fn assert_update_status(update: GitStatusUpdate) -> GitStatus {
    update.status.expect("Expected aggregated Git status")
}

fn wait_for_worker_update(worker: &GitWorker) -> Option<GitStatusUpdate> {
    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        if let Some(update) = worker.try_recv() {
            return Some(update);
        }

        assert!(
            Instant::now() < deadline,
            "Timed out waiting for Git worker update"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn test_worker_creation() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with very short poll interval for faster shutdown
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 1);
    assert!(worker.is_ok(), "Worker should be created successfully");

    worker.unwrap().shutdown();
}

#[test]
fn test_worker_shutdown_joins_background_thread_within_deadline() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 3600).unwrap();
    wait_for_worker_update(&worker).expect("initial update expected");
    let (sender, receiver) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        worker.shutdown();
        sender.send(()).unwrap();
    });

    receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("GitWorker::shutdown must join the background thread within the deadline");
}

#[test]
fn test_worker_initial_status() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with short poll interval for faster shutdown
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 1).unwrap();

    // Receive initial status
    let update = wait_for_worker_update(&worker);
    assert!(update.is_some(), "Should receive initial status");

    let status = assert_update_status(update.unwrap());
    match status {
        GitStatus::Clean => {
            // Expected for clean repository
        }
        _ => panic!("Expected Clean status, got {:?}", status),
    }

    worker.shutdown();
}

#[test]
fn test_worker_trigger_check() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with very long poll interval (we'll use trigger instead)
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 3600).unwrap();

    // Wait for initial status
    let initial = wait_for_worker_update(&worker);
    assert!(initial.is_some(), "Should receive initial status");

    // Make a change to the repository
    let file_path = repo.workdir().unwrap().join("new_file.txt");
    fs::write(&file_path, "new content").unwrap();

    // Trigger immediate check
    worker.trigger_check();

    // Should receive status update (status changed from Clean to Dirty)
    let update = wait_for_worker_update(&worker);
    assert!(update.is_some(), "Should receive triggered status update");

    // Verify status is now dirty
    match assert_update_status(update.unwrap()) {
        GitStatus::Dirty { .. } => {
            // Expected after adding new file
        }
        other => panic!("Expected Dirty status after adding file, got {:?}", other),
    }

    worker.shutdown();
}

#[test]
fn test_worker_running_flag() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with short poll interval for faster shutdown
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 1).unwrap();

    // Initially not running
    assert!(!worker.is_running(), "Should not be running initially");

    // Set running
    worker.set_running(true);
    assert!(
        worker.is_running(),
        "Should be running after set_running(true)"
    );

    // Clear running
    worker.set_running(false);
    assert!(
        !worker.is_running(),
        "Should not be running after set_running(false)"
    );

    worker.shutdown();
}

#[test]
fn test_worker_get_running_flag() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with short poll interval for faster shutdown
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 1).unwrap();

    // Get running flag
    let flag = worker.get_running_flag();

    // Modify flag
    flag.store(true, Ordering::SeqCst);
    assert!(worker.is_running(), "Worker should reflect flag state");

    worker.shutdown();
}

#[test]
fn test_worker_get_trigger_sender() {
    let (_temp_dir, repo) = create_test_repo();
    create_initial_commit(&repo);

    // Create worker with very long poll interval (we'll use trigger instead)
    let worker = GitWorker::new(repo.workdir().unwrap().to_path_buf(), 3600).unwrap();

    // Wait for initial status
    let initial = wait_for_worker_update(&worker);
    assert!(initial.is_some(), "Should receive initial status");

    // Make a change to the repository
    let file_path = repo.workdir().unwrap().join("another_file.txt");
    fs::write(&file_path, "another content").unwrap();

    // Get trigger sender
    let sender = worker.get_trigger_sender();

    // Send trigger via sender
    sender.send(()).unwrap();

    // Should receive status update (status changed from Clean to Dirty)
    let update = wait_for_worker_update(&worker);
    assert!(update.is_some(), "Should receive triggered status update");

    // Verify status is now dirty
    match assert_update_status(update.unwrap()) {
        GitStatus::Dirty { .. } => {
            // Expected after adding new file
        }
        other => panic!("Expected Dirty status after adding file, got {:?}", other),
    }

    worker.shutdown();
}

#[test]
fn test_worker_aggregates_multiple_roots() {
    let workspace = TempDir::new().unwrap();
    let local_repo = Repository::init(workspace.path()).unwrap();
    create_initial_commit(&local_repo);

    let mount_repo_dir = TempDir::new().unwrap();
    let mount_repo = Repository::init(mount_repo_dir.path()).unwrap();
    create_initial_commit(&mount_repo);

    let sinota_dir = workspace.path().join(".sinota");
    fs::create_dir_all(&sinota_dir).unwrap();
    fs::write(
        sinota_dir.join("mounts.toml"),
        format!(
            "version = 1\n\n[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_repo_dir.path())
        ),
    )
    .unwrap();

    let worker = GitWorker::new(workspace.path().to_path_buf(), 3600).unwrap();
    let initial = wait_for_worker_update(&worker).expect("initial update expected");
    assert!(initial.status.is_some());
    assert_eq!(initial.root_statuses.len(), 2);
    assert_eq!(initial.root_statuses[0].alias, "local");
    assert_eq!(initial.root_statuses[1].alias, "kb");
    assert!(matches!(initial.status, Some(GitStatus::Clean)));

    let mount_file = mount_repo_dir.path().join("new_file.txt");
    fs::write(&mount_file, "dirty mount").unwrap();
    worker.trigger_check();
    let update = wait_for_worker_update(&worker).expect("status update expected after trigger");
    assert!(matches!(update.status, Some(GitStatus::Dirty { .. })));
    assert_eq!(update.root_statuses.len(), 2);
    worker.shutdown();
}
