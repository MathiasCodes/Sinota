//! What has to happen before a changed or new file can be loaded which took
//! block IDs or aliases from other loaded pages outside Sinota
//! (`spec/96-file-reload.md` §3.3).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;
use crate::core::persistence::is_new_page_without_text;
use crate::core::reload::{ConflictCopy, StaleOwners, find_stale_owners};

use super::conflict_report::block_if_unloadable;
use super::conflict_resolution::{park_event, queue_deletion_check, write_copy_or_block};
use super::state::AppRuntimeState;

/// A conflict copy of a page which is about to be replaced.
pub(crate) struct MemberCopy {
    pub(crate) key: PageKey,
    pub(crate) page_name: String,
    pub(crate) copy: ConflictCopy,
}

/// The pages to reload with an incoming file.
#[derive(Default)]
pub(crate) struct Takeover {
    pub(crate) members: Vec<PageKey>,
    /// Copies of the dirty ones among `members`.
    pub(crate) copies: Vec<MemberCopy>,
}

pub(crate) struct TakeoverContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) workspace_dir: &'a Path,
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
    pub(crate) link_index: &'a Rc<RefCell<LinkIndex>>,
}

/// Find the pages which have to be replaced with the file `path` of
/// `page_key`, and save the unsaved text of the dirty ones. The copy of the
/// incoming page itself is left to the caller, which writes it afterwards.
///
/// `None` means the event has to wait; it has then been queued or set aside.
/// Nothing is written before all reasons to wait are ruled out.
pub(crate) fn prepare_takeover(
    context: TakeoverContext<'_>,
    page_key: &PageKey,
    path: &Path,
) -> Option<Takeover> {
    let TakeoverContext {
        config,
        workspace_dir,
        executor,
        runtime_state,
        link_index,
    } = context;
    let owners = find_stale_owners(&executor.document, page_key, path, workspace_dir, config);
    if must_wait(runtime_state, &owners, page_key, path) {
        return None;
    }

    // No copy is written while the files cannot be loaded.
    let group: Vec<PageKey> = std::iter::once(page_key)
        .chain(&owners.present)
        .filter(|key| executor.document.get_page(key).is_some())
        .cloned()
        .collect();
    let unsaved: Vec<PageKey> = group
        .iter()
        .filter(|key| {
            executor
                .document
                .get_page(key)
                .is_some_and(|page| page.dirty)
                && !is_new_page_without_text(&executor.document, key)
        })
        .cloned()
        .collect();
    if !unsaved.is_empty()
        && block_if_unloadable(
            config,
            workspace_dir,
            executor,
            runtime_state,
            page_key,
            &group,
            &unsaved,
        )
    {
        // A blocked incoming page is retried as such.
        if !unsaved.contains(page_key) {
            park_event(runtime_state, page_key, path);
        }
        return None;
    }
    if owners.present.is_empty() && owners.gone.is_empty() {
        return Some(Takeover::default());
    }

    // A page whose copy failed last is tried first, so that no further copies
    // are written while it keeps failing. The incoming page comes last, unless
    // it is that page.
    let failed = |key: &PageKey| runtime_state.copy_retry_at.contains_key(key);
    let mut order: Vec<PageKey> = owners.present.clone();
    order.sort_by_key(|key| !failed(key));
    if failed(page_key) && executor.document.get_page(page_key).is_some() {
        order.insert(0, page_key.clone());
    }

    // Every unsaved text is in a copy before any page is replaced.
    let mut takeover = Takeover::default();
    for key in &order {
        let Some(page) = executor.document.get_page(key) else {
            continue;
        };
        if !page.dirty || is_new_page_without_text(&executor.document, key) {
            continue;
        }
        let page_name = page.display_name.clone();
        let Some(copy) = write_copy_or_block(
            config,
            workspace_dir,
            executor,
            runtime_state,
            link_index,
            key,
        ) else {
            // A failed incoming page is retried as a blocked page.
            if key != page_key {
                park_event(runtime_state, page_key, path);
            }
            return None;
        };
        // The caller announces the copy of the incoming page.
        if key != page_key {
            takeover.copies.push(MemberCopy {
                key: key.clone(),
                page_name,
                copy,
            });
        }
    }

    takeover.members = owners.present;
    Some(takeover)
}

/// Whether a stale owner cannot be replaced yet. Queues or sets aside the
/// event in that case.
fn must_wait(
    runtime_state: &mut AppRuntimeState,
    owners: &StaleOwners,
    page_key: &PageKey,
    path: &Path,
) -> bool {
    let others = || owners.present.iter().chain(&owners.gone);
    let now = Instant::now();
    let reason = if others().any(|key| runtime_state.pending_local_saves.contains_key(key)) {
        "owner_save_pending"
    } else if others().any(|key| {
        runtime_state
            .copy_retry_at
            .get(key)
            .is_some_and(|retry_at| *retry_at > now)
    }) {
        park_event(runtime_state, page_key, path);
        return true;
    } else if !owners.gone.is_empty() {
        for key in &owners.gone {
            queue_deletion_check(runtime_state, key);
        }
        "owner_deletion_pending"
    } else {
        return false;
    };

    let event = FileEvent::Modified(page_key.as_str().to_string(), path.to_path_buf());
    if !runtime_state.pending_file_events.contains(&event) {
        runtime_state.pending_file_events.push_back(event);
    }
    crate::log_event!(
        LogLevel::Debug,
        "EXTERNAL_EVENT_DEFERRED",
        "event" => "modify",
        "page" => page_key.as_str(),
        "reason" => reason
    );
    true
}
