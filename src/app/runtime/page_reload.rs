//! Replacing loaded pages with their changed files and bringing the runtime
//! state up to date (`spec/96-file-reload.md` §3).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::git::GitWorker;
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;
use crate::core::persistence::SaveConflictKind;
use crate::core::reload::{ReloadError, ReloadReport, reload_pages};
use crate::core::view_mode::{TasksOverviewProjectionRow, ViewMode};

use super::conflict_resolution::announce_conflict_resolved;
use super::page_excerpt::ExcerptCursor;
use super::page_takeover::MemberCopy;
use super::state::AppRuntimeState;

pub(crate) struct PageReloadContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) workspace_dir: &'a Path,
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
    pub(crate) link_index: &'a Rc<RefCell<LinkIndex>>,
    pub(crate) git_worker: Option<&'a GitWorker>,
}

fn cursor_block(mode: &EditorMode) -> Option<BlockId> {
    match mode {
        EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
        EditorMode::Select { selected_block, .. } => *selected_block,
        EditorMode::Visual { anchor, .. } => Some(anchor.block_id),
    }
}

fn page_of(document: &Document, block_id: BlockId) -> Option<PageKey> {
    document
        .find_page_of_block(&block_id)
        .map(|page| page.key.clone())
}

fn cockpit_ids(executor: &CommandExecutor) -> Vec<BlockId> {
    executor
        .collect_tasks_overview_projection()
        .iter()
        .filter_map(TasksOverviewProjectionRow::source_block_id)
        .collect()
}

/// Reload the pages `page_keys` together. `copies` are the conflict copies
/// written for them, announced once their pages are replaced.
///
/// The cursor of an excerpt on these pages is returned for `settle_excerpts`.
/// On an error no page has changed.
pub(crate) fn reload_loaded_pages(
    context: PageReloadContext<'_>,
    page_keys: &[PageKey],
    copies: &[MemberCopy],
) -> Result<Option<ExcerptCursor>, ReloadError> {
    let PageReloadContext {
        config,
        workspace_dir,
        executor,
        runtime_state,
        link_index,
        git_worker,
    } = context;

    let cursor = cursor_block(&executor.editor_mode());
    let cursor_page = cursor
        .and_then(|id| page_of(&executor.document, id))
        .filter(|key| page_keys.contains(key));
    let was_edit_mode = matches!(executor.editor_mode(), EditorMode::Edit { .. });
    let was_visual_mode = matches!(executor.editor_mode(), EditorMode::Visual { .. });
    let mut excerpt = match &executor.view_mode {
        ViewMode::BlockExcerpt { root_block_id, .. }
            if page_of(&executor.document, *root_block_id)
                .is_some_and(|key| page_keys.contains(&key)) =>
        {
            Some(ExcerptCursor {
                root: *root_block_id,
                block: cursor,
                mapped: None,
                was_edit: was_edit_mode,
                was_visual: was_visual_mode,
            })
        }
        _ => None,
    };
    let cockpit_selection_before = executor
        .view_mode
        .is_tasks_overview()
        .then(|| (executor.selected_block(), cockpit_ids(executor)));

    let reports = reload_pages(
        &mut executor.document,
        page_keys,
        workspace_dir,
        cursor.filter(|_| cursor_page.is_some()),
        config,
    )?;

    for report in &reports {
        runtime_state.retry_manager.clear(&report.page_key);
        runtime_state.duplicate_paths.remove(&report.page_key);
        executor.clear_history_for_page(&report.page_key);
    }
    match reports.as_slice() {
        [report] => link_index.borrow_mut().rebuild_for_page_with_schemes(
            &report.page_key,
            &executor.document,
            Some(&report.old_block_ids),
            executor.link_schemes(),
        ),
        // Blocks which changed their page would be dropped page by page.
        _ => link_index
            .borrow_mut()
            .rebuild_from_document_with_schemes(&executor.document, executor.link_schemes()),
    }
    executor.page_stats_dirty = true;

    if let Some((previous_selected, previous_ids)) = cockpit_selection_before {
        let next_ids = cockpit_ids(executor);
        let remapped = previous_selected
            .filter(|selected| next_ids.contains(selected))
            .or_else(|| {
                let previous_index = previous_ids
                    .iter()
                    .position(|id| Some(*id) == previous_selected)?;
                next_ids
                    .get(previous_index.min(next_ids.len().saturating_sub(1)))
                    .copied()
            })
            .or_else(|| next_ids.first().copied());
        executor.set_editor_mode(EditorMode::Select {
            selected_block: remapped,
            multi_block_selection: None,
            table_row_selection: None,
        });
        executor.ensure_visible_selection();
    } else if let Some(shown) = &mut excerpt {
        // Its page may still be loaded after these ones.
        shown.mapped = mapping_of(&reports, cursor_page.as_ref());
    } else if let Some(page_key) = cursor_page
        && (!was_visual_mode
            || cursor.and_then(|id| page_of(&executor.document, id)) != Some(page_key.clone()))
    {
        restore_cursor(executor, &reports, &page_key, was_edit_mode);
    }

    for report in &reports {
        executor.document.mark_page_clean(&report.page_key);
        runtime_state
            .conflict_blocked_pages
            .remove(&report.page_key);
        runtime_state.stream_cache.invalidate_page(&report.page_key);
    }
    executor.reconcile_panes_after_external_document_change();
    runtime_state.invalidate_pane_viewports_after_document_mutation();
    runtime_state.refresh_pane_searches_after_document_mutation(executor);
    runtime_state.wrap_cache.clear();
    runtime_state.format_cache.clear();
    if let Some(worker) = git_worker {
        worker.trigger_check();
    }
    for report in &reports {
        crate::log_event!(
            LogLevel::Info,
            "EXTERNAL_EVENT_APPLIED",
            "event" => "modify",
            "page" => report.page_key.as_str(),
            "outcome" => "reloaded",
            "blocks_added" => report.blocks_added,
            "blocks_removed" => report.blocks_removed,
            "blocks_modified" => report.blocks_modified
        );
    }
    for member in copies {
        announce_conflict_resolved(
            executor,
            runtime_state,
            &member.key,
            &member.page_name,
            SaveConflictKind::Modified,
            &member.copy,
        );
    }
    Ok(excerpt)
}

/// The block which matches the cursor's one on the page `page_key`.
fn mapping_of(reports: &[ReloadReport], page_key: Option<&PageKey>) -> Option<BlockId> {
    reports
        .iter()
        .find(|report| Some(&report.page_key) == page_key)
        .and_then(|report| report.cursor_mapping)
}

/// Put the cursor, which was on `page_key`, on the matching block of that page.
fn restore_cursor(
    executor: &mut CommandExecutor,
    reports: &[ReloadReport],
    page_key: &PageKey,
    was_edit_mode: bool,
) {
    let target = mapping_of(reports, Some(page_key)).or_else(|| {
        executor.document.get_page(page_key).and_then(|page| {
            executor
                .document
                .displayed_root_blocks(page)
                .first()
                .copied()
        })
    });
    let Some(block_id) = target else {
        return;
    };
    executor.set_editor_mode(if was_edit_mode {
        EditorMode::Edit {
            cursor: Cursor::new(block_id, 0),
            char_selection: None,
        }
    } else {
        EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        }
    });
    executor.leave_hidden_frontmatter();
    executor.ensure_visible_selection();
}
