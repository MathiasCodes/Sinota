//! Where the unsaved text is kept for recovery: in the workspace or, while that
//! is not possible, in the state folder of the user
//! (`spec/95-persistence.md` §10.4).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::core::commands::{CommandExecutor, StatusAlertLevel};
use crate::core::config::AppConfig;
use crate::core::document::{Document, FileSignature, PageKey};
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    PageFile, PersistenceError, PreparedPageSave, RecoveryFallbacks, RunningSaves, SaveWarning,
    SavedContent, WithheldReason, clear_recovery_artifact, is_workspace_disconnected,
    prepare_page_save, remove_recovery_fallback, write_recovery_artifact_excluding,
    write_recovery_fallback,
};

use super::save_alert::{keep_opening_alert, show_notice};
use super::state::AppRuntimeState;
use super::unreadable_folders::report_unreadable_folders;

/// What is known about the stored text of this session.
#[derive(Debug, Default)]
pub(crate) struct RecoveryState {
    /// Last attempt to store it.
    pub(crate) last_snapshot: Option<Instant>,
    /// An artifact of this session, or one it has recovered, may be in the
    /// workspace.
    may_be_in_workspace: bool,
    /// The artifact of this session outside the workspace.
    own_fallback: Option<PathBuf>,
    /// Those of earlier sessions, or of one still running, whose text this
    /// session has recovered. They are never written.
    recovered_fallbacks: Vec<PathBuf>,
    /// The artifact in the workspace is that of an earlier session and could
    /// not be read. This session neither replaces nor removes it.
    foreign_in_workspace: bool,
    /// The user knows that the text can be stored nowhere.
    failure_shown: bool,
    /// The base and the text of each page in the stored artifact of this
    /// session.
    held: HashMap<PageKey, (Option<FileSignature>, String)>,
}

/// Where the text of the unsaved pages is.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct StoredRecovery {
    pub(super) pages: usize,
    /// `None` for the workspace.
    pub(super) fallback: Option<PathBuf>,
}

/// Store the unsaved pages except the `excluded` ones. With none left, the
/// artifacts are removed.
pub(super) fn store_recovery(
    config: &AppConfig,
    workspace_dir: &Path,
    document: &Document,
    recovery: &mut RecoveryState,
    excluded: &HashSet<PageKey>,
    saving: &RunningSaves,
) -> Result<StoredRecovery, PersistenceError> {
    let stored = write_recovery(config, workspace_dir, document, recovery, excluded, saving);
    recovery.held = match stored {
        Ok(_) => held_texts(document, excluded),
        Err(_) => HashMap::new(),
    };
    stored
}

/// The saves of the running autosave.
pub(super) fn running_saves(runtime_state: &AppRuntimeState) -> RunningSaves {
    runtime_state
        .pending_local_saves
        .iter()
        .map(|(key, pending)| {
            let saved = SavedContent {
                size_bytes: pending.size_bytes,
                content_hash: pending.content_hash,
            };
            (key.clone(), saved)
        })
        .collect()
}

/// Before `saves` write their pages, store the unsaved text unless the artifact
/// holds what they write. A crash after a save then finds its text there.
pub(super) fn store_before_save(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    saves: &[&PreparedPageSave],
) {
    let excluded = super::conflict_resolution::pages_covered_by_conflict_copy(
        config,
        workspace_dir,
        executor,
        runtime_state,
    );
    let is_held = saves
        .iter()
        .filter(|save| !excluded.contains(&save.page_key))
        .all(|save| {
            runtime_state
                .recovery
                .held
                .get(&save.page_key)
                .is_some_and(|(base, text)| {
                    *base == save.base_signature && *text == save.rendered_markdown
                })
        });
    if is_held {
        return;
    }
    let mut saving = running_saves(runtime_state);
    saving.extend(saved_contents(saves.iter().copied()));
    let stored = store_recovery(
        config,
        workspace_dir,
        &executor.document,
        &mut runtime_state.recovery,
        &excluded,
        &saving,
    );
    report_recovery(executor, runtime_state, &stored);
}

