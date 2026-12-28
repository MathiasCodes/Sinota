use crate::app::main_loop_helpers::{
    RegistryActionDispatchEvaluation, build_command_list_entries_with_capabilities,
    detect_link_for_statusbar, ensure_active_stream_date_loaded_for_follow,
    evaluate_focused_registry_action_for_dispatch,
    should_reset_wheel_scroll_suppression_for_command,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::types::BoundaryDirection;
use crate::core::commands::{Command, CommandExecutor, StatusAlertLevel};
use crate::core::config::AppConfig;
use crate::core::git::GitWorker;
use crate::core::logging::LogLevel;
use crate::core::move_to_workspace::build_recursive_linked_page_tree;
use crate::core::persistence::{SaveWarning, save_dirty_pages};
use crate::core::view_mode::{StreamCursorContext, ViewMode};
use crate::ui::command_list::CommandListState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};
use crate::ui::keymap_config::{ExecutableDescriptor, command_registry_entry};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::table_editor::TableEditorState;
use crate::ui::tui::{KeyAction, Keymap, KeymapDialog};
use crate::ui::workspace_switcher::WorkspaceSwitcherState;
use std::path::{Path, PathBuf};

use super::autocomplete::record_recent_target_if_eligible;
use crate::app::runtime::recovery_store::store_before_saving_all;
use crate::app::runtime::save_alert::show_notice;
use crate::app::runtime::save_failure::{SaveBoundary, report_save_failures};
use crate::app::runtime::save_pipeline::flush_autosave_pipeline;

const STATUS_BAR_HEIGHT: usize = 3;

pub(crate) enum CommandDispatchOutcome {
    Handled,
    Quit,
}

#[allow(clippy::too_many_arguments)] // Mirrors the root command route's owner-state bindings.
pub(crate) fn dispatch_terminal_paste(
    payload: String,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    command_list: &mut CommandListState,
    workspace_switcher: &mut WorkspaceSwitcherState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    workspace_recent: &[PathBuf],
    workspace_dir: &Path,
    config: &AppConfig,
    git_worker: Option<&GitWorker>,
    current_wrap_width: usize,
    should_render: &mut bool,
) -> CommandDispatchOutcome {
    executor.set_pending_terminal_paste_payload(None);

    if runtime_state.code_copy_chooser.is_some()
        || runtime_state.template_picker.is_some()
        || rename_page_dialog.is_open()
        || delete_page_dialog.is_open()
        || move_page_dialog.is_open()
        || workspace_switcher.is_open()
        || command_list.is_open()
        || runtime_state.table_editor.is_some()
        || quick_open.is_open()
        || runtime_state.page_search.is_open()
        || executor.page_link_autocomplete.is_some()
        || executor.tag_autocomplete.is_some()
        || executor.property_autocomplete.is_some()
    {
        return CommandDispatchOutcome::Handled;
    }

    let command = match executor.editor_mode() {
        crate::core::commands::EditorMode::Edit { .. } => Command::PasteFromClipboard,
        crate::core::commands::EditorMode::Select { .. } => Command::PasteBlocksFromClipboard,
        crate::core::commands::EditorMode::Visual { .. } => return CommandDispatchOutcome::Handled,
    };

    executor.set_pending_terminal_paste_payload(Some(payload));
    let outcome = dispatch_key_action(
        KeyAction::Command(command),
        keymap,
        executor,
        runtime_state,
        quick_open,
        command_list,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        workspace_recent,
        workspace_dir,
        config,
        git_worker,
        current_wrap_width,
        should_render,
    );
    executor.set_pending_terminal_paste_payload(None);
    outcome
}

