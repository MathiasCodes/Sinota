// Git command execution
//
// This module provides Git command execution functions (fetch, commit, push, pull).
// All operations run in background threads to avoid blocking the UI.

use git2::{
    BranchType, Cred, CredentialType, ErrorCode, FetchOptions, RemoteCallbacks, Repository,
    StatusOptions, TreeWalkMode,
};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use super::absent::{
    ReadFailures, add_all_keeping_unreadable, is_only_unreadable, is_unreadable_intent_to_add,
};
use super::repository::{GitRoot, ignore_staged_saves};
use super::stash::{create_scoped_auto_stash, restore_auto_stash};
use super::status::{
    GitBatchAggregate, GitBatchResult, GitRootOperationResult, GitRootOperationResultKind,
    RepositoryConflictState, aggregate_batch_result,
};
use super::worker::GitStatusUpdate;
use super::{
    GitError, GitOperation, GitOperationError, check_index_conflicts, check_repository_state,
    detect_repository, discover_participating_git_roots,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitBatchStartOutcome {
    Started,
    SkippedRunning,
    SkippedNoRepositories,
}

/// Execute git fetch in a background thread
///
/// Fetches from the default remote (origin) without blocking the UI.
/// Logs the result but does not return it (fire-and-forget).
///
/// # Arguments
/// * `workspace_path` - Path to the workspace directory
/// * `is_running` - Optional shared flag to track running state
/// * `trigger_sender` - Optional sender to trigger status check after completion
///
/// # Returns
/// * `Ok(())` if fetch was started successfully
/// * `Err(GitError)` if repository detection failed
pub fn execute_fetch(
    workspace_path: &Path,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_fetch_with_timeout(
        workspace_path,
        30,
        is_running,
        trigger_sender,
        status_sender,
    )
}

pub fn execute_fetch_with_timeout(
    workspace_path: &Path,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_fetch_with_timeout_outcome(
        workspace_path,
        network_timeout_seconds,
        is_running,
        trigger_sender,
        status_sender,
    )
    .map(|_| ())
}

pub fn execute_fetch_with_timeout_outcome(
    workspace_path: &Path,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<GitBatchStartOutcome, GitError> {
    if !try_start_git_batch(is_running.as_ref()) {
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "GIT_FETCH_BATCH_SKIPPED_RUNNING"
        );
        return Ok(GitBatchStartOutcome::SkippedRunning);
    }

    let participating_roots = discover_participating_git_roots(workspace_path);
    if participating_roots.is_empty() {
        clear_git_batch_running(is_running.as_ref());
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_FETCH_BATCH_NO_REPOSITORIES",
            "workspace" => workspace_path.display()
        );
        return Ok(GitBatchStartOutcome::SkippedNoRepositories);
    }

    // Spawn background thread for fetch
    thread::spawn(move || {
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_FETCH_BATCH_START",
            "roots" => participating_roots.len()
        );
        let batch_result =
            execute_fetch_batch_for_roots(participating_roots, network_timeout_seconds);

        emit_fetch_failure_alerts(&batch_result, status_sender.as_ref());

        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_FETCH_BATCH_COMPLETE",
            "aggregate" => format!("{:?}", batch_result.aggregate),
            "roots" => batch_result.root_results.len()
        );
        for root_result in &batch_result.root_results {
            crate::log_event!(
                crate::core::logging::LogLevel::Info,
                "GIT_FETCH_BATCH_ROOT_RESULT",
                "alias" => root_result.alias.as_str(),
                "repo_path" => root_result.repository_path.as_str(),
                "result" => format!("{:?}", root_result.kind),
                "message" => root_result.message.as_deref().unwrap_or("")
            );
        }
        if matches!(
            batch_result.aggregate,
            GitBatchAggregate::Failure | GitBatchAggregate::PartialFailure
        ) {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_FETCH_BATCH_HAS_FAILURES",
                "aggregate" => format!("{:?}", batch_result.aggregate)
            );
        }

        clear_git_batch_running(is_running.as_ref());

        // Trigger status check after completion
        if let Some(ref sender) = trigger_sender {
            let _ = sender.send(());
        }
    });

    Ok(GitBatchStartOutcome::Started)
}

fn execute_fetch_batch_for_roots(
    roots: Vec<GitRoot>,
    network_timeout_seconds: u64,
) -> GitBatchResult {
    if roots.is_empty() {
        return GitBatchResult {
            operation: GitOperation::Fetch,
            root_results: Vec::new(),
            aggregate: GitBatchAggregate::NoRepositories,
        };
    }

    let mut handles = Vec::with_capacity(roots.len());
    for (idx, root) in roots.into_iter().enumerate() {
        handles.push(thread::spawn(move || {
            let operation_result =
                match fetch_from_remote(&root.repository_root_path, network_timeout_seconds) {
                    Ok(()) => GitRootOperationResult {
                        alias: root.alias,
                        repository_path: root.repository_root_path.display().to_string(),
                        operation: GitOperation::Fetch,
                        kind: GitRootOperationResultKind::Success,
                        message: None,
                    },
                    Err(error) => GitRootOperationResult {
                        alias: root.alias,
                        repository_path: root.repository_root_path.display().to_string(),
                        operation: GitOperation::Fetch,
                        kind: GitRootOperationResultKind::Failed,
                        message: Some(error.message),
                    },
                };
            (idx, operation_result)
        }));
    }

    let mut indexed_results = Vec::new();
    for handle in handles {
        if let Ok(result) = handle.join() {
            indexed_results.push(result);
        }
    }
    indexed_results.sort_by_key(|(idx, _)| *idx);
    let root_results: Vec<GitRootOperationResult> = indexed_results
        .into_iter()
        .map(|(_, result)| result)
        .collect();
    let aggregate = aggregate_batch_result(&root_results);

    GitBatchResult {
        operation: GitOperation::Fetch,
        root_results,
        aggregate,
    }
}

fn emit_fetch_failure_alerts(
    batch_result: &GitBatchResult,
    status_sender: Option<&Sender<GitStatusUpdate>>,
) {
    let Some(sender) = status_sender else {
        return;
    };

    for root_result in &batch_result.root_results {
        if root_result.kind != GitRootOperationResultKind::Failed {
            continue;
        }
        let message = root_result
            .message
            .as_deref()
            .unwrap_or("fetch failed")
            .to_string();
        let _ = sender.send(GitStatusUpdate {
            status: None,
            root_statuses: Vec::new(),
            operation_error: Some(GitOperationError::failed(
                GitOperation::Fetch,
                root_result.alias.clone(),
                message,
            )),
        });
    }
}

/// Execute git commit & push in a background thread
///
/// Stages all changes, commits with the provided message, and pushes to remote.
/// Logs the result but does not return it (fire-and-forget).
///
/// # Arguments
/// * `workspace_path` - Path to the workspace directory
/// * `message` - Commit message
/// * `is_running` - Optional shared flag to track running state
/// * `trigger_sender` - Optional sender to trigger status check after completion
///
/// # Returns
/// * `Ok(())` if commit & push was started successfully
/// * `Err(GitError)` if repository detection failed
pub fn execute_commit(
    workspace_path: &Path,
    message: String,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_commit_with_timeout(
        workspace_path,
        message,
        30,
        is_running,
        trigger_sender,
        status_sender,
    )
}

pub fn execute_commit_with_timeout(
    workspace_path: &Path,
    message: String,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_commit_with_timeout_outcome(
        workspace_path,
        message,
        network_timeout_seconds,
        is_running,
        trigger_sender,
        status_sender,
    )
    .map(|_| ())
}

pub fn execute_commit_with_timeout_outcome(
    workspace_path: &Path,
    message: String,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<GitBatchStartOutcome, GitError> {
    if !try_start_git_batch(is_running.as_ref()) {
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "GIT_COMMIT_PUSH_BATCH_SKIPPED_RUNNING"
        );
        return Ok(GitBatchStartOutcome::SkippedRunning);
    }

    let participating_roots = discover_participating_git_roots(workspace_path);
    if participating_roots.is_empty() {
        clear_git_batch_running(is_running.as_ref());
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_COMMIT_PUSH_BATCH_NO_REPOSITORIES",
            "workspace" => workspace_path.display()
        );
        return Ok(GitBatchStartOutcome::SkippedNoRepositories);
    }

    thread::spawn(move || {
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_COMMIT_PUSH_BATCH_START",
            "roots" => participating_roots.len()
        );
        let batch_result = execute_commit_push_batch_for_roots(
            participating_roots,
            &message,
            network_timeout_seconds,
        );
        emit_commit_push_alerts(&batch_result, status_sender.as_ref());

        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_COMMIT_PUSH_BATCH_COMPLETE",
            "aggregate" => format!("{:?}", batch_result.aggregate),
            "roots" => batch_result.root_results.len()
        );
        for root_result in &batch_result.root_results {
            crate::log_event!(
                crate::core::logging::LogLevel::Info,
                "GIT_COMMIT_PUSH_BATCH_ROOT_RESULT",
                "alias" => root_result.alias.as_str(),
                "repo_path" => root_result.repository_path.as_str(),
                "result" => format!("{:?}", root_result.kind),
                "message" => root_result.message.as_deref().unwrap_or("")
            );
        }
        if matches!(
            batch_result.aggregate,
            GitBatchAggregate::Failure | GitBatchAggregate::PartialFailure
        ) {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_COMMIT_PUSH_BATCH_HAS_FAILURES",
                "aggregate" => format!("{:?}", batch_result.aggregate)
            );
        }

        clear_git_batch_running(is_running.as_ref());

        if let Some(ref sender) = trigger_sender {
            let _ = sender.send(());
        }
    });

    Ok(GitBatchStartOutcome::Started)
}

