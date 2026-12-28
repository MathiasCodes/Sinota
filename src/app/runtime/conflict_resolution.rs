//! Runtime side of save-conflict protection (spec/96-file-reload.md section
//! 4.3): conflict copies, user notices, and the retry schedule for pages
//! whose resolution is pending.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::core::commands::{CommandExecutor, StatusAlertLevel};
use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey};
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    SaveConflictKind, SaveFailure, detect_page_conflict, disconnected_folder, disk_fingerprint,
    page_file_path_for_page, page_local_fingerprint,
};
use crate::core::reload::{ConflictCopy, ResolvedConflict, write_conflict_copy};

use super::conflict_report::report_reload_failed_after_copy;
use super::save_alert::{
    end_conflict, end_settled_conflicts, keep_opening_alert, rename_conflict, show_conflict_error,
    show_notice,
};
use super::save_failure::{SaveBoundary, report_save_failures};
use super::state::AppRuntimeState;

/// Delay before an unresolved conflict is retried.
pub(super) const CONFLICT_RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// A conflict copy already written for a page whose resolution has not
/// finished (for example because loading the disk version failed). It lets a
/// retry reuse the copy instead of writing another one while neither the disk
/// content nor the local page content changed.
#[derive(Debug, Clone)]
pub(crate) struct ConflictCopyRecord {
    copy: ConflictCopy,
    /// Size and content hash of the disk file the copy was made against;
    /// `None` when the file was gone.
    disk: Option<(u64, u64)>,
    local: Option<u64>,
}

/// Keep a page blocked and schedule its next resolution attempt.
pub(crate) fn block_for_retry(runtime_state: &mut AppRuntimeState, page_key: &PageKey) {
    runtime_state.save_failures.remove(page_key);
    runtime_state
        .conflict_blocked_pages
        .insert(page_key.clone(), Instant::now() + CONFLICT_RETRY_INTERVAL);
}

/// Keep a dirty page whose file cannot be read blocked, and tell the user as
/// for a failed save: once until it has been saved.
pub(crate) fn block_unreadable(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
    path: &Path,
) {
    // Unlike `block_for_retry` this keeps the record of the announced failure.
    runtime_state
        .conflict_blocked_pages
        .insert(page_key.clone(), Instant::now() + CONFLICT_RETRY_INTERVAL);
    crate::log_event!(
        LogLevel::Warn,
        "SAVE_BLOCKED_UNREADABLE",
        "page" => page_key.as_str()
    );
    let error = std::fs::read(path).err().map_or_else(
        || std::io::ErrorKind::PermissionDenied.to_string(),
        |error| error.to_string(),
    );
    let failure = SaveFailure {
        page_key: page_key.clone(),
        error,
    };
    report_save_failures(executor, runtime_state, &[failure], SaveBoundary::Autosave);
}

/// Whether a change on disk of the page is not dealt with yet, however it was
/// found.
pub(crate) fn has_open_conflict(runtime_state: &AppRuntimeState, page_key: &PageKey) -> bool {
    runtime_state.conflict_blocked_pages.contains_key(page_key)
        || runtime_state.parked_events.contains_key(page_key)
        || runtime_state.rejected_takeovers.contains_key(page_key)
        || runtime_state.pending_file_events.iter().any(|event| {
            matches!(
                event,
                FileEvent::Deleted(key) | FileEvent::Modified(key, _) if key == page_key.as_str()
            )
        })
}

/// Set the changed file of `page_key` aside until the next retry, because a
/// page which it would replace cannot be replaced yet.
pub(crate) fn park_event(runtime_state: &mut AppRuntimeState, page_key: &PageKey, path: &Path) {
    runtime_state.parked_events.insert(
        page_key.clone(),
        (path.to_path_buf(), Instant::now() + CONFLICT_RETRY_INTERVAL),
    );
}

