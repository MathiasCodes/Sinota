//! Alerts of saves and save conflicts. They can arise while the user is idle
//! and several in one go, so each one asks for a frame and stays part of the
//! status alert until a frame has drawn it.

use crate::core::commands::{CommandExecutor, StatusAlertLevel};
use crate::core::document::PageKey;

use super::state::AppRuntimeState;

/// Stands between the alerts which share the status alert. Line breaks belong
/// to one alert, for example the output of Git.
pub(crate) const ALERT_SEPARATOR: char = '\u{2029}';

/// A failed page whose alert no frame has drawn yet.
#[derive(Debug, Clone)]
pub(crate) struct UnseenFailure {
    pub(crate) page_key: PageKey,
    pub(crate) page_name: String,
    pub(crate) error: String,
}

/// An alert other than a failed save.
#[derive(Debug)]
struct Notice {
    level: StatusAlertLevel,
    message: String,
    /// The page and cause which count as announced once it has been drawn.
    conflict: Option<(PageKey, String)>,
}

/// What the status alert says and no frame has drawn yet.
#[derive(Debug, Default)]
pub(crate) struct UnseenAlert {
    notices: Vec<Notice>,
    failures: Vec<UnseenFailure>,
    /// The status alert composed of both.
    message: String,
}

/// Show `message` together with the alerts not drawn yet.
pub(crate) fn show_notice(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    level: StatusAlertLevel,
    message: String,
) {
    add_notice(executor, runtime_state, level, message, None);
}

/// Show the error of an open conflict, unless a frame has shown this page and
/// cause before. Returns whether it was shown.
pub(crate) fn show_conflict_error(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
    cause: String,
    message: String,
) -> bool {
    let announced = runtime_state.announced_conflicts.get(page_key);
    if announced.is_some_and(|causes| causes.contains(&cause)) {
        return false;
    }
    let conflict = Some((page_key.clone(), cause));
    add_notice(
        executor,
        runtime_state,
        StatusAlertLevel::Error,
        message,
        conflict,
    );
    true
}

/// End the conflict of a page: its causes count as new again, and its errors
/// which no frame has drawn yet are dropped.
pub(crate) fn end_conflict(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    page_key: &PageKey,
) {
    runtime_state.announced_conflicts.remove(page_key);
    let unseen = &mut runtime_state.unseen_alert;
    let waiting = unseen.notices.len();
    unseen
        .notices
        .retain(|notice| !matches!(&notice.conflict, Some((key, _)) if key == page_key));
    if unseen.notices.len() == waiting {
        return;
    }
    // Another alert may have replaced the composed one.
    let shown = std::mem::take(&mut unseen.message);
    if executor
        .status_alert()
        .is_none_or(|alert| alert.message != shown)
    {
        return;
    }
    executor.clear_status_alert();
    runtime_state.flash_message = None;
    show(executor, runtime_state);
}

/// End the conflicts of pages which have been saved, loaded or removed.
pub(crate) fn end_settled_conflicts(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let waiting = runtime_state.unseen_alert.notices.iter();
    let settled: Vec<PageKey> = waiting
        .filter_map(|notice| notice.conflict.as_ref().map(|(key, _)| key))
        .chain(runtime_state.announced_conflicts.keys())
        .filter(|key| {
            executor
                .document
                .get_page(key)
                .is_none_or(|page| !page.dirty)
        })
        .cloned()
        .collect();
    for page_key in settled {
        end_conflict(executor, runtime_state, &page_key);
    }
}

/// The open conflict of a renamed page goes on under its new key.
pub(crate) fn rename_conflict(
    runtime_state: &mut AppRuntimeState,
    old_key: &PageKey,
    new_key: &PageKey,
) {
    if let Some(causes) = runtime_state.announced_conflicts.remove(old_key) {
        let announced = &mut runtime_state.announced_conflicts;
        announced.insert(new_key.clone(), causes);
    }
    let notices = runtime_state.unseen_alert.notices.iter_mut();
    for (key, _) in notices.filter_map(|notice| notice.conflict.as_mut()) {
        if key == old_key {
            *key = new_key.clone();
        }
    }
}