fn execute_commit_push_batch_for_roots(
    roots: Vec<GitRoot>,
    message: &str,
    network_timeout_seconds: u64,
) -> GitBatchResult {
    if roots.is_empty() {
        return GitBatchResult {
            operation: GitOperation::Commit,
            root_results: Vec::new(),
            aggregate: GitBatchAggregate::NoRepositories,
        };
    }

    let shared_message = Arc::new(message.to_string());
    let mut handles = Vec::with_capacity(roots.len());
    for (idx, root) in roots.into_iter().enumerate() {
        let message = shared_message.clone();
        handles.push(thread::spawn(move || {
            let result = commit_push_for_root(root, message.as_str(), network_timeout_seconds);
            (idx, result)
        }));
    }

    let mut indexed_results = Vec::new();
    for handle in handles {
        if let Ok(result) = handle.join() {
            indexed_results.push(result);
        }
    }
    indexed_results.sort_by_key(|(idx, _)| *idx);
    let root_results: Vec<GitRootOperationResult> = indexed_results
        .into_iter()
        .map(|(_, result)| result)
        .collect();

    GitBatchResult {
        operation: GitOperation::Commit,
        aggregate: aggregate_batch_result(&root_results),
        root_results,
    }
}

fn commit_push_for_root(
    root: GitRoot,
    message: &str,
    network_timeout_seconds: u64,
) -> GitRootOperationResult {
    let repo_path = root.repository_root_path.clone();
    let content_root_path = root.content_root_path.clone();
    let repo_display_path = repo_path.display().to_string();
    let repo = match Repository::open(&repo_path) {
        Ok(repo) => repo,
        Err(error) => {
            return GitRootOperationResult {
                alias: root.alias,
                repository_path: repo_display_path,
                operation: GitOperation::Commit,
                kind: GitRootOperationResultKind::Failed,
                message: Some(error.message().to_string()),
            };
        }
    };

    let conflict_state = check_repository_state(&repo);
    if conflict_state != RepositoryConflictState::Clean {
        return GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_display_path,
            operation: GitOperation::Commit,
            kind: GitRootOperationResultKind::BlockedConflict,
            message: Some(conflict_state.i18n_key_suffix().to_string()),
        };
    }
    if matches!(check_index_conflicts(&repo), Ok(true)) {
        return GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_display_path,
            operation: GitOperation::Commit,
            kind: GitRootOperationResultKind::BlockedConflict,
            message: Some(
                RepositoryConflictState::IndexConflicts
                    .i18n_key_suffix()
                    .to_string(),
            ),
        };
    }

    match commit_all_changes(&repo_path, &content_root_path, message) {
        Ok(false) => GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_display_path,
            operation: GitOperation::Commit,
            kind: GitRootOperationResultKind::SkippedClean,
            message: None,
        },
        Err(error) => GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_display_path,
            operation: GitOperation::Commit,
            kind: GitRootOperationResultKind::Failed,
            message: Some(error.message),
        },
        Ok(true) => match push_to_remote(&repo_path, network_timeout_seconds) {
            Ok(()) => GitRootOperationResult {
                alias: root.alias,
                repository_path: repo_display_path,
                operation: GitOperation::Commit,
                kind: GitRootOperationResultKind::Success,
                message: None,
            },
            Err(error) => GitRootOperationResult {
                alias: root.alias,
                repository_path: repo_display_path,
                operation: GitOperation::Push,
                kind: GitRootOperationResultKind::Failed,
                message: Some(error.message),
            },
        },
    }
}

fn emit_commit_push_alerts(
    batch_result: &GitBatchResult,
    status_sender: Option<&Sender<GitStatusUpdate>>,
) {
    let Some(sender) = status_sender else {
        return;
    };

    for root_result in &batch_result.root_results {
        let op_error = match root_result.kind {
            GitRootOperationResultKind::Failed => Some(GitOperationError::failed(
                root_result.operation,
                root_result.alias.clone(),
                root_result
                    .message
                    .clone()
                    .unwrap_or_else(|| "operation failed".to_string()),
            )),
            GitRootOperationResultKind::BlockedConflict => {
                Some(GitOperationError::blocked_conflict(
                    root_result.operation,
                    root_result.alias.clone(),
                    root_result
                        .message
                        .clone()
                        .unwrap_or_else(|| "conflict".to_string()),
                ))
            }
            _ => None,
        };
        if let Some(operation_error) = op_error {
            let _ = sender.send(GitStatusUpdate {
                status: None,
                root_statuses: Vec::new(),
                operation_error: Some(operation_error),
            });
        }
    }
}

/// Commit all changes (blocking operation, should run in background thread)
///
/// Returns:
/// - `Ok(true)` if a commit was created.
/// - `Ok(false)` if no staged changes existed and the repository was clean.
pub(super) fn commit_all_changes(
    repo_path: &Path,
    content_root_path: &Path,
    message: &str,
) -> Result<bool, GitError> {
    // Open repository
    let repo = Repository::open(repo_path)?;
    ignore_staged_saves(&repo)?;

    // Get index
    let mut index = repo.index()?;

    // Stage path-scoped changes (including new files)
    let scope_pathspec = root_pathspec(repo_path, content_root_path)?;
    let pathspec = scope_pathspec.clone().unwrap_or_else(|| ".".to_string());
    let workdir = repo
        .workdir()
        .ok_or_else(|| GitError::new("Repository has no working directory"))?;
    add_all_keeping_unreadable(&mut index, workdir, &pathspec)?;
    index.write()?;

    let parent_commit = match repo.head() {
        Ok(head) => {
            let oid = head
                .target()
                .ok_or_else(|| GitError::new("HEAD has no target (detached?)"))?;
            Some(repo.find_commit(oid)?)
        }
        Err(_) => None, // No HEAD (initial commit)
    };

    let tree_id = build_scoped_commit_tree(
        &repo,
        &index,
        parent_commit.as_ref(),
        scope_pathspec.as_deref(),
    )?;
    let tree = repo.find_tree(tree_id)?;

    if let Some(parent) = parent_commit.as_ref() {
        let parent_tree = parent.tree()?;
        if parent_tree.id() == tree.id() {
            return Ok(false);
        }
    }

    let sig = repo.signature()?;

    if let Some(parent) = parent_commit {
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])?;
    } else {
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[])?;
    }

    Ok(true)
}

/// Fetch from remote (blocking operation, should run in background thread)
fn fetch_from_remote(repo_path: &Path, network_timeout_seconds: u64) -> Result<(), GitError> {
    // Open repository
    let repo = Repository::open(repo_path)?;
    let upstream_target = resolve_upstream_target(&repo)?;
    if upstream_target.is_local_upstream {
        crate::log_event!(
            crate::core::logging::LogLevel::Debug,
            "GIT_FETCH_SKIPPED_LOCAL_UPSTREAM",
            "repo_path" => repo_path.display(),
            "upstream_ref" => upstream_target.remote_tracking_ref.as_str()
        );
        return Ok(());
    }
    let timeout = sanitize_network_timeout(network_timeout_seconds);
    let deadline = Instant::now() + timeout;

    // Find remote (active branch upstream remote, fallback: origin)
    let mut remote = repo
        .find_remote(&upstream_target.remote_name)
        .map_err(|e| {
            GitError::new(format!(
                "Failed to find remote '{}': {}",
                upstream_target.remote_name, e
            ))
        })?;
    // SSH remotes are routed directly to CLI to avoid long libgit2/libssh2 auth
    // stalls and to reuse the user's working OpenSSH configuration.
    let remote_url = remote.url().ok().map(ToOwned::to_owned);
    if is_ssh_remote_url(remote_url.as_deref()) {
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_FETCH_SSH_DIRECT_CLI",
            "repo_path" => repo_path.display(),
            "remote_name" => upstream_target.remote_name.as_str(),
            "remote" => remote_url.as_deref().unwrap_or("unknown")
        );
        return run_git_cli(
            repo_path,
            &["fetch", upstream_target.remote_name.as_str()],
            timeout,
        );
    }

    // Set up callbacks (for progress reporting, authentication, etc.)
    let mut callbacks = build_remote_callbacks(&repo, Some(deadline));
    callbacks.sideband_progress(|_| Instant::now() < deadline);
    callbacks.transfer_progress(|stats| {
        if Instant::now() >= deadline {
            return false;
        }
        if stats.received_objects() == stats.total_objects() {
            crate::log_event!(
                crate::core::logging::LogLevel::Debug,
                "GIT_FETCH_PROGRESS",
                "received" => stats.received_objects(),
                "total" => stats.total_objects()
            );
        }
        true
    });

    // Set up fetch options
    let mut fetch_options = FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    match remote.fetch(&[] as &[&str], Some(&mut fetch_options), None) {
        Ok(()) => Ok(()),
        Err(error) if should_fallback_to_git_cli(&error) => {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_FETCH_AUTH_FALLBACK_TO_CLI",
                "repo_path" => repo_path.display(),
                "remote_name" => upstream_target.remote_name.as_str(),
                "libgit2_error" => error.message()
            );
            run_git_cli(
                repo_path,
                &["fetch", upstream_target.remote_name.as_str()],
                timeout,
            )
            .map_err(|cli_error| git_cli_fallback_error("fetch", error, cli_error))
        }
        Err(error) => Err(error.into()),
    }
}

