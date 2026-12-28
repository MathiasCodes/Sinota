use std::cell::RefCell;
use std::io::stdout;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crossterm::{execute, terminal::SetTitle};
use ratatui::prelude::Rect;

use crate::app::entry_helpers::create_executor_from_document;
use crate::app::workspace_open::{prepare_workspace_open, surface_retained_stash_recovery_report};
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::file_watcher::{FileWatcher, FileWatcherConfig};
use crate::core::format::FormatCache;
use crate::core::git::{GitWorker, discover_participating_git_roots};
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;
#[cfg(not(test))]
use crate::core::logging::switch_log_path;
use crate::core::mounts::load_workspace_mounts;
use crate::core::persistence::{
    SaveConflictKind, disconnected_folder_around, ensure_workspace_dir, is_new_page_without_text,
    save_dirty_pages,
};
use crate::core::reload::{ResolvedConflict, RetryManager};
use crate::core::syntax::SyntaxHighlighter;
use crate::core::view_mode::ViewMode;
use crate::core::workspace_state::{WorkspaceState, normalize_workspace_path, workspace_name};
use crate::render::viewport::{Viewport, ViewportConfig};
use crate::render::wrap::WrapCache;
use crate::ui::autocomplete::PageLinkAutocompleteUiState;
use crate::ui::command_list::CommandListState;
use crate::ui::quick_open::QuickOpenState;
use crate::ui::renderer::SyntaxHighlightCache;
use crate::ui::stream_cache::StreamBlockCache;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

use super::conflict_resolution::{register_save_conflict, write_copy_or_block};
use super::recovery_store::{
    clear_recovery, may_be_stored, store_before_saving_all, take_over_fallbacks,
};
use super::save_failure::{SaveBoundary, report_save_failures};
use super::save_pipeline::{SavePipeline, flush_autosave_pipeline};
use super::state::{AppRuntimeState, PaneRenderState};

pub(crate) struct WorkspaceUiState<'a> {
    pub(crate) quick_open: &'a mut QuickOpenState,
    pub(crate) command_list: &'a mut CommandListState,
    pub(crate) workspace_switcher: &'a mut WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: &'a mut crate::ui::page_lifecycle_dialog::RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a mut crate::ui::page_lifecycle_dialog::DeletePageDialogState,
    pub(crate) move_page_dialog:
        &'a mut crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState,
    pub(crate) autocomplete_ui: &'a mut PageLinkAutocompleteUiState,
}

