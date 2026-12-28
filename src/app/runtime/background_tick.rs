use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::{
    AppConfig, ThemeConfig, ThemeFileSettingStatus, ThemeLoadStatus, get_global_config_path,
    load_theme_file_setting_from_config_path, resolve_theme_config_path,
};
use crate::core::document::{PageKey, PageOrigin};
use crate::core::file_watcher::{FileEvent, page_key_of_file, same_watch_path_identity};
use crate::core::git::{GitOperation, GitStatus, GitWorker};
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    PagePlaces, SaveConflictKind, adopt_written_file, detect_page_conflict, differs_in_case_only,
    disconnected_folder, disconnected_folder_around, display_name_from_filename,
    file_signature_from_path, is_externally_modified, is_new_page_without_text,
    page_file_path_for_page, read_external_modification,
};
use crate::core::reload::{ConflictCopy, ReloadError, handle_deleted_page, import_new_page};
use crate::core::syntax::SyntaxHighlighter;
use crate::ui::status_bar::GitStatusDisplay;

use super::conflict_report::report_reload_failed_after_copy;
use super::conflict_resolution::{
    announce_conflict_resolved, block_for_retry, block_unreadable, park_event,
    queue_deletion_check, queue_due_conflict_resolutions, write_copy_or_block,
};
use super::page_excerpt::settle_excerpts;
use super::page_reload::{PageReloadContext, reload_loaded_pages};
use super::page_relocation::{
    PageLocation, location_at, other_file_of_page, page_places, takeover_location,
};
use super::page_takeover::{MemberCopy, TakeoverContext, prepare_takeover};
use super::returned_ids::return_released_block_ids;
use super::save_alert::end_conflict;
use super::state::AppRuntimeState;

const MAX_FILE_EVENTS_PER_TICK: usize = 8;

pub(crate) struct BackgroundTickResult {
    pub(crate) file_events_processed: bool,
    pub(crate) git_status_updated: bool,
}

struct ModifiedPageEventContext<'a> {
    config: &'a AppConfig,
    workspace_dir: &'a Path,
    executor: &'a mut CommandExecutor,
    runtime_state: &'a mut AppRuntimeState,
    link_index: &'a Rc<RefCell<LinkIndex>>,
    git_worker: Option<&'a GitWorker>,
}

pub(crate) fn process_background_tick(
    config: &mut AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    git_worker: Option<&GitWorker>,
) -> BackgroundTickResult {
    let mut result = BackgroundTickResult {
        file_events_processed: false,
        git_status_updated: false,
    };

    queue_due_conflict_resolutions(config, workspace_dir, executor, runtime_state);
    // A removed or renamed page forgets its duplicate.
    runtime_state
        .duplicate_paths
        .retain(|key, _| executor.document.get_page(key).is_some());
    runtime_state.rejected_files.forget_gone();

    if let Some(watcher) = runtime_state.file_watcher.as_ref() {
        while let Some(event) = watcher.try_recv() {
            // Folders in each other report a deletion twice. Two of them
            // would confirm each other without a pause.
            if matches!(event, FileEvent::Deleted(_))
                && runtime_state.pending_file_events.contains(&event)
            {
                continue;
            }
            runtime_state.pending_file_events.push_back(event);
        }
    }

    for folder in runtime_state.skipped_events.take_connected(|file| {
        disconnected_folder_around(&executor.document, workspace_dir, &config.persistence, file)
            .is_some()
    }) {
        runtime_state
            .pending_file_events
            .push_back(FileEvent::FolderChanged(folder));
    }

    runtime_state.tick_places = None;
    // The folder events come first and all together, so that the new place of
    // a moved file is known before a deletion of the old one is counted.
    let mut folders = Vec::new();
    let mut ignore_roots = Vec::new();
    runtime_state
        .pending_file_events
        .retain(|event| match event {
            crate::core::file_watcher::FileEvent::FolderChanged(folder) => {
                folders.push(folder.clone());
                false
            }
            crate::core::file_watcher::FileEvent::IgnoreRulesChanged(root) => {
                ignore_roots.push(root.clone());
                false
            }
            _ => true,
        });
    // Counted before the folders add theirs, which wait for the next tick.
    let events_to_process = runtime_state
        .pending_file_events
        .len()
        .min(MAX_FILE_EVENTS_PER_TICK);
    if !folders.is_empty() {
        result.file_events_processed = true;
        handle_folder_events(folders, config, workspace_dir, executor, runtime_state);
    }
    if !ignore_roots.is_empty() {
        result.file_events_processed = true;
        queue_files_no_longer_ignored(ignore_roots, config, workspace_dir, executor, runtime_state);
    }

    for _ in 0..events_to_process {
        let Some(event) = runtime_state.pending_file_events.pop_front() else {
            break;
        };
        use crate::core::file_watcher::FileEvent;
        result.file_events_processed = true;

        match event {
            FileEvent::Deleted(page_key_str) => {
                handle_deleted_page_event(
                    &page_key_str,
                    config,
                    workspace_dir,
                    executor,
                    runtime_state,
                    link_index,
                );
            }
            FileEvent::Modified(page_key_str, file_path) => {
                handle_modified_page_event(
                    &page_key_str,
                    &file_path,
                    ModifiedPageEventContext {
                        config,
                        workspace_dir,
                        executor,
                        runtime_state,
                        link_index,
                        git_worker,
                    },
                );
            }
            // Taken out of the queue above.
            FileEvent::FolderChanged(_) | FileEvent::IgnoreRulesChanged(_) => {}
            FileEvent::ConfigChanged => {
                handle_config_change_event(
                    config,
                    executor,
                    runtime_state,
                    &get_global_config_path(),
                );
            }
            FileEvent::ThemeChanged(path) => {
                if same_watch_path_identity(&path, &runtime_state.active_theme_path) {
                    handle_theme_change_event(config, executor, runtime_state, &path, false);
                }
            }
        }
    }

    if result.file_events_processed {
        close_stale_code_copy_chooser(executor, runtime_state);
    }

    // After processing file events, check if a BlockExcerpt root block was
    // removed by an external reload or page deletion (spec §10.2, BEV-9).
    if result.file_events_processed && executor.check_excerpt_root_validity() {
        runtime_state.wrap_cache.clear();
        runtime_state.format_cache.clear();
    }

    // After the excerpt check: an excerpt of a removed page does not move to
    // the copy which gets its root's ID back.
    result.file_events_processed |= return_released_block_ids(executor, runtime_state);

    if let Some(worker) = git_worker
        && let Some(update) = worker.try_recv()
    {
        runtime_state.last_git_status = update.status.as_ref().map(|status| {
            let color = match status {
                GitStatus::Clean => config.git.colors.clean,
                GitStatus::Dirty { .. } => config.git.colors.dirty,
                GitStatus::Conflict => config.git.colors.conflict,
                GitStatus::Error(_) => config.git.colors.error,
                GitStatus::Offline => config.git.colors.error,
            };
            GitStatusDisplay {
                text: crate::ui::git_status_formatter::format_git_status(
                    status,
                    config.locale.language.as_str(),
                ),
                color,
            }
        });
        result.git_status_updated = true;

        // Handle operation errors by setting Alert (spec 85 section 10)
        if let Some(op_error) = update.operation_error {
            let operation_label_key =
                format!("git.operation.{}", op_error.operation.label_key_suffix());
            let operation_label = rust_i18n::t!(&operation_label_key).to_string();
            let localized_detail = if op_error.blocked_conflict {
                let conflict_key = format!("git.alert.{}", op_error.message);
                let candidate = rust_i18n::t!(&conflict_key).to_string();
                if candidate == conflict_key {
                    op_error.message.clone()
                } else {
                    candidate
                }
            } else {
                op_error.message.clone()
            };
            let i18n_key = format!("git.alert.{}", op_error.alert_key());
            let localized_message = rust_i18n::t!(
                &i18n_key,
                operation = operation_label,
                root = op_error.root_alias.as_str(),
                message = localized_detail.as_str()
            );
            // Workspace-open preparation may already have installed a
            // conflict or retained-stash Alert. Its recovery guidance takes
            // precedence over the queued startup-pull detail.
            if op_error.operation != GitOperation::StartupPull || executor.status_alert().is_none()
            {
                executor.set_status_error(localized_message.to_string());
            }

            crate::log_event!(
                LogLevel::Warn,
                "GIT_OPERATION_ERROR_ALERT",
                "operation" => format!("{:?}", op_error.operation),
                "message" => op_error.message
            );
        }
    }

    result
}

