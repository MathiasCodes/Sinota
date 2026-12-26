use std::collections::BTreeMap;
use std::path::Path;

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::Document;
use crate::core::git::{
    GitBatchAggregate, GitOperation, GitOperationError, GitRoot, GitRootOperationResultKind,
    RepositoryConflictState, RetainedAutoStash, check_index_conflicts, check_repository_state,
    detect_repository, discover_participating_git_roots_from_mounts,
    discover_retained_sinota_auto_stashes_for_roots, ensure_gitignore,
    startup_pull_rebase_batch_for_roots_with_timeout,
};
use crate::core::logging::LogLevel;
use crate::core::mounts::{MountConfigError, load_workspace_mounts};
use crate::core::persistence::{
    PersistenceError, RecoveryFallbacks, SaveConflictKind, disconnected_folder,
    is_new_page_without_text, load_document, recover_pages, settle_never_saved_page,
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct StartupGitState {
    pub(crate) pull_failed: bool,
    pub(crate) operation_errors: Vec<GitOperationError>,
    pub(crate) conflict_state: Option<RepositoryConflictState>,
}

pub(crate) struct WorkspaceOpenPreparation {
    pub(crate) document: Document,
    pub(crate) git_startup_state: StartupGitState,
    pub(crate) retained_stash_recovery_report: Option<RetainedStashRecoveryReport>,
    /// Conflicts resolved while recovering dirty pages; shown once the
    /// executor exists.
    pub(crate) recovered_conflicts: Vec<crate::core::reload::ResolvedConflict>,
    /// Recovery artifacts outside the workspace.
    pub(crate) recovery_fallbacks: RecoveryFallbacks,
}

#[derive(Debug)]
pub(crate) enum WorkspaceOpenError {
    InvalidMountConfig(MountConfigError),
    DocumentLoad(PersistenceError),
    /// The format marker is newer or unreadable (spec 97 section 2.6).
    FormatRefused(crate::core::workspace_format::FormatRefusal),
}

impl std::fmt::Display for WorkspaceOpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidMountConfig(error) => {
                write!(formatter, "invalid workspace mount configuration: {error}")
            }
            Self::DocumentLoad(error) => write!(formatter, "could not load document: {error}"),
            Self::FormatRefused(refusal) => write!(formatter, "{refusal}"),
        }
    }
}

impl std::error::Error for WorkspaceOpenError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetainedStashRecoveryReport {
    stashes: Vec<RetainedAutoStash>,
}

impl RetainedStashRecoveryReport {
    fn from_scans(
        before_git: Vec<RetainedAutoStash>,
        after_git: Vec<RetainedAutoStash>,
    ) -> Option<Self> {
        let mut unique_stashes = BTreeMap::new();
        for stash in before_git.into_iter().chain(after_git) {
            unique_stashes.insert(
                (
                    stash.alias.clone(),
                    stash.repository_path.clone(),
                    stash.stash_oid.clone(),
                ),
                stash,
            );
        }

        (!unique_stashes.is_empty()).then(|| Self {
            stashes: unique_stashes.into_values().collect(),
        })
    }

    pub(crate) fn stashes(&self) -> &[RetainedAutoStash] {
        &self.stashes
    }
}

pub(crate) fn prepare_workspace_open(
    workspace_dir: &Path,
    config: &AppConfig,
) -> Result<WorkspaceOpenPreparation, WorkspaceOpenError> {
    prepare_workspace_open_with_progress(workspace_dir, config, |_| {})
}

pub(crate) fn prepare_workspace_open_with_progress<F>(
    workspace_dir: &Path,
    config: &AppConfig,
    progress: F,
) -> Result<WorkspaceOpenPreparation, WorkspaceOpenError>
where
    F: FnMut(crate::app::startup_progress::Stage),
{
    prepare_workspace_open_with_hooks(
        workspace_dir,
        config,
        run_startup_git_batch,
        load_document,
        progress,
    )
}

#[cfg(test)]
pub(crate) fn prepare_workspace_open_after_git_for_test<RunGit>(
    workspace_dir: &Path,
    config: &AppConfig,
    run_git: RunGit,
) -> Result<WorkspaceOpenPreparation, WorkspaceOpenError>
where
    RunGit: FnOnce(&[GitRoot], &AppConfig) -> StartupGitState,
{
    prepare_workspace_open_with(workspace_dir, config, run_git, load_document)
}