/// Push to remote (blocking operation, should run in background thread)
fn push_to_remote(repo_path: &Path, network_timeout_seconds: u64) -> Result<(), GitError> {
    // Open repository
    let repo = Repository::open(repo_path)?;

    // Get current branch name
    let head = repo
        .head()
        .map_err(|e| GitError::new(format!("Failed to get HEAD: {}", e)))?;
    let branch_name = head
        .shorthand()
        .ok()
        .ok_or_else(|| GitError::new("HEAD is not a valid branch"))?;
    let timeout = sanitize_network_timeout(network_timeout_seconds);
    let deadline = Instant::now() + timeout;

    // Find remote (default: origin)
    let mut remote = repo
        .find_remote("origin")
        .map_err(|e| GitError::new(format!("Failed to find remote 'origin': {}", e)))?;
    // SSH remotes are routed directly to CLI for the same auth-compatibility
    // and latency reasons as fetch.
    let remote_url = remote.url().ok().map(ToOwned::to_owned);
    if is_ssh_remote_url(remote_url.as_deref()) {
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_PUSH_SSH_DIRECT_CLI",
            "repo_path" => repo_path.display(),
            "branch" => branch_name,
            "remote" => remote_url.as_deref().unwrap_or("unknown")
        );
        return run_git_cli(repo_path, &["push", "origin", branch_name], timeout);
    }

    // Set up callbacks (for progress reporting, authentication, etc.)
    let mut callbacks = build_remote_callbacks(&repo, Some(deadline));
    callbacks.sideband_progress(|_| Instant::now() < deadline);
    callbacks.push_update_reference(|refname, status| {
        if let Some(s) = status {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_PUSH_REJECTED",
                "ref" => refname,
                "status" => s
            );
        }
        Ok(())
    });

    // Set up push options
    let mut push_options = git2::PushOptions::new();
    push_options.remote_callbacks(callbacks);

    // Push current branch to remote
    let refspec = format!("refs/heads/{}:refs/heads/{}", branch_name, branch_name);
    match remote.push(&[&refspec], Some(&mut push_options)) {
        Ok(()) => Ok(()),
        Err(error) if should_fallback_to_git_cli(&error) => {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_PUSH_AUTH_FALLBACK_TO_CLI",
                "repo_path" => repo_path.display(),
                "branch" => branch_name,
                "libgit2_error" => error.message()
            );
            run_git_cli(repo_path, &["push", "origin", branch_name], timeout)
                .map_err(|cli_error| git_cli_fallback_error("push", error, cli_error))
        }
        Err(error) => Err(error.into()),
    }
}

/// Execute pull rebase command (fetch + rebase with auto-stash)
///
/// This function spawns a background thread to avoid blocking the UI.
/// The pull rebase operation is logged via the logging system.
///
/// # Arguments
/// * `workspace_path` - Path to the workspace directory
/// * `is_running` - Optional shared flag to track running state
/// * `trigger_sender` - Optional sender to trigger status check after completion
pub fn execute_pull_rebase(
    workspace_path: &Path,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_pull_rebase_with_timeout(
        workspace_path,
        30,
        is_running,
        trigger_sender,
        status_sender,
    )
}

pub fn execute_pull_rebase_with_timeout(
    workspace_path: &Path,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<(), GitError> {
    execute_pull_rebase_with_timeout_outcome(
        workspace_path,
        network_timeout_seconds,
        is_running,
        trigger_sender,
        status_sender,
    )
    .map(|_| ())
}

pub fn execute_pull_rebase_with_timeout_outcome(
    workspace_path: &Path,
    network_timeout_seconds: u64,
    is_running: Option<Arc<AtomicBool>>,
    trigger_sender: Option<std::sync::mpsc::Sender<()>>,
    status_sender: Option<std::sync::mpsc::Sender<GitStatusUpdate>>,
) -> Result<GitBatchStartOutcome, GitError> {
    if !try_start_git_batch(is_running.as_ref()) {
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "GIT_PULL_BATCH_SKIPPED_RUNNING"
        );
        return Ok(GitBatchStartOutcome::SkippedRunning);
    }

    let participating_roots = discover_participating_git_roots(workspace_path);
    if participating_roots.is_empty() {
        clear_git_batch_running(is_running.as_ref());
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_PULL_BATCH_NO_REPOSITORIES",
            "workspace" => workspace_path.display()
        );
        return Ok(GitBatchStartOutcome::SkippedNoRepositories);
    }

    thread::spawn(move || {
        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_PULL_BATCH_START",
            "roots" => participating_roots.len()
        );
        let batch_result = execute_pull_batch_for_roots(
            participating_roots,
            GitOperation::Pull,
            network_timeout_seconds,
        );
        emit_pull_alerts(&batch_result, status_sender.as_ref());

        crate::log_event!(
            crate::core::logging::LogLevel::Info,
            "GIT_PULL_BATCH_COMPLETE",
            "aggregate" => format!("{:?}", batch_result.aggregate),
            "roots" => batch_result.root_results.len()
        );
        for root_result in &batch_result.root_results {
            crate::log_event!(
                crate::core::logging::LogLevel::Info,
                "GIT_PULL_BATCH_ROOT_RESULT",
                "alias" => root_result.alias.as_str(),
                "repo_path" => root_result.repository_path.as_str(),
                "result" => format!("{:?}", root_result.kind),
                "message" => root_result.message.as_deref().unwrap_or("")
            );
        }
        if matches!(
            batch_result.aggregate,
            GitBatchAggregate::Failure | GitBatchAggregate::PartialFailure
        ) {
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "GIT_PULL_BATCH_HAS_FAILURES",
                "aggregate" => format!("{:?}", batch_result.aggregate)
            );
        }

        clear_git_batch_running(is_running.as_ref());

        // Trigger status check after completion
        if let Some(ref sender) = trigger_sender {
            let _ = sender.send(());
        }
    });

    Ok(GitBatchStartOutcome::Started)
}

fn try_start_git_batch(is_running: Option<&Arc<AtomicBool>>) -> bool {
    let Some(flag) = is_running else {
        return true;
    };
    flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
}

fn clear_git_batch_running(is_running: Option<&Arc<AtomicBool>>) {
    if let Some(flag) = is_running {
        flag.store(false, Ordering::SeqCst);
    }
}

pub fn startup_pull_rebase_batch(workspace_path: &Path) -> GitBatchResult {
    startup_pull_rebase_batch_with_timeout(workspace_path, 30)
}

pub fn startup_pull_rebase_batch_with_timeout(
    workspace_path: &Path,
    network_timeout_seconds: u64,
) -> GitBatchResult {
    let roots = discover_participating_git_roots(workspace_path);
    startup_pull_rebase_batch_for_roots_with_timeout(roots, network_timeout_seconds)
}

pub fn startup_pull_rebase_batch_for_roots_with_timeout(
    roots: Vec<GitRoot>,
    network_timeout_seconds: u64,
) -> GitBatchResult {
    execute_pull_batch_for_roots(roots, GitOperation::StartupPull, network_timeout_seconds)
}

/// Execute pull rebase synchronously (blocking, for startup)
///
/// This function is used during workspace load to pull changes before
/// the document is loaded, preventing conflicts with journal entries.
///
/// Unlike `execute_pull_rebase`, this function runs synchronously (blocking)
/// and does not spawn a background thread. It's intended for use during
/// application startup before the TUI is initialized.
///
/// # Arguments
/// * `workspace_path` - Path to the workspace directory
///
/// # Returns
/// * `Ok(())` - Pull succeeded
/// * `Err(GitError)` - Pull failed (network error, merge conflict, etc.)
pub fn pull_rebase_sync(workspace_path: &Path) -> Result<(), GitError> {
    let git_repo = detect_repository(workspace_path)
        .ok_or_else(|| GitError::new("No Git repository found"))?;

    let repo_path = git_repo.repo().path().to_path_buf();

    // Call pull_rebase_with_autostash directly (synchronous, blocking)
    pull_rebase_with_autostash(&repo_path, workspace_path, 30)
}

fn execute_pull_batch_for_roots(
    roots: Vec<GitRoot>,
    operation: GitOperation,
    network_timeout_seconds: u64,
) -> GitBatchResult {
    if roots.is_empty() {
        return GitBatchResult {
            operation,
            root_results: Vec::new(),
            aggregate: GitBatchAggregate::NoRepositories,
        };
    }

    let mut handles = Vec::with_capacity(roots.len());
    for (idx, root) in roots.into_iter().enumerate() {
        handles.push(thread::spawn(move || {
            let result = pull_rebase_for_root(root, operation, network_timeout_seconds);
            (idx, result)
        }));
    }

    let mut indexed_results = Vec::new();
    for handle in handles {
        if let Ok(result) = handle.join() {
            indexed_results.push(result);
        }
    }
    indexed_results.sort_by_key(|(idx, _)| *idx);
    let root_results: Vec<GitRootOperationResult> = indexed_results
        .into_iter()
        .map(|(_, result)| result)
        .collect();
    let aggregate = aggregate_batch_result(&root_results);

    GitBatchResult {
        operation,
        root_results,
        aggregate,
    }
}

