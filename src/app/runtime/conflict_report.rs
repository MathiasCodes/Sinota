//! Errors of save conflicts which cannot be resolved yet
//! (spec/96-file-reload.md section 4.3).

use std::path::Path;

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::logging::LogLevel;
use crate::core::persistence::SaveConflictKind;
use crate::core::reload::{ConflictCopy, find_unloadable_pages};

use super::conflict_resolution::{block_for_retry, current_copy, register_save_conflict};
use super::save_alert::show_conflict_error;
use super::state::AppRuntimeState;

/// Block the pages `unsaved` if one of the files of `group`, which would be
/// loaded together, cannot be loaded: no conflict copy is written then.
///
/// Only the page `incoming`, whose file asked for this, and pages which are
/// rejected themselves are reported. Another page may be loadable without the
/// group, so its own conflict is made due and decides.
#[allow(clippy::too_many_arguments)]
pub(crate) fn block_if_unloadable(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    incoming: &PageKey,
    group: &[PageKey],
    unsaved: &[PageKey],
) -> bool {
    let removed = std::collections::HashSet::new();
    let failed = find_unloadable_pages(&executor.document, group, &removed, workspace_dir, config);
    let Some((first_rejected, first_error)) = failed.first() else {
        return false;
    };
    let name_of = |executor: &CommandExecutor, key: &PageKey| {
        executor.document.get_page(key).map_or_else(
            || key.as_str().to_string(),
            |page| page.display_name.clone(),
        )
    };
    for page_key in unsaved {
        let own = failed.iter().find(|(rejected, _)| rejected == page_key);
        if own.is_none() && page_key != incoming {
            register_save_conflict(runtime_state, page_key, SaveConflictKind::Modified);
            continue;
        }
        let page_name = name_of(executor, page_key);
        let cause = match own {
            Some((_, error)) => error.to_string(),
            None => format!("\"{}\": {first_error}", name_of(executor, first_rejected)),
        };
        // After an aborted workspace switch the edits are in a copy already.
        if let Some(copy) = current_copy(config, workspace_dir, executor, runtime_state, page_key) {
            report_reload_failed_after_copy(
                executor,
                runtime_state,
                page_key,
                &page_name,
                &copy,
                &cause,
            );
            continue;
        }
        block_for_retry(runtime_state, page_key);
        let message = rust_i18n::t!(
            "persistence.alert.save_conflict_load_failed",
            page = page_name.as_str(),
            error = cause.as_str()
        )
        .to_string();
        let key = format!("load: {cause}");
        if show_conflict_error(executor, runtime_state, page_key, key, message) {
            crate::log_event!(
                LogLevel::Error,
                "SAVE_CONFLICT_LOAD_FAILED",
                "page" => page_key.as_str(),
                "error" => cause
            );
        }
    }
    true
}

/// The copy exists but the disk version could not be loaded into the page.
/// The page stays dirty and blocked; only the reload is retried.
pub(crate) fn report_reload_failed_after_copy(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
    page_name: &str,
    copy: &ConflictCopy,
    error: &str,
) {
    block_for_retry(runtime_state, page_key);
    let message = rust_i18n::t!(
        "persistence.alert.save_conflict_reload_failed",
        page = page_name,
        copy = copy.display_name.as_str(),
        error = error
    )
    .to_string();
    let cause = format!("reload: {error}");
    if show_conflict_error(executor, runtime_state, page_key, cause, message) {
        crate::log_event!(
            LogLevel::Error,
            "SAVE_CONFLICT_RELOAD_FAILED",
            "page" => page_key.as_str(),
            "copy" => copy.display_name.as_str(),
            "error" => error
        );
    }
}