fn close_stale_code_copy_chooser(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let Some(chooser) = runtime_state.code_copy_chooser.as_ref() else {
        return;
    };
    let current_source = executor
        .document
        .get_block(&chooser.source_block())
        .map(|block| block.text.to_string());
    if !chooser.source_is_fresh(current_source.as_deref()) {
        runtime_state.code_copy_chooser = None;
        executor.set_status_warning(rust_i18n::t!("clipboard.alert.stale_code_source").to_string());
    }
}

fn handle_config_change_event(
    config: &mut AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    config_path: &Path,
) {
    let (theme_file, report) = load_theme_file_setting_from_config_path(config_path);
    match report.status {
        ThemeFileSettingStatus::Loaded | ThemeFileSettingStatus::Missing => {
            config.theme.file = theme_file;
            let resolution = resolve_theme_config_path(config);
            if let Some(invalid_value) = resolution.invalid_value.as_deref() {
                let message = format!("Invalid theme.file '{}'; using theme.toml", invalid_value);
                set_runtime_theme_warning(executor, runtime_state, message);
            }

            if resolution.path != runtime_state.active_theme_path {
                runtime_state.active_theme_path = resolution.path.clone();
                handle_theme_change_event(config, executor, runtime_state, &resolution.path, true);
            }
        }
        ThemeFileSettingStatus::ReadError => {
            set_runtime_theme_warning(
                executor,
                runtime_state,
                "Theme switch skipped: could not read config.toml".to_string(),
            );
        }
        ThemeFileSettingStatus::ParseError => {
            set_runtime_theme_warning(
                executor,
                runtime_state,
                "Theme switch skipped: invalid config.toml".to_string(),
            );
        }
    }
}

fn handle_theme_change_event(
    config: &mut AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    theme_path: &Path,
    switched_theme_file: bool,
) {
    let previous_visual = config.visual.clone();
    let (theme, report) = ThemeConfig::load_from_path_with_report(theme_path);
    let theme_label = theme_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("theme.toml");

    match report.status {
        ThemeLoadStatus::Loaded => {
            config.visual = runtime_state.base_visual_config.clone();
            theme.apply_to(&mut config.visual);
            runtime_state.wrap_cache.clear();
            runtime_state.format_cache.clear();
            runtime_state.highlight_cache.clear();
            runtime_state.syntax_highlighter =
                SyntaxHighlighter::new(config.visual.code_block.syntax_theme.clone());
            runtime_state.stream_cache.clear();
            runtime_state.last_page_rows = std::rc::Rc::from(Vec::new());
            runtime_state.last_stream_rows = std::rc::Rc::from(Vec::new());
            runtime_state.invalidate_all_prepared_rows();
            runtime_state.flash_message = Some(if switched_theme_file {
                format!("[Theme Switched] {}", theme_label)
            } else {
                format!("[Theme Reloaded] {}", theme_label)
            });
            runtime_state.flash_pending_clear = true;

            crate::log_event!(
                LogLevel::Info,
                "THEME_RELOAD",
                "path" => report.path.display(),
                "status" => "loaded"
            );
        }
        ThemeLoadStatus::Missing => {
            config.visual = previous_visual;
            set_runtime_theme_warning(
                executor,
                runtime_state,
                format!("Theme reload skipped: {} missing", theme_label),
            );
            crate::log_event!(
                LogLevel::Warn,
                "THEME_RELOAD",
                "path" => report.path.display(),
                "status" => "missing"
            );
        }
        ThemeLoadStatus::ReadError => {
            config.visual = previous_visual;
            set_runtime_theme_warning(
                executor,
                runtime_state,
                format!("Theme reload failed: could not read {}", theme_label),
            );
            crate::log_event!(
                LogLevel::Warn,
                "THEME_RELOAD",
                "path" => report.path.display(),
                "status" => "read_error"
            );
        }
        ThemeLoadStatus::ParseError => {
            config.visual = previous_visual;
            set_runtime_theme_warning(
                executor,
                runtime_state,
                format!("Theme reload failed: invalid {}", theme_label),
            );
            crate::log_event!(
                LogLevel::Warn,
                "THEME_RELOAD",
                "path" => report.path.display(),
                "status" => "parse_error"
            );
        }
    }
}

fn set_runtime_theme_warning(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    message: String,
) {
    runtime_state.flash_message = Some(message.clone());
    runtime_state.flash_pending_clear = true;
    executor.set_status_warning(message);
}

/// The places scanned for pages, resolved once for each background tick.
fn tick_places(
    runtime_state: &mut AppRuntimeState,
    workspace_dir: &Path,
    config: &AppConfig,
) -> Rc<PagePlaces> {
    let places = runtime_state
        .tick_places
        .get_or_insert_with(|| Rc::new(page_places(workspace_dir, &config.persistence)));
    Rc::clone(places)
}

/// The file of `page`, without a look at the file system.
fn page_file_of(
    page: &crate::core::document::Page,
    places: &PagePlaces,
    workspace_dir: &Path,
    config: &AppConfig,
) -> Option<PathBuf> {
    match &page.origin {
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => Some(places.mount_path(mount_alias)?.join(relative_path)),
        _ => page_file_path_for_page(page, workspace_dir, &config.persistence, false).ok(),
    }
}