fn pull_rebase_for_root(
    root: GitRoot,
    operation: GitOperation,
    network_timeout_seconds: u64,
) -> GitRootOperationResult {
    let repo_path = root.repository_root_path.clone();
    let content_root_path = root.content_root_path.clone();
    let repo = match Repository::open(&repo_path) {
        Ok(repo) => repo,
        Err(error) => {
            return GitRootOperationResult {
                alias: root.alias,
                repository_path: repo_path.display().to_string(),
                operation,
                kind: GitRootOperationResultKind::Failed,
                message: Some(error.message().to_string()),
            };
        }
    };

    let conflict_state = check_repository_state(&repo);
    if conflict_state != RepositoryConflictState::Clean {
        return GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_path.display().to_string(),
            operation,
            kind: GitRootOperationResultKind::BlockedConflict,
            message: Some(conflict_state.i18n_key_suffix().to_string()),
        };
    }
    if matches!(check_index_conflicts(&repo), Ok(true)) {
        return GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_path.display().to_string(),
            operation,
            kind: GitRootOperationResultKind::BlockedConflict,
            message: Some(
                RepositoryConflictState::IndexConflicts
                    .i18n_key_suffix()
                    .to_string(),
            ),
        };
    }

    match pull_rebase_with_autostash(&repo_path, &content_root_path, network_timeout_seconds) {
        Ok(()) => GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_path.display().to_string(),
            operation,
            kind: GitRootOperationResultKind::Success,
            message: None,
        },
        Err(error) => GitRootOperationResult {
            alias: root.alias,
            repository_path: repo_path.display().to_string(),
            operation,
            kind: GitRootOperationResultKind::Failed,
            message: Some(error.message),
        },
    }
}

fn emit_pull_alerts(
    batch_result: &GitBatchResult,
    status_sender: Option<&Sender<GitStatusUpdate>>,
) {
    let Some(sender) = status_sender else {
        return;
    };

    for root_result in &batch_result.root_results {
        let op_error = match root_result.kind {
            GitRootOperationResultKind::Failed => Some(GitOperationError::failed(
                batch_result.operation,
                root_result.alias.clone(),
                root_result
                    .message
                    .clone()
                    .unwrap_or_else(|| "pull failed".to_string()),
            )),
            GitRootOperationResultKind::BlockedConflict => {
                Some(GitOperationError::blocked_conflict(
                    batch_result.operation,
                    root_result.alias.clone(),
                    root_result
                        .message
                        .clone()
                        .unwrap_or_else(|| "conflict".to_string()),
                ))
            }
            _ => None,
        };
        if let Some(operation_error) = op_error {
            let _ = sender.send(GitStatusUpdate {
                status: None,
                root_statuses: Vec::new(),
                operation_error: Some(operation_error),
            });
        }
    }
}

/// Pull rebase with auto-stash (blocking operation, should run in background thread)
pub(super) fn pull_rebase_with_autostash(
    repo_path: &Path,
    content_root_path: &Path,
    network_timeout_seconds: u64,
) -> Result<(), GitError> {
    let mut repo = Repository::open(repo_path)?;
    let upstream_target = resolve_upstream_target(&repo)?;
    let timeout = sanitize_network_timeout(network_timeout_seconds);
    let deadline = Instant::now() + timeout;

    let has_changes = has_stashable_changes(&repo, repo_path, content_root_path)?;

    // Auto-stash if there are uncommitted changes
    let auto_stash = if has_changes {
        Some(create_scoped_auto_stash(
            &mut repo,
            repo_path,
            content_root_path,
            timeout,
        )?)
    } else {
        None
    };

    if auto_stash.is_some() {
        // The path-scoped stash uses the external Git CLI, which changes the
        // worktree and index outside this libgit2 handle. Reopen before rebase
        // so libgit2 observes the clean post-stash repository state.
        repo = Repository::open(repo_path)?;
    }

    // Fetch from remote — capture error instead of early-returning via `?`
    // so that the operation-owned stash is always restored if one was created.
    let fetch_result: Result<(), GitError> = (|| {
        if upstream_target.is_local_upstream {
            crate::log_event!(
                crate::core::logging::LogLevel::Debug,
                "GIT_PULL_FETCH_SKIPPED_LOCAL_UPSTREAM",
                "repo_path" => repo_path.display(),
                "upstream_ref" => upstream_target.remote_tracking_ref.as_str()
            );
            return Ok(());
        }
        let mut remote = repo
            .find_remote(&upstream_target.remote_name)
            .map_err(|e| {
                GitError::new(format!(
                    "Failed to find remote '{}': {}",
                    upstream_target.remote_name, e
                ))
            })?;
        // Startup pull uses the same SSH-direct-to-CLI rule to prevent
        // multi-minute startup delays on libgit2 SSH auth failure paths.
        let remote_url = remote.url().ok().map(ToOwned::to_owned);
        if is_ssh_remote_url(remote_url.as_deref()) {
            crate::log_event!(
                crate::core::logging::LogLevel::Info,
                "GIT_PULL_FETCH_SSH_DIRECT_CLI",
                "repo_path" => repo_path.display(),
                "remote_name" => upstream_target.remote_name.as_str(),
                "remote" => remote_url.as_deref().unwrap_or("unknown")
            );
            return run_git_cli(
                repo_path,
                &["fetch", upstream_target.remote_name.as_str()],
                timeout,
            );
        }

        let mut fetch_options = FetchOptions::new();
        let mut callbacks = build_remote_callbacks(&repo, Some(deadline));
        callbacks.sideband_progress(|_| Instant::now() < deadline);
        callbacks.transfer_progress(|_stats| Instant::now() < deadline);
        fetch_options.remote_callbacks(callbacks);

        match remote.fetch(&[] as &[&str], Some(&mut fetch_options), None) {
            Ok(()) => Ok(()),
            Err(error) if should_fallback_to_git_cli(&error) => {
                crate::log_event!(
                    crate::core::logging::LogLevel::Warn,
                    "GIT_PULL_FETCH_AUTH_FALLBACK_TO_CLI",
                    "repo_path" => repo_path.display(),
                    "remote_name" => upstream_target.remote_name.as_str(),
                    "libgit2_error" => error.message()
                );
                run_git_cli(
                    repo_path,
                    &["fetch", upstream_target.remote_name.as_str()],
                    timeout,
                )
                .map_err(|cli_error| git_cli_fallback_error("fetch", error, cli_error))
            }
            Err(error) => Err(GitError::new(format!("Failed to fetch: {}", error))),
        }
    })();

    // Only attempt rebase if fetch succeeded; stash cleanup runs below either way.
    let rebase_result: Option<Result<(), GitError>> = if fetch_result.is_ok() {
        Some(perform_rebase(
            &mut repo,
            &upstream_target.remote_tracking_ref,
        ))
    } else {
        None
    };

    // ALWAYS restore the stash created by this operation — even if fetch or rebase failed.
    // Without this, untracked files (e.g. new page files added while Sinota
    // was not running) would be lost in the stash on network errors.
    if let Some(auto_stash) = auto_stash {
        restore_auto_stash(&mut repo, &auto_stash, timeout)?;
    }

    // Return the first error encountered (fetch error takes priority)
    fetch_result?;
    if let Some(result) = rebase_result {
        result
    } else {
        Ok(())
    }
}

fn build_remote_callbacks(repo: &Repository, deadline: Option<Instant>) -> RemoteCallbacks<'_> {
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(move |url, username_from_url, allowed_types| {
        if deadline.is_some_and(|limit| Instant::now() >= limit) {
            return Err(git2::Error::from_str("Git network operation timed out"));
        }
        let username_candidates = credential_username_candidates(url, username_from_url);
        let fallback_username = username_candidates
            .first()
            .map(String::as_str)
            .unwrap_or("git");

        // Username-only pre-auth round (common for SSH when URL has no user).
        if allowed_types.contains(CredentialType::USERNAME)
            && !allowed_types.contains(CredentialType::SSH_KEY)
            && !allowed_types.contains(CredentialType::USER_PASS_PLAINTEXT)
        {
            return Cred::username(fallback_username);
        }

        if allowed_types.contains(CredentialType::SSH_KEY) {
            for username in &username_candidates {
                if let Ok(cred) = Cred::ssh_key_from_agent(username) {
                    return Ok(cred);
                }
            }

            for username in &username_candidates {
                if let Some(cred) = default_ssh_key_credential(username) {
                    return Ok(cred);
                }
            }
        }

        // For HTTP(S), reuse configured credential helpers.
        if allowed_types.contains(CredentialType::USER_PASS_PLAINTEXT)
            && !looks_like_ssh_url(url)
            && let Ok(config) = repo.config()
            && let Ok(cred) = Cred::credential_helper(&config, url, username_from_url)
        {
            return Ok(cred);
        }

        if allowed_types.contains(CredentialType::USERNAME) {
            return Cred::username(fallback_username);
        }

        Err(git2::Error::from_str(
            "No supported authentication method succeeded",
        ))
    });
    callbacks
}

pub(super) fn has_stashable_changes(
    repo: &Repository,
    repo_path: &Path,
    content_root_path: &Path,
) -> Result<bool, GitError> {
    ignore_staged_saves(repo)?;
    let mut opts = StatusOptions::new();
    opts.include_untracked(true);
    opts.include_ignored(false);
    // libgit2 2.0 refreshes the index by default; this check stays read-only.
    opts.update_index(false);
    if let Some(pathspec) = root_pathspec(repo_path, content_root_path)? {
        opts.pathspec(pathspec)?;
    }

    let statuses = repo.statuses(Some(&mut opts))?;
    let mut failures = repo.workdir().map(ReadFailures::new);
    Ok(statuses.iter().any(|entry| {
        entry
            .path()
            .map(|path| !path.starts_with(".sinota/"))
            .unwrap_or(true)
            && !failures
                .as_mut()
                .is_some_and(|failures| is_only_unreadable(failures, &entry))
    }))
}