#[allow(clippy::too_many_arguments)] // UI state already bundled; remaining params are distinct concerns
pub(crate) fn process_pending_workspace_switch(
    pending_workspace_switch: &mut Option<PathBuf>,
    config: &AppConfig,
    workspace_state: &mut WorkspaceState,
    workspace_state_path: &Path,
    workspace_dir: &mut PathBuf,
    git_worker: &mut Option<GitWorker>,
    current_wrap_width: usize,
    link_index: &mut Rc<RefCell<LinkIndex>>,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    ui_state: WorkspaceUiState<'_>,
) {
    let Some(target_path) = pending_workspace_switch.take() else {
        return;
    };

    // A refused target aborts before anything is saved or written, in the
    // current workspace as well as in the target (spec 97 section 5.4).
    let normalized_target = normalize_workspace_path(&target_path);
    // Nothing may be created on a disconnected drive (spec 96 section 4.2).
    let refusal = disconnected_folder_around(
        &executor.document,
        workspace_dir,
        &config.persistence,
        &normalized_target,
    )
    .map(|folder| {
        rust_i18n::t!(
            "dialogs.workspace_switcher.target_disconnected",
            folder = folder.display().to_string()
        )
        .to_string()
    })
    .or_else(|| {
        crate::core::workspace_format::check_marker(&normalized_target)
            .map(|refusal| refusal.message())
    });
    if let Some(message) = refusal {
        runtime_state.flash_message = Some(message.clone());
        ui_state.workspace_switcher.set_error(message);
        return;
    }

    flush_autosave_pipeline(config, executor, runtime_state, None);

    let mut resolved_conflicts = Vec::new();
    let has_unsaved = executor.document.dirty_page_count() > 0;
    if has_unsaved {
        let warnings = store_before_saving_all(config, workspace_dir, executor, runtime_state);
        match save_dirty_pages(&mut executor.document, workspace_dir, config) {
            Err(e) => {
                runtime_state.flash_message =
                    Some(format!("Workspace switch failed to save: {}", e));
                ui_state
                    .workspace_switcher
                    .set_error(format!("Workspace switch failed to save: {}", e));
                return;
            }
            Ok(mut report) => {
                report.extend_warnings(warnings);
                // Keep both versions of pages that changed on disk before the
                // document is replaced (spec/96-file-reload.md section 4.3).
                // Only the copies are written here, because the switch can
                // still be aborted: the background tick then resolves the
                // registered conflicts completely and reuses the copies.
                for conflict in &report.conflicts {
                    register_save_conflict(runtime_state, &conflict.page_key, conflict.kind);
                }
                if let Some(message) = report_save_failures(
                    executor,
                    runtime_state,
                    &report.failed,
                    SaveBoundary::WorkspaceSwitch,
                ) {
                    ui_state.workspace_switcher.set_error(message);
                    // The next tick drops the saved pages from the artifact.
                    runtime_state.recovery.last_snapshot = None;
                    return;
                }
                if report
                    .conflicts
                    .iter()
                    .any(|conflict| conflict.kind == SaveConflictKind::Unreadable)
                {
                    let message = "Workspace switch failed to save: page file state cannot be read"
                        .to_string();
                    runtime_state.flash_message = Some(message.clone());
                    ui_state.workspace_switcher.set_error(message);
                    return;
                }
                for conflict in &report.conflicts {
                    // A new page without text has nothing to keep. An aborted
                    // switch leaves its registered conflict to the next tick.
                    if is_new_page_without_text(&executor.document, &conflict.page_key) {
                        continue;
                    }
                    let page_name = executor
                        .document
                        .get_page(&conflict.page_key)
                        .map(|page| page.display_name.clone())
                        .unwrap_or_else(|| conflict.page_key.as_str().to_string());
                    // The user asked for the switch, so a failure is shown
                    // even if it has been before.
                    runtime_state.announced_conflicts.remove(&conflict.page_key);
                    let Some(copy) = write_copy_or_block(
                        config,
                        workspace_dir,
                        executor,
                        runtime_state,
                        link_index,
                        &conflict.page_key,
                    ) else {
                        // The flash message names the page and the cause.
                        if let Some(message) = runtime_state.flash_message.clone() {
                            ui_state.workspace_switcher.set_error(message);
                        }
                        return;
                    };
                    resolved_conflicts.push(ResolvedConflict {
                        page_key: conflict.page_key.clone(),
                        page_name,
                        kind: conflict.kind,
                        copy,
                        // The document is discarded by the switch.
                        reload_pending: false,
                    });
                }
                if !report.warnings.is_empty() {
                    executor.set_status_warning(
                        rust_i18n::t!("persistence.alert.frontmatter_children_repaired")
                            .to_string(),
                    );
                }
            }
        }
    }
    if has_unsaved || may_be_stored(&runtime_state.recovery) {
        clear_recovery(
            config,
            workspace_dir,
            &executor.document,
            &mut runtime_state.recovery,
        );
    }

    let new_workspace_dir = match ensure_workspace_dir(&normalized_target, config) {
        Ok(dir) => dir,
        Err(e) => {
            runtime_state.flash_message = Some(format!("Workspace switch failed: {}", e));
            ui_state
                .workspace_switcher
                .set_error(format!("Workspace switch failed: {}", e));
            return;
        }
    };

    let target_preparation = match prepare_workspace_open(&new_workspace_dir, config) {
        Ok(preparation) => preparation,
        Err(error) => {
            let message = format!("Workspace switch failed: {error}");
            runtime_state.flash_message = Some(message.clone());
            ui_state.workspace_switcher.set_error(message);
            return;
        }
    };
    let crate::app::workspace_open::WorkspaceOpenPreparation {
        document: new_document,
        git_startup_state,
        retained_stash_recovery_report,
        recovered_conflicts,
        recovery_fallbacks,
    } = target_preparation;
    resolved_conflicts.extend(recovered_conflicts);

    let new_link_index = Rc::new(RefCell::new(LinkIndex::new()));

    let mut new_executor = create_executor_from_document(
        new_document,
        Rc::clone(&new_link_index),
        config.editor.coalesce_window_ms,
    );
    new_executor.set_backlinks_sort_order(config.visual.backlinks.sort_order);
    new_executor.set_max_loaded_days(config.editor.max_loaded_days);
    new_executor.set_auto_indent_after_heading_enter(config.editor.auto_indent_after_heading_enter);
    new_executor.set_task_status_auto_fold(config.editor.task_status_auto_fold);
    new_executor.set_smart_quotes(config.editor.smart_quotes);
    new_executor.set_persistence_context(new_workspace_dir.clone(), config.persistence.clone());
    new_executor.set_tasks_config(config.tasks.clone());
    new_executor.set_link_schemes(config.visual.link_schemes.clone());
    new_executor.set_callouts_config(
        config.visual.callouts.clone(),
        &config.visual.standard_bullet,
    );
    new_executor.set_list_bullets(
        &config.visual.standard_bullet,
        &config.visual.collapsed_bullet,
    );

    crate::app::bootstrap::initialize_startup_mode(&mut new_executor, &new_workspace_dir, config);
    if let Some(conflict_state) = &git_startup_state.conflict_state {
        let i18n_key = format!("git.alert.{}", conflict_state.i18n_key_suffix());
        new_executor.set_status_error(rust_i18n::t!(&i18n_key).to_string());
    }
    surface_retained_stash_recovery_report(
        &mut new_executor,
        retained_stash_recovery_report.as_ref(),
    );

    let new_format_cache = FormatCache::new();
    let mut new_highlight_cache = SyntaxHighlightCache::new();
    let mut new_wrap_cache = WrapCache::new();
    let new_stream_cache = StreamBlockCache::new();
    let mut new_viewport = Viewport::new(ViewportConfig::default());

    let first_block = match &new_executor.view_mode {
        ViewMode::SinglePage(page_key) => new_executor.document.get_page(page_key).and_then(|p| {
            new_executor
                .document
                .displayed_root_blocks(p)
                .first()
                .copied()
        }),
        ViewMode::JournalStream { anchor_date, .. } => {
            let page_name = format!("{}", anchor_date.format("%Y-%m-%d"));
            new_executor
                .document
                .get_page_by_name(&page_name)
                .and_then(|p| {
                    new_executor
                        .document
                        .displayed_root_blocks(p)
                        .first()
                        .copied()
                })
        }
        ViewMode::TasksOverview { .. }
        | ViewMode::NamespaceTarget { .. }
        | ViewMode::TagTarget { .. }
        | ViewMode::PropertyKeyTarget { .. }
        | ViewMode::PropertyValueTarget { .. } => None,
        ViewMode::BlockExcerpt { root_block_id, .. } => Some(*root_block_id),
    };
    if let Some(block) = first_block {
        new_viewport.set_focus(block);
    }
    let new_last_focus = new_viewport.focused_block();

    new_executor.set_wrap_width(current_wrap_width);
    let resize_inv = new_executor.handle_resize();
    new_wrap_cache.apply_invalidations(&resize_inv.invalidations);
    new_highlight_cache.apply_invalidations(&resize_inv.invalidations);

    runtime_state.flash_message = None;
    runtime_state.flash_pending_clear = false;
    let new_file_watcher = if config.reload.enabled {
        let mounts = load_workspace_mounts(&new_workspace_dir).unwrap_or_default();
        match FileWatcher::new(FileWatcherConfig {
            workspace_dir: &new_workspace_dir,
            mounts: &mounts,
            persistence: &config.persistence,
            config_path: Some(&crate::core::config::get_global_config_path()),
            debounce_ms: config.reload.debounce_ms,
        }) {
            Ok(watcher) => Some(watcher),
            Err(err) => {
                runtime_state.flash_message = Some(format!("File watching unavailable: {}", err));
                None
            }
        }
    } else {
        None
    };

    if let Some(watcher) = runtime_state.file_watcher.take() {
        watcher.shutdown();
    }

    *workspace_dir = new_workspace_dir;
    runtime_state.workspace_ready = true;
    runtime_state.pending_file_events.clear();
    *link_index = new_link_index;
    *executor = new_executor;
    runtime_state.format_cache = new_format_cache;
    runtime_state.highlight_cache = new_highlight_cache;
    runtime_state.wrap_cache = new_wrap_cache;
    runtime_state.stream_cache = new_stream_cache;
    runtime_state.viewport = new_viewport;
    runtime_state.last_focus = new_last_focus;
    runtime_state.last_page_rows = std::rc::Rc::from(Vec::new());
    runtime_state.tasks_overview_visual_rows_cache = None;
    runtime_state.tasks_overview_visual_rows_variants.clear();
    runtime_state.last_stream_rows = std::rc::Rc::from(Vec::new());
    runtime_state.last_viewport_area = Rect::default();
    runtime_state.source_reveal_block = None;
    runtime_state.source_reveal_applied = false;
    runtime_state.prepared_rows_key = None;
    runtime_state.page_search.close();
    runtime_state.primary_pane_render = PaneRenderState::default();
    runtime_state.reference_pane_render = PaneRenderState::default();
    runtime_state.reference_pane_visible = false;
    runtime_state.scroll_delta = None;
    runtime_state.scroll_boundary_hint = None;
    runtime_state.pending_stream_scroll_anchor = None;
    runtime_state.wheel_scroll_suppressed_target = None;
    runtime_state.statusbar_time_refresh_deadline = None;
    runtime_state.pending_local_saves.clear();
    runtime_state.pending_delete_checks.clear();
    runtime_state.duplicate_paths.clear();
    runtime_state.rejected_files.clear();
    runtime_state.skipped_events = Default::default();
    runtime_state.conflict_blocked_pages.clear();
    runtime_state.conflict_copy_records.clear();
    runtime_state.copy_retry_at.clear();
    runtime_state.announced_conflicts.clear();
    runtime_state.save_failures.clear();
    runtime_state.unseen_alert = Default::default();
    runtime_state.unsynced_autosave = false;
    runtime_state.parked_events.clear();
    runtime_state.rejected_takeovers.clear();
    runtime_state.info_overlays = Default::default();
    runtime_state.table_editor = None;
    runtime_state.file_watcher = new_file_watcher;
    runtime_state.retry_manager = RetryManager::new();
    runtime_state.save_pipeline = SavePipeline::new();
    runtime_state.inline_image_dimension_cache.clear();
    runtime_state.resolved_path_cache.clear();
    runtime_state.last_scroll_at = None;
    runtime_state.inline_image_followup_render_pending = false;
    runtime_state.base_visual_config = config.visual.clone();
    runtime_state.active_theme_path = crate::core::config::get_theme_config_path(config);
    runtime_state.syntax_highlighter =
        SyntaxHighlighter::new(config.visual.code_block.syntax_theme.clone());
    runtime_state.last_git_status = None;
    runtime_state.last_git_running = false;
    runtime_state.pending_autosave_git_sync = false;

    ui_state.quick_open.close();
    ui_state.quick_open.clear_input();
    ui_state.quick_open.results.clear();
    ui_state.quick_open.selected = 0;
    ui_state
        .quick_open
        .restore_workspace_ui_state(workspace_dir);
    ui_state.command_list.close();
    ui_state.workspace_switcher.clear_error();
    ui_state.workspace_switcher.close();
    ui_state.rename_page_dialog.close();
    ui_state.delete_page_dialog.close();
    ui_state.move_page_dialog.close();
    *ui_state.autocomplete_ui = PageLinkAutocompleteUiState::new();
    runtime_state.last_change_time = None;
    // Shown on the new executor: the old one was replaced above.
    crate::app::runtime::conflict_resolution::show_resolved_conflicts(
        config,
        workspace_dir,
        executor,
        runtime_state,
        resolved_conflicts,
    );
    take_over_fallbacks(executor, runtime_state, recovery_fallbacks);

    workspace_state.record_opened(workspace_dir);
    if let Err(e) = workspace_state.save_to_path(workspace_state_path) {
        runtime_state.flash_message =
            Some(format!("Warning: Could not save workspace state: {}", e));
    }

    let title = format!("{} - Sinota", workspace_name(workspace_dir));
    let _ = execute!(stdout(), SetTitle(title));

    #[cfg(not(test))]
    {
        let log_dir = workspace_dir.join(".sinota").join("log");
        if let Err(e) = std::fs::create_dir_all(&log_dir) {
            runtime_state.flash_message =
                Some(format!("Warning: Could not create log directory: {}", e));
        }
        switch_log_path(log_dir.join("sinota.log"));
    }

    if let Some(worker) = git_worker.take() {
        worker.shutdown();
    }
    *git_worker =
        if config.git.enabled && !discover_participating_git_roots(workspace_dir).is_empty() {
            match GitWorker::new(workspace_dir.clone(), config.git.poll_interval_seconds) {
                Ok(worker) => {
                    if git_startup_state.pull_failed {
                        worker.set_offline_mode(true);
                    }
                    for operation_error in git_startup_state.operation_errors {
                        worker.send_operation_error(operation_error);
                    }
                    worker.trigger_check();
                    Some(worker)
                }
                Err(error) => {
                    crate::log_event!(
                        LogLevel::Warn,
                        "GIT_WORKER_INIT",
                        "error" => error
                    );
                    None
                }
            }
        } else {
            None
        };
    runtime_state.last_git_running = git_worker
        .as_ref()
        .map(|worker| worker.is_running())
        .unwrap_or(false);
}

#[cfg(test)]
#[path = "workspace_switch/tests/mod.rs"]
mod tests;