/// [`store_before_save`] for a save of all dirty pages at once. Preparing the
/// saves repairs pages; the caller reports the returned warnings.
pub(super) fn store_before_saving_all(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> Vec<SaveWarning> {
    let saves = prepare_dirty_saves(config, workspace_dir, &mut executor.document);
    store_before_save(
        config,
        workspace_dir,
        executor,
        runtime_state,
        &saves.iter().collect::<Vec<_>>(),
    );
    saves.into_iter().flat_map(|save| save.warnings).collect()
}

/// Prepare the saves of all dirty pages, which repairs pages as saving them
/// does. The save itself reports the pages which cannot be prepared.
pub(super) fn prepare_dirty_saves(
    config: &AppConfig,
    workspace_dir: &Path,
    document: &mut Document,
) -> Vec<PreparedPageSave> {
    let dirty: Vec<PageKey> = document
        .get_dirty_pages()
        .iter()
        .map(|page| page.key.clone())
        .collect();
    dirty
        .iter()
        .filter_map(|key| prepare_page_save(document, key, workspace_dir, config).ok())
        .collect()
}

/// What `saves` write.
pub(super) fn saved_contents<'a>(
    saves: impl IntoIterator<Item = &'a PreparedPageSave>,
) -> RunningSaves {
    saves
        .into_iter()
        .map(|save| {
            let saved = SavedContent {
                size_bytes: save.expected_size_bytes,
                content_hash: save.expected_content_hash,
            };
            (save.page_key.clone(), saved)
        })
        .collect()
}

fn held_texts(
    document: &Document,
    excluded: &HashSet<PageKey>,
) -> HashMap<PageKey, (Option<FileSignature>, String)> {
    document
        .get_dirty_pages()
        .into_iter()
        .filter(|page| !excluded.contains(&page.key))
        .map(|page| {
            let text = PageFile::from_page_in_document(page, document).to_file_content();
            (page.key.clone(), (page.file_signature, text))
        })
        .collect()
}

fn write_recovery(
    config: &AppConfig,
    workspace_dir: &Path,
    document: &Document,
    recovery: &mut RecoveryState,
    excluded: &HashSet<PageKey>,
    saving: &RunningSaves,
) -> Result<StoredRecovery, PersistenceError> {
    recovery.last_snapshot = Some(Instant::now());
    // The folder a disconnected drive leaves behind would hide the artifact
    // as soon as the drive is back.
    let mut workspace_error = None;
    if !recovery.foreign_in_workspace
        && !is_workspace_disconnected(document, workspace_dir, &config.persistence)
    {
        recovery.may_be_in_workspace = true;
        match write_recovery_artifact_excluding(document, workspace_dir, excluded, saving) {
            Ok(pages) => {
                remove_own_fallback(recovery);
                remove_recovered_fallbacks(recovery);
                return Ok(StoredRecovery {
                    pages,
                    fallback: None,
                });
            }
            Err(error) => {
                log_failure("RECOVERY_WRITE_FAILED", workspace_dir, &error);
                workspace_error = Some(error);
            }
        }
    }

    match write_recovery_fallback(
        document,
        workspace_dir,
        &config.persistence,
        excluded,
        recovery.own_fallback.as_deref(),
        saving,
    ) {
        Ok(Some((path, pages))) => {
            if recovery.own_fallback.is_none() {
                crate::log_event!(
                    LogLevel::Warn,
                    "RECOVERY_FALLBACK_USED",
                    "path" => path.display()
                );
                recovery.own_fallback = Some(path.clone());
            }
            remove_recovered_fallbacks(recovery);
            Ok(StoredRecovery {
                pages,
                fallback: Some(path),
            })
        }
        Ok(None) => {
            remove_own_fallback(recovery);
            remove_recovered_fallbacks(recovery);
            Ok(StoredRecovery {
                pages: 0,
                fallback: None,
            })
        }
        Err(error) => {
            log_failure("RECOVERY_FALLBACK_FAILED", workspace_dir, &error);
            // The cause in the workspace says more to the user.
            Err(workspace_error.unwrap_or(error))
        }
    }
}

/// Whether [`clear_recovery`] may have something to remove.
pub(super) fn may_be_stored(recovery: &RecoveryState) -> bool {
    recovery.may_be_in_workspace
        || recovery.own_fallback.is_some()
        || !recovery.recovered_fallbacks.is_empty()
}

/// Remove the stored text, as nothing is unsaved.
pub(super) fn clear_recovery(
    config: &AppConfig,
    workspace_dir: &Path,
    document: &Document,
    recovery: &mut RecoveryState,
) {
    remove_own_fallback(recovery);
    remove_recovered_fallbacks(recovery);
    recovery.failure_shown = false;
    recovery.held.clear();
    if recovery.foreign_in_workspace {
        return;
    }
    if is_workspace_disconnected(document, workspace_dir, &config.persistence) {
        // An artifact on the drive is removed once it is back.
        return;
    }
    match clear_recovery_artifact(workspace_dir) {
        Ok(()) => {
            recovery.last_snapshot = None;
            recovery.may_be_in_workspace = false;
        }
        Err(error) => log_failure("RECOVERY_CLEAR_FAILED", workspace_dir, &error),
    }
}