fn build_scoped_commit_tree(
    repo: &Repository,
    index: &git2::Index,
    parent_commit: Option<&git2::Commit<'_>>,
    scope_pathspec: Option<&str>,
) -> Result<git2::Oid, GitError> {
    let mut scoped_index = git2::Index::new()?;
    if let Some(parent) = parent_commit {
        let parent_tree = parent.tree()?;
        scoped_index.read_tree(&parent_tree)?;
    }

    let mut scoped_paths: HashSet<String> = HashSet::new();
    let mut failures = repo.workdir().map(ReadFailures::new);
    for entry in index.iter() {
        let path = std::str::from_utf8(&entry.path)
            .map_err(|_| GitError::new("Index path is not valid UTF-8"))?;
        if path_is_in_scope(path, scope_pathspec) {
            scoped_paths.insert(path.to_string());
            // Left out, the path keeps its committed version, if it has one.
            if !failures
                .as_mut()
                .is_some_and(|failures| is_unreadable_intent_to_add(failures, &entry))
            {
                scoped_index.add(&entry)?;
            }
        }
    }

    if let Some(parent) = parent_commit {
        let parent_tree = parent.tree()?;
        let mut parent_scoped_paths: Vec<String> = Vec::new();
        parent_tree.walk(TreeWalkMode::PreOrder, |root, entry| {
            if entry.kind() == Some(git2::ObjectType::Blob)
                && let Ok(name) = entry.name()
            {
                let full_path = format!("{}{}", root, name);
                if path_is_in_scope(&full_path, scope_pathspec) {
                    parent_scoped_paths.push(full_path);
                }
            }
            git2::TreeWalkResult::Ok
        })?;

        for path in parent_scoped_paths {
            if !scoped_paths.contains(&path) {
                scoped_index.remove_path(Path::new(&path))?;
            }
        }
    }

    scoped_index.write_tree_to(repo).map_err(Into::into)
}

fn path_is_in_scope(path: &str, scope_pathspec: Option<&str>) -> bool {
    let Some(scope) = scope_pathspec else {
        return true;
    };
    let trimmed = scope.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "." {
        return true;
    }
    path == trimmed || path.starts_with(&format!("{}/", trimmed))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GitUpstreamTarget {
    remote_name: String,
    remote_tracking_ref: String,
    is_local_upstream: bool,
}

fn resolve_upstream_target(repo: &Repository) -> Result<GitUpstreamTarget, GitError> {
    let branch_name = active_branch_name(repo)?;
    let fallback = GitUpstreamTarget {
        remote_name: "origin".to_string(),
        remote_tracking_ref: format!("refs/remotes/origin/{}", branch_name),
        is_local_upstream: false,
    };

    if let Some(target) = upstream_target_from_branch_config(repo, &branch_name) {
        return Ok(target);
    }

    let Ok(local_branch) = repo.find_branch(&branch_name, BranchType::Local) else {
        return Ok(fallback);
    };
    let Ok(upstream_branch) = local_branch.upstream() else {
        return Ok(fallback);
    };

    let upstream_ref = upstream_branch
        .get()
        .name()
        .ok()
        .map(ToOwned::to_owned)
        .ok_or_else(|| GitError::new("Upstream branch has no reference name"))?;
    let remote_name = parse_remote_name_from_tracking_ref(&upstream_ref)
        .map(ToOwned::to_owned)
        .ok_or_else(|| GitError::new("Failed to resolve upstream remote name"))?;

    Ok(GitUpstreamTarget {
        remote_name,
        remote_tracking_ref: upstream_ref,
        is_local_upstream: false,
    })
}

fn upstream_target_from_branch_config(
    repo: &Repository,
    branch_name: &str,
) -> Option<GitUpstreamTarget> {
    let config = repo.config().ok()?;
    let remote_name = config
        .get_string(&format!("branch.{}.remote", branch_name))
        .ok()?;
    if remote_name.trim().is_empty() {
        return None;
    }
    let merge_ref = config
        .get_string(&format!("branch.{}.merge", branch_name))
        .ok()?;
    let branch_ref = merge_ref.strip_prefix("refs/heads/")?;
    if branch_ref.is_empty() {
        return None;
    }

    if remote_name == "." {
        return Some(GitUpstreamTarget {
            remote_name,
            remote_tracking_ref: merge_ref,
            is_local_upstream: true,
        });
    }

    Some(GitUpstreamTarget {
        remote_tracking_ref: format!("refs/remotes/{}/{}", remote_name, branch_ref),
        remote_name,
        is_local_upstream: false,
    })
}

fn active_branch_name(repo: &Repository) -> Result<String, GitError> {
    let head = repo
        .head()
        .map_err(|e| GitError::new(format!("Failed to get HEAD: {}", e)))?;
    head.shorthand()
        .ok()
        .map(ToOwned::to_owned)
        .ok_or_else(|| GitError::new("HEAD is not a valid branch"))
}

fn parse_remote_name_from_tracking_ref(reference: &str) -> Option<&str> {
    let prefix = "refs/remotes/";
    let stripped = reference.strip_prefix(prefix)?;
    let (remote, _) = stripped.split_once('/')?;
    if remote.is_empty() {
        None
    } else {
        Some(remote)
    }
}

pub(super) fn root_pathspec(
    repo_path: &Path,
    content_root_path: &Path,
) -> Result<Option<String>, GitError> {
    let repo_root = Repository::open(repo_path)
        .ok()
        .and_then(|repo| repo.workdir().map(|path| path.to_path_buf()))
        .unwrap_or_else(|| repo_path.to_path_buf());
    let repo_root = std::fs::canonicalize(&repo_root).unwrap_or(repo_root);
    let content_root = normalize_content_root_for_repo(&repo_root, content_root_path);
    let relative = content_root.strip_prefix(&repo_root).map_err(|_| {
        GitError::new(format!(
            "Content root '{}' is outside repository root '{}'",
            content_root.display(),
            repo_root.display()
        ))
    })?;
    if relative.as_os_str().is_empty() {
        Ok(None)
    } else {
        Ok(Some(path_to_git_pathspec(relative)))
    }
}

fn normalize_content_root_for_repo(repo_root: &Path, content_root_path: &Path) -> PathBuf {
    if content_root_path.is_absolute() {
        std::fs::canonicalize(content_root_path).unwrap_or_else(|_| content_root_path.to_path_buf())
    } else {
        let joined = repo_root.join(content_root_path);
        std::fs::canonicalize(&joined).unwrap_or(joined)
    }
}

fn path_to_git_pathspec(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn credential_username_candidates(url: &str, username_from_url: Option<&str>) -> Vec<String> {
    let mut candidates = Vec::new();
    push_unique_username(&mut candidates, username_from_url);
    push_unique_username(
        &mut candidates,
        parse_username_from_remote_url(url).as_deref(),
    );
    push_unique_username(
        &mut candidates,
        std::env::var("GIT_SSH_USER").ok().as_deref(),
    );
    push_unique_username(&mut candidates, std::env::var("USER").ok().as_deref());
    push_unique_username(&mut candidates, std::env::var("USERNAME").ok().as_deref());
    push_unique_username(&mut candidates, Some("git"));
    candidates
}

fn push_unique_username(candidates: &mut Vec<String>, value: Option<&str>) {
    let Some(value) = value else {
        return;
    };
    let trimmed = value.trim();
    if trimmed.is_empty() || candidates.iter().any(|existing| existing == trimmed) {
        return;
    }
    candidates.push(trimmed.to_string());
}

fn parse_username_from_remote_url(url: &str) -> Option<String> {
    // scp-style: user@host:path
    let scp_prefix = url.split(':').next()?;
    if let Some((user, host)) = scp_prefix.split_once('@')
        && !user.is_empty()
        && !host.is_empty()
        && !host.contains('/')
    {
        return Some(user.to_string());
    }

    // ssh://user@host/...
    if let Some(rest) = url.strip_prefix("ssh://")
        && let Some((userinfo, _)) = rest.split_once('@')
        && !userinfo.is_empty()
    {
        return Some(userinfo.to_string());
    }

    None
}

fn looks_like_ssh_url(url: &str) -> bool {
    url.starts_with("ssh://")
        || (url.contains('@') && url.contains(':') && !url.starts_with("http://"))
}

fn is_ssh_remote_url(remote_url: Option<&str>) -> bool {
    remote_url.is_some_and(looks_like_ssh_url)
}

fn default_ssh_key_credential(username: &str) -> Option<Cred> {
    for private_key in default_ssh_key_paths() {
        let public_key = public_key_path_for_private_key(&private_key);
        if let Ok(cred) = Cred::ssh_key(username, public_key.as_deref(), &private_key, None) {
            return Some(cred);
        }
    }
    None
}

fn default_ssh_key_paths() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    else {
        return Vec::new();
    };

    let ssh_dir = home.join(".ssh");
    let candidates = ["id_ed25519", "id_rsa", "id_ecdsa", "id_dsa"];
    candidates
        .iter()
        .map(|name| ssh_dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

fn public_key_path_for_private_key(private_key: &Path) -> Option<PathBuf> {
    let mut public = private_key.as_os_str().to_os_string();
    public.push(".pub");
    let public_path = PathBuf::from(public);
    public_path.is_file().then_some(public_path)
}

fn should_fallback_to_git_cli(error: &git2::Error) -> bool {
    error.code() == ErrorCode::Auth || error.message().to_ascii_lowercase().contains("auth")
}

pub(super) fn run_git_cli(
    repo_path: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<(), GitError> {
    let mut child = ProcessCommand::new("git")
        .arg("-C")
        .arg(repo_path)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| GitError::new(format!("git CLI failed to start: {}", error)))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| GitError::new("git CLI stdout pipe unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| GitError::new("git CLI stderr pipe unavailable"))?;

    let stdout_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = std::io::BufReader::new(stdout).read_to_end(&mut buffer);
        buffer
    });
    let stderr_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = std::io::BufReader::new(stderr).read_to_end(&mut buffer);
        buffer
    });

    let start = Instant::now();
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(GitError::new(format!(
                        "git {} timed out after {} seconds",
                        args.join(" "),
                        timeout.as_secs()
                    )));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(GitError::new(format!(
                    "git CLI wait failed for '{}': {}",
                    args.join(" "),
                    error
                )));
            }
        }
    };

    let stdout_bytes = stdout_reader
        .join()
        .map_err(|_| GitError::new("git CLI stdout reader thread panicked"))?;
    let stderr_bytes = stderr_reader
        .join()
        .map_err(|_| GitError::new("git CLI stderr reader thread panicked"))?;

    if exit_status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_string();
    let stdout = String::from_utf8_lossy(&stdout_bytes).trim().to_string();
    let detail = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        "no output".to_string()
    };

    Err(GitError::new(format!(
        "git {} failed with status {}: {}",
        args.join(" "),
        exit_status,
        detail
    )))
}

