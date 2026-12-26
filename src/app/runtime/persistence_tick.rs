use std::path::Path;
use std::time::{Duration, Instant};

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::git::{GitBatchStartOutcome, GitWorker, execute_commit_with_timeout_outcome};
use crate::core::logging::LogLevel;
use crate::core::persistence::{clear_recovery_artifact, write_recovery_artifact_excluding};

use super::conflict_resolution::has_open_conflict;
use super::save_pipeline::{maybe_schedule_autosave, process_autosave_pipeline};
use super::state::AppRuntimeState;

pub(crate) fn process_persistence_tick(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    git_worker: Option<&GitWorker>,
) {
    process_autosave_pipeline(config, executor, runtime_state, git_worker);
    // A conflict may have been resolved since the last autosave completed.
    request_due_git_sync(config, executor, runtime_state);
    maybe_start_pending_autosave_git_sync(config, workspace_dir, runtime_state, git_worker);

    if executor.document.dirty_page_count() > 0 {
        let should_write_snapshot = runtime_state
            .last_recovery_snapshot_time
            .map(|ts| ts.elapsed() >= Duration::from_secs(1))
            .unwrap_or(true);
        if should_write_snapshot {
            // A page whose local version already lives in a conflict copy is
            // not recovered over the original.
            let excluded = super::conflict_resolution::pages_covered_by_conflict_copy(
                config,
                workspace_dir,
                executor,
                runtime_state,
            );
            match write_recovery_artifact_excluding(&executor.document, workspace_dir, &excluded) {
                Ok(_) => {
                    runtime_state.last_recovery_snapshot_time = Some(Instant::now());
                }
                Err(e) => {
                    crate::log_event!(
                        LogLevel::Warn,
                        "RECOVERY_WRITE_FAILED",
                        "error" => e.to_string()
                    );
                }
            }
        }
    } else if runtime_state.last_recovery_snapshot_time.is_some() {
        match clear_recovery_artifact(workspace_dir) {
            Ok(()) => {
                runtime_state.last_recovery_snapshot_time = None;
            }
            Err(e) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "RECOVERY_CLEAR_FAILED",
                    "error" => e.to_string()
                );
            }
        }
    }

    if executor.document.dirty_page_count() > 0 {
        // Pages can be dirty without an edit: recovered ones, a new journal page
        // whose first save failed, or one which waits for its next attempt.
        let change_time = *runtime_state
            .last_change_time
            .get_or_insert_with(Instant::now);
        if change_time.elapsed() >= Duration::from_secs(config.editor.auto_save_idle_seconds) {
            maybe_schedule_autosave(config, workspace_dir, executor, runtime_state);
        }
    }

    maybe_start_pending_autosave_git_sync(config, workspace_dir, runtime_state, git_worker);
}

/// Request the Git sync for what autosave has written, once nothing but pages
/// which cannot be saved is unsaved. Those do not hold it back.
pub(crate) fn request_due_git_sync(
    config: &AppConfig,
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    if !runtime_state.unsynced_autosave
        || !config.git.enabled
        || !config.git.auto_commit_push_on_autosave
    {
        return;
    }
    let only_failed_pages_unsaved = executor.document.get_dirty_pages().iter().all(|page| {
        runtime_state.save_failures.contains_key(&page.key)
            && !has_open_conflict(runtime_state, &page.key)
    });
    if only_failed_pages_unsaved {
        runtime_state.pending_autosave_git_sync = true;
        runtime_state.unsynced_autosave = false;
    }
}

fn maybe_start_pending_autosave_git_sync(
    config: &AppConfig,
    workspace_dir: &Path,
    runtime_state: &mut AppRuntimeState,
    git_worker: Option<&GitWorker>,
) {
    if !should_start_autosave_git_sync(config, runtime_state.pending_autosave_git_sync, git_worker)
    {
        return;
    }

    let is_running = git_worker.map(|worker| worker.get_running_flag());
    let trigger_sender = git_worker.map(|worker| worker.get_trigger_sender());
    let status_sender = git_worker.map(|worker| worker.get_status_sender());
    match execute_commit_with_timeout_outcome(
        workspace_dir,
        config.git.commit_message.clone(),
        config.git.network_timeout_seconds,
        is_running,
        trigger_sender,
        status_sender,
    ) {
        Ok(GitBatchStartOutcome::Started) | Ok(GitBatchStartOutcome::SkippedNoRepositories) => {
            runtime_state.pending_autosave_git_sync = false;
        }
        Ok(GitBatchStartOutcome::SkippedRunning) => {
            // Keep pending request queued; another batch is already running.
        }
        Err(e) => {
            crate::log_event!(
                LogLevel::Warn,
                "GIT_AUTOSAVE_COMMIT_PUSH_FAILED",
                "error" => e.message
            );
        }
    }
}

fn should_start_autosave_git_sync(
    config: &AppConfig,
    pending_autosave_git_sync: bool,
    git_worker: Option<&GitWorker>,
) -> bool {
    if !config.git.enabled || !config.git.auto_commit_push_on_autosave || !pending_autosave_git_sync
    {
        return false;
    }

    !git_worker
        .map(|worker| worker.is_running())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::process_persistence_tick;
    use super::should_start_autosave_git_sync;
    use crate::app::runtime::state::AppRuntimeState;
    use crate::core::commands::CommandExecutor;
    use crate::core::config::AppConfig;
    use crate::core::git::GitWorker;
    use crate::core::index::LinkIndex;
    use git2::Repository;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::Ordering;
    use tempfile::TempDir;

    #[test]
    fn test_should_start_autosave_git_sync_requires_pending_enabled_git() {
        let mut config = AppConfig::default();
        config.git.auto_commit_push_on_autosave = true;

        assert!(should_start_autosave_git_sync(&config, true, None));
        assert!(!should_start_autosave_git_sync(&config, false, None));

        config.git.enabled = false;
        assert!(!should_start_autosave_git_sync(&config, true, None));
    }

    #[test]
    fn test_should_start_autosave_git_sync_respects_disabled_option() {
        let config = AppConfig::default();
        assert!(!should_start_autosave_git_sync(&config, true, None));
    }

    #[test]
    fn test_process_persistence_tick_starts_pending_git_sync_after_worker_is_idle() {
        let temp_dir = TempDir::new().unwrap();
        let mut config =
            AppConfig::load_from_path(std::path::Path::new("/tmp/sinota-test-git-sync.toml"));
        config.reload.enabled = false;
        config.git.auto_commit_push_on_autosave = true;

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
        runtime_state.pending_autosave_git_sync = true;

        process_persistence_tick(
            &config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            None,
        );

        assert!(
            !runtime_state.pending_autosave_git_sync,
            "pending autosave git sync should be consumed when a batch can start"
        );
    }

    #[test]
    fn test_process_persistence_tick_keeps_pending_when_git_batch_running() {
        let temp_dir = TempDir::new().unwrap();
        Repository::init(temp_dir.path()).unwrap();

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.git.enabled = true;
        config.git.auto_commit_push_on_autosave = true;

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
        runtime_state.pending_autosave_git_sync = true;

        let worker = GitWorker::new(temp_dir.path().to_path_buf(), 3600).unwrap();
        worker.get_running_flag().store(true, Ordering::SeqCst);

        process_persistence_tick(
            &config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            Some(&worker),
        );

        assert!(
            runtime_state.pending_autosave_git_sync,
            "pending autosave git sync must remain queued when start is rejected due to running batch"
        );
        worker.shutdown();
    }
}