fn lowercased(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Created, removed or renamed folders change every page file below them
/// (`spec/96-file-reload.md` §4.2). The platform may report a folder alone.
fn handle_folder_events(
    mut folders: Vec<PathBuf>,
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let mut reported = HashSet::new();
    folders.retain(|folder| reported.insert(folder.clone()));
    let places = tick_places(runtime_state, workspace_dir, config);

    // Also found under the spelling a folder had before a renaming in case.
    let spellings: HashSet<PathBuf> = folders.iter().map(|folder| lowercased(folder)).collect();
    let mut gone = Vec::new();
    // Files of loaded pages which the scan below leaves out.
    let mut excluded = Vec::new();
    for page in executor.document.pages() {
        let Some(path) = page_file_of(page, &places, workspace_dir, config) else {
            continue;
        };
        let concerned = page.file_signature.is_some()
            && lowercased(&path)
                .ancestors()
                .skip(1)
                .any(|folder| spellings.contains(folder));
        if !concerned {
            continue;
        }
        match std::fs::metadata(&path) {
            Err(error) if is_no_file(&error) => gone.push(page.key.clone()),
            _ if places.is_excluded(&path) => {
                excluded.push((page.key.as_str().to_string(), path));
            }
            _ => {}
        }
    }
    gone.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    excluded.sort();
    // The deletions come first: a renamed file is loaded as a page again.
    for page_key in gone {
        queue_deletion_check(runtime_state, &page_key);
    }

    let mut waiting: HashSet<FileEvent> = runtime_state
        .pending_file_events
        .iter()
        .filter(|event| matches!(event, FileEvent::Modified(..)))
        .cloned()
        .collect();
    for (page_key, path) in excluded {
        let event = FileEvent::Modified(page_key, path);
        if waiting.insert(event.clone()) {
            runtime_state.pending_file_events.push_back(event);
        }
    }
    // A folder below another one is scanned with it.
    let outermost = folders.iter().filter(|folder| {
        !folder
            .ancestors()
            .skip(1)
            .any(|above| reported.contains(above))
    });
    for folder in outermost.filter(|folder| folder.is_dir()) {
        for path in places.page_files_below(folder) {
            let Some(page_key) = page_key_of_file(&path) else {
                continue;
            };
            // A check counted before the file was found here does not count:
            // the file is looked at first.
            runtime_state
                .pending_delete_checks
                .remove(&PageKey::from_canonical(page_key.clone()));
            let event = FileEvent::Modified(page_key, path);
            if waiting.insert(event.clone()) {
                runtime_state.pending_file_events.push_back(event);
            }
        }
    }
}

/// After a change of `.gitignore` in `roots`, look at the files there which
/// loading would read now and which belong to no page, or to one which has not
/// followed them while they were ignored (`spec/95-persistence.md` §2.1.1).
/// Pages of files ignored since stay loaded.
fn queue_files_no_longer_ignored(
    roots: Vec<PathBuf>,
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let places = tick_places(runtime_state, workspace_dir, config);
    // Neither the unchanged files of pages nor known duplicates are news.
    let mut known: HashSet<PathBuf> = executor
        .document
        .pages()
        .filter_map(|page| {
            let path = page_file_of(page, &places, workspace_dir, config)?;
            let file = std::fs::metadata(&path).ok()?;
            let loaded = page.file_signature?;
            let unchanged = file.len() == loaded.size_bytes
                && file.modified().is_ok_and(|time| time == loaded.modified);
            unchanged.then_some(path)
        })
        .chain(runtime_state.duplicate_paths.values().cloned())
        .collect();
    known.extend(
        runtime_state
            .pending_file_events
            .iter()
            .filter_map(|event| match event {
                FileEvent::Modified(_, path) => Some(path.clone()),
                _ => None,
            }),
    );
    for root in roots {
        for path in places.page_files_below(&root) {
            if let Some(page_key) = page_key_of_file(&path)
                && known.insert(path.clone())
            {
                // The file is looked at before a deletion is decided.
                runtime_state
                    .pending_delete_checks
                    .remove(&PageKey::from_canonical(page_key.clone()));
                runtime_state
                    .pending_file_events
                    .push_back(FileEvent::Modified(page_key, path));
            }
        }
    }
}

fn handle_deleted_page_event(
    page_key_str: &str,
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
) {
    let page_key = PageKey::from_canonical(page_key_str.to_string());

    // The files of a disconnected drive are not deleted. Neither is a known file
    // whose path cannot be resolved, as when `mounts.toml` has vanished with
    // the workspace.
    if let Some(page) = executor.document.get_page(&page_key)
        && (disconnected_folder(&executor.document, page, workspace_dir, &config.persistence)
            .is_some()
            || (page.file_signature.is_some()
                && page_file_path_for_page(page, workspace_dir, &config.persistence, false)
                    .is_err()))
    {
        runtime_state.pending_delete_checks.remove(&page_key);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "reason" => "disconnected_drive"
        );
        return;
    }

    // On Windows, fs::rename replacing an existing file generates a spurious Remove
    // event for the destination before the corresponding Create event arrives.
    // Suppress the deletion if we have a pending own-save for this page (in-flight
    // autosave) or if the file still exists on disk (atomic replace already finished).
    if runtime_state.pending_local_saves.contains_key(&page_key) {
        // A known file which is gone while the save is pending, for example
        // after a rename, is checked again once the save has completed.
        if let Some(page) = executor.document.get_page(&page_key)
            && page.file_signature.is_some()
            && let Ok(file_path) =
                page_file_path_for_page(page, workspace_dir, &config.persistence, false)
            && matches!(file_path.try_exists(), Ok(false))
        {
            queue_deletion_check(runtime_state, &page_key);
            return;
        }
        runtime_state.pending_delete_checks.remove(&page_key);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "reason" => "pending_local_save"
        );
        return;
    }
    runtime_state.rejected_files.forget_page(&page_key);

    // A page which was never saved has no file which could be deleted. The
    // event concerns an earlier file of its name.
    if executor
        .document
        .get_page(&page_key)
        .is_some_and(|page| page.file_signature.is_none())
    {
        runtime_state.pending_delete_checks.remove(&page_key);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "reason" => "never_saved_page"
        );
        return;
    }
    if let Some(page) = executor.document.get_page(&page_key)
        && let Ok(file_path) =
            page_file_path_for_page(page, workspace_dir, &config.persistence, false)
        && file_path.exists()
    {
        runtime_state.pending_delete_checks.remove(&page_key);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "reason" => "file_still_exists"
        );
        return;
    }

    let checks = runtime_state
        .pending_delete_checks
        .entry(page_key.clone())
        .and_modify(|count| *count = count.saturating_add(1))
        .or_insert(1);

    if *checks < 2 {
        // A move can be reported as a removal and a creation; the backoff of an
        // earlier failed reload must not drop the latter.
        runtime_state.retry_manager.clear(&page_key);
        runtime_state
            .pending_file_events
            .push_back(crate::core::file_watcher::FileEvent::Deleted(
                page_key.as_str().to_string(),
            ));
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_DEFERRED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "check" => *checks
        );
        return;
    }
    runtime_state.pending_delete_checks.remove(&page_key);

    // The file may live on elsewhere, for example when another program copied
    // it and deleted the original later. The page then continues there.
    let places = tick_places(runtime_state, workspace_dir, config);
    if let Some(page) = executor.document.get_page(&page_key)
        && let Some(path) = other_file_of_page(
            &places,
            &executor.document,
            workspace_dir,
            page,
            runtime_state.duplicate_paths.get(&page_key),
            &config.persistence,
        )
    {
        runtime_state.retry_manager.clear(&page_key);
        runtime_state.pending_file_events.push_back(
            crate::core::file_watcher::FileEvent::Modified(page_key.as_str().to_string(), path),
        );
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_ROUTED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "route" => "other_file"
        );
        return;
    }

    // A dirty page whose file vanished keeps its local version as a conflict
    // copy before the page is removed (spec/96-file-reload.md section 4.3).
    let mut conflict_notice = None;
    if let Some(page) = executor.document.get_page(&page_key)
        && page.dirty
    {
        let page_name = page.display_name.clone();
        let Some(copy) = write_copy_or_block(
            config,
            workspace_dir,
            executor,
            runtime_state,
            link_index,
            &page_key,
        ) else {
            return;
        };
        conflict_notice = Some((page_name, copy));
    }

    // The active live target—not whether it currently owns a cursor or
    // selection—determines whether the watcher must transition to a fallback.
    // Select mode may legitimately be cursorless while still displaying this
    // page in the active pane.
    let deleted_page_is_active = executor.current_view_target()
        == crate::core::view_state::ViewTarget::SinglePage(page_key.clone());
    let cockpit_selection_before = executor.view_mode.is_tasks_overview().then(|| {
        let selected = executor.selected_block();
        let rows = executor.collect_tasks_overview_projection();
        let ids: Vec<_> = rows
            .iter()
            .filter_map(crate::core::view_mode::TasksOverviewProjectionRow::source_block_id)
            .collect();
        (selected, ids)
    });

    if let Some(_blocks_removed) = handle_deleted_page(&mut executor.document, &page_key) {
        runtime_state.rejected_takeovers.remove(&page_key);
        executor.clear_history_for_page(&page_key);
        link_index
            .borrow_mut()
            .rebuild_from_document_with_schemes(&executor.document, executor.link_schemes());

        if deleted_page_is_active {
            let _ = executor.execute(Command::OpenTodayJournal);
            // Opening the fallback target records the deleted page in the legacy
            // active history unless it is removed after the fallback command.
            executor.clear_history_for_page(&page_key);
        }
        // A confirmed watcher deletion is the same shared-document lifecycle
        // transition as an in-app delete. Reuse its centralized reconciliation
        // so deleted target-keyed view state cannot revive on recreation.
        executor.reconcile_deleted_single_page_target(&page_key);
        if let Some((Some(selected), previous_ids)) = cockpit_selection_before
            && executor.document.get_block(&selected).is_none()
            && executor.view_mode.is_tasks_overview()
        {
            let next_ids: Vec<_> = executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(crate::core::view_mode::TasksOverviewProjectionRow::source_block_id)
                .collect();
            let remapped = previous_ids
                .iter()
                .position(|id| *id == selected)
                .and_then(|index| {
                    next_ids
                        .get(index.min(next_ids.len().saturating_sub(1)))
                        .copied()
                })
                .or_else(|| next_ids.first().copied());
            executor.set_editor_mode(EditorMode::Select {
                selected_block: remapped,
                multi_block_selection: None,
                table_row_selection: None,
            });
        }

        runtime_state.last_change_time = Some(Instant::now());
        executor.reconcile_panes_after_external_document_change();
        runtime_state.invalidate_pane_viewports_after_document_mutation();
        runtime_state.refresh_pane_searches_after_document_mutation(executor);
        runtime_state.wrap_cache.clear();
        runtime_state.format_cache.clear();
        runtime_state.stream_cache.invalidate_page(&page_key);
        crate::log_event!(
            LogLevel::Info,
            "EXTERNAL_EVENT_APPLIED",
            "event" => "delete",
            "page" => page_key.as_str(),
            "outcome" => "page_removed"
        );
        if let Some((page_name, copy)) = conflict_notice {
            announce_conflict_resolved(
                executor,
                runtime_state,
                &page_key,
                &page_name,
                SaveConflictKind::Deleted,
                &copy,
            );
        }
    }
}