fn sanitize_network_timeout(network_timeout_seconds: u64) -> Duration {
    Duration::from_secs(network_timeout_seconds.max(1))
}

fn git_cli_fallback_error(
    operation: &str,
    libgit2_error: git2::Error,
    cli_error: GitError,
) -> GitError {
    GitError::new(format!(
        "Failed to {} via git CLI after libgit2 authentication failed: {}; libgit2 error: {}",
        operation, cli_error.message, libgit2_error
    ))
}

/// Perform rebase operation
fn perform_rebase(repo: &mut Repository, upstream_name: &str) -> Result<(), GitError> {
    // Get the upstream commit
    let upstream_ref = repo
        .find_reference(upstream_name)
        .map_err(|e| GitError::new(format!("Failed to find upstream branch: {}", e)))?;
    let upstream_commit = repo.reference_to_annotated_commit(&upstream_ref)?;

    let mut rebase = repo
        .rebase(None, Some(&upstream_commit), None, None)
        .map_err(|e| GitError::new(format!("Failed to start rebase: {}", e)))?;

    // Process each rebase operation
    while let Some(op) = rebase.next() {
        match op {
            Ok(_) => {
                // Check for conflicts before committing
                let index = repo.index()?;
                if index.has_conflicts() {
                    // Abort rebase on conflict
                    rebase.abort()?;
                    return Err(GitError::new("Rebase aborted: conflicts detected"));
                }

                // Commit the rebased operation
                if let Err(e) = rebase.commit(None, &repo.signature()?, None) {
                    // Other error during commit
                    rebase.abort()?;
                    return Err(GitError::new(format!("Rebase commit failed: {}", e)));
                }
            }
            Err(e) => {
                rebase.abort()?;
                return Err(GitError::new(format!("Rebase operation failed: {}", e)));
            }
        }
    }

    // Finish rebase
    rebase
        .finish(None)
        .map_err(|e| GitError::new(format!("Failed to finish rebase: {}", e)))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::{ErrorClass, Repository, Signature};
    use std::fs;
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
        index.add_path(std::path::Path::new("test.txt")).unwrap();
        index.write().unwrap();

        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let sig = Signature::now("Test User", "test@example.com").unwrap();

        repo.commit(Some("HEAD"), &sig, &sig, "Initial commit", &tree, &[])
            .unwrap();
    }

    #[test]
    fn test_should_fallback_to_git_cli_for_auth_errors() {
        let error = git2::Error::new(
            ErrorCode::Auth,
            ErrorClass::Ssh,
            "remote rejected authentication",
        );
        assert!(should_fallback_to_git_cli(&error));
    }

    #[test]
    fn test_parse_username_from_github_scp_remote_url() {
        assert_eq!(
            parse_username_from_remote_url("git@github.com:example-user/notes.git").as_deref(),
            Some("git")
        );
    }

    #[test]
    fn test_is_ssh_remote_url_detects_ssh_remotes() {
        assert!(is_ssh_remote_url(Some(
            "git@github.com:example-user/notes.git"
        )));
        assert!(is_ssh_remote_url(Some(
            "ssh://git@github.com/example-user/notes.git"
        )));
    }

    #[test]
    fn test_is_ssh_remote_url_rejects_https_remotes() {
        assert!(!is_ssh_remote_url(Some(
            "https://github.com/example-user/notes.git"
        )));
        assert!(!is_ssh_remote_url(None));
    }

    #[test]
    fn test_resolve_upstream_target_uses_configured_non_origin_upstream() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let origin_remote = TempDir::new().unwrap();
        let upstream_remote = TempDir::new().unwrap();
        Repository::init_bare(origin_remote.path()).unwrap();
        Repository::init_bare(upstream_remote.path()).unwrap();

        repo.remote("origin", &origin_remote.path().to_string_lossy())
            .unwrap();
        repo.remote("upstream", &upstream_remote.path().to_string_lossy())
            .unwrap();

        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = repo.config().unwrap();
        config
            .set_str(&format!("branch.{}.remote", branch_name), "upstream")
            .unwrap();
        config
            .set_str(
                &format!("branch.{}.merge", branch_name),
                &format!("refs/heads/{}", branch_name),
            )
            .unwrap();

        let target = resolve_upstream_target(&repo).unwrap();
        assert_eq!(target.remote_name, "upstream");
        assert_eq!(
            target.remote_tracking_ref,
            format!("refs/remotes/upstream/{}", branch_name)
        );
    }

    #[test]
    fn test_resolve_upstream_target_falls_back_to_origin_when_no_upstream() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let target = resolve_upstream_target(&repo).unwrap();
        assert_eq!(target.remote_name, "origin");
        assert_eq!(
            target.remote_tracking_ref,
            format!("refs/remotes/origin/{}", branch_name)
        );
        assert!(!target.is_local_upstream);
    }

    #[test]
    fn test_resolve_upstream_target_supports_local_upstream_config() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = repo.config().unwrap();
        config
            .set_str(&format!("branch.{}.remote", branch_name), ".")
            .unwrap();
        config
            .set_str(
                &format!("branch.{}.merge", branch_name),
                &format!("refs/heads/{}", branch_name),
            )
            .unwrap();

        let target = resolve_upstream_target(&repo).unwrap();
        assert_eq!(target.remote_name, ".");
        assert_eq!(
            target.remote_tracking_ref,
            format!("refs/heads/{}", branch_name)
        );
        assert!(target.is_local_upstream);
    }

    #[test]
    fn test_has_stashable_changes_ignores_sinota_internal_state() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let sinota_dir = repo.workdir().unwrap().join(".sinota");
        fs::create_dir_all(&sinota_dir).unwrap();
        fs::write(
            sinota_dir.join("ui_state.toml"),
            "current_page = \"Home\"\n",
        )
        .unwrap();

        assert!(
            !has_stashable_changes(&repo, repo.path(), repo.workdir().unwrap()).unwrap(),
            "Sinota internal state should not trigger startup auto-stash"
        );
    }

    #[test]
    fn test_has_stashable_changes_detects_user_untracked_file() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        fs::write(repo.workdir().unwrap().join("note.md"), "- user note\n").unwrap();

        assert!(has_stashable_changes(&repo, repo.path(), repo.workdir().unwrap()).unwrap());
    }

    #[test]
    fn test_has_stashable_changes_does_not_write_index() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // Stage a file, then make its index stat data stale.
        let file_path = repo.workdir().unwrap().join("stale.md");
        fs::write(&file_path, "stale\n").unwrap();
        let set_mtime = |secs: u64| {
            let mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            fs::File::options()
                .write(true)
                .open(&file_path)
                .unwrap()
                .set_modified(mtime)
                .unwrap();
        };
        set_mtime(1_000_000_000);
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("stale.md")).unwrap();
        index.write().unwrap();
        set_mtime(1_100_000_000);

        has_stashable_changes(&repo, repo.path(), repo.workdir().unwrap()).unwrap();

        let index = git2::Index::open(&repo.path().join("index")).unwrap();
        let entry = index.get_path(Path::new("stale.md"), 0).unwrap();
        assert_eq!(
            entry.mtime.seconds(),
            1_000_000_000,
            "The pre-stash check must not refresh the index"
        );
    }

    #[test]
    fn test_execute_fetch_no_repository_is_noop() {
        let temp_dir = TempDir::new().unwrap();
        let result = execute_fetch(temp_dir.path(), None, None, None);
        assert!(
            result.is_ok(),
            "Should no-op when no participating repository exists"
        );
    }

    #[test]
    fn test_execute_fetch_no_remote() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // execute_fetch spawns a background thread, so we can't easily test the result
        // We just verify it doesn't panic when called
        let result = execute_fetch(repo.workdir().unwrap(), None, None, None);
        assert!(
            result.is_ok(),
            "Should succeed even without remote (fetch will fail in background)"
        );
    }

    #[test]
    fn test_fetch_from_remote_uses_configured_non_origin_upstream_remote() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let origin_remote = TempDir::new().unwrap();
        let upstream_remote = TempDir::new().unwrap();
        Repository::init_bare(origin_remote.path()).unwrap();
        Repository::init_bare(upstream_remote.path()).unwrap();

        repo.remote("origin", &origin_remote.path().to_string_lossy())
            .unwrap();
        repo.remote("upstream", &upstream_remote.path().to_string_lossy())
            .unwrap();

        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = repo.config().unwrap();
        config
            .set_str(&format!("branch.{}.remote", branch_name), "upstream")
            .unwrap();
        config
            .set_str(
                &format!("branch.{}.merge", branch_name),
                &format!("refs/heads/{}", branch_name),
            )
            .unwrap();

        let result = fetch_from_remote(repo.path(), 30);
        assert!(
            result.is_ok(),
            "Fetch should follow configured upstream remote"
        );
    }

    #[test]
    fn test_fetch_from_remote_skips_when_upstream_is_local_branch() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = repo.config().unwrap();
        config
            .set_str(&format!("branch.{}.remote", branch_name), ".")
            .unwrap();
        config
            .set_str(
                &format!("branch.{}.merge", branch_name),
                &format!("refs/heads/{}", branch_name),
            )
            .unwrap();

        let result = fetch_from_remote(repo.path(), 30);
        assert!(
            result.is_ok(),
            "Fetch should be a no-op for local upstream configuration"
        );
    }

    #[test]
    fn test_execute_fetch_batch_for_roots_partial_failure() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let mount_repo = Repository::init(mount_root.path()).unwrap();
        Repository::init_bare(remote.path()).unwrap();

        for repo in [&local_repo, &mount_repo] {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();
        }

        create_initial_commit(&local_repo);
        create_initial_commit(&mount_repo);

        local_repo
            .remote("origin", &remote.path().to_string_lossy())
            .unwrap();

        let batch = execute_fetch_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            30,
        );

        assert_eq!(batch.operation, GitOperation::Fetch);
        assert_eq!(batch.root_results.len(), 2);
        assert_eq!(batch.root_results[0].alias, "local");
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(batch.root_results[1].alias, "kb");
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::Failed
        );
        assert_eq!(batch.aggregate, GitBatchAggregate::PartialFailure);
    }

    #[test]
    fn test_execute_pull_rebase_no_repository() {
        let temp_dir = TempDir::new().unwrap();
        let result = execute_pull_rebase(temp_dir.path(), None, None, None);
        assert!(
            result.is_ok(),
            "Should no-op when no participating repository exists"
        );
    }

    #[test]
    fn test_execute_pull_rebase_no_remote() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // execute_pull_rebase spawns a background thread, so we can't easily test the result
        // We just verify it doesn't panic when called
        let result = execute_pull_rebase(repo.workdir().unwrap(), None, None, None);
        assert!(
            result.is_ok(),
            "Should succeed even without remote (pull will fail in background)"
        );
    }

    #[test]
    fn test_execute_pull_batch_for_roots_partial_failure() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let mount_repo = Repository::init(mount_root.path()).unwrap();
        Repository::init_bare(remote.path()).unwrap();

        for repo in [&local_repo, &mount_repo] {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();
        }

        create_initial_commit(&local_repo);
        create_initial_commit(&mount_repo);

        local_repo
            .remote("origin", &remote.path().to_string_lossy())
            .unwrap();
        push_to_remote(local_repo.path(), 30).unwrap();

        let batch = execute_pull_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            GitOperation::Pull,
            30,
        );

        assert_eq!(batch.root_results.len(), 2);
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::Failed
        );
        assert_eq!(batch.aggregate, GitBatchAggregate::PartialFailure);
    }

    #[test]
    fn test_pull_rebase_root_blocked_when_rebase_state_detected() {
        let root = TempDir::new().unwrap();
        let repo = Repository::init(root.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        create_initial_commit(&repo);

        std::fs::create_dir_all(root.path().join(".git").join("rebase-merge")).unwrap();

        let result = pull_rebase_for_root(
            GitRoot {
                alias: "local".to_string(),
                content_root_path: root.path().to_path_buf(),
                repository_root_path: root.path().to_path_buf(),
            },
            GitOperation::Pull,
            30,
        );

        assert_eq!(result.kind, GitRootOperationResultKind::BlockedConflict);
        assert_eq!(
            result.message.as_deref(),
            Some(RepositoryConflictState::Rebase.i18n_key_suffix())
        );
    }

    #[test]
    fn test_commit_all_changes_initial_commit() {
        let (_temp_dir, repo) = create_test_repo();

        // Create a file
        let file_path = repo.workdir().unwrap().join("test.txt");
        fs::write(&file_path, "test content").unwrap();

        // Commit changes
        let result = commit_all_changes(repo.path(), repo.workdir().unwrap(), "Initial commit");
        assert!(result.unwrap(), "Should create an initial commit");

        // Verify commit exists
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.message().unwrap(), "Initial commit");
    }

    #[test]
    fn test_commit_all_changes_with_parent() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // Create another file
        let file_path = repo.workdir().unwrap().join("test2.txt");
        fs::write(&file_path, "second file").unwrap();

        // Commit changes
        let result = commit_all_changes(repo.path(), repo.workdir().unwrap(), "Second commit");
        assert!(result.unwrap(), "Should create a commit");

        // Verify commit exists and has parent
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.message().unwrap(), "Second commit");
        assert_eq!(commit.parent_count(), 1, "Should have one parent");
    }

    #[test]
    fn test_commit_all_changes_stages_new_files() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // Create multiple new files
        let file1 = repo.workdir().unwrap().join("new1.txt");
        let file2 = repo.workdir().unwrap().join("new2.txt");
        fs::write(&file1, "content 1").unwrap();
        fs::write(&file2, "content 2").unwrap();

        // Commit changes
        let result = commit_all_changes(repo.path(), repo.workdir().unwrap(), "Add new files");
        assert!(result.unwrap(), "Should create a commit");

        // Verify both files are in the commit
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        let tree = commit.tree().unwrap();
        assert!(
            tree.get_name("new1.txt").is_some(),
            "new1.txt should be in commit"
        );
        assert!(
            tree.get_name("new2.txt").is_some(),
            "new2.txt should be in commit"
        );
    }

    /// Writes a file with a name as saving `pages/Page.md` uses it.
    fn write_staged_save(root: &Path) -> PathBuf {
        let page = root.join("pages/Page.md");
        fs::create_dir_all(page.parent().unwrap()).unwrap();
        let staged = crate::core::persistence::atomic_staging_candidate_path(&page);
        fs::write(&staged, "half a page").unwrap();
        staged
    }

    #[test]
    fn files_of_a_running_save_are_not_committed() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);
        let root = repo.workdir().unwrap();
        let staged = write_staged_save(root);

        assert!(!has_stashable_changes(&repo, repo.path(), root).unwrap());
        let status = super::super::compute_status_for_content_root(&repo, root).unwrap();
        assert!(status.is_clean(), "{status:?}");
        assert!(!commit_all_changes(repo.path(), root, "Nothing").unwrap());

        // Also with the folder as the scope, and next to a real change.
        fs::write(root.join("pages/Page.md"), "- text\n").unwrap();
        assert!(commit_all_changes(repo.path(), &root.join("pages"), "Page").unwrap());

        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        assert!(tree.get_path(Path::new("pages/Page.md")).is_ok());
        assert_eq!(
            tree.get_path(staged.strip_prefix(root).unwrap())
                .map(|_| ())
                .unwrap_err()
                .code(),
            ErrorCode::NotFound
        );
        assert!(staged.exists());
    }

    /// An earlier version can have committed such a file.
    #[test]
    fn the_deletion_of_a_committed_save_file_is_committed() {
        let (_temp_dir, repo) = create_test_repo();
        let root = repo.workdir().unwrap();
        let staged = write_staged_save(root);
        let relative = staged.strip_prefix(root).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(relative).unwrap();
        index.write().unwrap();
        create_initial_commit(&repo);
        let head_tree = || repo.head().unwrap().peel_to_tree().unwrap();
        assert!(head_tree().get_path(relative).is_ok());

        fs::remove_file(&staged).unwrap();

        assert!(has_stashable_changes(&repo, repo.path(), root).unwrap());
        assert!(commit_all_changes(repo.path(), root, "Remove").unwrap());
        assert!(head_tree().get_path(relative).is_err());
    }

    #[test]
    fn test_commit_all_changes_stages_only_content_root_subtree() {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();

        let content_root = temp_dir.path().join("notes");
        fs::create_dir_all(&content_root).unwrap();
        fs::write(content_root.join("in-scope.md"), "in scope\n").unwrap();
        fs::write(temp_dir.path().join("out-of-scope.md"), "out of scope\n").unwrap();

        let committed = commit_all_changes(repo.path(), &content_root, "Scoped commit").unwrap();
        assert!(committed);

        let head = repo.head().unwrap().peel_to_commit().unwrap();
        let tree = head.tree().unwrap();
        assert!(tree.get_name("notes").is_some());
        assert!(tree.get_name("out-of-scope.md").is_none());
    }

    #[test]
    fn test_has_stashable_changes_ignores_changes_outside_content_root() {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();

        let content_root = temp_dir.path().join("notes");
        fs::create_dir_all(&content_root).unwrap();
        fs::write(content_root.join("in-scope.md"), "in scope\n").unwrap();
        let _ = commit_all_changes(repo.path(), &content_root, "Initial scoped commit").unwrap();

        fs::write(temp_dir.path().join("out-of-scope.md"), "outside\n").unwrap();
        assert!(
            !has_stashable_changes(&repo, repo.path(), &content_root).unwrap(),
            "out-of-scope changes must not trigger auto-stash"
        );

        fs::write(content_root.join("in-scope.md"), "changed\n").unwrap();
        assert!(has_stashable_changes(&repo, repo.path(), &content_root).unwrap());
    }

    #[test]
    fn test_commit_all_changes_excludes_pre_staged_out_of_scope_entries() {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();

        let content_root = temp_dir.path().join("notes");
        fs::create_dir_all(&content_root).unwrap();
        let in_scope = content_root.join("in-scope.md");
        let out_scope = temp_dir.path().join("out-of-scope.md");
        fs::write(&in_scope, "v1\n").unwrap();
        fs::write(&out_scope, "v1\n").unwrap();
        commit_all_changes(repo.path(), temp_dir.path(), "Initial").unwrap();

        fs::write(&in_scope, "v2\n").unwrap();
        fs::write(&out_scope, "v2\n").unwrap();

        let mut index = repo.index().unwrap();
        index
            .add_path(Path::new("out-of-scope.md"))
            .expect("pre-stage out-of-scope file");
        index.write().unwrap();

        let committed = commit_all_changes(repo.path(), &content_root, "Scoped commit").unwrap();
        assert!(committed);

        let head = repo.head().unwrap().peel_to_commit().unwrap();
        let tree = head.tree().unwrap();
        let in_blob = tree
            .get_path(Path::new("notes/in-scope.md"))
            .unwrap()
            .to_object(&repo)
            .unwrap()
            .peel_to_blob()
            .unwrap();
        let out_blob = tree
            .get_path(Path::new("out-of-scope.md"))
            .unwrap()
            .to_object(&repo)
            .unwrap()
            .peel_to_blob()
            .unwrap();
        assert_eq!(std::str::from_utf8(in_blob.content()).unwrap(), "v2\n");
        assert_eq!(std::str::from_utf8(out_blob.content()).unwrap(), "v1\n");
    }

    #[test]
    fn test_create_scoped_stash_does_not_stash_out_of_scope_changes() {
        let temp_dir = TempDir::new().unwrap();
        let mut repo = Repository::init(temp_dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        config.set_bool("core.autocrlf", false).unwrap();

        let content_root = temp_dir.path().join("notes");
        fs::create_dir_all(&content_root).unwrap();
        let in_scope = content_root.join("in-scope.md");
        let out_scope = temp_dir.path().join("out-of-scope.md");
        fs::write(&in_scope, "v1\n").unwrap();
        fs::write(&out_scope, "v1\n").unwrap();
        commit_all_changes(repo.path(), temp_dir.path(), "Initial").unwrap();

        fs::write(&in_scope, "v2\n").unwrap();
        fs::write(&out_scope, "v2\n").unwrap();

        let repo_path = repo.path().to_path_buf();
        let stash = create_scoped_auto_stash(
            &mut repo,
            &repo_path,
            &content_root,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&in_scope).unwrap(), "v1\n");
        assert_eq!(fs::read_to_string(&out_scope).unwrap(), "v2\n");

        restore_auto_stash(&mut repo, &stash, Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn test_execute_commit_no_repository_is_noop() {
        let temp_dir = TempDir::new().unwrap();
        let result = execute_commit(temp_dir.path(), "Test".to_string(), None, None, None);
        assert!(
            result.is_ok(),
            "Should no-op when no participating repository exists"
        );
    }

    #[test]
    fn test_execute_commit_push_batch_for_roots_dirty_local_and_dirty_mount() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let local_remote = TempDir::new().unwrap();
        let mount_remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let mount_repo = Repository::init(mount_root.path()).unwrap();
        Repository::init_bare(local_remote.path()).unwrap();
        Repository::init_bare(mount_remote.path()).unwrap();

        for repo in [&local_repo, &mount_repo] {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();
        }

        create_initial_commit(&local_repo);
        create_initial_commit(&mount_repo);

        local_repo
            .remote("origin", &local_remote.path().to_string_lossy())
            .unwrap();
        mount_repo
            .remote("origin", &mount_remote.path().to_string_lossy())
            .unwrap();
        push_to_remote(local_repo.path(), 30).unwrap();
        push_to_remote(mount_repo.path(), 30).unwrap();

        fs::write(local_root.path().join("local.txt"), "local change").unwrap();
        fs::write(mount_root.path().join("mount.txt"), "mount change").unwrap();

        let batch = execute_commit_push_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            "Batch commit",
            30,
        );

        assert_eq!(batch.aggregate, GitBatchAggregate::Success);
        assert_eq!(batch.root_results.len(), 2);
        assert_eq!(batch.root_results[0].alias, "local");
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(batch.root_results[1].alias, "kb");
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::Success
        );
    }

    #[test]
    fn test_execute_commit_push_batch_for_roots_clean_mount_skipped() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let local_remote = TempDir::new().unwrap();
        let mount_remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let mount_repo = Repository::init(mount_root.path()).unwrap();
        Repository::init_bare(local_remote.path()).unwrap();
        Repository::init_bare(mount_remote.path()).unwrap();

        for repo in [&local_repo, &mount_repo] {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();
        }

        create_initial_commit(&local_repo);
        create_initial_commit(&mount_repo);

        local_repo
            .remote("origin", &local_remote.path().to_string_lossy())
            .unwrap();
        mount_repo
            .remote("origin", &mount_remote.path().to_string_lossy())
            .unwrap();
        push_to_remote(local_repo.path(), 30).unwrap();
        push_to_remote(mount_repo.path(), 30).unwrap();

        fs::write(local_root.path().join("local.txt"), "local change").unwrap();

        let batch = execute_commit_push_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            "Batch commit",
            30,
        );

        assert_eq!(batch.aggregate, GitBatchAggregate::Success);
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::SkippedClean
        );
    }

    #[test]
    fn test_execute_commit_push_batch_for_roots_commit_failure_skips_push_for_that_root() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let local_remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let _mount_repo = Repository::init_bare(mount_root.path()).unwrap();
        Repository::init_bare(local_remote.path()).unwrap();

        let mut config = local_repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();

        create_initial_commit(&local_repo);

        local_repo
            .remote("origin", &local_remote.path().to_string_lossy())
            .unwrap();
        push_to_remote(local_repo.path(), 30).unwrap();

        fs::write(local_root.path().join("local.txt"), "local change").unwrap();

        let batch = execute_commit_push_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            "Batch commit",
            30,
        );

        assert_eq!(batch.aggregate, GitBatchAggregate::PartialFailure);
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::Failed
        );
        assert_eq!(batch.root_results[1].operation, GitOperation::Commit);
    }

    #[test]
    fn test_execute_commit_push_batch_for_roots_partial_push_failure() {
        let local_root = TempDir::new().unwrap();
        let mount_root = TempDir::new().unwrap();
        let local_remote = TempDir::new().unwrap();

        let local_repo = Repository::init(local_root.path()).unwrap();
        let mount_repo = Repository::init(mount_root.path()).unwrap();
        Repository::init_bare(local_remote.path()).unwrap();

        for repo in [&local_repo, &mount_repo] {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();
        }

        create_initial_commit(&local_repo);
        create_initial_commit(&mount_repo);

        local_repo
            .remote("origin", &local_remote.path().to_string_lossy())
            .unwrap();
        mount_repo
            .remote("origin", "file:///this/remote/does/not/exist")
            .unwrap();
        push_to_remote(local_repo.path(), 30).unwrap();

        fs::write(local_root.path().join("local.txt"), "local change").unwrap();
        fs::write(mount_root.path().join("mount.txt"), "mount change").unwrap();

        let batch = execute_commit_push_batch_for_roots(
            vec![
                GitRoot {
                    alias: "local".to_string(),
                    content_root_path: local_root.path().to_path_buf(),
                    repository_root_path: local_root.path().to_path_buf(),
                },
                GitRoot {
                    alias: "kb".to_string(),
                    content_root_path: mount_root.path().to_path_buf(),
                    repository_root_path: mount_root.path().to_path_buf(),
                },
            ],
            "Batch commit",
            30,
        );

        assert_eq!(batch.aggregate, GitBatchAggregate::PartialFailure);
        assert_eq!(
            batch.root_results[0].kind,
            GitRootOperationResultKind::Success
        );
        assert_eq!(
            batch.root_results[1].kind,
            GitRootOperationResultKind::Failed
        );
        assert_eq!(batch.root_results[1].operation, GitOperation::Push);
    }

    #[test]
    fn test_execute_commit_with_running_flag() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        // Create a file to commit
        let file_path = repo.workdir().unwrap().join("test2.txt");
        fs::write(&file_path, "content").unwrap();

        // Create running flag
        let is_running = Arc::new(AtomicBool::new(false));
        let flag_clone = is_running.clone();

        // Execute commit (spawns background thread)
        let result = execute_commit(
            repo.workdir().unwrap(),
            "Test commit".to_string(),
            Some(flag_clone),
            None,
            None,
        );
        assert!(result.is_ok(), "Should start commit successfully");

        // Wait a bit for background thread to start
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Flag should be set (or already cleared if commit was very fast)
        // We can't reliably test the flag state due to timing, but we can verify
        // the commit was created
        std::thread::sleep(std::time::Duration::from_millis(500));

        // Verify commit exists
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.message().unwrap(), "Test commit");
    }

    #[test]
    fn test_manual_git_commands_do_not_start_when_batch_already_running() {
        let (_temp_dir, repo) = create_test_repo();
        create_initial_commit(&repo);

        let is_running = Arc::new(AtomicBool::new(true));
        let (trigger_sender, trigger_receiver) = std::sync::mpsc::channel();

        let commit_result = execute_commit(
            repo.workdir().unwrap(),
            "should not run".to_string(),
            Some(is_running.clone()),
            Some(trigger_sender.clone()),
            None,
        );
        assert!(commit_result.is_ok());

        let fetch_result = execute_fetch(
            repo.workdir().unwrap(),
            Some(is_running.clone()),
            Some(trigger_sender.clone()),
            None,
        );
        assert!(fetch_result.is_ok());

        let pull_result = execute_pull_rebase(
            repo.workdir().unwrap(),
            Some(is_running.clone()),
            Some(trigger_sender),
            None,
        );
        assert!(pull_result.is_ok());

        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            trigger_receiver.try_recv().is_err(),
            "no command should start while a git batch is marked running"
        );
        assert!(
            is_running.load(Ordering::SeqCst),
            "running gate must remain unchanged"
        );
    }
}