fn prepare_workspace_open_with<RunGit, LoadDocument>(
    workspace_dir: &Path,
    config: &AppConfig,
    run_git: RunGit,
    load: LoadDocument,
) -> Result<WorkspaceOpenPreparation, WorkspaceOpenError>
where
    RunGit: FnOnce(&[GitRoot], &AppConfig) -> StartupGitState,
    LoadDocument: FnOnce(&Path, &AppConfig) -> Result<Document, PersistenceError>,
{
    prepare_workspace_open_with_hooks(workspace_dir, config, run_git, load, |_| {})
}

fn prepare_workspace_open_with_hooks<RunGit, LoadDocument, Progress>(
    workspace_dir: &Path,
    config: &AppConfig,
    run_git: RunGit,
    load: LoadDocument,
    mut progress: Progress,
) -> Result<WorkspaceOpenPreparation, WorkspaceOpenError>
where
    RunGit: FnOnce(&[GitRoot], &AppConfig) -> StartupGitState,
    LoadDocument: FnOnce(&Path, &AppConfig) -> Result<Document, PersistenceError>,
    Progress: FnMut(crate::app::startup_progress::Stage),
{
    let mounts =
        load_workspace_mounts(workspace_dir).map_err(WorkspaceOpenError::InvalidMountConfig)?;
    let participating_roots = discover_participating_git_roots_from_mounts(workspace_dir, &mounts);

    let (git_startup_state, retained_stash_recovery_report) = if config.git.enabled {
        if !participating_roots.is_empty() {
            progress(crate::app::startup_progress::Stage::Git);
        }
        let retained_before_git =
            discover_retained_sinota_auto_stashes_for_roots(&participating_roots);
        let git_startup_state = run_git(&participating_roots, config);
        let retained_after_git =
            discover_retained_sinota_auto_stashes_for_roots(&participating_roots);
        (
            git_startup_state,
            RetainedStashRecoveryReport::from_scans(retained_before_git, retained_after_git),
        )
    } else {
        (StartupGitState::default(), None)
    };

    // Startup Git may have brought in a marker; classify again and add a
    // missing one (spec 97 section 2.6).
    crate::core::workspace_format::ensure_marker_after_startup_git(workspace_dir)
        .map_err(WorkspaceOpenError::FormatRefused)?;

    progress(crate::app::startup_progress::Stage::Document);
    let mut document = load(workspace_dir, config).map_err(WorkspaceOpenError::DocumentLoad)?;
    let (recovered_conflicts, recovery_fallbacks) =
        recover_document_state(&mut document, workspace_dir, config);

    Ok(WorkspaceOpenPreparation {
        document,
        git_startup_state,
        retained_stash_recovery_report,
        recovered_conflicts,
        recovery_fallbacks,
    })
}

fn run_startup_git_batch(roots: &[GitRoot], config: &AppConfig) -> StartupGitState {
    let mut result = StartupGitState::default();
    if let Some(local_root) = roots.iter().find(|root| root.alias == "local")
        && let Some(git_repo) = detect_repository(&local_root.content_root_path)
    {
        let _ = ensure_gitignore(&local_root.content_root_path);
        let repository_state = check_repository_state(git_repo.repo());
        if repository_state.is_conflict() {
            result.conflict_state = Some(repository_state);
            crate::log_event!(
                LogLevel::Warn,
                "GIT_CONFLICT_STATE_DETECTED",
                "state" => format!("{:?}", repository_state)
            );
        } else if let Ok(true) = check_index_conflicts(git_repo.repo()) {
            result.conflict_state = Some(RepositoryConflictState::IndexConflicts);
            crate::log_event!(LogLevel::Warn, "GIT_INDEX_CONFLICTS_DETECTED");
        }
    }

    if !config.git.auto_pull_on_load {
        return result;
    }

    crate::log_event!(
        LogLevel::Info,
        "GIT_STARTUP_PULL_BATCH_START",
        "roots" => roots.len()
    );
    let batch_result = startup_pull_rebase_batch_for_roots_with_timeout(
        roots.to_vec(),
        config.git.network_timeout_seconds,
    );
    for root_result in &batch_result.root_results {
        let operation_error = match root_result.kind {
            GitRootOperationResultKind::Failed => Some(GitOperationError::failed(
                GitOperation::StartupPull,
                root_result.alias.clone(),
                root_result
                    .message
                    .clone()
                    .unwrap_or_else(|| "startup pull failed".to_string()),
            )),
            GitRootOperationResultKind::BlockedConflict => {
                Some(GitOperationError::blocked_conflict(
                    GitOperation::StartupPull,
                    root_result.alias.clone(),
                    root_result
                        .message
                        .clone()
                        .unwrap_or_else(|| "conflict".to_string()),
                ))
            }
            _ => None,
        };
        if let Some(error) = operation_error {
            result.operation_errors.push(error);
        }
    }
    result.pull_failed = matches!(
        batch_result.aggregate,
        GitBatchAggregate::PartialFailure | GitBatchAggregate::Failure
    );
    crate::log_event!(
        LogLevel::Info,
        "GIT_STARTUP_PULL_BATCH_COMPLETE",
        "aggregate" => format!("{:?}", batch_result.aggregate),
        "roots" => batch_result.root_results.len(),
        "errors" => result.operation_errors.len()
    );
    result
}