/// An open conflict of a page stays with it when it is renamed, so that a copy
/// already written is not written again. A new page under the old name starts
/// without the failures of this one.
pub(crate) fn follow_renamed_page(
    config: &AppConfig,
    workspace_dir: &Path,
    document: &Document,
    runtime_state: &mut AppRuntimeState,
    old_key: &PageKey,
    new_key: &PageKey,
) {
    runtime_state.retry_manager.clear(old_key);
    // The renamed page may be a conflict copy, which still exists.
    if let Some(page) = document.get_page(new_key)
        && let Ok(path) = page_file_path_for_page(page, workspace_dir, &config.persistence, false)
    {
        for record in runtime_state.conflict_copy_records.values_mut() {
            if record.copy.key == *old_key {
                record.copy.key = new_key.clone();
                record.copy.display_name = page.display_name.clone();
                record.copy.path = path.clone();
            }
        }
    }
    rename_conflict(runtime_state, old_key, new_key);
    if let Some(record) = runtime_state.conflict_copy_records.remove(old_key) {
        let records = &mut runtime_state.conflict_copy_records;
        records.insert(new_key.clone(), record);
    }
    if let Some(retry_at) = runtime_state.conflict_blocked_pages.remove(old_key) {
        let blocked = &mut runtime_state.conflict_blocked_pages;
        blocked.insert(new_key.clone(), retry_at);
    }
}

fn queue_due_parked_events(runtime_state: &mut AppRuntimeState, now: Instant) {
    let due: Vec<PageKey> = runtime_state
        .parked_events
        .iter()
        .filter(|(_, (_, retry_at))| *retry_at <= now)
        .map(|(key, _)| key.clone())
        .collect();
    for page_key in due {
        if let Some((path, _)) = runtime_state.parked_events.remove(&page_key) {
            let event = FileEvent::Modified(page_key.as_str().to_string(), path);
            runtime_state.pending_file_events.push_back(event);
        }
    }
}

/// Mark a page as conflicted so autosave skips it until it is resolved, and
/// schedule its resolution on the next background tick.
pub(crate) fn register_save_conflict(
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
    kind: SaveConflictKind,
) {
    // An unreadable file is the failure which may have been announced, and is
    // not announced again until the page has been saved.
    if kind != SaveConflictKind::Unreadable {
        runtime_state.save_failures.remove(page_key);
    }
    runtime_state
        .conflict_blocked_pages
        .entry(page_key.clone())
        .or_insert_with(Instant::now);
}

/// Queue a deletion event for a page whose file is missing, unless one is
/// waiting: two in the same tick would confirm each other without a pause.
pub(crate) fn queue_deletion_check(runtime_state: &mut AppRuntimeState, page_key: &PageKey) {
    // The backoff of an earlier failed reload must not drop the event for a
    // file which was moved under the same key.
    runtime_state.retry_manager.clear(page_key);
    let event = crate::core::file_watcher::FileEvent::Deleted(page_key.as_str().to_string());
    if !runtime_state.pending_file_events.contains(&event) {
        runtime_state.pending_file_events.push_back(event);
    }
}

