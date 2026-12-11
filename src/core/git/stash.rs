use git2::Repository;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

use super::commands::{root_pathspec, run_git_cli};
use super::repository::{GitRoot, discover_participating_git_roots};
use super::status::{GitError, RetainedAutoStash};

pub(super) const AUTO_STASH_MARKER: &str = "sinota-auto-stash";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AutoStashIdentity {
    oid: String,
}

pub(super) fn create_scoped_auto_stash(
    repo: &mut Repository,
    repo_path: &Path,
    content_root_path: &Path,
    timeout: Duration,
) -> Result<AutoStashIdentity, GitError> {
    let marker = format!("{AUTO_STASH_MARKER}:{}", Uuid::new_v4());
    let pathspec = root_pathspec(repo_path, content_root_path)?.unwrap_or_else(|| ".".to_string());
    let cli_repo_path = repo.workdir().unwrap_or(repo_path);
    run_git_cli(
        cli_repo_path,
        &[
            "stash",
            "push",
            "--include-untracked",
            "-m",
            marker.as_str(),
            "--",
            pathspec.as_str(),
        ],
        timeout,
    )?;

    find_stash_by_marker(repo, &marker)?.ok_or_else(|| {
        GitError::new(
            "Sinota auto-stash was created but could not be identified; inspect and recover it manually",
        )
    })
}

pub(super) fn restore_auto_stash(
    repo: &mut Repository,
    stash: &AutoStashIdentity,
    timeout: Duration,
) -> Result<(), GitError> {
    find_stash_index(repo, &stash.oid)?.ok_or_else(|| {
        GitError::new(
            "Sinota auto-stash could not be found; inspect and recover local changes manually",
        )
    })?;

    let cli_repo_path = repo.workdir().unwrap_or(repo.path()).to_path_buf();
    if let Err(error) = run_git_cli(
        &cli_repo_path,
        &["stash", "apply", stash.oid.as_str()],
        timeout,
    ) {
        if refreshed_index_has_conflicts(repo).unwrap_or(false) {
            return Err(GitError::new(format!(
                "Sinota auto-stash restoration produced index conflicts; local changes remain in the retained stash and require manual recovery: {error}"
            )));
        }
        return Err(GitError::new(format!(
            "Sinota auto-stash restoration failed; local changes remain in the retained stash and require manual recovery: {error}"
        )));
    }

    let has_conflicts = refreshed_index_has_conflicts(repo).map_err(|error| {
        GitError::new(format!(
            "Sinota auto-stash was applied but index conflicts could not be checked; local changes remain in the retained stash and require manual recovery: {error}"
        ))
    })?;
    if has_conflicts {
        return Err(GitError::new(
            "Sinota auto-stash restoration produced index conflicts; local changes remain in the retained stash and require manual recovery",
        ));
    }

    let index = find_stash_index(repo, &stash.oid)?.ok_or_else(|| {
        GitError::new(
            "Sinota auto-stash could not be found after restoration; inspect local changes manually",
        )
    })?;
    let stash_ref = format!("stash@{{{index}}}");
    run_git_cli(
        &cli_repo_path,
        &["stash", "drop", stash_ref.as_str()],
        timeout,
    )
    .map_err(|error| {
        GitError::new(format!(
            "Sinota auto-stash was restored but could not be removed; inspect it manually: {error}"
        ))
    })
}

pub(super) fn discover_retained_auto_stashes(roots: &[GitRoot]) -> Vec<RetainedAutoStash> {
    roots
        .iter()
        .flat_map(discover_retained_auto_stashes_for_root)
        .collect()
}

/// Discover retained Sinota auto-stashes without modifying participating repositories.
pub fn discover_retained_sinota_auto_stashes(workspace_path: &Path) -> Vec<RetainedAutoStash> {
    let roots = discover_participating_git_roots(workspace_path);
    discover_retained_auto_stashes(&roots)
}

/// Discover retained Sinota auto-stashes for an already validated root set.
///
/// Workspace-open preparation uses this to inspect the same participating roots
/// before and after its startup Git batch without rediscovering mounts.
pub fn discover_retained_sinota_auto_stashes_for_roots(
    roots: &[GitRoot],
) -> Vec<RetainedAutoStash> {
    discover_retained_auto_stashes(roots)
}

fn discover_retained_auto_stashes_for_root(root: &GitRoot) -> Vec<RetainedAutoStash> {
    let Ok(mut repo) = Repository::open(&root.repository_root_path) else {
        return Vec::new();
    };
    let mut retained = Vec::new();
    if let Err(error) = repo.stash_foreach(|_, message, oid| {
        if message.contains(AUTO_STASH_MARKER) {
            retained.push(RetainedAutoStash {
                alias: root.alias.clone(),
                repository_path: root.repository_root_path.clone(),
                stash_oid: oid.to_string(),
                stash_message: message.to_string(),
                manual_recovery_required: true,
            });
        }
        true
    }) {
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "GIT_RETAINED_AUTO_STASH_DISCOVERY_FAILED",
            "alias" => root.alias.as_str(),
            "repo_path" => root.repository_root_path.display(),
            "error" => error.message()
        );
    }
    retained
}

fn find_stash_by_marker(
    repo: &mut Repository,
    marker: &str,
) -> Result<Option<AutoStashIdentity>, GitError> {
    let mut result = None;
    repo.stash_foreach(|_, message, oid| {
        if message.contains(marker) {
            result = Some(AutoStashIdentity {
                oid: oid.to_string(),
            });
            false
        } else {
            true
        }
    })?;
    Ok(result)
}

fn find_stash_index(repo: &mut Repository, stash_oid: &str) -> Result<Option<usize>, GitError> {
    let mut result = None;
    repo.stash_foreach(|index, _, oid| {
        if oid.to_string() == stash_oid {
            result = Some(index);
            false
        } else {
            true
        }
    })?;
    Ok(result)
}

fn refreshed_index_has_conflicts(repo: &Repository) -> Result<bool, GitError> {
    let mut index = repo.index()?;
    index.read(true)?;
    Ok(index.has_conflicts())
}
