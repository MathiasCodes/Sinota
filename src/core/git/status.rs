// Public API for future features
#![allow(dead_code)]

// Git status computation

use super::absent::{ReadFailures, is_only_unreadable};
use git2::{Repository, StatusOptions};
use std::fmt;
use std::path::{Path, PathBuf};

/// Git status information
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitStatus {
    /// Repository is clean and synced with remote
    Clean,
    /// Repository has uncommitted changes, ahead, or behind
    Dirty {
        uncommitted: usize,
        ahead: usize,
        behind: usize,
    },
    /// Repository has merge conflicts
    Conflict,
    /// Error occurred while computing status
    Error(String),
    /// Auto-pull on workspace load failed (network error, merge conflict)
    /// Displayed as "Git: Offline" in status bar
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRootStatusSnapshot {
    pub alias: String,
    pub status: GitStatus,
}

impl GitStatus {
    /// Check if status is clean
    pub fn is_clean(&self) -> bool {
        matches!(self, GitStatus::Clean)
    }

    /// Check if status is dirty
    pub fn is_dirty(&self) -> bool {
        matches!(self, GitStatus::Dirty { .. })
    }

    /// Check if status is conflict
    pub fn is_conflict(&self) -> bool {
        matches!(self, GitStatus::Conflict)
    }

    /// Check if status is error
    pub fn is_error(&self) -> bool {
        matches!(self, GitStatus::Error(_))
    }

    /// Check if status is offline
    pub fn is_offline(&self) -> bool {
        matches!(self, GitStatus::Offline)
    }
}

pub fn aggregate_root_statuses(snapshots: &[GitRootStatusSnapshot]) -> Option<GitStatus> {
    if snapshots.is_empty() {
        return None;
    }

    if snapshots
        .iter()
        .any(|snapshot| matches!(snapshot.status, GitStatus::Conflict))
    {
        return Some(GitStatus::Conflict);
    }

    if snapshots
        .iter()
        .any(|snapshot| matches!(snapshot.status, GitStatus::Error(_) | GitStatus::Offline))
    {
        return Some(GitStatus::Error("One or more Git roots failed".to_string()));
    }

    let mut uncommitted = 0usize;
    let mut ahead = 0usize;
    let mut behind = 0usize;
    for snapshot in snapshots {
        if let GitStatus::Dirty {
            uncommitted: root_uncommitted,
            ahead: root_ahead,
            behind: root_behind,
        } = &snapshot.status
        {
            uncommitted += *root_uncommitted;
            ahead += *root_ahead;
            behind += *root_behind;
        }
    }

    if uncommitted == 0 && ahead == 0 && behind == 0 {
        Some(GitStatus::Clean)
    } else {
        Some(GitStatus::Dirty {
            uncommitted,
            ahead,
            behind,
        })
    }
}

/// Git error type
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError {
    pub message: String,
}

impl GitError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Git operation type for error reporting
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitOperation {
    Commit,
    Push,
    Pull,
    Fetch,
    StartupPull,
}

impl GitOperation {
    pub fn label_key_suffix(&self) -> &'static str {
        match self {
            GitOperation::Commit => "commit",
            GitOperation::Push => "push",
            GitOperation::Pull => "pull",
            GitOperation::Fetch => "fetch",
            GitOperation::StartupPull => "startup_pull",
        }
    }
}

/// Git operation error for Alert system display
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitOperationError {
    pub operation: GitOperation,
    pub root_alias: String,
    pub blocked_conflict: bool,
    pub message: String,
}