fn handle_modified_page_event(
    page_key_str: &str,
    event_file_path: &Path, // absolute path from the FileEvent — used for import
    context: ModifiedPageEventContext<'_>,
) {
    let ModifiedPageEventContext {
        config,
        workspace_dir,
        executor,
        runtime_state,
        link_index,
        git_worker,
    } = context;
    let page_key = PageKey::from_canonical(page_key_str.to_string());
    let mut suppress_duplicate_flash = false;
    let mut conflict_notice: Option<(String, ConflictCopy)> = None;

    // Nothing is read from the folder which a disconnected drive leaves behind.
    // The folder is scanned once it no longer counts as disconnected.
    if let Some(folder) = disconnected_folder_around(
        &executor.document,
        workspace_dir,
        &config.persistence,
        event_file_path,
    ) {
        runtime_state.skipped_events.note(folder, event_file_path);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "disconnected_drive"
        );
        return;
    }

    // The watcher also reports files which a former `.gitignore` did not
    // exclude. By the present one, only the file of a loaded page counts.
    let places = tick_places(runtime_state, workspace_dir, config);
    let is_own_file = executor
        .document
        .get_page(&page_key)
        .and_then(|page| page_file_of(page, &places, workspace_dir, config))
        .is_some_and(|own| own == event_file_path || differs_in_case_only(&own, event_file_path));
    if !is_own_file && places.is_excluded(event_file_path) {
        runtime_state.rejected_takeovers.remove(&page_key);
        crate::log_event!(
            LogLevel::Debug,
            "IMPORT_SKIPPED",
            "page" => page_key.as_str(),
            "reason" => "gitignore"
        );
        return;
    }

    // A renamed file arrives as a new page. The old page, which owns the same
    // block IDs and aliases, has to be removed before the import
    // (spec/96-file-reload.md section 4.2).
    if executor.document.get_page(&page_key).is_none()
        && runtime_state
            .pending_file_events
            .iter()
            .any(|event| matches!(event, crate::core::file_watcher::FileEvent::Deleted(_)))
    {
        runtime_state.pending_file_events.push_back(
            crate::core::file_watcher::FileEvent::Modified(
                page_key.as_str().to_string(),
                event_file_path.to_path_buf(),
            ),
        );
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_DEFERRED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "deletion_pending"
        );
        return;
    }

    // While a save of the page is running, its file is judged only afterwards,
    // against the base which the save sets (spec/96-file-reload.md §4.3): the
    // worker may replace it between two reads. An event for the file which
    // already holds what is being written needs no second look.
    if runtime_state.pending_local_saves.contains_key(&page_key) {
        let holds_save = executor
            .document
            .get_page(&page_key)
            .and_then(|page| {
                page_file_path_for_page(page, workspace_dir, &config.persistence, false).ok()
            })
            .is_some_and(|own| {
                own == event_file_path && matches_pending_local_save(runtime_state, &page_key, &own)
            });
        if holds_save {
            crate::log_event!(
                LogLevel::Debug,
                "EXTERNAL_EVENT_SUPPRESSED",
                "event" => "modify",
                "page" => page_key.as_str(),
                "reason" => "matches_pending_local_save"
            );
            return;
        }
        let event = crate::core::file_watcher::FileEvent::Modified(
            page_key.as_str().to_string(),
            event_file_path.to_path_buf(),
        );
        if !runtime_state.pending_file_events.contains(&event) {
            runtime_state.pending_file_events.push_back(event);
        }
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_DEFERRED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "save_pending"
        );
        return;
    }

    runtime_state.pending_delete_checks.remove(&page_key);

    // The page's own file is gone. The deletion handler confirms this, also
    // for a clean page. This precedes the retry backoff of a failed reload.
    if let Some(page) = executor.document.get_page(&page_key)
        && page.file_signature.is_some()
        && let Ok(own_path) =
            page_file_path_for_page(page, workspace_dir, &config.persistence, false)
        && own_path == event_file_path
        && matches!(own_path.try_exists(), Ok(false))
    {
        queue_deletion_check(runtime_state, &page_key);
        return;
    }

    // Renamed only in case where the file system ignores it: the old path still
    // names the file, so no deletion ends the backoff as after another move. The
    // page takes the new path below before it is loaded, so this happens once.
    if let Some(page) = executor.document.get_page(&page_key)
        && let Ok(own_path) =
            page_file_path_for_page(page, workspace_dir, &config.persistence, false)
        && differs_in_case_only(&own_path, event_file_path)
        && takeover_location(
            &places,
            &executor.document,
            workspace_dir,
            event_file_path,
            page,
            &config.persistence,
        )
        .is_some()
    {
        runtime_state.retry_manager.clear(&page_key);
    }

    if !runtime_state.retry_manager.should_retry(&page_key) {
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_SUPPRESSED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "retry_backoff"
        );
        return;
    }

    let mut takeover = None;
    if let Some(page) = executor.document.get_page(&page_key) {
        let Some(route) = resolve_existing_page_event_route(
            &places,
            &executor.document,
            workspace_dir,
            event_file_path,
            page,
            &config.persistence,
        ) else {
            crate::log_event!(
                LogLevel::Debug,
                "EXTERNAL_EVENT_SUPPRESSED",
                "event" => "modify",
                "page" => page_key.as_str(),
                "reason" => "route_unresolved"
            );
            return;
        };

        match route {
            ExistingPageEventRoute::ReloadCurrentPath => {}
            ExistingPageEventRoute::UpdatePathAndReload(location) => {
                let name = name_when_loaded(&page_key, &location.origin, event_file_path, config);
                if let Some(page_mut) = executor.document.get_page_mut(&page_key) {
                    page_mut.origin = location.origin;
                    page_mut.local_path = location.local_path;
                    suppress_duplicate_flash = true;
                    crate::log_event!(
                        LogLevel::Debug,
                        "EXTERNAL_EVENT_APPLIED",
                        "event" => "modify",
                        "page" => page_key.as_str(),
                        "outcome" => "path_metadata_updated"
                    );
                }
                // A file with the same content is not loaded again below.
                if let Some(name) = name
                    && executor.document.set_page_display_name(&page_key, &name)
                {
                    link_index
                        .borrow_mut()
                        .remap_page_registration(&page_key, &page_key, name);
                    runtime_state.invalidate_pane_viewports_after_document_mutation();
                }
            }
            ExistingPageEventRoute::RouteViaImportPath => {
                crate::log_event!(
                    LogLevel::Debug,
                    "EXTERNAL_EVENT_ROUTED",
                    "event" => "modify",
                    "page" => page_key.as_str(),
                    "route" => "import_path"
                );
                // Remember a duplicate which can take over later.
                if event_file_path.is_file()
                    && location_at(&places, workspace_dir, event_file_path, page).is_some()
                {
                    runtime_state
                        .duplicate_paths
                        .insert(page_key.clone(), event_file_path.to_path_buf());
                }
                route_event_to_import_path(
                    &page_key,
                    event_file_path,
                    ImportPathRouteContext {
                        config,
                        workspace_dir,
                        executor,
                        runtime_state,
                        link_index,
                    },
                    true,
                );
                return;
            }
        }

        if let Ok(disk_path) = page_file_path_for_page(
            executor.document.get_page(&page_key).unwrap(),
            workspace_dir,
            &config.persistence,
            false,
        ) {
            // A page whose file holds what a save would write agrees with it.
            adopt_written_file(
                &mut executor.document,
                &page_key,
                workspace_dir,
                &config.persistence,
            );
            // Pages whose block IDs or aliases the file took are replaced with
            // it. Their copies precede the one of this page.
            if executor.document.get_page(&page_key).is_some_and(|page| {
                is_externally_modified(page, &disk_path)
                    && (!page.dirty
                        || detect_page_conflict(page, &disk_path)
                            == Some(SaveConflictKind::Modified))
            }) {
                let context = TakeoverContext {
                    config,
                    workspace_dir,
                    executor,
                    runtime_state,
                    link_index,
                };
                let Some(prepared) = prepare_takeover(context, &page_key, event_file_path) else {
                    return;
                };
                takeover = Some(prepared);
            }
            if let Some(page) = executor.document.get_page(&page_key)
                && page.dirty
            {
                match detect_page_conflict(page, &disk_path) {
                    None => {
                        runtime_state.rejected_files.forget(&disk_path);
                        runtime_state.rejected_takeovers.remove(&page_key);
                        runtime_state.conflict_blocked_pages.remove(&page_key);
                        runtime_state.conflict_copy_records.remove(&page_key);
                        end_conflict(executor, runtime_state, &page_key);
                        crate::log_event!(
                            LogLevel::Debug,
                            "EXTERNAL_EVENT_SUPPRESSED",
                            "event" => "modify",
                            "page" => page_key.as_str(),
                            "reason" => "dirty_page_no_conflict"
                        );
                        return;
                    }
                    Some(SaveConflictKind::Deleted) => {
                        // The deletion handler writes the copy and removes
                        // the page after its confirmation checks.
                        queue_deletion_check(runtime_state, &page_key);
                        return;
                    }
                    Some(SaveConflictKind::Unreadable) => {
                        // Fail closed: the page is not written; the check is
                        // retried by the conflict retry schedule.
                        block_unreadable(executor, runtime_state, &page_key, &disk_path);
                        return;
                    }
                    // Nothing to keep: the file is loaded without a copy.
                    Some(SaveConflictKind::Modified)
                        if is_new_page_without_text(&executor.document, &page_key) => {}
                    Some(SaveConflictKind::Modified) => {
                        let page_name = page.display_name.clone();
                        let Some(copy) = write_copy_or_block(
                            config,
                            workspace_dir,
                            executor,
                            runtime_state,
                            link_index,
                            &page_key,
                        ) else {
                            return;
                        };
                        conflict_notice = Some((page_name, copy));
                    }
                }
            }
            if let Some(page) = executor.document.get_page(&page_key) {
                match read_external_modification(page, &disk_path) {
                    Ok(true) => {}
                    // An unreadable file is not an unchanged one: the event is
                    // kept until the file can be read or is gone.
                    Err(error) if !page.dirty && is_unreadable(&disk_path, &error) => {
                        park_event(runtime_state, &page_key, event_file_path);
                        return;
                    }
                    Ok(false) | Err(_) => {
                        runtime_state.rejected_files.forget(&disk_path);
                        runtime_state.rejected_takeovers.remove(&page_key);
                        crate::log_event!(
                            LogLevel::Debug,
                            "EXTERNAL_EVENT_SUPPRESSED",
                            "event" => "modify",
                            "page" => page_key.as_str(),
                            "reason" => "no_external_signature_change"
                        );
                        return;
                    }
                }
            }
        }
    }

    let loaded = executor.document.get_page(&page_key).is_some();
    if takeover.is_none() && !loaded {
        let context = TakeoverContext {
            config,
            workspace_dir,
            executor,
            runtime_state,
            link_index,
        };
        let Some(prepared) = prepare_takeover(context, &page_key, event_file_path) else {
            return;
        };
        takeover = Some(prepared);
    }
    let mut takeover = takeover.unwrap_or_default();
    let mut page_keys = std::mem::take(&mut takeover.members);
    let has_members = !page_keys.is_empty();
    // A retry of an event which failed with other pages stays one.
    let reported = runtime_state.rejected_takeovers.get(&page_key).cloned();
    let mut excerpt = None;
    if loaded {
        page_keys.insert(0, page_key.clone());
        if let Some((page_name, copy)) = conflict_notice.take() {
            takeover.copies.push(MemberCopy {
                key: page_key.clone(),
                page_name,
                copy,
            });
        }
    }

    if !page_keys.is_empty() {
        let context = PageReloadContext {
            config,
            workspace_dir,
            executor,
            runtime_state,
            link_index,
            git_worker,
        };
        match reload_loaded_pages(context, &page_keys, &takeover.copies) {
            Ok(shown) => {
                excerpt = shown;
                if loaded {
                    runtime_state.rejected_files.forget(event_file_path);
                }
            }
            Err(e) => {
                let failure = ReloadFailure {
                    page_key: &page_key,
                    event_file_path,
                    copies: &takeover.copies,
                    suppress_duplicate_flash,
                    with_others: reported.is_some() || page_keys.iter().any(|key| *key != page_key),
                };
                handle_reload_failure(failure, &e, executor, runtime_state);
                return;
            }
        }
    }

    let mut import_failure = None;
    if !loaded {
        runtime_state.retry_manager.clear(&page_key);
        import_failure = route_event_to_import_path(
            &page_key,
            event_file_path,
            ImportPathRouteContext {
                config,
                workspace_dir,
                executor,
                runtime_state,
                link_index,
            },
            false,
        );
    }
    // A file which failed to load after pages had given it their IDs, or with
    // them, is tried again, and so is an unreadable one.
    match import_failure {
        // Not a rejection which was reported: a later one is its own.
        Some(failure) if failure.unreadable => {
            park_event(runtime_state, &page_key, event_file_path);
        }
        Some(failure) if (has_members || reported.is_some()) && event_file_path.exists() => {
            runtime_state
                .rejected_takeovers
                .insert(page_key.clone(), failure.message);
            park_event(runtime_state, &page_key, event_file_path);
        }
        _ => {
            runtime_state.rejected_takeovers.remove(&page_key);
        }
    }
    settle_excerpts(executor, excerpt);
}