/// Queue resolution events for conflicted pages that are due for a retry.
pub(crate) fn queue_due_conflict_resolutions(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let now = Instant::now();
    queue_due_parked_events(runtime_state, now);
    end_settled_conflicts(executor, runtime_state);
    let due: Vec<PageKey> = runtime_state
        .conflict_blocked_pages
        .iter()
        .filter(|(_, next_retry)| **next_retry <= now)
        .map(|(key, _)| key.clone())
        .collect();

    for page_key in due {
        let Some(page) = executor.document.get_page(&page_key) else {
            runtime_state.conflict_blocked_pages.remove(&page_key);
            continue;
        };
        let Ok(path) = page_file_path_for_page(page, workspace_dir, &config.persistence, false)
        else {
            runtime_state.conflict_blocked_pages.remove(&page_key);
            continue;
        };
        match detect_page_conflict(page, &path) {
            None => {
                runtime_state.conflict_blocked_pages.remove(&page_key);
                runtime_state.conflict_copy_records.remove(&page_key);
                end_conflict(executor, runtime_state, &page_key);
            }
            // Released, so that the next save reports the page as failed.
            Some(_)
                if disconnected_folder(
                    &executor.document,
                    page,
                    workspace_dir,
                    &config.persistence,
                )
                .is_some() =>
            {
                runtime_state.conflict_blocked_pages.remove(&page_key);
            }
            Some(kind) => {
                runtime_state
                    .conflict_blocked_pages
                    .insert(page_key.clone(), now + CONFLICT_RETRY_INTERVAL);
                let event = match kind {
                    SaveConflictKind::Unreadable => {
                        block_unreadable(executor, runtime_state, &page_key, &path);
                        continue;
                    }
                    SaveConflictKind::Modified => {
                        FileEvent::Modified(page_key.as_str().to_string(), path)
                    }
                    SaveConflictKind::Deleted => {
                        queue_deletion_check(runtime_state, &page_key);
                        continue;
                    }
                };
                runtime_state.pending_file_events.push_back(event);
            }
        }
    }
}

/// Size and content hash of the file of a page, and the hash of its local
/// content.
fn conflict_state(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    page_key: &PageKey,
) -> (Option<(u64, u64)>, Option<u64>) {
    let disk = executor
        .document
        .get_page(page_key)
        .and_then(|page| {
            page_file_path_for_page(page, workspace_dir, &config.persistence, false).ok()
        })
        .and_then(|path| disk_fingerprint(&path));
    (disk, page_local_fingerprint(&executor.document, page_key))
}

/// The conflict copy of a page which still reflects both its local content and
/// its file.
pub(super) fn current_copy(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    runtime_state: &AppRuntimeState,
    page_key: &PageKey,
) -> Option<ConflictCopy> {
    let record = runtime_state.conflict_copy_records.get(page_key)?;
    let (disk, local) = conflict_state(config, workspace_dir, executor, page_key);
    (record.disk == disk && record.local == local && record.copy.path.exists())
        .then(|| record.copy.clone())
}

/// Write the local version of a conflicted page as a conflict copy.
///
/// Returns `None` after blocking the page, showing an error and scheduling a
/// retry when the copy cannot be written; the original and the disk stay as
/// they are.
pub(crate) fn write_copy_or_block(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    page_key: &PageKey,
) -> Option<ConflictCopy> {
    let page_name = executor
        .document
        .get_page(page_key)
        .map(|page| page.display_name.clone())
        .unwrap_or_else(|| page_key.as_str().to_string());
    if let Some(copy) = current_copy(config, workspace_dir, executor, runtime_state, page_key) {
        return Some(copy);
    }
    let (disk, local) = conflict_state(config, workspace_dir, executor, page_key);
    let now = chrono::Local::now().naive_local();
    match write_conflict_copy(&mut executor.document, page_key, workspace_dir, config, now) {
        Ok(copy) => {
            runtime_state.copy_retry_at.remove(page_key);
            runtime_state.conflict_copy_records.insert(
                page_key.clone(),
                ConflictCopyRecord {
                    copy: copy.clone(),
                    disk,
                    local,
                },
            );
            if copy.imported {
                link_index.borrow_mut().rebuild_for_page_with_schemes(
                    &copy.key,
                    &executor.document,
                    Some(&[]),
                    executor.link_schemes(),
                );
                executor.page_stats_dirty = true;
                runtime_state.invalidate_all_prepared_rows();
                runtime_state.wrap_cache.clear();
                runtime_state.format_cache.clear();
                runtime_state.stream_cache.invalidate_page(&copy.key);
            }
            Some(copy)
        }
        Err(error) => {
            block_for_retry(runtime_state, page_key);
            runtime_state
                .copy_retry_at
                .insert(page_key.clone(), Instant::now() + CONFLICT_RETRY_INTERVAL);
            let message = rust_i18n::t!(
                "persistence.alert.save_conflict_copy_failed",
                page = page_name.as_str(),
                error = error.to_string()
            )
            .to_string();
            let cause = format!("copy: {error}");
            show_conflict_error(executor, runtime_state, page_key, cause, message);
            crate::log_event!(
                LogLevel::Error,
                "SAVE_CONFLICT_COPY_FAILED",
                "page" => page_key.as_str(),
                "error" => error.to_string()
            );
            None
        }
    }
}