fn add_notice(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    level: StatusAlertLevel,
    message: String,
    conflict: Option<(PageKey, String)>,
) {
    let notices = &mut runtime_state.unseen_alert.notices;
    if !notices
        .iter()
        .any(|old| old.level == level && old.message == message && old.conflict == conflict)
    {
        notices.push(Notice {
            level,
            message,
            conflict,
        });
    }
    show(executor, runtime_state);
}

/// Show the failed pages together with the alerts not drawn yet. Returns the
/// part about the failures.
pub(crate) fn show_failures(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    failures: Vec<UnseenFailure>,
) -> Option<String> {
    if failures.is_empty() {
        return None;
    }
    let unseen = &mut runtime_state.unseen_alert.failures;
    unseen.retain(|old| failures.iter().all(|new| new.page_key != old.page_key));
    unseen.extend(failures);
    // The pages of a save come in no particular order.
    unseen.sort_by(|a, b| a.page_name.cmp(&b.page_name));
    show(executor, runtime_state);
    failure_message(&runtime_state.unseen_alert.failures)
}

fn failure_message(failures: &[UnseenFailure]) -> Option<String> {
    let first = failures.first()?;
    let message = if failures.len() == 1 {
        rust_i18n::t!(
            "persistence.alert.save_failed",
            page = first.page_name.as_str(),
            error = first.error.as_str()
        )
    } else {
        rust_i18n::t!(
            "persistence.alert.save_failed_several",
            page = first.page_name.as_str(),
            error = first.error.as_str(),
            count = failures.len() - 1
        )
    };
    Some(message.to_string())
}

fn show(executor: &mut CommandExecutor, runtime_state: &mut AppRuntimeState) {
    // Saved, removed or conflicted pages are no longer failed ones.
    let records = &runtime_state.save_failures;
    runtime_state.unseen_alert.failures.retain(|failure| {
        records.contains_key(&failure.page_key)
            && executor
                .document
                .get_page(&failure.page_key)
                .is_some_and(|page| page.dirty)
    });
    let unseen = &runtime_state.unseen_alert;
    let is_error = !unseen.failures.is_empty()
        || unseen
            .notices
            .iter()
            .any(|notice| notice.level == StatusAlertLevel::Error);
    // Failures come first: only what has been seen counts as announced.
    let mut alerts: Vec<String> = failure_message(&unseen.failures).into_iter().collect();
    alerts.extend(unseen.notices.iter().map(|notice| notice.message.clone()));
    if alerts.is_empty() {
        return;
    }
    let message = alerts.join(&ALERT_SEPARATOR.to_string());

    if is_error {
        executor.set_status_error(message.clone());
    } else {
        executor.set_status_warning(message.clone());
    }
    runtime_state.unseen_alert.message = message;
    runtime_state.flash_message = Some(alerts.join("\n"));
    runtime_state.flash_pending_clear = true;
    runtime_state.alert_frame_requested = true;
}

/// Note a drawn frame and the alert box it showed. Failures in it count as
/// announced. Those replaced by another alert are announced again after their
/// next attempt, as are those whose lines the viewport cut off. A hidden alert
/// box keeps them waiting.
pub(crate) fn alert_frame_drawn(
    runtime_state: &mut AppRuntimeState,
    drawn: Option<&str>,
    first_alert_complete: bool,
) {
    runtime_state.alert_frame_requested = false;
    let Some(drawn) = drawn else {
        return;
    };
    let unseen = std::mem::take(&mut runtime_state.unseen_alert);
    if drawn != unseen.message || !first_alert_complete {
        return;
    }
    for failure in unseen.failures {
        if let Some(record) = runtime_state.save_failures.get_mut(&failure.page_key) {
            record.announced = true;
        }
    }
    for (page_key, cause) in unseen.notices.into_iter().filter_map(|n| n.conflict) {
        runtime_state
            .announced_conflicts
            .entry(page_key)
            .or_default()
            .insert(cause);
    }
}