/// The name which loading the file at `path` would give a page of this origin.
fn name_when_loaded(
    page_key: &PageKey,
    origin: &PageOrigin,
    path: &Path,
    config: &AppConfig,
) -> Option<String> {
    if matches!(origin, PageOrigin::LocalJournal)
        && let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str())
    {
        let template = &config.persistence.journal_title_template;
        return Some(crate::core::journal::format_journal_display_name(
            date, template,
        ));
    }
    Some(display_name_from_filename(path.file_name()?.to_str()?))
}

struct ReloadFailure<'a> {
    page_key: &'a PageKey,
    event_file_path: &'a Path,
    copies: &'a [MemberCopy],
    suppress_duplicate_flash: bool,
    /// The file would have replaced other pages too.
    with_others: bool,
}

/// No page was replaced; report why and retry if that can help.
fn handle_reload_failure(
    failure: ReloadFailure<'_>,
    e: &ReloadError,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let ReloadFailure {
        page_key,
        event_file_path,
        copies,
        suppress_duplicate_flash,
        with_others,
    } = failure;
    // A rejection is news once per content and cause. After a copy, the
    // conflict reports it.
    let news = match e {
        ReloadError::DuplicateConflict(cause) if copies.is_empty() => runtime_state
            .rejected_files
            .note(event_file_path, page_key, cause),
        _ => false,
    };
    // Without the event the pages would stay as they are, although the other
    // files may be changed again. It is retried, and reported once.
    if with_others {
        let error = e.to_string();
        park_event(runtime_state, page_key, event_file_path);
        if runtime_state
            .rejected_takeovers
            .insert(page_key.clone(), error.clone())
            == Some(error)
            && !news
        {
            for member in copies {
                block_for_retry(runtime_state, &member.key);
            }
            return;
        }
    }
    let conflict_reported = !copies.is_empty();
    for member in copies {
        report_reload_failed_after_copy(
            executor,
            runtime_state,
            &member.key,
            &member.page_name,
            &member.copy,
            &e.to_string(),
        );
    }
    if let ReloadError::DuplicateConflict(conflict) = e {
        let message = format!("Reload rejected for '{}': {}", page_key.as_str(), conflict);
        // The reload-failed-after-copy error already names the problem; do not
        // overwrite it.
        if news {
            executor.set_status_warning(message.clone());
        }
        if news && !suppress_duplicate_flash {
            runtime_state.flash_message = Some(message);
            runtime_state.flash_pending_clear = true;
        }
        if news || conflict_reported {
            crate::log_event!(
                LogLevel::Warn,
                "RELOAD_REJECTED_DUPLICATE",
                "page" => page_key.as_str(),
                "error" => conflict
            );
        }
        return;
    }
    let error_msg = e.to_string();
    if with_others {
        crate::log_event!(
            LogLevel::Warn,
            "RELOAD_FAILED",
            "page" => page_key.as_str(),
            "error" => error_msg
        );
        return;
    }
    // Locked since it was looked at: set aside like an event which finds the
    // file locked.
    if let ReloadError::Io(io_error) = e
        && is_unreadable(event_file_path, io_error)
    {
        park_event(runtime_state, page_key, event_file_path);
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_DEFERRED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "unreadable_at_reload",
            "error" => error_msg
        );
        return;
    }
    runtime_state
        .retry_manager
        .record_failure(page_key, error_msg.clone());

    if should_defer_reload_error(e) {
        runtime_state.pending_file_events.push_back(
            crate::core::file_watcher::FileEvent::Modified(
                page_key.as_str().to_string(),
                event_file_path.to_path_buf(),
            ),
        );
        crate::log_event!(
            LogLevel::Debug,
            "EXTERNAL_EVENT_DEFERRED",
            "event" => "modify",
            "page" => page_key.as_str(),
            "reason" => "transient_reload_failure",
            "error" => error_msg.clone()
        );
    }

    let retry_count = runtime_state.retry_manager.retry_count(page_key);
    crate::log_event!(
        LogLevel::Warn,
        "RELOAD_FAILED",
        "page" => page_key.as_str(),
        "attempt" => retry_count,
        "error" => error_msg
    );
}