/// Tell the user once that the text can be stored nowhere, until it can be.
pub(super) fn report_recovery(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    stored: &Result<StoredRecovery, PersistenceError>,
) {
    let shown = std::mem::replace(&mut runtime_state.recovery.failure_shown, stored.is_err());
    if let Err(error) = stored
        && !shown
    {
        let message = rust_i18n::t!(
            "persistence.alert.recovery_failed",
            error = error.to_string()
        );
        show_notice(
            executor,
            runtime_state,
            StatusAlertLevel::Error,
            message.to_string(),
        );
    }
}

/// Take over the stored text found when the workspace was opened, and name what
/// is not recovered, after the folders which are not loaded. The recovered
/// artifacts outside the workspace are removed as soon as their text is stored
/// or saved.
pub(crate) fn take_over_fallbacks(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    found: RecoveryFallbacks,
) {
    runtime_state.recovery = RecoveryState {
        may_be_in_workspace: found.in_workspace,
        recovered_fallbacks: found.applied,
        foreign_in_workspace: found.unreadable.as_ref().is_some_and(|kept| kept.in_place),
        ..Default::default()
    };
    keep_opening_alert(executor, runtime_state);
    report_unreadable_folders(executor, runtime_state);
    if let Some(kept) = found.unreadable {
        crate::log_event!(
            LogLevel::Warn,
            "RECOVERY_LOAD_FAILED",
            "path" => kept.path.display(),
            "error" => kept.error
        );
        let (error, path) = (&kept.error, kept.path.display());
        let message = if kept.in_place {
            rust_i18n::t!(
                "persistence.alert.recovery_unreadable",
                error = error,
                path = path
            )
        } else {
            rust_i18n::t!(
                "persistence.alert.recovery_damaged",
                error = error,
                path = path
            )
        };
        show_notice(
            executor,
            runtime_state,
            StatusAlertLevel::Warning,
            message.to_string(),
        );
    }
    for moved in found.moved {
        crate::log_event!(
            LogLevel::Info,
            "RECOVERY_OF_FORMER_PATH",
            "path" => moved.path.display(),
            "former" => moved.former
        );
        let message = rust_i18n::t!("persistence.alert.recovery_moved", former = moved.former);
        show_notice(
            executor,
            runtime_state,
            StatusAlertLevel::Warning,
            message.to_string(),
        );
    }
    for withheld in found.withheld {
        crate::log_event!(
            LogLevel::Warn,
            "RECOVERY_WITHHELD",
            "path" => withheld.path.display(),
            "pages" => withheld.pages,
            "reason" => format!("{:?}", withheld.reason)
        );
        let (count, path) = (withheld.pages, withheld.path.display());
        let message = match withheld.reason {
            WithheldReason::FilesMissing => rust_i18n::t!(
                "persistence.alert.recovery_withheld",
                count = count,
                path = path
            ),
            WithheldReason::OtherText => rust_i18n::t!(
                "persistence.alert.recovery_postponed",
                count = count,
                path = path
            ),
        };
        show_notice(
            executor,
            runtime_state,
            StatusAlertLevel::Warning,
            message.to_string(),
        );
    }
}

/// What the user has to know after quitting about text which is not saved.
pub(super) fn exit_message(stored: &Result<StoredRecovery, PersistenceError>) -> Option<String> {
    match stored {
        Ok(StoredRecovery {
            pages,
            fallback: Some(path),
        }) => Some(
            rust_i18n::t!(
                "persistence.exit.kept_outside_workspace",
                count = pages,
                path = path.display()
            )
            .to_string(),
        ),
        Ok(_) => None,
        Err(error) => {
            Some(rust_i18n::t!("persistence.exit.lost", error = error.to_string()).to_string())
        }
    }
}

fn remove_own_fallback(recovery: &mut RecoveryState) {
    recovery.own_fallback.take_if(|path| is_removed(path));
}

fn remove_recovered_fallbacks(recovery: &mut RecoveryState) {
    recovery
        .recovered_fallbacks
        .retain(|path| !is_removed(path));
}

fn is_removed(path: &Path) -> bool {
    remove_recovery_fallback(path)
        .inspect_err(|error| log_failure("RECOVERY_CLEAR_FAILED", path, error))
        .is_ok()
}

fn log_failure(event: &str, path: &Path, error: &PersistenceError) {
    crate::log_event!(
        LogLevel::Warn,
        event,
        "path" => path.display(),
        "error" => error.to_string()
    );
}

#[cfg(test)]
#[path = "tests/recovery_store_tests.rs"]
mod tests;