fn recover_document_state(
    document: &mut Document,
    workspace_dir: &Path,
    config: &AppConfig,
) -> (
    Vec<crate::core::reload::ResolvedConflict>,
    RecoveryFallbacks,
) {
    match recover_pages(document, workspace_dir, &config.persistence) {
        Ok(found) if !found.keys.is_empty() => {
            let recovered = found
                .keys
                .iter()
                .map(|key| key.as_str().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            crate::log_event!(
                LogLevel::Warn,
                "RECOVERY_LOADED",
                "pages" => recovered,
                "count" => found.keys.len()
            );
            for page_key in &found.never_saved {
                settle_never_saved_page(document, page_key, workspace_dir, &config.persistence);
            }
            let conflicts =
                resolve_recovered_conflicts(document, workspace_dir, config, &found.keys);
            (conflicts, found.fallbacks)
        }
        Ok(found) => (Vec::new(), found.fallbacks),
        Err(error) => {
            crate::log_event!(
                LogLevel::Warn,
                "RECOVERY_LOAD_FAILED",
                "error" => error.to_string()
            );
            Default::default()
        }
    }
}

/// A recovered page whose file no longer matches its recorded base keeps both
/// versions: the recovered local version becomes a conflict copy and the page
/// takes the disk version (spec/96-file-reload.md section 4.3). The resolved
/// pairs are returned so the caller can show the warning.
fn resolve_recovered_conflicts(
    document: &mut Document,
    workspace_dir: &Path,
    config: &AppConfig,
    recovered_pages: &[crate::core::document::PageKey],
) -> Vec<crate::core::reload::ResolvedConflict> {
    let mut resolved = Vec::new();
    for page_key in recovered_pages {
        let Some(page) = document.get_page(page_key) else {
            continue;
        };
        let Ok(path) = crate::core::persistence::page_file_path_for_page(
            page,
            workspace_dir,
            &config.persistence,
            false,
        ) else {
            continue;
        };
        let Some(kind) = crate::core::persistence::detect_page_conflict(page, &path) else {
            continue;
        };
        // Not deleted: the page stays recovered and dirty.
        if kind == SaveConflictKind::Deleted
            && disconnected_folder(document, page, workspace_dir, &config.persistence).is_some()
        {
            continue;
        }
        // A new page without text takes the file, with nothing to keep.
        if kind == SaveConflictKind::Modified && is_new_page_without_text(document, page_key) {
            match crate::core::reload::reload_page(document, page_key, workspace_dir, None, config)
            {
                Ok(_) => document.mark_page_clean(page_key),
                Err(error) => crate::log_event!(
                    LogLevel::Warn,
                    "RELOAD_FAILED",
                    "page" => page_key.as_str(),
                    "error" => error.to_string()
                ),
            }
            continue;
        }
        match crate::core::reload::resolve_conflict_noted(
            document,
            page_key,
            kind,
            workspace_dir,
            config,
            chrono::Local::now().naive_local(),
        ) {
            Ok(outcome) => resolved.push(outcome),
            Err(error) => crate::log_event!(
                LogLevel::Warn,
                "SAVE_CONFLICT_UNRESOLVED",
                "page" => page_key.as_str(),
                "error" => error.to_string()
            ),
        }
    }
    resolved
}

pub(crate) fn surface_retained_stash_recovery_report(
    executor: &mut CommandExecutor,
    report: Option<&RetainedStashRecoveryReport>,
) {
    if executor.status_alert().is_none()
        && let Some(report) = report
    {
        executor.set_status_error(format_retained_stash_recovery_report(report));
    }
}

fn format_retained_stash_recovery_report(report: &RetainedStashRecoveryReport) -> String {
    let entries = report
        .stashes()
        .iter()
        .map(|stash| {
            rust_i18n::t!(
                "git.alert.retained_auto_stash_entry",
                root = stash.alias.as_str(),
                path = stash.repository_path.display().to_string()
            )
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    rust_i18n::t!("git.alert.retained_auto_stash_recovery", entries = entries).to_string()
}