fn should_defer_reload_error(error: &ReloadError) -> bool {
    match error {
        ReloadError::Io(io_error) => matches!(
            io_error.kind(),
            std::io::ErrorKind::NotFound
                | std::io::ErrorKind::PermissionDenied
                | std::io::ErrorKind::WouldBlock
                | std::io::ErrorKind::Interrupted
                | std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::InvalidData
        ),
        ReloadError::ParseError(_) => true,
        _ => false,
    }
}

enum ExistingPageEventRoute {
    ReloadCurrentPath,
    UpdatePathAndReload(PageLocation),
    RouteViaImportPath,
}

fn resolve_existing_page_event_route(
    places: &PagePlaces,
    document: &crate::core::document::Document,
    workspace_dir: &Path,
    event_file_path: &Path,
    page: &crate::core::document::Page,
    persistence: &crate::core::config::PersistenceConfig,
) -> Option<ExistingPageEventRoute> {
    let expected_path = page_file_path_for_page(page, workspace_dir, persistence, false).ok()?;
    if expected_path == event_file_path {
        return Some(ExistingPageEventRoute::ReloadCurrentPath);
    }

    // A file moved outside Sinota. While the page's file exists, the other one
    // is a duplicate, which the import rejects.
    let location = takeover_location(
        places,
        document,
        workspace_dir,
        event_file_path,
        page,
        persistence,
    );
    Some(match location {
        Some(location) => ExistingPageEventRoute::UpdatePathAndReload(location),
        // The spelling from before a renaming in case: still the own file.
        None if differs_in_case_only(&expected_path, event_file_path) => {
            ExistingPageEventRoute::ReloadCurrentPath
        }
        None => ExistingPageEventRoute::RouteViaImportPath,
    })
}