#[allow(clippy::too_many_arguments)] // Shared command/action execution hub
pub(crate) fn dispatch_key_action(
    action: KeyAction,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    command_list: &mut CommandListState,
    workspace_switcher: &mut WorkspaceSwitcherState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    workspace_recent: &[PathBuf],
    workspace_dir: &Path,
    config: &AppConfig,
    git_worker: Option<&GitWorker>,
    current_wrap_width: usize,
    should_render: &mut bool,
) -> CommandDispatchOutcome {
    let dialog = if delete_page_dialog.is_open() {
        KeymapDialog::DeleteConfirmation
    } else if move_page_dialog.is_open() {
        KeymapDialog::MovePageToWorkspace
    } else {
        KeymapDialog::None
    };
    let dispatch_evaluation = evaluate_focused_registry_action_for_dispatch(
        &action,
        executor,
        runtime_state.table_editor.is_some(),
        &runtime_state.page_search,
        dialog,
    );
    if let RegistryActionDispatchEvaluation::Rejected(message) = dispatch_evaluation {
        runtime_state.flash_message = Some(message);
        runtime_state.flash_pending_clear = true;
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }

    match action {
        KeyAction::Quit => CommandDispatchOutcome::Quit,
        KeyAction::OpenQuickOpen => {
            keymap.clear_pending();
            quick_open.open(&executor.document);
            CommandDispatchOutcome::Handled
        }
        KeyAction::OpenWorkspaceSwitcher => {
            keymap.clear_pending();
            workspace_switcher.open(workspace_recent.to_vec());
            CommandDispatchOutcome::Handled
        }
        KeyAction::OpenTemplatePicker => {
            keymap.clear_pending();
            runtime_state.template_picker = Some(
                crate::ui::template_picker::TemplatePickerState::new(&executor.document),
            );
            *should_render = true;
            CommandDispatchOutcome::Handled
        }
        KeyAction::OpenCommandList => {
            keymap.clear_pending();
            let link_info = detect_link_for_statusbar(executor);
            let RegistryActionDispatchEvaluation::Permitted(capabilities) = dispatch_evaluation
            else {
                unreachable!("OpenCommandList is an ordinary registry action");
            };
            let entries = build_command_list_entries_with_capabilities(
                keymap,
                executor.editor_mode().clone(),
                executor.selected_block().is_some(),
                &executor.view_mode,
                &link_info,
                runtime_state.table_editor.is_some(),
                &capabilities,
            );
            command_list.open(entries);
            CommandDispatchOutcome::Handled
        }
        KeyAction::Command(cmd) => {
            keymap.clear_pending();
            if matches!(cmd, Command::CopyCodeBlockToClipboard) {
                let source_info = match executor.editor_mode() {
                    crate::core::commands::EditorMode::Edit { cursor, .. } => {
                        Some((cursor.block_id, Some(cursor.byte_offset)))
                    }
                    crate::core::commands::EditorMode::Select {
                        selected_block: Some(block_id),
                        multi_block_selection: None,
                        ..
                    } => Some((block_id, None)),
                    _ => None,
                };
                if let Some((block_id, cursor_offset)) = source_info
                    && let Some(block) = executor.document.get_block(&block_id)
                {
                    let source = block.text.to_string();
                    let candidates = crate::core::code_block::code_occurrences(&source);
                    let cursor_matches = cursor_offset.is_some_and(|offset| {
                        crate::core::code_block::code_occurrence_at_offset(
                            &candidates,
                            &source,
                            offset,
                        )
                        .is_some()
                    });
                    if candidates.len() > 1 && !cursor_matches {
                        runtime_state.code_copy_chooser =
                            crate::ui::code_copy_chooser::CodeCopyChooserState::new(
                                block_id, &source,
                            );
                        if let Some(chooser) = runtime_state.code_copy_chooser.as_mut() {
                            let terminal_height =
                                runtime_state.last_viewport_area.height.saturating_add(3);
                            chooser.set_viewport_height(
                                crate::app::runtime::render_cycle::chooser_viewport_height(
                                    ratatui::prelude::Rect::new(0, 0, 0, terminal_height),
                                ),
                            );
                        }
                        *should_render = true;
                        return CommandDispatchOutcome::Handled;
                    }
                }
            }
            dispatch_command_action(
                cmd,
                executor,
                runtime_state,
                quick_open,
                rename_page_dialog,
                delete_page_dialog,
                move_page_dialog,
                workspace_dir,
                config,
                git_worker,
                current_wrap_width,
                should_render,
            )
        }
        KeyAction::None => CommandDispatchOutcome::Handled,
    }
}

