// Git repository detection and state management

use git2::Repository;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::core::logging::LogLevel;
use crate::core::mounts::{WorkspaceMount, load_workspace_mounts_cached};

/// Wrapper around git2::Repository with additional state
pub struct GitRepository {
    repo: Repository,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRoot {
    pub alias: String,
    pub content_root_path: PathBuf,
    pub repository_root_path: PathBuf,
}

impl GitRepository {
    /// Create a new GitRepository from a git2::Repository
    pub fn new(repo: Repository) -> Self {
        Self { repo }
    }

    /// Get a reference to the underlying git2::Repository
    pub fn repo(&self) -> &Repository {
        &self.repo
    }
}

/// Let this handle ignore the files in which a page is being written, unless
/// they are tracked (`spec/85-git-integration.md` §2.5). Changes no file.
pub(super) fn ignore_staged_saves(repo: &Repository) -> Result<(), git2::Error> {
    repo.add_ignore_rule(crate::core::persistence::STAGED_FILES_IGNORE_RULE)
}

/// Detect if the given path is a Git repository
///
/// Uses git2::Repository::discover() to find the repository root,
/// which searches upward from the given path.
///
/// # Arguments
/// * `workspace_path` - Path to check (typically the workspace directory)
///
/// # Returns
/// * `Some(GitRepository)` if a repository is found
/// * `None` if no repository is found or if an error occurs
pub fn detect_repository(workspace_path: &Path) -> Option<GitRepository> {
    match Repository::discover(workspace_path) {
        Ok(repo) => Some(GitRepository::new(repo)),
        Err(_) => None,
    }
}

pub fn discover_participating_git_roots(workspace_dir: &Path) -> Vec<GitRoot> {
    let mounts = load_workspace_mounts_cached(workspace_dir).unwrap_or_default();
    discover_participating_git_roots_from_mounts(workspace_dir, &mounts)
}

pub fn discover_participating_git_roots_from_mounts(
    workspace_dir: &Path,
    mounts: &[WorkspaceMount],
) -> Vec<GitRoot> {
    let mut candidates: Vec<(String, PathBuf)> =
        vec![("local".to_string(), workspace_dir.to_path_buf())];
    let mut sorted_mounts = mounts.to_vec();
    sorted_mounts.sort_by(|a, b| a.alias.cmp(&b.alias));
    candidates.extend(
        sorted_mounts
            .into_iter()
            .map(|mount| (mount.alias, mount.path)),
    );

    let mut roots = Vec::new();
    let mut seen_repo_roots = HashSet::new();

    for (alias, content_root_path) in candidates {
        let Some(repo) = detect_repository(&content_root_path) else {
            continue;
        };

        let Some(workdir) = repo.repo().workdir() else {
            continue;
        };
        let discovered_path = workdir.to_path_buf();
        let canonical_repo_root = std::fs::canonicalize(&discovered_path).unwrap_or_else(|error| {
            crate::log_event!(
                LogLevel::Warn,
                "GIT_ROOT_CANONICALIZE_FAILED",
                "alias" => alias.as_str(),
                "path" => discovered_path.display(),
                "error" => error.to_string()
            );
            discovered_path.clone()
        });

        if seen_repo_roots.insert(canonical_repo_root.clone()) {
            roots.push(GitRoot {
                alias,
                content_root_path,
                repository_root_path: canonical_repo_root,
            });
        }
    }

    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_detect_repository_valid_repo() {
        // Create a temporary directory with a Git repository
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path();

        // Initialize a Git repository
        Repository::init(repo_path).unwrap();

        // Detect repository
        let git_repo = detect_repository(repo_path);
        assert!(git_repo.is_some(), "Should detect valid Git repository");
    }

    #[test]
    fn test_detect_repository_no_repo() {
        // Create a temporary directory without a Git repository
        let temp_dir = TempDir::new().unwrap();
        let non_repo_path = temp_dir.path();

        // Detect repository
        let git_repo = detect_repository(non_repo_path);
        assert!(
            git_repo.is_none(),
            "Should not detect repository in non-Git directory"
        );
    }

    #[test]
    fn test_detect_repository_nested_path() {
        // Create a temporary directory with a Git repository
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path();

        // Initialize a Git repository
        Repository::init(repo_path).unwrap();

        // Create a nested subdirectory
        let nested_path = repo_path.join("subdir").join("nested");
        fs::create_dir_all(&nested_path).unwrap();

        // Detect repository from nested path (should find parent repo)
        let git_repo = detect_repository(&nested_path);
        assert!(
            git_repo.is_some(),
            "Should detect repository from nested path"
        );
    }

    #[test]
    fn test_git_repository_wrapper() {
        // Create a temporary directory with a Git repository
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path();

        // Initialize a Git repository
        let repo = Repository::init(repo_path).unwrap();

        // Wrap in GitRepository
        let git_repo = GitRepository::new(repo);

        // Verify we can access the underlying repository
        assert!(!git_repo.repo().is_bare());
    }
}
