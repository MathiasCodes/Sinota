//! Alerts of saves and save conflicts. They can arise while the user is idle
//! and several in one go, so each one asks for a frame and stays part of the
//! status alert until a frame has drawn it. This also holds if another part of
//! Sinota replaces the status alert.

use crate::core::commands::{CommandExecutor, StatusAlert, StatusAlertLevel};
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

/// What the status alert says and no frame has drawn yet. Its parts are the
/// replacing alert, the failures as one and each notice, in this order.
#[derive(Debug, Default)]
pub(crate) struct UnseenAlert {
    /// An alert which replaced the composed one while others were waiting.
    other: Option<StatusAlert>,
    failures: Vec<UnseenFailure>,
    notices: Vec<Notice>,
    /// The status alert composed of them.
    message: String,
    /// The flash message which goes with it.
    flash: String,
    /// The number of leading parts which a frame has drawn completely.
    shown: usize,
    /// The last frame had no room for all parts.
    cut_off: bool,
}

impl UnseenAlert {
    /// The parts before the first notice.
    fn leading_parts(&self) -> usize {
        usize::from(self.other.is_some()) + usize::from(!self.failures.is_empty())
    }

    fn parts(&self) -> usize {
        self.leading_parts() + self.notices.len()
    }

    /// Forget the parts which have been seen. The status alert has to be
    /// composed again afterwards.
    fn drop_seen(&mut self) {
        let mut seen = std::mem::take(&mut self.shown);
        if seen > 0 && self.other.take().is_some() {
            seen -= 1;
        }
        if seen > 0 && !self.failures.is_empty() {
            self.failures.clear();
            seen -= 1;
        }
        self.notices.drain(..seen.min(self.notices.len()));
    }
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

/// Let the next notice join the status alert which another part of Sinota has
/// set. Only for the opening of a workspace: no frame has drawn that alert yet,
/// whereas later one which the user has seen would come back.
pub(crate) fn keep_opening_alert(executor: &CommandExecutor, runtime_state: &mut AppRuntimeState) {
    let unseen = &mut runtime_state.unseen_alert;
    let Some(alert) = executor.status_alert() else {
        return;
    };
    if alert.message == unseen.message {
        return;
    }
    unseen.drop_seen();
    unseen.message = alert.message.clone();
    unseen.other = Some(alert.clone());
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
    let of_page = |notice: &Notice| matches!(&notice.conflict, Some((key, _)) if key == page_key);
    let unseen = &runtime_state.unseen_alert;
    let seen_notices = unseen.shown.saturating_sub(unseen.leading_parts());
    if !unseen.notices.iter().skip(seen_notices).any(of_page) {
        return;
    }
    take_replacement(executor, runtime_state);
    let unseen = &mut runtime_state.unseen_alert;
    unseen.drop_seen();
    unseen.notices.retain(|notice| !of_page(notice));
    if executor.status_alert().is_none() {
        return;
    }
    executor.clear_status_alert();
    if runtime_state.flash_message.as_ref() == Some(&unseen.flash) {
        runtime_state.flash_message = None;
    }
    compose(executor, runtime_state, false);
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
    take_replacement(executor, runtime_state);
    runtime_state.unseen_alert.drop_seen();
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
    compose(executor, runtime_state, true);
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
    take_replacement(executor, runtime_state);
    runtime_state.unseen_alert.drop_seen();
    let unseen = &mut runtime_state.unseen_alert.failures;
    unseen.retain(|old| failures.iter().all(|new| new.page_key != old.page_key));
    unseen.extend(failures);
    // The pages of a save come in no particular order.
    unseen.sort_by(|a, b| a.page_name.cmp(&b.page_name));
    compose(executor, runtime_state, true);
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

/// Keep an alert which has replaced the composed one while parts of that are
/// waiting. Returns whether there was one; the status alert has then to be
/// composed again.
fn take_replacement(executor: &CommandExecutor, runtime_state: &mut AppRuntimeState) -> bool {
    let unseen = &mut runtime_state.unseen_alert;
    if unseen.shown >= unseen.parts() {
        return false;
    }
    let Some(alert) = executor.status_alert() else {
        return false;
    };
    if alert.message == unseen.message {
        return false;
    }
    unseen.drop_seen();
    unseen.other = Some(alert.clone());
    true
}

/// Show an alert which has replaced a waiting one together with it. Called
/// before a frame is drawn.
pub(crate) fn join_replacing_alert(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    if take_replacement(executor, runtime_state) {
        compose(executor, runtime_state, false);
    }
}

/// The user has dismissed the alert box. Alerts for which it had no room stay.
pub(crate) fn alerts_dismissed(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let unseen = &mut runtime_state.unseen_alert;
    if !unseen.cut_off {
        *unseen = Default::default();
        return;
    }
    // The first one has been dismissed even if it did not fit.
    unseen.shown = unseen.shown.max(1);
    unseen.drop_seen();
    compose(executor, runtime_state, false);
}

/// Set the status alert to all parts. Its flash message replaces one of another
/// part of Sinota only for a new alert.
fn compose(executor: &mut CommandExecutor, runtime_state: &mut AppRuntimeState, new_alert: bool) {
    // Saved, removed or conflicted pages are no longer failed ones.
    let records = &runtime_state.save_failures;
    runtime_state.unseen_alert.failures.retain(|failure| {
        records.contains_key(&failure.page_key)
            && executor
                .document
                .get_page(&failure.page_key)
                .is_some_and(|page| page.dirty)
    });
    let unseen = &mut runtime_state.unseen_alert;
    unseen.cut_off = false;
    let is_error = !unseen.failures.is_empty()
        || unseen
            .other
            .iter()
            .map(|alert| alert.level)
            .chain(unseen.notices.iter().map(|notice| notice.level))
            .any(|level| level == StatusAlertLevel::Error);
    // The replacing alert comes first: nothing shows it again. Then the
    // failures: only what has been seen counts as announced.
    let mut alerts: Vec<String> = Vec::new();
    alerts.extend(unseen.other.iter().map(|alert| alert.message.clone()));
    alerts.extend(failure_message(&unseen.failures));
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
    unseen.message = message;
    let flash = alerts.join("\n");
    let old_flash = std::mem::replace(&mut unseen.flash, flash.clone());
    if new_alert
        || runtime_state
            .flash_message
            .as_ref()
            .is_none_or(|current| *current == old_flash)
    {
        runtime_state.flash_message = Some(flash);
        runtime_state.flash_pending_clear = true;
    }
    runtime_state.alert_frame_requested = true;
}

/// Note a drawn frame, the alert box it showed and how many of its alerts it
/// showed completely. Failures among those count as announced; the others are
/// announced again after their next attempt. A hidden alert box and one without
/// room for all alerts keep them waiting.
pub(crate) fn alert_frame_drawn(
    runtime_state: &mut AppRuntimeState,
    drawn: Option<&str>,
    complete_alerts: usize,
) {
    runtime_state.alert_frame_requested = false;
    let unseen = &mut runtime_state.unseen_alert;
    let Some(drawn) = drawn else {
        unseen.cut_off = false;
        return;
    };
    if drawn != unseen.message {
        return;
    }
    let complete = complete_alerts.min(unseen.parts());
    if complete > usize::from(unseen.other.is_some()) {
        for failure in &unseen.failures {
            if let Some(record) = runtime_state.save_failures.get_mut(&failure.page_key) {
                record.announced = true;
            }
        }
    }
    let notices = complete.saturating_sub(unseen.leading_parts());
    let conflicts = unseen.notices.iter().take(notices);
    for (page_key, cause) in conflicts.filter_map(|notice| notice.conflict.as_ref()) {
        runtime_state
            .announced_conflicts
            .entry(page_key.clone())
            .or_default()
            .insert(cause.clone());
    }
    if complete == unseen.parts() {
        *unseen = Default::default();
    } else {
        unseen.shown = unseen.shown.max(complete);
        unseen.cut_off = true;
    }
}