impl GitOperationError {
    pub fn failed(
        operation: GitOperation,
        root_alias: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            operation,
            root_alias: root_alias.into(),
            blocked_conflict: false,
            message: message.into(),
        }
    }

    pub fn blocked_conflict(
        operation: GitOperation,
        root_alias: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            operation,
            root_alias: root_alias.into(),
            blocked_conflict: true,
            message: message.into(),
        }
    }

    pub fn alert_key(&self) -> &'static str {
        match (self.operation, self.blocked_conflict) {
            (GitOperation::StartupPull, true) => "startup_pull_blocked_for_root",
            (GitOperation::StartupPull, false) => "startup_pull_failed_for_root",
            (_, true) => "operation_blocked_for_root",
            (_, false) => "operation_failed_for_root",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitRootOperationResultKind {
    Success,
    SkippedClean,
    BlockedConflict,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRootOperationResult {
    pub alias: String,
    pub repository_path: String,
    pub operation: GitOperation,
    pub kind: GitRootOperationResultKind,
    pub message: Option<String>,
}

/// A Sinota auto-stash that remains in a participating repository and requires
/// manual recovery with external Git tooling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedAutoStash {
    pub alias: String,
    pub repository_path: PathBuf,
    pub stash_oid: String,
    pub stash_message: String,
    /// Always true because retained-stash discovery returns only entries that
    /// remain available for external manual recovery.
    pub manual_recovery_required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitBatchAggregate {
    Success,
    PartialFailure,
    Failure,
    NoRepositories,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBatchResult {
    pub operation: GitOperation,
    pub root_results: Vec<GitRootOperationResult>,
    pub aggregate: GitBatchAggregate,
}

pub fn aggregate_batch_result(root_results: &[GitRootOperationResult]) -> GitBatchAggregate {
    if root_results.is_empty() {
        return GitBatchAggregate::NoRepositories;
    }

    let successes = root_results
        .iter()
        .filter(|result| {
            matches!(
                result.kind,
                GitRootOperationResultKind::Success | GitRootOperationResultKind::SkippedClean
            )
        })
        .count();
    let failures = root_results
        .iter()
        .filter(|result| {
            matches!(
                result.kind,
                GitRootOperationResultKind::Failed | GitRootOperationResultKind::BlockedConflict
            )
        })
        .count();

    if failures == 0 {
        GitBatchAggregate::Success
    } else if successes == 0 {
        GitBatchAggregate::Failure
    } else {
        GitBatchAggregate::PartialFailure
    }
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Git error: {}", self.message)
    }
}

impl std::error::Error for GitError {}

impl From<git2::Error> for GitError {
    fn from(err: git2::Error) -> Self {
        GitError::new(err.message().to_string())
    }
}

/// Compute Git status for a repository
///
/// # Arguments
/// * `repo` - Git repository to check
///
/// # Returns
/// * `Ok(GitStatus)` - Status information
/// * `Err(GitError)` - Error occurred while computing status
pub fn compute_status(repo: &Repository) -> Result<GitStatus, GitError> {
    let content_root_path = repo
        .workdir()
        .ok_or_else(|| GitError::new("Repository has no working directory"))?;
    compute_status_for_content_root(repo, content_root_path)
}

pub fn compute_status_for_content_root(
    repo: &Repository,
    content_root_path: &Path,
) -> Result<GitStatus, GitError> {
    // Check for conflicts first
    if has_conflicts(repo)? {
        return Ok(GitStatus::Conflict);
    }

    // Count uncommitted changes
    let uncommitted = count_uncommitted(repo, content_root_path)?;

    // Count ahead/behind (requires remote tracking branch)
    let (ahead, behind) = match count_ahead_behind(repo) {
        Ok((a, b)) => (a, b),
        Err(_) => (0, 0), // No remote or detached HEAD - not an error
    };

    // Determine status
    if uncommitted == 0 && ahead == 0 && behind == 0 {
        Ok(GitStatus::Clean)
    } else {
        Ok(GitStatus::Dirty {
            uncommitted,
            ahead,
            behind,
        })
    }
}

/// Repository conflict state for detailed error reporting
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepositoryConflictState {
    /// Repository is in normal state (no ongoing operation)
    Clean,
    /// Repository is in merge state
    Merge,
    /// Repository is in rebase state
    Rebase,
    /// Repository is in cherry-pick state
    CherryPick,
    /// Repository is in revert state
    Revert,
    /// Repository index has conflicts (from any operation)
    IndexConflicts,
}

impl RepositoryConflictState {
    /// Get i18n key suffix for this conflict state
    pub fn i18n_key_suffix(&self) -> &'static str {
        match self {
            RepositoryConflictState::Clean => "none",
            RepositoryConflictState::Merge => "merge_in_progress",
            RepositoryConflictState::Rebase => "rebase_in_progress",
            RepositoryConflictState::CherryPick => "cherry_pick_in_progress",
            RepositoryConflictState::Revert => "revert_in_progress",
            RepositoryConflictState::IndexConflicts => "index_conflicts",
        }
    }

    /// Check if this state represents a conflict
    pub fn is_conflict(&self) -> bool {
        !matches!(self, RepositoryConflictState::Clean)
    }
}

/// Check repository state for ongoing operations (merge, rebase, etc.)
///
/// Returns the conflict state if any operation is in progress.
pub fn check_repository_state(repo: &Repository) -> RepositoryConflictState {
    use git2::RepositoryState;

    match repo.state() {
        RepositoryState::Merge => RepositoryConflictState::Merge,
        RepositoryState::Rebase
        | RepositoryState::RebaseInteractive
        | RepositoryState::RebaseMerge => RepositoryConflictState::Rebase,
        RepositoryState::CherryPick | RepositoryState::CherryPickSequence => {
            RepositoryConflictState::CherryPick
        }
        RepositoryState::Revert | RepositoryState::RevertSequence => {
            RepositoryConflictState::Revert
        }
        _ => RepositoryConflictState::Clean,
    }
}

/// Check if repository index has conflicts
pub fn check_index_conflicts(repo: &Repository) -> Result<bool, GitError> {
    let index = repo.index()?;
    Ok(index.has_conflicts())
}

/// Check for any conflict state (repository state OR index conflicts)
fn has_conflicts(repo: &Repository) -> Result<bool, GitError> {
    // Check repository state first (ongoing merge/rebase/etc.)
    if check_repository_state(repo).is_conflict() {
        return Ok(true);
    }

    // Then check index for conflicts
    check_index_conflicts(repo)
}

/// Count uncommitted changes (staged + unstaged), excluding Sinota's own
/// internal state directory (`.sinota/`).
///
/// `.sinota/ui_state.toml` is written on every navigation session and should
/// not cause the status bar to show "uncommitted changes" to the user.
/// The user can still commit `.sinota/` files manually if desired.
fn count_uncommitted(repo: &Repository, content_root_path: &Path) -> Result<usize, GitError> {
    super::repository::ignore_staged_saves(repo)?;
    let mut opts = StatusOptions::new();
    opts.include_untracked(true);
    opts.include_ignored(false);
    // libgit2 2.0 refreshes the index by default; status polling stays read-only.
    opts.update_index(false);
    if let Some(pathspec) = content_root_pathspec(repo, content_root_path)? {
        opts.pathspec(pathspec)?;
    }

    let statuses = repo.statuses(Some(&mut opts))?;
    let mut failures = repo.workdir().map(ReadFailures::new);
    let count = statuses
        .iter()
        .filter(|entry| {
            entry
                .path()
                .map(|p| !p.starts_with(".sinota/"))
                .unwrap_or(true)
                && !failures
                    .as_mut()
                    .is_some_and(|failures| is_only_unreadable(failures, entry))
        })
        .count();
    Ok(count)
}

fn content_root_pathspec(
    repo: &Repository,
    content_root_path: &Path,
) -> Result<Option<String>, GitError> {
    let repo_root = repo
        .workdir()
        .ok_or_else(|| GitError::new("Repository has no working directory"))?;
    let repo_root = std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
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

/// Count commits ahead and behind remote tracking branch
///
/// Returns (ahead, behind) tuple
fn count_ahead_behind(repo: &Repository) -> Result<(usize, usize), GitError> {
    // Get HEAD reference
    let head = repo.head()?;

    // Get local branch
    let local_oid = head
        .target()
        .ok_or_else(|| GitError::new("HEAD has no target (detached?)"))?;

    // Get upstream branch
    let branch = git2::Branch::wrap(head);
    let upstream = branch.upstream()?;
    let upstream_oid = upstream
        .get()
        .target()
        .ok_or_else(|| GitError::new("Upstream has no target"))?;

    // Compute ahead/behind
    let (ahead, behind) = repo.graph_ahead_behind(local_oid, upstream_oid)?;

    Ok((ahead, behind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_git_status_is_clean() {
        let status = GitStatus::Clean;
        assert!(status.is_clean());
        assert!(!status.is_dirty());
        assert!(!status.is_conflict());
        assert!(!status.is_error());
    }

    #[test]
    fn test_git_status_is_dirty() {
        let status = GitStatus::Dirty {
            uncommitted: 3,
            ahead: 2,
            behind: 1,
        };
        assert!(!status.is_clean());
        assert!(status.is_dirty());
        assert!(!status.is_conflict());
        assert!(!status.is_error());
    }

    #[test]
    fn test_git_status_is_conflict() {
        let status = GitStatus::Conflict;
        assert!(!status.is_clean());
        assert!(!status.is_dirty());
        assert!(status.is_conflict());
        assert!(!status.is_error());
    }

    #[test]
    fn test_git_status_is_error() {
        let status = GitStatus::Error("test error".to_string());
        assert!(!status.is_clean());
        assert!(!status.is_dirty());
        assert!(!status.is_conflict());
        assert!(status.is_error());
    }

    #[test]
    fn test_aggregate_batch_result_no_repositories() {
        assert_eq!(
            aggregate_batch_result(&[]),
            GitBatchAggregate::NoRepositories
        );
    }

    #[test]
    fn test_aggregate_batch_result_success() {
        let results = vec![
            GitRootOperationResult {
                alias: "local".to_string(),
                repository_path: "/tmp/local".to_string(),
                operation: GitOperation::Fetch,
                kind: GitRootOperationResultKind::Success,
                message: None,
            },
            GitRootOperationResult {
                alias: "kb".to_string(),
                repository_path: "/tmp/kb".to_string(),
                operation: GitOperation::Fetch,
                kind: GitRootOperationResultKind::SkippedClean,
                message: None,
            },
        ];
        assert_eq!(aggregate_batch_result(&results), GitBatchAggregate::Success);
    }

    #[test]
    fn test_aggregate_batch_result_failure() {
        let results = vec![
            GitRootOperationResult {
                alias: "local".to_string(),
                repository_path: "/tmp/local".to_string(),
                operation: GitOperation::Pull,
                kind: GitRootOperationResultKind::Failed,
                message: Some("failed".to_string()),
            },
            GitRootOperationResult {
                alias: "kb".to_string(),
                repository_path: "/tmp/kb".to_string(),
                operation: GitOperation::Pull,
                kind: GitRootOperationResultKind::BlockedConflict,
                message: Some("blocked".to_string()),
            },
        ];
        assert_eq!(aggregate_batch_result(&results), GitBatchAggregate::Failure);
    }

    #[test]
    fn test_aggregate_batch_result_partial_failure() {
        let results = vec![
            GitRootOperationResult {
                alias: "local".to_string(),
                repository_path: "/tmp/local".to_string(),
                operation: GitOperation::Commit,
                kind: GitRootOperationResultKind::Success,
                message: None,
            },
            GitRootOperationResult {
                alias: "kb".to_string(),
                repository_path: "/tmp/kb".to_string(),
                operation: GitOperation::Commit,
                kind: GitRootOperationResultKind::Failed,
                message: Some("push failed".to_string()),
            },
        ];
        assert_eq!(
            aggregate_batch_result(&results),
            GitBatchAggregate::PartialFailure
        );
    }

    #[test]
    fn test_git_operation_error_alert_keys() {
        let failed = GitOperationError::failed(GitOperation::Fetch, "kb", "boom");
        assert_eq!(failed.alert_key(), "operation_failed_for_root");

        let blocked =
            GitOperationError::blocked_conflict(GitOperation::Pull, "local", "merge in progress");
        assert_eq!(blocked.alert_key(), "operation_blocked_for_root");

        let startup_failed =
            GitOperationError::failed(GitOperation::StartupPull, "local", "network");
        assert_eq!(startup_failed.alert_key(), "startup_pull_failed_for_root");

        let startup_blocked = GitOperationError::blocked_conflict(
            GitOperation::StartupPull,
            "local",
            "index conflicts",
        );
        assert_eq!(startup_blocked.alert_key(), "startup_pull_blocked_for_root");
    }

    #[test]
    fn test_aggregate_root_statuses_no_roots_returns_none() {
        assert_eq!(aggregate_root_statuses(&[]), None);
    }

    #[test]
    fn test_aggregate_root_statuses_clean_when_all_clean() {
        let snapshots = vec![
            GitRootStatusSnapshot {
                alias: "local".to_string(),
                status: GitStatus::Clean,
            },
            GitRootStatusSnapshot {
                alias: "kb".to_string(),
                status: GitStatus::Clean,
            },
        ];

        assert_eq!(aggregate_root_statuses(&snapshots), Some(GitStatus::Clean));
    }

    #[test]
    fn test_aggregate_root_statuses_sums_dirty_counts() {
        let snapshots = vec![
            GitRootStatusSnapshot {
                alias: "local".to_string(),
                status: GitStatus::Dirty {
                    uncommitted: 2,
                    ahead: 1,
                    behind: 0,
                },
            },
            GitRootStatusSnapshot {
                alias: "kb".to_string(),
                status: GitStatus::Dirty {
                    uncommitted: 3,
                    ahead: 0,
                    behind: 4,
                },
            },
            GitRootStatusSnapshot {
                alias: "docs".to_string(),
                status: GitStatus::Clean,
            },
        ];

        assert_eq!(
            aggregate_root_statuses(&snapshots),
            Some(GitStatus::Dirty {
                uncommitted: 5,
                ahead: 1,
                behind: 4
            })
        );
    }

    #[test]
    fn test_aggregate_root_statuses_conflict_outranks_error_and_dirty() {
        let snapshots = vec![
            GitRootStatusSnapshot {
                alias: "local".to_string(),
                status: GitStatus::Dirty {
                    uncommitted: 1,
                    ahead: 0,
                    behind: 0,
                },
            },
            GitRootStatusSnapshot {
                alias: "kb".to_string(),
                status: GitStatus::Error("fetch failed".to_string()),
            },
            GitRootStatusSnapshot {
                alias: "docs".to_string(),
                status: GitStatus::Conflict,
            },
        ];

        assert_eq!(
            aggregate_root_statuses(&snapshots),
            Some(GitStatus::Conflict)
        );
    }

    #[test]
    fn test_aggregate_root_statuses_error_outranks_dirty_and_clean() {
        let snapshots = vec![
            GitRootStatusSnapshot {
                alias: "local".to_string(),
                status: GitStatus::Dirty {
                    uncommitted: 4,
                    ahead: 1,
                    behind: 1,
                },
            },
            GitRootStatusSnapshot {
                alias: "kb".to_string(),
                status: GitStatus::Offline,
            },
        ];

        assert!(matches!(
            aggregate_root_statuses(&snapshots),
            Some(GitStatus::Error(_))
        ));
    }

    // Formatting tests moved to src/ui/git_status_formatter.rs

    #[test]
    fn test_git_error_from_string() {
        let error = GitError::new("test error");
        assert_eq!(error.message, "test error");
        assert_eq!(error.to_string(), "Git error: test error");
    }

    // Integration tests with real Git repositories
    mod integration {
        use super::*;
        use git2::{Repository, Signature};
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
        fn test_compute_status_clean_repo() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            let status = compute_status(&repo).unwrap();
            assert!(status.is_clean(), "Repository should be clean after commit");
        }

        #[test]
        fn test_compute_status_uncommitted_changes() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            // Modify the file
            let file_path = repo.workdir().unwrap().join("test.txt");
            fs::write(&file_path, "modified content").unwrap();

            let status = compute_status(&repo).unwrap();
            assert!(
                status.is_dirty(),
                "Repository should be dirty with uncommitted changes"
            );

            if let GitStatus::Dirty {
                uncommitted,
                ahead,
                behind,
            } = status
            {
                assert_eq!(uncommitted, 1, "Should have 1 uncommitted change");
                assert_eq!(ahead, 0, "Should not be ahead (no remote)");
                assert_eq!(behind, 0, "Should not be behind (no remote)");
            } else {
                panic!("Expected Dirty status");
            }
        }

        #[test]
        fn test_compute_status_new_file() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            // Create a new file
            let file_path = repo.workdir().unwrap().join("new.txt");
            fs::write(&file_path, "new file").unwrap();

            let status = compute_status(&repo).unwrap();
            assert!(
                status.is_dirty(),
                "Repository should be dirty with new file"
            );

            if let GitStatus::Dirty { uncommitted, .. } = status {
                assert_eq!(
                    uncommitted, 1,
                    "Should have 1 uncommitted change (new file)"
                );
            } else {
                panic!("Expected Dirty status");
            }
        }

        #[test]
        fn test_compute_status_staged_changes() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            // Modify and stage the file
            let file_path = repo.workdir().unwrap().join("test.txt");
            fs::write(&file_path, "staged content").unwrap();

            let mut index = repo.index().unwrap();
            index.add_path(std::path::Path::new("test.txt")).unwrap();
            index.write().unwrap();

            let status = compute_status(&repo).unwrap();
            assert!(
                status.is_dirty(),
                "Repository should be dirty with staged changes"
            );

            if let GitStatus::Dirty { uncommitted, .. } = status {
                assert_eq!(uncommitted, 1, "Should have 1 uncommitted change (staged)");
            } else {
                panic!("Expected Dirty status");
            }
        }

        #[test]
        fn test_compute_status_no_commits() {
            let (_temp_dir, repo) = create_test_repo();

            // Repository with no commits - should handle gracefully
            let result = compute_status(&repo);
            // This might be Clean or Error depending on git2 behavior
            assert!(result.is_ok(), "Should handle repository with no commits");
        }

        #[test]
        fn test_compute_status_sinota_dir_not_counted() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            // Simulate Sinota writing ui_state.toml during a session
            let sinota_dir = repo.workdir().unwrap().join(".sinota");
            fs::create_dir_all(&sinota_dir).unwrap();
            fs::write(
                sinota_dir.join("ui_state.toml"),
                "[quick_open]\nrecents = []\n",
            )
            .unwrap();

            let status = compute_status(&repo).unwrap();
            assert!(
                status.is_clean(),
                "Repository should be clean when only .sinota/ files are modified"
            );
        }

        #[test]
        fn test_compute_status_sinota_dir_not_counted_with_real_changes() {
            let (_temp_dir, repo) = create_test_repo();
            create_initial_commit(&repo);

            // Both a real note change and a .sinota/ write
            let note_path = repo.workdir().unwrap().join("my-note.md");
            fs::write(&note_path, "- new content\n").unwrap();

            let sinota_dir = repo.workdir().unwrap().join(".sinota");
            fs::create_dir_all(&sinota_dir).unwrap();
            fs::write(
                sinota_dir.join("ui_state.toml"),
                "[quick_open]\nrecents = []\n",
            )
            .unwrap();

            let status = compute_status(&repo).unwrap();
            assert!(status.is_dirty(), "Dirty because of the real note change");
            if let GitStatus::Dirty { uncommitted, .. } = status {
                assert_eq!(uncommitted, 1, "Only the note counts; .sinota/ is excluded");
            } else {
                panic!("Expected Dirty status");
            }
        }

        #[test]
        fn test_compute_status_does_not_write_index() {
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
            index.add_path(std::path::Path::new("stale.md")).unwrap();
            index.write().unwrap();
            set_mtime(1_100_000_000);

            compute_status(&repo).unwrap();

            let index = git2::Index::open(&repo.path().join("index")).unwrap();
            let entry = index.get_path(std::path::Path::new("stale.md"), 0).unwrap();
            assert_eq!(
                entry.mtime.seconds(),
                1_000_000_000,
                "Status polling must not refresh the index"
            );
        }

        #[test]
        fn test_compute_status_scopes_uncommitted_count_to_content_root() {
            let temp_dir = TempDir::new().unwrap();
            let repo = Repository::init(temp_dir.path()).unwrap();

            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test User").unwrap();
            config.set_str("user.email", "test@example.com").unwrap();

            let content_root = temp_dir.path().join("notes");
            fs::create_dir_all(&content_root).unwrap();
            fs::write(content_root.join("in-scope.md"), "in scope\n").unwrap();

            let mut index = repo.index().unwrap();
            index
                .add_path(std::path::Path::new("notes/in-scope.md"))
                .unwrap();
            index.write().unwrap();
            let tree_id = index.write_tree().unwrap();
            let tree = repo.find_tree(tree_id).unwrap();
            let sig = Signature::now("Test User", "test@example.com").unwrap();
            repo.commit(Some("HEAD"), &sig, &sig, "Initial", &tree, &[])
                .unwrap();

            fs::write(temp_dir.path().join("outside.md"), "outside\n").unwrap();
            let scoped_clean = compute_status_for_content_root(&repo, &content_root).unwrap();
            assert!(scoped_clean.is_clean());

            fs::write(content_root.join("in-scope.md"), "changed\n").unwrap();
            let scoped_dirty = compute_status_for_content_root(&repo, &content_root).unwrap();
            assert!(scoped_dirty.is_dirty());
            if let GitStatus::Dirty { uncommitted, .. } = scoped_dirty {
                assert_eq!(uncommitted, 1);
            } else {
                panic!("Expected Dirty status");
            }
        }
    }
}
