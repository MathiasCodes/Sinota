//! Runtime side of pages which cannot be saved (spec/96-file-reload.md section
//! 4.4): the alert and the retry schedule of autosave.

use std::time::Instant;

use crate::core::commands::CommandExecutor;
use crate::core::document::PageKey;
use crate::core::logging::LogLevel;
use crate::core::persistence::SaveFailure;

use super::conflict_resolution::CONFLICT_RETRY_INTERVAL;
use super::save_alert::{UnseenFailure, show_failures};
use super::state::AppRuntimeState;

/// The save which met the failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveBoundary {
    /// Announces a page once, until it has been saved.
    Autosave,
    /// Saves on request of the user, so it announces every failure.
    GitCommand,
    WorkspaceSwitch,
}

/// A page which could not be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaveFailureRecord {
    /// The next autosave attempt.
    pub(crate) retry_at: Instant,
    /// Whether a frame has shown the alert.
    pub(crate) announced: bool,
}

/// Whether autosave has to leave the page alone for now.
pub(crate) fn is_waiting_for_retry(runtime_state: &AppRuntimeState, page_key: &PageKey) -> bool {
    runtime_state
        .save_failures
        .get(page_key)
        .is_some_and(|record| record.retry_at > Instant::now())
}

/// Forget failed pages which have been saved, renamed or removed since, so that
/// a later failure is announced again.
pub(crate) fn forget_settled_save_failures(
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    runtime_state.save_failures.retain(|key, _| {
        executor
            .document
            .get_page(key)
            .is_some_and(|page| page.dirty)
    });
}

/// Schedule the next autosave attempt of the failed pages and tell the user.
/// Returns the alert, if one was shown.
pub(crate) fn report_save_failures(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    failures: &[SaveFailure],
    boundary: SaveBoundary,
) -> Option<String> {
    let retry_at = Instant::now() + CONFLICT_RETRY_INTERVAL;
    let mut unseen = Vec::new();
    for failure in failures {
        let Some(page) = executor.document.get_page(&failure.page_key) else {
            continue;
        };
        let page_name = page.display_name.clone();
        crate::log_event!(
            LogLevel::Warn,
            "PAGE_SAVE_FAILED",
            "page" => failure.page_key.as_str(),
            "boundary" => format!("{:?}", boundary),
            "error" => failure.error.as_str()
        );
        let record = runtime_state
            .save_failures
            .entry(failure.page_key.clone())
            .or_insert(SaveFailureRecord {
                retry_at,
                announced: false,
            });
        record.retry_at = retry_at;
        if !record.announced || boundary != SaveBoundary::Autosave {
            unseen.push(UnseenFailure {
                page_key: failure.page_key.clone(),
                page_name,
                error: failure.error.clone(),
            });
        }
    }
    if !failures.is_empty() {
        // The retry needs the autosave timer, also without a further edit.
        runtime_state
            .last_change_time
            .get_or_insert_with(Instant::now);
    }

    show_failures(executor, runtime_state, unseen)
}