#[allow(clippy::too_many_arguments)] // Command dispatch hub needs access to all UI components
pub(crate) fn dispatch_command_key_event(
    normalized: &NormalizedKey,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    command_list: &mut CommandListState,
    workspace_switcher: &mut WorkspaceSwitcherState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    workspace_recent: &[PathBuf],
    workspace_dir: &Path,
    config: &AppConfig,
    git_worker: Option<&GitWorker>,
    current_wrap_width: usize,
    should_render: &mut bool,
) -> CommandDispatchOutcome {
    if let Some(picker) = runtime_state.template_picker.as_mut() {
        let plain = !normalized.modifiers.ctrl && !normalized.modifiers.alt;
        match normalized.code {
            NormalizedKeyCode::Escape if picker.escape() => {
                runtime_state.template_picker = None;
            }
            NormalizedKeyCode::Up => picker.move_selection(-1),
            NormalizedKeyCode::Down => picker.move_selection(1),
            NormalizedKeyCode::PageUp => picker.select_page(-1, 8),
            NormalizedKeyCode::PageDown => picker.select_page(1, 8),
            NormalizedKeyCode::Backspace if plain => picker.backspace_filter_char(),
            NormalizedKeyCode::Delete if plain => picker.delete_filter_char(),
            NormalizedKeyCode::Left if plain => picker.move_filter_left(),
            NormalizedKeyCode::Right if plain => picker.move_filter_right(),
            NormalizedKeyCode::Home if plain => picker.move_filter_home(),
            NormalizedKeyCode::End if plain => picker.move_filter_end(),
            NormalizedKeyCode::Char(ch) if plain && is_printable_char(ch) => {
                picker.insert_filter_char(ch)
            }
            NormalizedKeyCode::Enter => {
                let reference = picker.selected_reference().cloned();
                if let Some(reference) = reference {
                    runtime_state.template_picker = None;
                    return dispatch_key_action(
                        KeyAction::Command(Command::ApplyTemplate {
                            template: reference,
                        }),
                        keymap,
                        executor,
                        runtime_state,
                        quick_open,
                        command_list,
                        workspace_switcher,
                        rename_page_dialog,
                        delete_page_dialog,
                        move_page_dialog,
                        workspace_recent,
                        workspace_dir,
                        config,
                        git_worker,
                        current_wrap_width,
                        should_render,
                    );
                }
            }
            _ => {}
        }
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }

    if let Some(chooser) = runtime_state.code_copy_chooser.as_mut() {
        match normalized.code {
            NormalizedKeyCode::Escape => runtime_state.code_copy_chooser = None,
            NormalizedKeyCode::Up => chooser.move_selection(-1),
            NormalizedKeyCode::Down => chooser.move_selection(1),
            NormalizedKeyCode::PageUp => chooser.page(-1),
            NormalizedKeyCode::PageDown => chooser.page(1),
            NormalizedKeyCode::Enter => {
                let source_id = chooser.source_block();
                let current_source = executor
                    .document
                    .get_block(&source_id)
                    .map(|block| block.text.to_string());
                let outcome = chooser.confirm(current_source.as_deref());
                runtime_state.code_copy_chooser = None;
                match outcome {
                    crate::ui::code_copy_chooser::CodeCopyChooserOutcome::Confirmed(text) => {
                        if text.is_empty() {
                            executor.set_status_warning(
                                rust_i18n::t!("clipboard.alert.empty_code_snippet").to_string(),
                            );
                        } else if let Err(error) = crate::core::clipboard::set_text(&text) {
                            executor.set_status_error(format!(
                                "{}: {}",
                                rust_i18n::t!("clipboard.alert.copy_code_block_failed"),
                                error.message()
                            ));
                        }
                    }
                    crate::ui::code_copy_chooser::CodeCopyChooserOutcome::Stale => {
                        executor.set_status_warning(
                            rust_i18n::t!("clipboard.alert.stale_code_source").to_string(),
                        );
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }
    let has_link = detect_link_for_statusbar(executor).is_some();
    let table_editor_editing = runtime_state
        .table_editor
        .as_ref()
        .is_some_and(|editor| editor.editing);
    let context = crate::ui::tui::KeymapContext::from_executor(
        executor,
        has_link,
        runtime_state.table_editor.is_some(),
        table_editor_editing,
    );
    let action = keymap.map_with_full_context(normalized, &context);

    dispatch_key_action(
        action,
        keymap,
        executor,
        runtime_state,
        quick_open,
        command_list,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        workspace_recent,
        workspace_dir,
        config,
        git_worker,
        current_wrap_width,
        should_render,
    )
}

#[allow(clippy::too_many_arguments)] // Help dialog dispatch needs runtime components to execute actions
pub(crate) fn dispatch_command_list_key_event(
    normalized: &NormalizedKey,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    command_list: &mut CommandListState,
    workspace_switcher: &mut WorkspaceSwitcherState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    workspace_recent: &[PathBuf],
    workspace_dir: &Path,
    config: &AppConfig,
    git_worker: Option<&GitWorker>,
    current_wrap_width: usize,
    should_render: &mut bool,
) -> CommandDispatchOutcome {
    keymap.clear_pending();
    if matches!(normalized.code, NormalizedKeyCode::Escape) {
        if command_list.has_active_filter() {
            command_list.clear_filter();
        } else {
            command_list.close();
        }
        return CommandDispatchOutcome::Handled;
    }

    let context = crate::ui::tui::KeymapContext::from_executor(
        executor,
        detect_link_for_statusbar(executor).is_some(),
        false,
        false,
    );
    let toggles_dialog = matches!(
        keymap.map_direct_with_full_context(normalized, &context),
        KeyAction::OpenCommandList
    );
    if toggles_dialog {
        command_list.close();
        return CommandDispatchOutcome::Handled;
    }

    match (&normalized.code, &normalized.modifiers) {
        (NormalizedKeyCode::Up, _) => {
            command_list.select_previous();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Down, _) => {
            command_list.select_next();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::PageUp, _) => {
            command_list.page_up();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::PageDown, _) => {
            command_list.page_down();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Home, m) if !m.ctrl && !m.alt && !m.shift => {
            command_list.move_filter_home();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::End, m) if !m.ctrl && !m.alt && !m.shift => {
            command_list.move_filter_end();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Home, m) if m.ctrl && !m.alt && !m.shift => {
            command_list.go_home();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::End, m) if m.ctrl && !m.alt && !m.shift => {
            command_list.go_end();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Left, m) if !m.ctrl && !m.alt && !m.shift => {
            command_list.move_filter_left();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Right, m) if !m.ctrl && !m.alt && !m.shift => {
            command_list.move_filter_right();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Delete, m) if !m.ctrl && !m.alt => {
            command_list.delete_filter_char();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Backspace, m) if !m.ctrl && !m.alt => {
            command_list.backspace_filter_char();
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Enter, m) if !m.ctrl && !m.alt && !m.shift => {
            if let Some(action) = command_list.selected_action() {
                command_list.close();
                if matches!(action, KeyAction::OpenCommandList) {
                    return CommandDispatchOutcome::Handled;
                }
                return dispatch_key_action(
                    action,
                    keymap,
                    executor,
                    runtime_state,
                    quick_open,
                    command_list,
                    workspace_switcher,
                    rename_page_dialog,
                    delete_page_dialog,
                    move_page_dialog,
                    workspace_recent,
                    workspace_dir,
                    config,
                    git_worker,
                    current_wrap_width,
                    should_render,
                );
            }
            return CommandDispatchOutcome::Handled;
        }
        (NormalizedKeyCode::Char(c), m) if !m.ctrl && !m.alt && is_printable_char(*c) => {
            command_list.insert_filter_char(*c);
            return CommandDispatchOutcome::Handled;
        }
        _ => {}
    }

    CommandDispatchOutcome::Handled
}

#[allow(clippy::too_many_arguments)] // Command action requires access to executor and multiple dialogs
fn dispatch_command_action(
    mut cmd: Command,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    workspace_dir: &Path,
    config: &AppConfig,
    git_worker: Option<&GitWorker>,
    current_wrap_width: usize,
    should_render: &mut bool,
) -> CommandDispatchOutcome {
    let mut opened_lifecycle_dialog = false;

    if matches!(cmd, Command::OpenTaskDueDialog) {
        if runtime_state.task_priority_dialog.is_some() {
            return CommandDispatchOutcome::Handled;
        }
        let source = executor.selected_tasks_overview_source();
        if let Some((page, block_id)) = source {
            if let Some(block) = executor.document.get_block(&block_id) {
                let original_text = block.text.to_string();
                let metadata = crate::core::format::parse_task_metadata(&original_text);
                if metadata
                    .as_ref()
                    .is_some_and(|metadata| metadata.due_error.is_some())
                {
                    runtime_state.flash_message =
                        Some(rust_i18n::t!("dialogs.task_due.invalid_source").to_string());
                    runtime_state.flash_pending_clear = true;
                    *should_render = true;
                    return CommandDispatchOutcome::Handled;
                }
                let linked = metadata.as_ref().is_some_and(|metadata| {
                    matches!(
                        metadata.due_syntax.as_ref(),
                        Some(crate::core::format::DueDateSyntax::Linked)
                    )
                });
                let has_due = metadata
                    .as_ref()
                    .is_some_and(|metadata| metadata.due_syntax.is_some());
                let input = metadata
                    .as_ref()
                    .and_then(|metadata| metadata.due_date)
                    .map(|date| date.format("%Y-%m-%d").to_string())
                    .unwrap_or_default();
                let cursor = input.len();
                runtime_state.task_due_dialog =
                    Some(crate::ui::task_due_dialog::TaskDueDialogState {
                        source_page: page,
                        source_block: block_id,
                        original_text: original_text.clone(),
                        task_label: original_text.lines().next().unwrap_or_default().to_string(),
                        input,
                        cursor,
                        linked,
                        has_due,
                        remove_focused: false,
                    });
            } else {
                runtime_state.flash_message =
                    Some(rust_i18n::t!("dialogs.task_due.stale").to_string());
                runtime_state.flash_pending_clear = true;
            }
        } else {
            runtime_state.flash_message =
                Some(rust_i18n::t!("dialogs.task_due.no_selected_task").to_string());
            runtime_state.flash_pending_clear = true;
        }
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }

    if matches!(cmd, Command::OpenTaskPriorityDialog) {
        if runtime_state.task_due_dialog.is_some() {
            return CommandDispatchOutcome::Handled;
        }
        if let Some((page, block_id)) = executor.selected_tasks_overview_source() {
            if let Some(block) = executor.document.get_block(&block_id) {
                let original_text = block.text.to_string();
                let metadata = crate::core::format::parse_task_metadata(&original_text);
                if metadata
                    .as_ref()
                    .is_none_or(|metadata| metadata.priority_error.is_some())
                {
                    runtime_state.flash_message =
                        Some(rust_i18n::t!("dialogs.task_priority.invalid_source").to_string());
                    runtime_state.flash_pending_clear = true;
                } else {
                    let priority = metadata
                        .and_then(|metadata| metadata.priority)
                        .unwrap_or(crate::core::format::TaskPriority::Normal);
                    let selected_index = match priority {
                        crate::core::format::TaskPriority::High => 0,
                        crate::core::format::TaskPriority::Normal => 1,
                        crate::core::format::TaskPriority::Low => 2,
                    };
                    runtime_state.task_priority_dialog =
                        Some(crate::ui::task_priority_dialog::TaskPriorityDialogState {
                            source_page: page,
                            source_block: block_id,
                            original_text: original_text.clone(),
                            task_label: original_text
                                .lines()
                                .next()
                                .unwrap_or_default()
                                .to_string(),
                            original_priority: priority,
                            selected_index,
                        });
                }
            } else {
                runtime_state.flash_message =
                    Some(rust_i18n::t!("dialogs.task_priority.stale").to_string());
                runtime_state.flash_pending_clear = true;
            }
        } else {
            runtime_state.flash_message =
                Some(rust_i18n::t!("dialogs.task_priority.no_selected_task").to_string());
            runtime_state.flash_pending_clear = true;
        }
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }

    if matches!(cmd, Command::OpenPageSearch) {
        let opened = runtime_state.page_search.open(executor);
        if opened {
            runtime_state.wrap_cache.clear();
            runtime_state.viewport.invalidate_cache();
            *should_render = true;
        }
        return CommandDispatchOutcome::Handled;
    }

    if matches!(cmd, Command::FindNextMatch) {
        if runtime_state.page_search.find_next(executor) {
            runtime_state.wrap_cache.clear();
            runtime_state.viewport.invalidate_cache();
            *should_render = true;
        }
        runtime_state.page_search.sync_view(executor);
        return CommandDispatchOutcome::Handled;
    }

    if matches!(cmd, Command::FindPreviousMatch) {
        if runtime_state.page_search.find_previous(executor) {
            runtime_state.wrap_cache.clear();
            runtime_state.viewport.invalidate_cache();
            *should_render = true;
        }
        runtime_state.page_search.sync_view(executor);
        return CommandDispatchOutcome::Handled;
    }

    if move_page_dialog.is_open() {
        match cmd {
            Command::MovePageToWorkspaceSelectAllLinkedPages => {
                move_page_dialog.select_all_linked_pages();
                *should_render = true;
                return CommandDispatchOutcome::Handled;
            }
            Command::MovePageToWorkspaceDeselectAllLinkedPages => {
                move_page_dialog.deselect_all_linked_pages();
                *should_render = true;
                return CommandDispatchOutcome::Handled;
            }
            _ => {}
        }
    }

    if matches!(cmd, Command::OpenRenamePageDialog) {
        if let ViewMode::SinglePage(page_key) = &executor.view_mode {
            if page_key.is_journal() {
                runtime_state.flash_message =
                    Some(rust_i18n::t!("dialogs.rename_page.journal_not_supported").to_string());
                runtime_state.flash_pending_clear = true;
            } else if let Some(page) = executor.document.get_page(page_key) {
                rename_page_dialog.open(
                    page.key.clone(),
                    page.display_name.clone(),
                    &executor.document,
                );
            }
        }
        opened_lifecycle_dialog = true;
    }

    if !opened_lifecycle_dialog && matches!(cmd, Command::OpenDeletePageDialog) {
        let delete_target = match &executor.view_mode {
            ViewMode::SinglePage(page_key) => Some(page_key.clone()),
            ViewMode::JournalStream { .. } => match executor.stream_cursor_context() {
                StreamCursorContext::Backlinks { host_page_key } => Some(host_page_key.clone()),
                StreamCursorContext::MainContent => {
                    executor.active_block_id().and_then(|block_id| {
                        executor
                            .document
                            .find_page_of_block(&block_id)
                            .map(|page| page.key.clone())
                    })
                }
            },
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => None,
        };

        if let Some(page_key) = delete_target
            && let Some(page) = executor.document.get_page(&page_key)
        {
            delete_page_dialog.open(page.display_name.clone(), page.key.is_journal());
        }
        opened_lifecycle_dialog = true;
    }

    if !opened_lifecycle_dialog && matches!(cmd, Command::OpenMovePageToWorkspaceDialog) {
        if let ViewMode::SinglePage(page_key) = &executor.view_mode {
            if page_key.is_journal() {
                runtime_state.flash_message = Some(
                    rust_i18n::t!("dialogs.move_page_to_workspace.journal_not_supported")
                        .to_string(),
                );
                runtime_state.flash_pending_clear = true;
            } else if let Some(page) = executor.document.get_page(page_key) {
                let linked_page_tree = {
                    let link_index = executor.link_index().borrow();
                    build_recursive_linked_page_tree(&executor.document, &link_index, page_key)
                };
                move_page_dialog.open(
                    page.display_name.clone(),
                    workspace_dir.to_path_buf(),
                    &config.persistence.pages_directory,
                    &linked_page_tree,
                );
            }
        }
        opened_lifecycle_dialog = true;
    }

    if opened_lifecycle_dialog {
        *should_render = true;
        return CommandDispatchOutcome::Handled;
    }

    if should_reset_wheel_scroll_suppression_for_command(&cmd) {
        let _ = ensure_active_stream_date_loaded_for_follow(executor);
        runtime_state.wheel_scroll_suppressed_target = None;
    }

    if matches!(cmd, Command::OpenTableEditor { .. }) {
        cmd = match command_registry_entry("open_table_editor")
            .expect("open_table_editor is a required registry command")
            .descriptor
            .materialize(current_wrap_width)
        {
            ExecutableDescriptor::Core(command @ Command::OpenTableEditor { .. }) => command,
            _ => unreachable!("open_table_editor must materialize to its core command"),
        };
    }

    let previous_target = executor.current_view_target();
    let mut execution =
        crate::app::runtime::command_execution::execute_command(&cmd, executor, runtime_state);
    crate::app::runtime::command_execution::log_command_end(&execution);
    if let Some(outcome) = execution.result.template_outcome {
        let key = match outcome {
            crate::core::commands::TemplateOutcome::UnresolvedReference => {
                "templates.warning.unresolved_reference"
            }
            crate::core::commands::TemplateOutcome::IneligibleActiveBlock => {
                "templates.warning.ineligible_active_block"
            }
            crate::core::commands::TemplateOutcome::EmptyTemplate => {
                "templates.warning.empty_template"
            }
            crate::core::commands::TemplateOutcome::InvalidPlaceholder => {
                "templates.warning.invalid_placeholder"
            }
        };
        runtime_state.flash_message = Some(rust_i18n::t!(key).to_string());
        runtime_state.flash_pending_clear = true;
    }
    let result = &execution.result;

    match &cmd {
        Command::ScrollReferencePaneUp if result.success => {
            runtime_state.extend_inactive_stream_after_scroll(executor, BoundaryDirection::Newest)
        }
        Command::ScrollReferencePaneDown if result.success => {
            runtime_state.extend_inactive_stream_after_scroll(executor, BoundaryDirection::Oldest)
        }
        _ => {}
    }

    if result.success && matches!(cmd, Command::FocusOtherPane) {
        runtime_state.activate_pane_render_state(executor.pane_state.active_pane());
    }
    if result.success && matches!(cmd, Command::CloseReferencePane) {
        runtime_state.close_reference_pane_render_state();
    }

    if result.success {
        if should_record_quick_open_recent_target(&cmd, &previous_target, executor)
            && let Err(error) =
                record_recent_target_if_eligible(executor, quick_open, workspace_dir)
        {
            runtime_state.flash_message = Some(format!(
                "Warning: Could not save Quick Open history: {}",
                error
            ));
            runtime_state.flash_pending_clear = true;
        }

        match cmd {
            Command::GitCommit | Command::GitFetch | Command::GitPullRebase => {
                flush_autosave_pipeline(config, executor, runtime_state, git_worker);
                let warnings =
                    store_before_saving_all(config, workspace_dir, executor, runtime_state);
                match save_dirty_pages(&mut executor.document, workspace_dir, config) {
                    Err(e) => {
                        crate::log_event!(
                            LogLevel::Warn,
                            "GIT_SAVE_FAILED",
                            "error" => format!("{}", e)
                        );
                    }
                    Ok(mut report) => {
                        report.extend_warnings(warnings);
                        runtime_state.last_change_time = None;
                        for conflict in &report.conflicts {
                            crate::app::runtime::conflict_resolution::register_save_conflict(
                                runtime_state,
                                &conflict.page_key,
                                conflict.kind,
                            );
                        }
                        if report.warnings.iter().any(|warning| {
                            matches!(warning, SaveWarning::RepairedFrontmatterChildren { .. })
                        }) {
                            show_notice(
                                executor,
                                runtime_state,
                                StatusAlertLevel::Warning,
                                rust_i18n::t!("persistence.alert.frontmatter_children_repaired")
                                    .to_string(),
                            );
                        }
                        // Autosave goes on retrying the failed pages.
                        report_save_failures(
                            executor,
                            runtime_state,
                            &report.failed,
                            SaveBoundary::GitCommand,
                        );
                    }
                }

                let is_running = git_worker.as_ref().map(|w| w.get_running_flag());
                let trigger_sender = git_worker.as_ref().map(|w| w.get_trigger_sender());
                let status_sender = git_worker.as_ref().map(|w| w.get_status_sender());

                match cmd {
                    Command::GitCommit => {
                        use crate::core::git::execute_commit_with_timeout;
                        let commit_message = config.git.commit_message.clone();
                        if let Err(e) = execute_commit_with_timeout(
                            workspace_dir,
                            commit_message,
                            config.git.network_timeout_seconds,
                            is_running.clone(),
                            trigger_sender.clone(),
                            status_sender.clone(),
                        ) {
                            crate::log_event!(
                                LogLevel::Warn,
                                "GIT_COMMIT_PUSH_FAILED",
                                "error" => e.message
                            );
                        }
                    }
                    Command::GitFetch => {
                        use crate::core::git::execute_fetch_with_timeout;
                        if let Err(e) = execute_fetch_with_timeout(
                            workspace_dir,
                            config.git.network_timeout_seconds,
                            is_running.clone(),
                            trigger_sender.clone(),
                            status_sender.clone(),
                        ) {
                            crate::log_event!(
                                LogLevel::Warn,
                                "GIT_FETCH_FAILED",
                                "error" => e.message
                            );
                        }
                    }
                    Command::GitPullRebase => {
                        use crate::core::git::execute_pull_rebase_with_timeout;
                        if let Err(e) = execute_pull_rebase_with_timeout(
                            workspace_dir,
                            config.git.network_timeout_seconds,
                            is_running.clone(),
                            trigger_sender.clone(),
                            status_sender.clone(),
                        ) {
                            crate::log_event!(
                                LogLevel::Warn,
                                "GIT_PULL_REBASE_FAILED",
                                "error" => e.message
                            );
                        }
                    }
                    _ => unreachable!(),
                }

                if let Some(worker) = git_worker {
                    worker.trigger_check();
                }
            }
            _ => {}
        }
    }

    crate::app::runtime::command_execution::integrate_command_result(
        &cmd,
        &execution,
        executor,
        runtime_state,
    );

    if let Some(table_editor_data) = execution.result.table_editor_data.take() {
        let mut table_editor =
            TableEditorState::open(*table_editor_data, config.visual.table.clone());
        table_editor.set_terminal_height(
            runtime_state.last_viewport_area.height as usize + STATUS_BAR_HEIGHT,
        );
        runtime_state.table_editor = Some(table_editor);
    }

    if execution.result.success
        && matches!(cmd, Command::Home)
        && matches!(
            executor.editor_mode(),
            crate::core::commands::EditorMode::Select { .. }
        )
        && matches!(executor.view_mode, ViewMode::JournalStream { .. })
        && let Some(scroll_top) = select_home_stream_scroll_top(executor, runtime_state)
    {
        runtime_state.viewport.set_scroll_offset(scroll_top);
    }

    crate::app::runtime::command_execution::complete_command(
        &execution,
        executor,
        runtime_state,
        should_render,
    );
    crate::app::runtime::command_execution::log_slow_command(&execution);

    if let Some(extend_cmd) = executor.check_stream_extension() {
        // A keyboard follow-up is still a productive UI command. Integrate it
        // through the shared boundary without repeating surface completion.
        crate::app::runtime::command_execution::integrate_follow_up_command(
            &extend_cmd,
            executor,
            runtime_state,
        );
    }

    CommandDispatchOutcome::Handled
}

fn should_record_quick_open_recent_target(
    cmd: &Command,
    previous_target: &crate::core::view_state::ViewTarget,
    executor: &CommandExecutor,
) -> bool {
    let current_target = executor.current_view_target();
    match cmd {
        Command::OpenPageByName { .. } | Command::OpenTasksOverview => true,
        Command::OpenPageAndJumpToBlock { .. }
        | Command::OpenTaskSourceFromSelection
        | Command::FollowLink
        | Command::NavigateBack
        | Command::NavigateForward
        | Command::ToggleJournalStream
        | Command::OpenTodayJournal
        | Command::OpenJournalAtDate { .. }
        | Command::JumpToJournalDate { .. } => current_target != *previous_target,
        _ => false,
    }
}

fn select_home_stream_scroll_top(
    executor: &CommandExecutor,
    runtime_state: &AppRuntimeState,
) -> Option<usize> {
    let selected_block = executor.selected_block()?;
    let host_date =
        match executor.stream_cursor_context() {
            StreamCursorContext::Backlinks { host_page_key } => {
                crate::core::view_mode::parse_journal_date(host_page_key.as_str())?
            }
            StreamCursorContext::MainContent => executor
                .document
                .find_page_of_block(&selected_block)
                .and_then(|page| crate::core::view_mode::parse_journal_date(page.key.as_str()))?,
        };

    runtime_state.last_stream_rows.iter().position(|row| {
        matches!(
            row,
            crate::ui::renderer::StreamVisualRow::DateHeader { date, .. } if *date == host_date
        )
    })
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod commands_tests;

#[cfg(test)]
#[path = "stream_backlink_select_tests.rs"]
mod stream_backlink_select_tests;
