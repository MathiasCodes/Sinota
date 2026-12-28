//! The warning about folders whose pages are not loaded for lack of permission
//! (`spec/95-persistence.md` §2.1).

use std::path::PathBuf;

use crate::core::commands::{CommandExecutor, StatusAlertLevel};

use super::save_alert::show_notice;
use super::state::AppRuntimeState;

/// How many folders the alert names before it only counts them.
const NAMED_FOLDERS: usize = 3;

/// Name the folders which loading the document of `executor` has left out.
pub(super) fn report_unreadable_folders(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let loaded = executor.document.loaded_workspace.as_ref();
    let Some(message) = loaded.and_then(|loaded| message(&loaded.unreadable_folders)) else {
        return;
    };
    show_notice(executor, runtime_state, StatusAlertLevel::Warning, message);
}

fn message(folders: &[PathBuf]) -> Option<String> {
    if folders.is_empty() {
        return None;
    }
    let named = folders
        .iter()
        .take(NAMED_FOLDERS)
        .map(|folder| folder.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let others = folders.len().saturating_sub(NAMED_FOLDERS);
    let message = if others == 0 {
        rust_i18n::t!("persistence.alert.unreadable_folders", folders = named)
    } else {
        rust_i18n::t!(
            "persistence.alert.unreadable_folders_more",
            folders = named,
            count = others
        )
    };
    Some(message.to_string())
}

#[cfg(test)]
#[path = "tests/unreadable_folder_tests.rs"]
mod tests;