/// Why a file could not be imported.
struct ImportFailure {
    message: String,
    /// The file is there but cannot be read for now.
    unreadable: bool,
}

/// Whether the error says that there is no file at the path: also below a folder
/// which was replaced by a file.
fn is_no_file(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};

    matches!(error.kind(), NotFound | NotADirectory)
}

/// Whether reading a file failed in a way which can pass, for example while
/// another program has locked it.
fn is_unreadable(path: &Path, error: &std::io::Error) -> bool {
    !is_no_file(error) && error.kind() != std::io::ErrorKind::InvalidData && !path.is_dir()
}

struct ImportPathRouteContext<'a> {
    config: &'a AppConfig,
    workspace_dir: &'a Path,
    executor: &'a mut CommandExecutor,
    runtime_state: &'a mut AppRuntimeState,
    link_index: &'a Rc<RefCell<LinkIndex>>,
}

fn route_event_to_import_path(
    page_key: &PageKey,
    event_file_path: &Path,
    context: ImportPathRouteContext<'_>,
    suppress_flash_for_duplicate: bool,
) -> Option<ImportFailure> {
    let ImportPathRouteContext {
        config,
        workspace_dir,
        executor,
        runtime_state,
        link_index,
    } = context;
    // Without `.gitignore`, which has been applied before.
    let import_origin =
        tick_places(runtime_state, workspace_dir, config).origin_by_place(event_file_path);
    match import_new_page(
        &mut executor.document,
        page_key,
        event_file_path,
        workspace_dir,
        config,
        import_origin,
    ) {
        Ok(report) => {
            runtime_state.rejected_files.forget(event_file_path);
            executor.clear_history_for_page(&report.page_key);
            link_index.borrow_mut().rebuild_for_page_with_schemes(
                &report.page_key,
                &executor.document,
                Some(&[]),
                executor.link_schemes(),
            );
            executor.page_stats_dirty = true;
            runtime_state.last_change_time = Some(Instant::now());
            runtime_state.invalidate_all_prepared_rows();
            runtime_state.wrap_cache.clear();
            runtime_state.format_cache.clear();
            runtime_state.stream_cache.invalidate_page(page_key);
            crate::log_event!(
                LogLevel::Info,
                "EXTERNAL_EVENT_APPLIED",
                "event" => "modify",
                "page" => page_key.as_str(),
                "outcome" => "imported",
                "blocks" => report.blocks_imported
            );
            None
        }
        Err(ReloadError::EmptyPage) => {
            runtime_state.rejected_files.forget(event_file_path);
            crate::log_event!(
                LogLevel::Debug,
                "IMPORT_SKIPPED",
                "page" => page_key.as_str(),
                "reason" => "empty_page"
            );
            None
        }
        Err(ReloadError::DuplicateConflict(conflict)) => {
            // Looking at the file again does not repeat the warning.
            if runtime_state
                .rejected_files
                .note(event_file_path, page_key, &conflict)
            {
                let message = format!("Import rejected for '{}': {}", page_key.as_str(), conflict);
                executor.set_status_warning(message.clone());
                if !suppress_flash_for_duplicate {
                    runtime_state.flash_message = Some(message);
                    runtime_state.flash_pending_clear = true;
                }
                crate::log_event!(
                    LogLevel::Warn,
                    "IMPORT_REJECTED_DUPLICATE",
                    "page" => page_key.as_str(),
                    "error" => conflict
                );
            }
            Some(ImportFailure {
                message: conflict,
                unreadable: false,
            })
        }
        Err(import_err) => {
            let error = import_err.to_string();
            crate::log_event!(
                LogLevel::Warn,
                "IMPORT_FAILED",
                "page" => page_key.as_str(),
                "error" => error
            );
            Some(ImportFailure {
                message: error,
                unreadable: matches!(
                    &import_err,
                    ReloadError::Io(io_error) if is_unreadable(event_file_path, io_error)
                ),
            })
        }
    }
}