/// Tell the user that a conflict was resolved and log it at `warn`.
pub(crate) fn announce_conflict_resolved(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
    page_name: &str,
    kind: SaveConflictKind,
    copy: &ConflictCopy,
) {
    runtime_state.conflict_blocked_pages.remove(page_key);
    runtime_state.conflict_copy_records.remove(page_key);
    end_conflict(executor, runtime_state, page_key);
    let key = match kind {
        SaveConflictKind::Modified => "persistence.alert.save_conflict_modified",
        SaveConflictKind::Deleted => "persistence.alert.save_conflict_deleted",
        SaveConflictKind::Unreadable => return,
    };
    let message =
        rust_i18n::t!(key, page = page_name, copy = copy.display_name.as_str()).to_string();
    show_notice(executor, runtime_state, StatusAlertLevel::Warning, message);
    crate::log_event!(
        LogLevel::Warn,
        "SAVE_CONFLICT_RESOLVED",
        "page" => page_key.as_str(),
        "kind" => format!("{:?}", kind),
        "copy" => copy.display_name.as_str()
    );
}

/// Show the notice for conflicts resolved headlessly (recovery at workspace
/// open, workspace switch). A page whose disk version could not be loaded gets
/// its copy recorded, so the runtime retries only the reload.
pub(crate) fn show_resolved_conflicts(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    resolved: Vec<ResolvedConflict>,
) {
    keep_opening_alert(executor, runtime_state);
    for outcome in resolved {
        let pending_page = outcome
            .reload_pending
            .then(|| executor.document.get_page(&outcome.page_key))
            .flatten();
        if let Some(page) = pending_page {
            let (disk, local) = conflict_state(config, workspace_dir, executor, &page.key);
            runtime_state.conflict_copy_records.insert(
                outcome.page_key.clone(),
                ConflictCopyRecord {
                    copy: outcome.copy.clone(),
                    disk,
                    local,
                },
            );
            report_reload_failed_after_copy(
                executor,
                runtime_state,
                &outcome.page_key,
                &outcome.page_name,
                &outcome.copy,
                "disk version could not be loaded",
            );
        } else {
            announce_conflict_resolved(
                executor,
                runtime_state,
                &outcome.page_key,
                &outcome.page_name,
                outcome.kind,
                &outcome.copy,
            );
        }
    }
    register_unresolved_conflicts(config, workspace_dir, executor, runtime_state);
}

/// Schedule the resolution of recovered pages which could not be resolved, so
/// that the user learns why.
fn register_unresolved_conflicts(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    for page in executor.document.pages().filter(|page| page.dirty) {
        if let Ok(path) = page_file_path_for_page(page, workspace_dir, &config.persistence, false)
            && let Some(kind) = detect_page_conflict(page, &path)
        {
            register_save_conflict(runtime_state, &page.key, kind);
        }
    }
}

/// Pages whose conflict copy still reflects both the local content and the
/// disk content, so no new copy is needed and the recovery artifact may skip
/// them. A page edited after the copy, or a changed file, no longer matches.
pub(crate) fn pages_covered_by_conflict_copy(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    runtime_state: &AppRuntimeState,
) -> std::collections::HashSet<PageKey> {
    runtime_state
        .conflict_copy_records
        .keys()
        .filter(|key| current_copy(config, workspace_dir, executor, runtime_state, key).is_some())
        .cloned()
        .collect()
}