fn matches_pending_local_save(
    runtime_state: &AppRuntimeState,
    page_key: &PageKey,
    file_path: &Path,
) -> bool {
    let Some(pending) = runtime_state.pending_local_saves.get(page_key) else {
        return false;
    };

    let Some(signature) = file_signature_from_path(file_path) else {
        return false;
    };

    signature.size_bytes == pending.size_bytes && signature.content_hash == pending.content_hash
}

#[cfg(test)]
#[path = "tests/background_tick_regression_tests.rs"]
mod regression_tests;

#[cfg(test)]
#[path = "tests/file_move_tests.rs"]
mod file_move_tests;

#[cfg(test)]
#[path = "tests/rename_conflict_tests.rs"]
mod rename_conflict_tests;

#[cfg(test)]
#[path = "tests/new_page_file_tests.rs"]
mod new_page_file_tests;

#[cfg(test)]
#[path = "tests/disconnected_drive_tests.rs"]
mod disconnected_drive_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::CommandExecutor;
    use crate::core::config::VisualConfig;
    use crate::core::git::{GitOperation, GitOperationError, GitWorker};
    use crate::core::index::LinkIndex;
    use git2::Repository;
    use ratatui::style::Color;
    use std::cell::RefCell;
    use std::io::Write;
    use std::path::Path;
    use std::rc::Rc;
    use tempfile::NamedTempFile;

    #[test]
    fn test_handle_theme_change_event_applies_theme_and_clears_caches() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-theme-reload-none.toml"));
        config.reload.enabled = false;
        config.visual.code_block.syntax_theme = "base16-ocean.dark".to_string();

        let base_visual_config = config.visual.clone();
        let mut runtime_state = AppRuntimeState::new(
            &config,
            base_visual_config.clone(),
            Path::new("/tmp"),
            &executor,
        );
        runtime_state.wrap_cache.clear();
        runtime_state.format_cache.clear();
        runtime_state.highlight_cache.clear();
        runtime_state.stream_cache.clear();

        config.visual.selection_bg = Color::Rgb(1, 1, 1);
        runtime_state.base_visual_config.selection_bg = Color::Rgb(40, 40, 40);

        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(temp_file, "[visual]").unwrap();
        writeln!(temp_file, "selection_bg = [9, 8, 7]").unwrap();
        temp_file.flush().unwrap();

        handle_theme_change_event(
            &mut config,
            &mut executor,
            &mut runtime_state,
            temp_file.path(),
            false,
        );

        assert_eq!(config.visual.selection_bg, Color::Rgb(9, 8, 7));
        assert_eq!(
            runtime_state.syntax_highlighter.theme(),
            "base16-ocean.dark"
        );
        assert!(
            runtime_state
                .flash_message
                .as_deref()
                .is_some_and(|msg| msg.starts_with("[Theme Reloaded] "))
        );
        assert!(runtime_state.flash_pending_clear);
    }

    #[test]
    fn test_handle_theme_change_event_preserves_previous_visual_on_parse_error() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-theme-reload-invalid.toml"));
        config.reload.enabled = false;
        config.visual.selection_bg = Color::Rgb(3, 3, 3);

        let mut runtime_state = AppRuntimeState::new(
            &config,
            VisualConfig::default(),
            Path::new("/tmp"),
            &executor,
        );

        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(temp_file, "[visual]").unwrap();
        writeln!(temp_file, "indent_width = 4").unwrap();
        temp_file.flush().unwrap();

        handle_theme_change_event(
            &mut config,
            &mut executor,
            &mut runtime_state,
            temp_file.path(),
            false,
        );

        assert_eq!(config.visual.selection_bg, Color::Rgb(3, 3, 3));
        assert!(
            runtime_state
                .flash_message
                .as_deref()
                .is_some_and(|msg| msg.starts_with("Theme reload failed: invalid "))
        );
        assert!(
            executor
                .status_alert()
                .is_some_and(|alert| alert.message.starts_with("Theme reload failed: invalid "))
        );
    }

    #[test]
    fn test_handle_config_change_event_sets_alert_for_invalid_theme_file_value() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut config = AppConfig::default();
        config.reload.enabled = false;

        let mut runtime_state = AppRuntimeState::new(
            &config,
            VisualConfig::default(),
            Path::new("/tmp"),
            &executor,
        );

        let mut config_file = NamedTempFile::new().unwrap();
        writeln!(config_file, "[theme]").unwrap();
        writeln!(config_file, "file = \"../outside.toml\"").unwrap();
        config_file.flush().unwrap();

        handle_config_change_event(
            &mut config,
            &mut executor,
            &mut runtime_state,
            config_file.path(),
        );

        assert_eq!(config.theme.file, "../outside.toml");
        assert!(
            runtime_state
                .flash_message
                .as_deref()
                .is_some_and(|msg| msg.contains("Invalid theme.file '../outside.toml'"))
        );
        assert!(executor.status_alert().is_some_and(|alert| {
            alert
                .message
                .contains("Invalid theme.file '../outside.toml'")
        }));
    }

    #[test]
    fn process_background_tick_localizes_conflict_block_alert_message() {
        let temp_dir = tempfile::tempdir().unwrap();
        Repository::init(temp_dir.path()).unwrap();

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);

        let worker = GitWorker::new(temp_dir.path().to_path_buf(), 3600).unwrap();
        worker.send_operation_error(GitOperationError::blocked_conflict(
            GitOperation::Pull,
            "kb",
            "merge_in_progress",
        ));

        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            &link_index,
            Some(&worker),
        );

        let alert = executor
            .status_alert()
            .expect("git conflict alert expected");
        assert!(
            alert
                .message
                .contains("Merge in progress - resolve conflicts before editing"),
            "conflict block detail must be localized in user-facing alert"
        );
        assert!(!alert.message.contains("merge_in_progress"));
        worker.shutdown();
    }
}
