use crate::app::main_loop_helpers::{
    RegistryActionDispatchEvaluation, evaluate_focused_registry_action_for_dispatch,
};
use crate::app::runtime::conflict_resolution::follow_renamed_page;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::view_mode::ViewMode;
use crate::core::workspace_state::WorkspaceState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogFocus, MovePageToWorkspaceDialogState,
    RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::table_editor::TableEditorState;
use crate::ui::tui::{KeyAction, Keymap, KeymapContext, KeymapDialog};
use crate::ui::workspace_switcher::{
    WorkspaceSwitchSubmit, WorkspaceSwitcherFocus, WorkspaceSwitcherState,
};
use std::path::PathBuf;

use super::autocomplete::save_quick_open_ui_state;
use crate::app::runtime::command_execution as boundary;
use crate::app::runtime::save_pipeline::flush_autosave_pipeline;

pub(crate) struct DialogDispatchContext<'a> {
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) config: &'a AppConfig,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
    pub(crate) workspace_state: &'a mut WorkspaceState,
    pub(crate) quick_open: &'a mut QuickOpenState,
    pub(crate) workspace_dir: &'a std::path::Path,
    pub(crate) workspace_state_path: &'a std::path::Path,
    pub(crate) rename_page_dialog: &'a mut RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a mut DeletePageDialogState,
    pub(crate) move_page_dialog: &'a mut MovePageToWorkspaceDialogState,
    pub(crate) workspace_switcher: &'a mut WorkspaceSwitcherState,
    pub(crate) pending_workspace_switch: &'a mut Option<PathBuf>,
    pub(crate) should_quit: &'a mut bool,
}

pub(crate) fn consume_plain_escape_for_dialogs(
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    table_editor: Option<&mut TableEditorState>,
) -> bool {
    if rename_page_dialog.is_open() {
        rename_page_dialog.close();
        true
    } else if delete_page_dialog.is_open() {
        delete_page_dialog.close();
        true
    } else if move_page_dialog.is_open() {
        move_page_dialog.close();
        true
    } else if let Some(table_editor) = table_editor {
        if table_editor.is_open() && table_editor.editing {
            table_editor.cancel_cell_edit();
            return true;
        }
        false
    } else {
        false
    }
}

pub(crate) fn dispatch_task_due_dialog_key_event(
    normalized: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    if runtime_state.task_due_dialog.is_none() {
        return false;
    }
    let mut command = None;
    {
        let dialog = runtime_state.task_due_dialog.as_mut().unwrap();
        match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Escape, _) => {
                runtime_state.task_due_dialog = None;
                return true;
            }
            (NormalizedKeyCode::Tab, _) => dialog.remove_focused = !dialog.remove_focused,
            (NormalizedKeyCode::Left, modifiers) if !modifiers.ctrl && !modifiers.alt => {
                dialog.move_left();
            }
            (NormalizedKeyCode::Right, modifiers) if !modifiers.ctrl && !modifiers.alt => {
                dialog.move_right();
            }
            (NormalizedKeyCode::Home, modifiers) if !modifiers.ctrl && !modifiers.alt => {
                dialog.move_home();
            }
            (NormalizedKeyCode::End, modifiers) if !modifiers.ctrl && !modifiers.alt => {
                dialog.move_end();
            }
            (NormalizedKeyCode::Backspace, _) if !dialog.remove_focused => dialog.backspace(),
            (NormalizedKeyCode::Char(ch), modifiers)
                if !dialog.remove_focused && !modifiers.ctrl && !modifiers.alt =>
            {
                dialog.insert_char(*ch);
            }
            (NormalizedKeyCode::Enter, modifiers) if !modifiers.ctrl && !modifiers.alt => {
                let due_date = if dialog.remove_focused {
                    if !dialog.has_due {
                        return true;
                    }
                    None
                } else {
                    let Some(date) = dialog.valid_date() else {
                        return true;
                    };
                    if executor.selected_tasks_overview_source()
                        == Some((dialog.source_page.clone(), dialog.source_block))
                        && executor
                            .document
                            .get_block(&dialog.source_block)
                            .is_some_and(|block| block.text.to_string() == dialog.original_text)
                        && crate::core::format::parse_task_metadata(&dialog.original_text)
                            .and_then(|metadata| metadata.due_date)
                            == Some(date)
                    {
                        runtime_state.task_due_dialog = None;
                        return true;
                    }
                    Some(date)
                };
                command = Some(Command::SetTaskDue {
                    source_page: dialog.source_page.clone(),
                    source_block: dialog.source_block,
                    due_date,
                    original_text: dialog.original_text.clone(),
                });
            }
            _ => {}
        }
    }
    if let Some(command) = command {
        let execution = boundary::execute_command(&command, executor, runtime_state);
        boundary::integrate_command_result(&command, &execution, executor, runtime_state);
        let mut should_render = false;
        boundary::complete_command(&execution, executor, runtime_state, &mut should_render);
        if execution.result.success {
            runtime_state.task_due_dialog = None;
        } else {
            runtime_state.flash_message = Some(rust_i18n::t!("dialogs.task_due.stale").to_string());
            runtime_state.flash_pending_clear = true;
        }
    }
    true
}

pub(crate) fn dispatch_task_priority_dialog_key_event(
    normalized: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    if runtime_state.task_priority_dialog.is_none() {
        return false;
    }
    match (&normalized.code, &normalized.modifiers) {
        (NormalizedKeyCode::Escape, _) => {
            runtime_state.task_priority_dialog = None;
        }
        (NormalizedKeyCode::Up, modifiers) if !modifiers.ctrl && !modifiers.alt => runtime_state
            .task_priority_dialog
            .as_mut()
            .unwrap()
            .move_up(),
        (NormalizedKeyCode::Down, modifiers) if !modifiers.ctrl && !modifiers.alt => runtime_state
            .task_priority_dialog
            .as_mut()
            .unwrap()
            .move_down(),
        (NormalizedKeyCode::Enter, modifiers)
            if !modifiers.ctrl && !modifiers.alt && !modifiers.shift =>
        {
            let (page, block, original_text, original_priority, priority) = {
                let dialog = runtime_state.task_priority_dialog.as_ref().unwrap();
                (
                    dialog.source_page.clone(),
                    dialog.source_block,
                    dialog.original_text.clone(),
                    dialog.original_priority,
                    dialog.selected_priority(),
                )
            };
            let current_source =
                executor.selected_tasks_overview_source() == Some((page.clone(), block));
            let current_text = executor
                .document
                .get_block(&block)
                .is_some_and(|source| source.text.to_string() == original_text);
            if !current_source || !current_text {
                runtime_state.flash_message =
                    Some(rust_i18n::t!("dialogs.task_priority.stale").to_string());
                runtime_state.flash_pending_clear = true;
                return true;
            }
            if priority == original_priority {
                runtime_state.task_priority_dialog = None;
                return true;
            }
            let command = Command::SetTaskPriority {
                source_page: page,
                source_block: block,
                priority,
                original_text,
            };
            let execution = boundary::execute_command(&command, executor, runtime_state);
            boundary::integrate_command_result(&command, &execution, executor, runtime_state);
            let mut should_render = false;
            boundary::complete_command(&execution, executor, runtime_state, &mut should_render);
            if execution.result.success {
                runtime_state.task_priority_dialog = None;
            } else {
                runtime_state.flash_message =
                    Some(rust_i18n::t!("dialogs.task_priority.stale").to_string());
                runtime_state.flash_pending_clear = true;
            }
        }
        _ => {}
    }
    true
}

pub(crate) fn dispatch_task_due_dialog_paste(
    payload: &str,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    if runtime_state.task_priority_dialog.is_some() {
        return true;
    }
    let Some(dialog) = runtime_state.task_due_dialog.as_mut() else {
        return false;
    };
    if !dialog.remove_focused {
        dialog.insert_text(payload);
    }
    true
}

pub(crate) fn task_dialog_owns_mouse(runtime_state: &AppRuntimeState) -> bool {
    task_property_dialog_is_open(runtime_state)
}

pub(crate) fn task_property_dialog_is_open(runtime_state: &AppRuntimeState) -> bool {
    runtime_state.task_due_dialog.is_some() || runtime_state.task_priority_dialog.is_some()
}

pub(crate) fn dispatch_dialog_key_event_with_keymap(
    normalized: &NormalizedKey,
    keymap: &Keymap,
    context: &mut DialogDispatchContext<'_>,
) -> bool {
    if context.runtime_state.task_due_dialog.is_some() {
        return dispatch_task_due_dialog_key_event(
            normalized,
            context.executor,
            context.runtime_state,
        );
    }
    if context.runtime_state.task_priority_dialog.is_some() {
        return dispatch_task_priority_dialog_key_event(
            normalized,
            context.executor,
            context.runtime_state,
        );
    }

    if context.rename_page_dialog.is_open() {
        match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Escape, _) => {
                context.rename_page_dialog.close();
            }
            (NormalizedKeyCode::Enter, m) if !m.shift && !m.ctrl && !m.alt => {
                if let Some(new_name) = context.rename_page_dialog.confirm_name() {
                    // A running autosave carries the old page key and path, so
                    // it has to be finished before the file is renamed.
                    flush_autosave_pipeline(
                        context.config,
                        context.executor,
                        context.runtime_state,
                        None,
                    );
                    let old_key = context.rename_page_dialog.current_key().cloned();
                    let new_key = PageKey::from_name(&new_name);
                    let command = Command::ConfirmRenamePage { new_name };
                    let execution = boundary::execute_command(
                        &command,
                        context.executor,
                        context.runtime_state,
                    );
                    boundary::log_command_end(&execution);
                    boundary::integrate_command_result(
                        &command,
                        &execution,
                        context.executor,
                        context.runtime_state,
                    );
                    let mut should_render = false;
                    boundary::complete_command(
                        &execution,
                        context.executor,
                        context.runtime_state,
                        &mut should_render,
                    );
                    boundary::log_slow_command(&execution);
                    let result = execution.result;
                    if result.success {
                        if let Some(old_key) = old_key {
                            follow_renamed_page(
                                context.config,
                                context.workspace_dir,
                                &context.executor.document,
                                context.runtime_state,
                                &old_key,
                                &new_key,
                            );
                        }
                        context.rename_page_dialog.close();
                    } else {
                        context.rename_page_dialog.mark_rename_failed();
                    }
                }
            }
            (NormalizedKeyCode::Backspace, _) => {
                context
                    .rename_page_dialog
                    .backspace(&context.executor.document);
            }
            (NormalizedKeyCode::Delete, m) if !m.ctrl && !m.alt => {
                context
                    .rename_page_dialog
                    .delete(&context.executor.document);
            }
            (NormalizedKeyCode::Left, m) if !m.ctrl && !m.alt && !m.shift => {
                context.rename_page_dialog.move_input_left();
            }
            (NormalizedKeyCode::Right, m) if !m.ctrl && !m.alt && !m.shift => {
                context.rename_page_dialog.move_input_right();
            }
            (NormalizedKeyCode::Home, m) if !m.ctrl && !m.alt => {
                context.rename_page_dialog.move_input_home();
            }
            (NormalizedKeyCode::End, m) if !m.ctrl && !m.alt => {
                context.rename_page_dialog.move_input_end();
            }
            (NormalizedKeyCode::Char(c), m) => {
                let is_normal_typing = !m.ctrl && !m.alt;
                let is_shift_only = m.shift && !m.ctrl && !m.alt;
                let is_altgr = m.ctrl && m.alt;

                if (is_normal_typing || is_shift_only || is_altgr) && is_printable_char(*c) {
                    context
                        .rename_page_dialog
                        .insert_char(*c, &context.executor.document);
                }
            }
            _ => {}
        }

        return true;
    }

    if context.delete_page_dialog.is_open() {
        let mut keymap_context =
            KeymapContext::from_executor(context.executor, false, false, false);
        keymap_context.dialog = KeymapDialog::DeleteConfirmation;
        let confirms_delete = keymap.map_direct_with_full_context(normalized, &keymap_context)
            == KeyAction::Command(Command::ConfirmDeletePage);
        match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Escape, _) => {
                context.delete_page_dialog.close();
            }
            _ if confirms_delete => {
                match evaluate_focused_registry_action_for_dispatch(
                    &KeyAction::Command(Command::ConfirmDeletePage),
                    context.executor,
                    false,
                    &context.runtime_state.page_search,
                    KeymapDialog::DeleteConfirmation,
                ) {
                    RegistryActionDispatchEvaluation::Permitted(_) => {}
                    RegistryActionDispatchEvaluation::Rejected(message) => {
                        context.runtime_state.flash_message = Some(message);
                        context.runtime_state.flash_pending_clear = true;
                        return true;
                    }
                    RegistryActionDispatchEvaluation::Deferred => {
                        unreachable!("ConfirmDeletePage is a registry command")
                    }
                }
                // A running autosave would write the file of a new page after
                // the page has been deleted.
                flush_autosave_pipeline(
                    context.config,
                    context.executor,
                    context.runtime_state,
                    None,
                );
                let command = Command::ConfirmDeletePage;
                let execution =
                    boundary::execute_command(&command, context.executor, context.runtime_state);
                boundary::log_command_end(&execution);
                boundary::integrate_command_result(
                    &command,
                    &execution,
                    context.executor,
                    context.runtime_state,
                );
                let mut should_render = false;
                boundary::complete_command(
                    &execution,
                    context.executor,
                    context.runtime_state,
                    &mut should_render,
                );
                boundary::log_slow_command(&execution);
                let result = execution.result;
                if result.success {
                    context.delete_page_dialog.close();
                } else {
                    context.delete_page_dialog.mark_delete_failed(
                        result.failure_cause.clone(),
                        result.failure_reason
                            == Some(
                                crate::core::commands::types::CommandFailureReason::DeleteTrashFailed,
                            ),
                    );
                }
            }
            _ => {}
        }

        return true;
    }

    if context.move_page_dialog.is_open() {
        match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Escape, _) => {
                context.move_page_dialog.close();
            }
            (NormalizedKeyCode::Enter, m) if !m.shift && !m.ctrl && !m.alt => {
                if let Some(submission) = context.move_page_dialog.confirm_submission() {
                    let moved_page_keys = match &context.executor.view_mode {
                        ViewMode::SinglePage(current_page_key) => {
                            let mut page_keys =
                                Vec::with_capacity(1 + submission.linked_page_keys.len());
                            page_keys.push(current_page_key.clone());
                            page_keys.extend(submission.linked_page_keys.iter().cloned());
                            page_keys
                        }
                        _ => Vec::new(),
                    };
                    let placeholder_text = if submission.keep_placeholder_page {
                        Some(resolve_retained_page_message(
                            context.config,
                            context.move_page_dialog.input(),
                        ))
                    } else {
                        None
                    };
                    // A running autosave would write the old file again after
                    // the page has been moved away.
                    flush_autosave_pipeline(
                        context.config,
                        context.executor,
                        context.runtime_state,
                        None,
                    );
                    let command = Command::ConfirmMovePageToWorkspace {
                        target_workspace_path: submission.target_workspace_path,
                        target_workspace_creation_confirmed: submission
                            .target_workspace_creation_confirmed,
                        keep_placeholder_page: submission.keep_placeholder_page,
                        linked_page_keys: submission.linked_page_keys,
                        placeholder_text,
                    };
                    let execution = boundary::execute_command(
                        &command,
                        context.executor,
                        context.runtime_state,
                    );
                    boundary::log_command_end(&execution);
                    boundary::integrate_command_result(
                        &command,
                        &execution,
                        context.executor,
                        context.runtime_state,
                    );
                    let mut should_render = false;
                    boundary::complete_command(
                        &execution,
                        context.executor,
                        context.runtime_state,
                        &mut should_render,
                    );
                    boundary::log_slow_command(&execution);
                    let result = execution.result;
                    if result.success {
                        if !submission.keep_placeholder_page
                            && context
                                .quick_open
                                .remove_recent_page_targets(&moved_page_keys)
                            && let Err(error) =
                                save_quick_open_ui_state(context.quick_open, context.workspace_dir)
                        {
                            context.runtime_state.flash_message = Some(format!(
                                "Warning: Could not save Quick Open history: {}",
                                error
                            ));
                            context.runtime_state.flash_pending_clear = true;
                        }
                        context.move_page_dialog.remember_confirmed_target();
                        context.move_page_dialog.close();
                    } else {
                        use crate::core::commands::types::CommandFailureReason;
                        match (result.failure_reason, result.failure_cause) {
                            (Some(CommandFailureReason::MoveTargetDisconnected), Some(folder)) => {
                                context
                                    .move_page_dialog
                                    .mark_move_target_disconnected(folder);
                            }
                            (reason, cause) => {
                                let changed_page = cause.filter(|_| {
                                    reason == Some(CommandFailureReason::MoveSourceChanged)
                                });
                                context.move_page_dialog.mark_move_failed(changed_page);
                            }
                        }
                    }
                }
            }
            (NormalizedKeyCode::Tab, m)
                if !m.shift
                    && !m.ctrl
                    && !m.alt
                    && matches!(
                        context.move_page_dialog.focus,
                        MovePageToWorkspaceDialogFocus::PathInput
                    ) =>
            {
                let pages_directory = context.config.persistence.pages_directory.clone();
                let current_page_display_name = context.move_page_dialog.page_display_name.clone();
                context
                    .move_page_dialog
                    .autocomplete_path(&pages_directory, &current_page_display_name);
            }
            (NormalizedKeyCode::Up, _) => {
                context.move_page_dialog.move_focus_up();
            }
            (NormalizedKeyCode::Down, _) => {
                context.move_page_dialog.move_focus_down();
            }
            (NormalizedKeyCode::Backspace, _) => {
                if matches!(
                    context.move_page_dialog.focus,
                    MovePageToWorkspaceDialogFocus::PathInput
                ) {
                    let pages_directory = context.config.persistence.pages_directory.clone();
                    let current_page_display_name =
                        context.move_page_dialog.page_display_name.clone();
                    context
                        .move_page_dialog
                        .backspace(&pages_directory, &current_page_display_name);
                }
            }
            (NormalizedKeyCode::Delete, _) => {
                if matches!(
                    context.move_page_dialog.focus,
                    MovePageToWorkspaceDialogFocus::PathInput
                ) {
                    let pages_directory = context.config.persistence.pages_directory.clone();
                    let current_page_display_name =
                        context.move_page_dialog.page_display_name.clone();
                    context
                        .move_page_dialog
                        .delete(&pages_directory, &current_page_display_name);
                }
            }
            (NormalizedKeyCode::Left, m)
                if !m.ctrl
                    && !m.alt
                    && !m.shift
                    && matches!(
                        context.move_page_dialog.focus,
                        MovePageToWorkspaceDialogFocus::PathInput
                    ) =>
            {
                context.move_page_dialog.move_input_left();
            }
            (NormalizedKeyCode::Right, m)
                if !m.ctrl
                    && !m.alt
                    && !m.shift
                    && matches!(
                        context.move_page_dialog.focus,
                        MovePageToWorkspaceDialogFocus::PathInput
                    ) =>
            {
                context.move_page_dialog.move_input_right();
            }
            (NormalizedKeyCode::Home, m)
                if !m.ctrl
                    && !m.alt
                    && matches!(
                        context.move_page_dialog.focus,
                        MovePageToWorkspaceDialogFocus::PathInput
                    ) =>
            {
                context.move_page_dialog.move_input_home();
            }
            (NormalizedKeyCode::End, m)
                if !m.ctrl
                    && !m.alt
                    && matches!(
                        context.move_page_dialog.focus,
                        MovePageToWorkspaceDialogFocus::PathInput
                    ) =>
            {
                context.move_page_dialog.move_input_end();
            }
            (NormalizedKeyCode::Char(c), m) => {
                let is_normal_typing = !m.ctrl && !m.alt;
                let is_shift_only = m.shift && !m.ctrl && !m.alt;
                let is_altgr = m.ctrl && m.alt;

                if (is_normal_typing || is_shift_only || is_altgr) && is_printable_char(*c) {
                    match context.move_page_dialog.focus {
                        MovePageToWorkspaceDialogFocus::PathInput => {
                            let pages_directory =
                                context.config.persistence.pages_directory.clone();
                            let current_page_display_name =
                                context.move_page_dialog.page_display_name.clone();
                            context.move_page_dialog.insert_char(
                                *c,
                                &pages_directory,
                                &current_page_display_name,
                            );
                        }
                        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle if *c == ' ' => {
                            context.move_page_dialog.toggle_keep_placeholder_page();
                        }
                        MovePageToWorkspaceDialogFocus::LinkedPageTree if *c == ' ' => {
                            context
                                .move_page_dialog
                                .toggle_active_linked_page_selection();
                        }
                        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle => {}
                        MovePageToWorkspaceDialogFocus::LinkedPageTree => {}
                    }
                }
            }
            _ => {}
        }

        return true;
    }

    if context.workspace_switcher.is_open() {
        if context.workspace_switcher.is_confirmation_open() {
            match (&normalized.code, &normalized.modifiers) {
                (NormalizedKeyCode::Escape, _) => {
                    context.workspace_switcher.cancel_confirmation();
                }
                (NormalizedKeyCode::Enter, m) if !m.shift && !m.ctrl && !m.alt => {
                    if let Some(path) = context.workspace_switcher.confirm_pending_switch() {
                        *context.pending_workspace_switch = Some(path);
                    }
                }
                _ => {}
            }

            return true;
        }

        match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Escape, _) => {
                if context.workspace_switcher.is_startup_selection() {
                    *context.should_quit = true;
                } else {
                    context.workspace_switcher.close();
                }
            }
            (NormalizedKeyCode::Up, _)
                if matches!(
                    context.workspace_switcher.focus,
                    WorkspaceSwitcherFocus::RecentList
                ) =>
            {
                context.workspace_switcher.move_focus_up();
            }
            (NormalizedKeyCode::Down, _)
                if matches!(
                    context.workspace_switcher.focus,
                    WorkspaceSwitcherFocus::RecentList
                ) =>
            {
                context.workspace_switcher.move_focus_down();
            }
            (NormalizedKeyCode::Up, _)
                if matches!(
                    context.workspace_switcher.focus,
                    WorkspaceSwitcherFocus::PathInput
                ) =>
            {
                context.workspace_switcher.move_focus_up();
            }
            (NormalizedKeyCode::Enter, m) if !m.shift && !m.ctrl && !m.alt => {
                let last_opened = context.workspace_state.last_opened.as_deref();
                if let Some(submit) = context
                    .workspace_switcher
                    .submit(context.config, last_opened)
                {
                    match submit {
                        WorkspaceSwitchSubmit::Switch(path) => {
                            *context.pending_workspace_switch = Some(path);
                        }
                        WorkspaceSwitchSubmit::AwaitingConfirmation => {}
                    }
                }
            }
            (NormalizedKeyCode::Delete, m)
                if !m.shift
                    && !m.ctrl
                    && !m.alt
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::RecentList
                    ) =>
            {
                if let Some(path) = context
                    .workspace_switcher
                    .selected_recent_path()
                    .map(PathBuf::from)
                {
                    let previous_state = context.workspace_state.clone();
                    if context.workspace_state.remove_recent(&path) {
                        if let Err(error) = context
                            .workspace_state
                            .save_to_path(context.workspace_state_path)
                        {
                            *context.workspace_state = previous_state;
                            context.workspace_switcher.set_error(format!(
                                "{}: {}",
                                rust_i18n::t!("dialogs.workspace_switcher.remove_failed"),
                                error
                            ));
                        } else {
                            context
                                .workspace_switcher
                                .sync_recent(context.workspace_state.recent.clone());
                        }
                    }
                }
            }
            (NormalizedKeyCode::Backspace, _)
                if matches!(
                    context.workspace_switcher.focus,
                    WorkspaceSwitcherFocus::PathInput
                ) =>
            {
                context.workspace_switcher.backspace();
            }
            (NormalizedKeyCode::Delete, m)
                if !m.shift
                    && !m.ctrl
                    && !m.alt
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::PathInput
                    ) =>
            {
                context.workspace_switcher.delete();
            }
            (NormalizedKeyCode::Left, m)
                if !m.ctrl
                    && !m.alt
                    && !m.shift
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::PathInput
                    ) =>
            {
                context.workspace_switcher.move_input_left();
            }
            (NormalizedKeyCode::Right, m)
                if !m.ctrl
                    && !m.alt
                    && !m.shift
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::PathInput
                    ) =>
            {
                context.workspace_switcher.move_input_right();
            }
            (NormalizedKeyCode::Home, m)
                if !m.ctrl
                    && !m.alt
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::PathInput
                    ) =>
            {
                context.workspace_switcher.move_input_home();
            }
            (NormalizedKeyCode::End, m)
                if !m.ctrl
                    && !m.alt
                    && matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::PathInput
                    ) =>
            {
                context.workspace_switcher.move_input_end();
            }
            (NormalizedKeyCode::Tab, _)
                if matches!(
                    context.workspace_switcher.focus,
                    WorkspaceSwitcherFocus::PathInput
                ) =>
            {
                context.workspace_switcher.autocomplete();
            }
            (NormalizedKeyCode::Tab, _) => {}
            (NormalizedKeyCode::Char(c), m) => {
                let is_normal_typing = !m.ctrl && !m.alt;
                let is_shift_only = m.shift && !m.ctrl && !m.alt;
                let is_altgr = m.ctrl && m.alt;

                if (is_normal_typing || is_shift_only || is_altgr) && is_printable_char(*c) {
                    if matches!(
                        context.workspace_switcher.focus,
                        WorkspaceSwitcherFocus::RecentList
                    ) {
                        context
                            .workspace_switcher
                            .set_focus(WorkspaceSwitcherFocus::PathInput);
                    }
                    context.workspace_switcher.insert_char(*c);
                }
            }
            _ => {}
        }

        return true;
    }

    false
}

#[cfg(test)]
fn dispatch_dialog_key_event(
    normalized: &NormalizedKey,
    context: &mut DialogDispatchContext<'_>,
) -> bool {
    dispatch_dialog_key_event_with_keymap(normalized, &Keymap::arrow_first(), context)
}

fn resolve_retained_page_message(config: &AppConfig, target_input: &str) -> String {
    let configured = config
        .persistence
        .move_to_workspace
        .retained_page_message
        .trim();
    if configured.is_empty() {
        rust_i18n::t!(
            "dialogs.move_page_to_workspace.default_retained_page_message",
            target => target_input.to_string()
        )
        .to_string()
    } else {
        configured.to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    use super::*;
    use crate::core::config::AppConfig;
    use crate::core::index::LinkIndex;
    use crate::core::workspace_ui_state::{RecentTarget, WorkspaceUiState};
    use crate::ui::input::NormalizedKey;

    fn test_runtime_state_and_executor() -> (CommandExecutor, AppRuntimeState) {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(link_index, 1000);
        let mut config = AppConfig::load_from_path(Path::new(
            "/tmp/sinota-test-dialogs-nonexistent-config.toml",
        ));
        config.reload.enabled = false;
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        (executor, runtime_state)
    }

    fn render_final_document(
        executor: &mut CommandExecutor,
        runtime_state: &mut AppRuntimeState,
        workspace_dir: &std::path::Path,
    ) -> String {
        use crate::ui::inline_images::{
            InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
        };

        let config = AppConfig::default();
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index
            .borrow_mut()
            .rebuild_from_document(&executor.document);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 28)).unwrap();
        let mut protocol_cache = InlineImageProtocolCache::new();
        let mut bg_loader = InlineImageBgLoader::new();
        let mut image_commands = Vec::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut command_list = crate::ui::command_list::CommandListState::default();
        crate::app::runtime::render_cycle::process_render_cycle(
            &mut terminal,
            crate::app::runtime::render_cycle::RenderCycleContext {
                config: &config,
                workspace_dir,
                current_wrap_width: 120,
                inline_image_machine: &InlineImageRenderMachine::Disabled,
                inline_image_protocol_cache: &mut protocol_cache,
                inline_image_bg_loader: &mut bg_loader,
                last_inline_image_commands: &mut image_commands,
                link_index: &link_index,
                executor,
                runtime_state,
                keymap: &Keymap::arrow_first(),
                quick_open: &mut quick_open,
                command_list: &mut command_list,
                table_editor: None,
                workspace_switcher: &WorkspaceSwitcherState::new(),
                rename_page_dialog: &RenamePageDialogState::new(),
                delete_page_dialog: &DeletePageDialogState::new(),
                move_page_dialog: &MovePageToWorkspaceDialogState::new(),
                autocomplete_ui: &crate::ui::autocomplete::PageLinkAutocompleteUiState::new(),
                git_worker: None,
            },
        )
        .unwrap();
        (0..28)
            .map(|y| {
                (0..120)
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn prime_prepared_rows(executor: &CommandExecutor, runtime: &mut AppRuntimeState) {
        use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};

        runtime.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
            view_target: executor.current_view_target(),
            view_mode: executor.view_mode.clone(),
            editor_mode: executor.editor_mode().clone(),
            stream_cursor_context: executor.stream_cursor_context().clone(),
            single_page_cursor_context: executor.single_page_cursor_context(),
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            page_search: &runtime.page_search,
            viewport_area: runtime.last_viewport_area,
            source_reveal_block: None,
            source_reveal_applied: false,
            inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions: &runtime.inline_image_dimension_cache,
        }));
        let reference = executor.pane_state.reference().unwrap();
        runtime.reference_pane_render.prepared_rows_key =
            Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
                view_target: reference.target.clone(),
                view_mode: executor.view_mode.clone(),
                editor_mode: executor.editor_mode().clone(),
                stream_cursor_context: executor.stream_cursor_context().clone(),
                single_page_cursor_context: executor.single_page_cursor_context(),
                property_browse_row_position: None,
                namespace_tag_row_position: None,
                page_search: &runtime.reference_pane_render.page_search,
                viewport_area: runtime.reference_pane_render.last_viewport_area,
                source_reveal_block: None,
                source_reveal_applied: false,
                inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
                inline_image_cell_size: None,
                inline_image_dimensions: &runtime.inline_image_dimension_cache,
            }));
    }

    #[test]
    fn test_consume_plain_escape_prioritizes_open_dialog_order() {
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();

        rename_page_dialog.open(
            crate::core::document::PageKey::from_name("page"),
            "Page".to_string(),
            &crate::core::document::Document::new(),
        );
        delete_page_dialog.open("Page".to_string(), false);

        assert!(consume_plain_escape_for_dialogs(
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            None,
        ));
        assert!(!rename_page_dialog.is_open());
        assert!(delete_page_dialog.is_open());
    }

    #[test]
    fn test_consume_plain_escape_cancels_table_editor_cell_edit() {
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let data = crate::core::commands::table_editor::TableEditorData {
            block_id: crate::core::document::BlockId::new(),
            table_segment_byte_range: 0..10,
            original_block_text: "| Name |\n| --- |\n| Alice |".to_string(),
            headers: vec!["Name".to_string()],
            alignments: vec![crate::core::commands::table_editor::TableAlignment::Left],
            rows: vec![vec!["Alice".to_string()]],
            available_width: 20,
        };
        let mut table_editor = crate::ui::table_editor::TableEditorState::open(
            data,
            crate::core::config::TableConfig::default(),
        );
        table_editor.enter_cell_edit();
        table_editor.insert_char('X');

        assert!(consume_plain_escape_for_dialogs(
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Some(&mut table_editor),
        ));
        assert!(!table_editor.editing);
        assert_eq!(table_editor.data.headers[0], "Name");
    }

    #[test]
    fn test_dispatch_workspace_switch_submit_sets_pending_and_closes() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let temp_dir = tempfile::tempdir().unwrap();
        let target = temp_dir.path().join("new-workspace");
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let config = AppConfig::default();

        workspace_switcher.open(Vec::new());
        workspace_switcher.set_input(target.display().to_string());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Enter), &mut context);

        assert!(handled);
        assert_eq!(pending_workspace_switch, Some(target));
        assert!(workspace_switcher.is_open());
        assert!(!should_quit);
    }

    #[test]
    fn test_dispatch_workspace_switch_submit_requests_confirmation_for_non_workspace_directory() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(temp_dir.path().join("foreign.txt"), "hello").unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let config = AppConfig::default();

        workspace_switcher.open(Vec::new());
        workspace_switcher.set_input(temp_dir.path().display().to_string());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Enter), &mut context);

        assert!(handled);
        assert!(pending_workspace_switch.is_none());
        assert!(workspace_switcher.is_confirmation_open());
        assert!(!should_quit);
    }

    #[test]
    fn test_dispatch_workspace_switch_confirmation_enter_sets_pending_switch() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(temp_dir.path().join("foreign.txt"), "hello").unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let config = AppConfig::default();

        workspace_switcher.open(Vec::new());
        workspace_switcher.set_input(temp_dir.path().display().to_string());
        let _ = workspace_switcher.submit(&config, None);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Enter), &mut context);

        assert!(handled);
        assert_eq!(
            pending_workspace_switch,
            Some(temp_dir.path().to_path_buf())
        );
        assert!(!should_quit);
    }

    #[test]
    fn test_dispatch_dialog_key_event_returns_false_when_no_dialog_open() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled = dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            &mut context,
        );

        assert!(!handled);
        assert!(pending_workspace_switch.is_none());
        assert!(!should_quit);
    }

    #[test]
    fn test_dispatch_workspace_switch_escape_quits_during_startup_selection() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        workspace_switcher.open_for_startup(Vec::new());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled = dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            &mut context,
        );

        assert!(handled);
        assert!(should_quit);
        assert!(workspace_switcher.is_open());
        assert!(pending_workspace_switch.is_none());
    }

    #[test]
    fn test_dispatch_workspace_switch_missing_workspace_asks_before_switching() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let target = temp_dir.path().join("on-the-drive");
        let mut workspace_state = WorkspaceState {
            recent: vec![target.clone()],
            ..WorkspaceState::default()
        };
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let config = AppConfig::default();
        workspace_switcher.open_for_startup(workspace_state.recent.clone());
        workspace_switcher.move_focus_up();
        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let press = |code, context: &mut DialogDispatchContext| {
            assert!(dispatch_dialog_key_event(
                &NormalizedKey::bare(code),
                context
            ));
        };

        press(NormalizedKeyCode::Enter, &mut context);
        assert!(context.workspace_switcher.is_confirmation_open());
        press(NormalizedKeyCode::Escape, &mut context);
        assert!(!context.workspace_switcher.is_confirmation_open());
        assert_eq!(
            context.workspace_switcher.recent,
            std::slice::from_ref(&target)
        );
        assert!(!*context.should_quit);

        press(NormalizedKeyCode::Enter, &mut context);
        assert!(context.pending_workspace_switch.is_none());
        press(NormalizedKeyCode::Enter, &mut context);
        assert_eq!(
            context.pending_workspace_switch.take(),
            Some(target.clone())
        );

        press(NormalizedKeyCode::Escape, &mut context);
        assert!(*context.should_quit);
        assert!(!target.exists());
        assert!(!workspace_state_path.exists());
    }

    #[test]
    fn test_dispatch_rename_dialog_supports_cursor_aware_mid_string_editing() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();
        let page = executor
            .document
            .get_or_create_page("Alpha".to_string())
            .key
            .clone();

        rename_page_dialog.open(page, "Alpha".to_string(), &executor.document);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            &mut context,
        ));
        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            &mut context,
        ));
        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Char('X')),
            &mut context,
        ));
        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            &mut context,
        ));

        assert_eq!(context.rename_page_dialog.input(), "AlpXa");
        assert!(context.rename_page_dialog.can_confirm);
    }

    /// Acceptance criterion TQ8 (`spec/190-typographic-quotes.md` §6).
    #[test]
    fn tq8_dialog_inputs_type_straight_quotes_with_smart_quotes_enabled() {
        use crate::core::config::SmartQuotes;

        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        executor.set_smart_quotes(SmartQuotes::De);
        let mut config = AppConfig::default();
        config.editor.smart_quotes = SmartQuotes::De;
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let page = executor
            .document
            .get_or_create_page("Alpha".to_string())
            .key
            .clone();

        rename_page_dialog.open(page, "Alpha".to_string(), &executor.document);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        // Quotes at an opening position and after a letter.
        let type_quotes = |context: &mut DialogDispatchContext<'_>| {
            for ch in ['"', '\'', 'a', '"', '\''] {
                assert!(dispatch_dialog_key_event(
                    &NormalizedKey::bare(NormalizedKeyCode::Char(ch)),
                    context,
                ));
            }
        };

        type_quotes(&mut context);
        assert_eq!(context.rename_page_dialog.input(), "Alpha\"'a\"'");
        context.rename_page_dialog.close();

        context.move_page_dialog.open(
            "Alpha".to_string(),
            temp_dir.path().to_path_buf(),
            "pages",
            &[],
        );
        type_quotes(&mut context);
        assert_eq!(context.move_page_dialog.input(), "\"'a\"'");
        context.move_page_dialog.close();

        context.workspace_switcher.open(Vec::new());
        type_quotes(&mut context);
        assert_eq!(context.workspace_switcher.input(), "\"'a\"'");
    }

    #[test]
    fn test_dispatch_delete_dialog_escape_closes_without_mutation() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();
        let page_count_before = executor.document.pages().count();

        delete_page_dialog.open("Alpha".to_string(), false);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            &mut context,
        ));
        assert!(!context.delete_page_dialog.is_open());
        assert_eq!(context.executor.document.pages().count(), page_count_before);
        assert!(!should_quit);
    }

    #[test]
    fn pck18d_delete_confirmation_rejects_without_live_capability() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();
        let primary_key = crate::core::document::PageKey::from_name("default");
        let reference_key = crate::core::document::PageKey::from_name("Denied Reference");
        let reference_block = executor.document.create_block_with_text("reference marker");
        executor
            .document
            .get_or_create_page("Denied Reference".to_string());
        executor
            .document
            .add_root_block_to_page(&reference_key, reference_block);
        executor.view_mode = ViewMode::single_page(primary_key.clone());
        assert!(
            executor
                .execute(Command::OpenPageByNameInReferencePane {
                    query: "Denied Reference".to_string(),
                    mount_alias: None,
                })
                .success
        );
        let page_count_before = executor.document.pages().count();
        let reference_before = executor.pane_state.reference().unwrap().clone();
        let primary_history_before = executor.pane_state.primary().navigation_history.clone();
        let reference_history_before = executor
            .pane_state
            .reference()
            .unwrap()
            .navigation_history
            .clone();
        runtime_state.viewport.set_scroll_offset(4);
        runtime_state
            .reference_pane_render
            .viewport
            .set_scroll_offset(9);
        runtime_state.viewport.set_focus(executor.cursor_block_id());
        runtime_state
            .reference_pane_render
            .viewport
            .set_focus(reference_block);
        runtime_state
            .viewport
            .cache_neighborhood(&primary_key, vec![executor.cursor_block_id()]);
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(&reference_key, vec![reference_block]);
        prime_prepared_rows(&executor, &mut runtime_state);
        assert!(runtime_state.prepared_rows_key.is_some());
        assert!(
            runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        assert!(runtime_state.viewport.has_cached_neighborhood());
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        let undo_before = executor.undo_stack_len();
        let redo_before = executor.redo_stack_len();
        delete_page_dialog.open("default".to_string(), false);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &mut context,
        ));
        assert!(context.delete_page_dialog.is_open());
        assert_eq!(context.executor.document.pages().count(), page_count_before);
        assert!(context.executor.document.get_page(&primary_key).is_some());
        assert_eq!(
            context
                .executor
                .document
                .get_block(&reference_block)
                .unwrap()
                .text
                .to_string(),
            "reference marker"
        );
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &reference_before
        );
        assert_eq!(
            context.executor.pane_state.primary().navigation_history,
            primary_history_before
        );
        assert_eq!(
            context
                .executor
                .pane_state
                .reference()
                .unwrap()
                .navigation_history,
            reference_history_before
        );
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 4);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .scroll_offset(),
            9
        );
        assert!(context.runtime_state.prepared_rows_key.is_some());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        assert!(context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert_eq!(context.executor.undo_stack_len(), undo_before);
        assert_eq!(context.executor.redo_stack_len(), redo_before);
        assert_eq!(
            context.runtime_state.flash_message,
            Some("Confirm Delete Page is not available in the current context".to_string())
        );
    }

    #[test]
    fn pck18d_delete_confirmation_executes_with_live_capability() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let page_key = crate::core::document::PageKey::from_name("Delete Me");
        let block_id = executor.document.create_block_with_text("root");
        executor
            .document
            .get_or_create_page("Delete Me".to_string());
        assert!(
            executor
                .document
                .add_root_block_to_page(&page_key, block_id)
        );
        executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
        let mut persistence = crate::core::config::PersistenceConfig::default();
        persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
        executor.set_persistence_context(temp_dir.path().to_path_buf(), persistence.clone());
        let page_file = crate::core::persistence::page_file_path(
            &page_key,
            "Delete Me",
            temp_dir.path(),
            &persistence,
            true,
        )
        .unwrap();
        std::fs::write(&page_file, "- content").unwrap();
        crate::core::commands::test_helpers::mark_file_loaded(&mut executor, &page_key, &page_file);

        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        delete_page_dialog.open("Delete Me".to_string(), false);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event_with_keymap(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &Keymap::arrow_first(),
            &mut context,
        ));
        assert!(context.executor.document.get_page(&page_key).is_none());
        assert!(!page_file.exists());
        assert!(!context.delete_page_dialog.is_open());
        assert!(context.runtime_state.flash_message.is_none());
    }

    #[test]
    fn test_dispatch_workspace_switch_delete_removes_recent_entry_and_updates_focus() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let mut workspace_state = WorkspaceState::default();
        workspace_state.record_opened(Path::new("/tmp/alpha"));
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();

        workspace_switcher.open(workspace_state.recent.clone());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled = dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            &mut context,
        );

        assert!(handled);
        assert!(workspace_state.recent.is_empty());
        assert!(workspace_state.last_opened.is_none());
        assert!(workspace_switcher.recent.is_empty());
        assert_eq!(workspace_switcher.focus, WorkspaceSwitcherFocus::PathInput);
        assert!(pending_workspace_switch.is_none());
        assert!(!should_quit);
    }

    #[test]
    fn test_dispatch_workspace_switch_delete_rolls_back_when_state_write_fails() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("state-directory");
        std::fs::create_dir(&workspace_state_path).unwrap();
        let mut workspace_state = WorkspaceState {
            last_opened: Some(PathBuf::from("/tmp/alpha")),
            recent: vec![PathBuf::from("/tmp/alpha")],
            ..Default::default()
        };
        let previous_state = workspace_state.clone();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        workspace_switcher.open(workspace_state.recent.clone());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        let handled = dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            &mut context,
        );

        assert!(handled);
        assert_eq!(*context.workspace_state, previous_state);
        let expected_error = "Could not update recent workspaces";
        assert!(
            context
                .workspace_switcher
                .error()
                .is_some_and(|error| error.starts_with(expected_error))
        );
    }

    #[test]
    fn test_dispatch_workspace_switch_tab_does_not_move_focus_from_recent_list() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState {
            recent: vec![PathBuf::from("/tmp/alpha")],
            ..Default::default()
        };
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        workspace_switcher.open(workspace_state.recent.clone());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Tab), &mut context);

        assert!(handled);
        assert_eq!(
            context.workspace_switcher.focus,
            WorkspaceSwitcherFocus::RecentList
        );
    }

    #[test]
    fn test_dispatch_workspace_switch_down_moves_focus_to_path_input_from_last_recent_item() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState {
            recent: vec![PathBuf::from("/tmp/alpha")],
            ..Default::default()
        };
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        workspace_switcher.open(workspace_state.recent.clone());

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Down), &mut context);

        assert!(handled);
        assert_eq!(
            context.workspace_switcher.focus,
            WorkspaceSwitcherFocus::PathInput
        );
    }

    #[test]
    fn test_dispatch_move_page_dialog_arrow_keys_navigate_linked_page_tree() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        move_page_dialog.open(
            "Arbeitsvertrag".to_string(),
            PathBuf::from("/tmp/notizen/privat"),
            "pages",
            &[
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: crate::core::document::PageKey::from_name("Alpha"),
                    display_name: "Alpha".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: crate::core::document::PageKey::from_name("Beta"),
                    display_name: "Beta".to_string(),
                    children: vec![],
                },
            ],
        );
        move_page_dialog.move_focus_down();
        move_page_dialog.move_focus_down();

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Down), &mut context);
        assert!(handled);
        assert_eq!(context.move_page_dialog.active_linked_page_row(), Some(1));

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Up), &mut context);
        assert!(handled);
        assert_eq!(context.move_page_dialog.active_linked_page_row(), Some(0));
    }

    #[test]
    fn test_dispatch_move_page_dialog_arrow_keys_navigate_across_fields() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let workspace_state_file = tempfile::NamedTempFile::new().unwrap();

        move_page_dialog.open(
            "Arbeitsvertrag".to_string(),
            PathBuf::from("/tmp/notizen/privat"),
            "pages",
            &[crate::core::move_to_workspace::RecursiveLinkedPageNode {
                page_key: crate::core::document::PageKey::from_name("Alpha"),
                display_name: "Alpha".to_string(),
                children: vec![],
            }],
        );

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: std::path::Path::new("/tmp"),
            workspace_state_path: workspace_state_file.path(),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Down), &mut context);
        assert!(handled);
        assert_eq!(
            context.move_page_dialog.focus,
            MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
        );

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Down), &mut context);
        assert!(handled);
        assert_eq!(
            context.move_page_dialog.focus,
            MovePageToWorkspaceDialogFocus::LinkedPageTree
        );
        assert_eq!(context.move_page_dialog.active_linked_page_row(), Some(0));

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Up), &mut context);
        assert!(handled);
        assert_eq!(
            context.move_page_dialog.focus,
            MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
        );
    }

    #[test]
    fn test_dispatch_move_page_dialog_tab_autocompletes_path_input() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let current_workspace = temp_dir.path().join("Privat");
        let sibling_workspace = temp_dir.path().join("Sensibel");
        std::fs::create_dir_all(&current_workspace).unwrap();
        std::fs::create_dir_all(&sibling_workspace).unwrap();

        move_page_dialog.open(
            "Arbeitsvertrag".to_string(),
            current_workspace,
            "pages",
            &[],
        );
        move_page_dialog.set_input("S".to_string(), "pages", "Arbeitsvertrag");

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Tab), &mut context);

        assert!(handled);
        assert_eq!(
            context.move_page_dialog.input(),
            format!("Sensibel{}", std::path::MAIN_SEPARATOR)
        );
    }

    #[test]
    fn test_dispatch_move_page_dialog_confirm_removes_moved_pages_from_recent_targets() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let current_workspace = temp_dir.path().join("Privat");
        let target_workspace = temp_dir.path().join("Sensibel");
        std::fs::create_dir_all(current_workspace.join(".sinota")).unwrap();
        std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
        std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
        executor.set_persistence_context(
            current_workspace.clone(),
            crate::core::config::PersistenceConfig::default(),
        );

        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        quick_open.set_recent_targets(vec![
            RecentTarget::Page {
                page_key: crate::core::document::PageKey::from_name("default"),
            },
            RecentTarget::TasksOverview,
        ]);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();

        move_page_dialog.open(
            "default".to_string(),
            current_workspace.clone(),
            "pages",
            &[],
        );
        for c in target_workspace.display().to_string().chars() {
            move_page_dialog.insert_char(c, "pages", "default");
        }
        assert!(move_page_dialog.can_confirm);

        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: &current_workspace,
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        let handled =
            dispatch_dialog_key_event(&NormalizedKey::bare(NormalizedKeyCode::Enter), &mut context);

        assert!(handled);
        assert!(!context.move_page_dialog.is_open());
        assert_eq!(
            context.quick_open.recent_targets(),
            &[RecentTarget::TasksOverview]
        );

        let persisted = WorkspaceUiState::load(&current_workspace);
        assert_eq!(
            persisted.quick_open_recent_targets,
            vec![RecentTarget::TasksOverview]
        );
    }

    #[test]
    fn rename_dialog_enter_routes_link_rewrite_through_runtime_boundary_once() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let workspace = tempfile::tempdir().unwrap();
        let source_key = crate::core::document::PageKey::from_name("Source");
        let target_key = crate::core::document::PageKey::from_name("Old Target");
        executor.document.get_or_create_page("Source".to_string());
        let source_block = executor
            .document
            .create_block_with_text("See [[Old Target]]");
        executor
            .document
            .add_root_block_to_page(&source_key, source_block);
        executor
            .document
            .get_or_create_page("Old Target".to_string());
        let target_block = executor.document.create_block_with_text("[[Old Target]]");
        executor
            .document
            .add_root_block_to_page(&target_key, target_block);
        executor.view_mode = ViewMode::single_page(target_key.clone());
        assert!(
            executor
                .execute(Command::OpenPageByNameInReferencePane {
                    query: "Source".to_string(),
                    mount_alias: None,
                })
                .success
        );
        let reference_pane = executor.pane_state.reference().unwrap().clone();
        executor.with_render_pane_state(
            &reference_pane.target,
            &reference_pane.state,
            |executor| {
                assert!(
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .open(executor)
                );
                for ch in "Old Target".chars() {
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .insert_char(ch, executor);
                }
            },
        );
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert!(runtime_state.page_search.open(&mut executor));
        for ch in "Old Target".chars() {
            runtime_state.page_search.insert_char(ch, &mut executor);
        }
        assert_eq!(runtime_state.page_search.match_count(), 1);
        let primary_history_before = executor.pane_state.primary().navigation_history.clone();
        let reference_history_before = executor
            .pane_state
            .reference()
            .unwrap()
            .navigation_history
            .clone();
        runtime_state.viewport.set_scroll_offset(11);
        runtime_state
            .reference_pane_render
            .viewport
            .set_scroll_offset(19);
        runtime_state.viewport.set_focus(source_block);
        runtime_state
            .reference_pane_render
            .viewport
            .set_focus(source_block);
        runtime_state
            .viewport
            .cache_neighborhood(&target_key, vec![source_block]);
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(&source_key, vec![source_block]);
        assert!(runtime_state.viewport.has_cached_neighborhood());
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        prime_prepared_rows(&executor, &mut runtime_state);
        assert!(runtime_state.prepared_rows_key.is_some());
        assert!(
            runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );

        let mut persistence = crate::core::config::PersistenceConfig::default();
        persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
        executor.set_persistence_context(workspace.path().to_path_buf(), persistence);
        let mut rename_page_dialog = RenamePageDialogState::new();
        rename_page_dialog.open(
            target_key.clone(),
            "Old Target".to_string(),
            &executor.document,
        );
        rename_page_dialog.set_input("New Target".to_string(), &executor.document);

        let config = AppConfig::default();
        let mut workspace_state = WorkspaceState::default();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let workspace_state_path = workspace.path().join("workspaces.toml");
        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: workspace.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &mut context,
        ));

        assert!(!context.rename_page_dialog.is_open());
        assert_eq!(
            context.executor.pane_state.primary().navigation_history,
            primary_history_before
        );
        assert_eq!(
            context
                .executor
                .pane_state
                .reference()
                .unwrap()
                .navigation_history,
            reference_history_before
        );
        assert!(context.executor.document.get_page(&target_key).is_none());
        assert_eq!(context.runtime_state.page_search.match_count(), 0);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            0
        );
        assert!(
            context
                .executor
                .document
                .get_page(&crate::core::document::PageKey::from_name("New Target"))
                .is_some()
        );
        assert_eq!(
            context
                .executor
                .document
                .get_block(&source_block)
                .unwrap()
                .text
                .to_string(),
            "See [[New Target]]"
        );
        assert_eq!(context.executor.undo_stack_len(), 0);
        assert_eq!(context.executor.redo_stack_len(), 0);
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 11);
        assert_eq!(
            context.executor.pane_state.reference().unwrap().target,
            crate::core::view_state::ViewTarget::SinglePage(source_key)
        );
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_none()
        );
        assert!(context.runtime_state.prepared_rows_key.is_none());
        assert!(!context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            !context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        let rendered = render_final_document(
            context.executor,
            context.runtime_state,
            context.workspace_dir,
        );
        assert!(rendered.contains("New Target"), "{rendered}");
        assert!(rendered.contains("See New Target"), "{rendered}");
    }

    #[test]
    fn delete_keymap_confirmation_routes_split_view_removal_through_runtime_boundary() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = temp_dir.path().join("workspaces.toml");
        let deleted_key = crate::core::document::PageKey::from_name("Delete Me");
        let block_id = executor.document.create_block_with_text("delete marker");
        executor
            .document
            .get_or_create_page("Delete Me".to_string());
        executor
            .document
            .add_root_block_to_page(&deleted_key, block_id);
        let other_key = crate::core::document::PageKey::from_name("Other");
        let other_block = executor.document.create_block_with_text("other marker");
        executor.document.get_or_create_page("Other".to_string());
        executor
            .document
            .add_root_block_to_page(&other_key, other_block);
        executor.view_mode = ViewMode::single_page(deleted_key.clone());
        assert!(
            executor
                .execute(Command::OpenPageByNameInReferencePane {
                    query: "Other".to_string(),
                    mount_alias: None,
                })
                .success
        );
        assert!(runtime_state.page_search.open(&mut executor));
        for ch in "delete marker".chars() {
            runtime_state.page_search.insert_char(ch, &mut executor);
        }
        let reference_pane = executor.pane_state.reference().unwrap().clone();
        executor.with_render_pane_state(
            &reference_pane.target,
            &reference_pane.state,
            |executor| {
                assert!(
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .open(executor)
                );
                for ch in "other marker".chars() {
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .insert_char(ch, executor);
                }
            },
        );
        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        let mut persistence = crate::core::config::PersistenceConfig::default();
        persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
        executor.set_persistence_context(temp_dir.path().to_path_buf(), persistence.clone());
        let page_file = crate::core::persistence::page_file_path(
            &deleted_key,
            "Delete Me",
            temp_dir.path(),
            &persistence,
            true,
        )
        .unwrap();
        std::fs::write(&page_file, "- delete marker").unwrap();
        crate::core::commands::test_helpers::mark_file_loaded(
            &mut executor,
            &deleted_key,
            &page_file,
        );
        let other_before = executor.pane_state.reference().unwrap().clone();
        let history_before = executor.navigation_history.clone();
        runtime_state.viewport.set_scroll_offset(7);
        runtime_state
            .reference_pane_render
            .viewport
            .set_scroll_offset(13);
        runtime_state.viewport.set_focus(block_id);
        runtime_state
            .reference_pane_render
            .viewport
            .set_focus(other_block);
        runtime_state
            .viewport
            .cache_neighborhood(&deleted_key, vec![block_id]);
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(
                &crate::core::document::PageKey::from_name("Other"),
                vec![executor.cursor_block_id()],
            );
        assert!(runtime_state.viewport.has_cached_neighborhood());
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        prime_prepared_rows(&executor, &mut runtime_state);
        assert!(runtime_state.prepared_rows_key.is_some());
        assert!(
            runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        let undo_before = executor.undo_stack_len();
        let redo_before = executor.redo_stack_len();

        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let config = AppConfig::default();
        delete_page_dialog.open("Delete Me".to_string(), false);
        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: temp_dir.path(),
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            &mut context,
        ));
        assert!(!context.delete_page_dialog.is_open());
        assert!(context.executor.document.get_page(&deleted_key).is_some());
        assert!(page_file.exists());
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &other_before
        );
        assert_eq!(context.executor.navigation_history, history_before);
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 7);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .scroll_offset(),
            13
        );
        assert!(context.runtime_state.prepared_rows_key.is_some());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        assert!(context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert_eq!(context.executor.undo_stack_len(), undo_before);
        assert_eq!(context.executor.redo_stack_len(), redo_before);
        context
            .delete_page_dialog
            .open("Delete Me".to_string(), false);
        let page_count_before_failure = context.executor.document.pages().count();
        let target_roots_before_failure = context
            .executor
            .document
            .get_page(&deleted_key)
            .unwrap()
            .root_blocks
            .clone();
        let target_text_before_failure = context
            .executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text
            .to_string();
        let reference_text_before_failure = context
            .executor
            .document
            .get_block(&other_block)
            .unwrap()
            .text
            .to_string();

        std::fs::remove_file(&page_file).unwrap();
        std::fs::create_dir(&page_file).unwrap();
        assert!(dispatch_dialog_key_event_with_keymap(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &Keymap::arrow_first(),
            &mut context,
        ));
        assert!(context.delete_page_dialog.is_open());
        assert!(context.delete_page_dialog.error);
        assert!(context.executor.document.get_page(&deleted_key).is_some());
        assert_eq!(
            context.executor.document.pages().count(),
            page_count_before_failure
        );
        assert_eq!(
            context
                .executor
                .document
                .get_page(&deleted_key)
                .unwrap()
                .root_blocks,
            target_roots_before_failure
        );
        assert_eq!(
            context
                .executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text
                .to_string(),
            target_text_before_failure
        );
        assert_eq!(
            context
                .executor
                .document
                .get_block(&other_block)
                .unwrap()
                .text
                .to_string(),
            reference_text_before_failure
        );
        assert_eq!(context.runtime_state.page_search.match_count(), 1);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(context.executor.undo_stack_len(), undo_before);
        assert_eq!(context.executor.redo_stack_len(), redo_before);
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &other_before
        );
        assert_eq!(context.executor.navigation_history, history_before);
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 7);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .scroll_offset(),
            13
        );
        assert!(context.runtime_state.prepared_rows_key.is_some());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        assert!(context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        std::fs::remove_dir(&page_file).unwrap();
        std::fs::write(&page_file, "- delete marker").unwrap();

        assert!(dispatch_dialog_key_event_with_keymap(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &Keymap::arrow_first(),
            &mut context,
        ));
        assert!(context.executor.document.get_page(&deleted_key).is_none());
        assert_eq!(context.runtime_state.page_search.match_count(), 0);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert!(!page_file.exists());
        assert!(!context.delete_page_dialog.is_open());
        assert_eq!(context.executor.undo_stack_len(), undo_before);
        assert_eq!(context.executor.redo_stack_len(), redo_before);
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &other_before
        );
        assert_eq!(context.executor.navigation_history, history_before);
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 7);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .scroll_offset(),
            13
        );
        assert!(context.runtime_state.prepared_rows_key.is_none());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_none()
        );
        assert!(!context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            !context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_none()
        );
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        context.runtime_state.page_search.close();
        context
            .runtime_state
            .reference_pane_render
            .page_search
            .close();
        let rendered = render_final_document(
            context.executor,
            context.runtime_state,
            context.workspace_dir,
        );
        assert!(rendered.contains("Other"), "{rendered}");
        assert!(!rendered.contains("delete marker"), "{rendered}");
    }

    #[test]
    fn move_dialog_enter_retains_placeholder_and_reference_pane_state() {
        let (mut executor, mut runtime_state) = test_runtime_state_and_executor();
        let temp_dir = tempfile::tempdir().unwrap();
        let current_workspace = temp_dir.path().join("Current");
        let target_workspace = temp_dir.path().join("Target");
        std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
        std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
        executor.set_persistence_context(
            current_workspace.clone(),
            crate::core::config::PersistenceConfig::default(),
        );
        let moved_key = crate::core::document::PageKey::from_name("default");
        let moved_block = executor.cursor_block_id();
        executor.document.get_block_mut(&moved_block).unwrap().text =
            crate::core::text::TextBuffer::from_str("move marker");
        let other_key = crate::core::document::PageKey::from_name("Other");
        let other_block = executor.document.create_block_with_text("other marker");
        executor.document.get_or_create_page("Other".to_string());
        executor
            .document
            .add_root_block_to_page(&other_key, other_block);
        assert!(
            executor
                .execute(Command::OpenPageByNameInReferencePane {
                    query: "Other".into(),
                    mount_alias: None,
                })
                .success
        );
        assert!(runtime_state.page_search.open(&mut executor));
        for ch in "move marker".chars() {
            runtime_state.page_search.insert_char(ch, &mut executor);
        }
        let reference_pane = executor.pane_state.reference().unwrap().clone();
        executor.with_render_pane_state(
            &reference_pane.target,
            &reference_pane.state,
            |executor| {
                assert!(
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .open(executor)
                );
                for ch in "other marker".chars() {
                    runtime_state
                        .reference_pane_render
                        .page_search
                        .insert_char(ch, executor);
                }
            },
        );
        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(
            executor.current_view_target(),
            crate::core::view_state::ViewTarget::SinglePage(moved_key.clone())
        );
        runtime_state.viewport.set_scroll_offset(5);
        runtime_state
            .reference_pane_render
            .viewport
            .set_scroll_offset(17);
        runtime_state.viewport.set_focus(moved_block);
        runtime_state
            .reference_pane_render
            .viewport
            .set_focus(other_block);
        runtime_state
            .viewport
            .cache_neighborhood(&moved_key, vec![moved_block]);
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(&other_key, vec![other_block]);
        assert!(runtime_state.viewport.has_cached_neighborhood());
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        prime_prepared_rows(&executor, &mut runtime_state);
        assert!(runtime_state.prepared_rows_key.is_some());
        assert!(
            runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_some()
        );
        let primary_history_before = executor.pane_state.primary().navigation_history.clone();
        let reference_history_before = executor
            .pane_state
            .reference()
            .unwrap()
            .navigation_history
            .clone();
        let reference_before = executor.pane_state.reference().unwrap().clone();
        let undo_before = executor.undo_stack_len();
        let redo_before = executor.redo_stack_len();

        let mut config = AppConfig::default();
        config.persistence.pages_directory = "pages".to_string();
        let mut workspace_state = WorkspaceState::default();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "default".to_string(),
            current_workspace.clone(),
            "pages",
            &[],
        );
        for c in target_workspace.display().to_string().chars() {
            move_page_dialog.insert_char(c, "pages", "default");
        }
        move_page_dialog.move_focus_down();
        move_page_dialog.toggle_keep_placeholder_page();
        assert!(move_page_dialog.can_confirm);
        let mut quick_open = QuickOpenState::new(20);
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut pending_workspace_switch = None;
        let mut should_quit = false;
        let workspace_state_path = current_workspace.join("workspaces.toml");
        let mut context = DialogDispatchContext {
            executor: &mut executor,
            config: &config,
            runtime_state: &mut runtime_state,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: &current_workspace,
            workspace_state_path: &workspace_state_path,
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };

        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &mut context,
        ));
        assert!(!context.move_page_dialog.is_open());
        assert!(target_workspace.join("pages").join("default.md").exists());
        assert_eq!(context.runtime_state.page_search.match_count(), 0);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        let retained_page = context.executor.document.get_page(&moved_key).unwrap();
        assert_eq!(retained_page.root_blocks.len(), 1);
        assert!(
            context
                .executor
                .document
                .get_block(&retained_page.root_blocks[0])
                .unwrap()
                .text
                .to_string()
                .contains("Target")
        );
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &reference_before
        );
        assert_eq!(
            context.executor.pane_state.primary().navigation_history,
            primary_history_before
        );
        assert_eq!(
            context
                .executor
                .pane_state
                .reference()
                .unwrap()
                .navigation_history,
            reference_history_before
        );
        assert_eq!(context.runtime_state.viewport.scroll_offset(), 5);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .viewport
                .scroll_offset(),
            17
        );
        assert_eq!(context.executor.undo_stack_len(), undo_before);
        assert_eq!(context.executor.redo_stack_len(), redo_before);
        assert_eq!(
            context.executor.current_view_target(),
            crate::core::view_state::ViewTarget::SinglePage(moved_key.clone())
        );
        assert!(context.runtime_state.prepared_rows_key.is_none());
        assert!(
            context
                .runtime_state
                .reference_pane_render
                .prepared_rows_key
                .is_none()
        );
        assert!(!context.runtime_state.viewport.has_cached_neighborhood());
        assert!(
            !context
                .runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        let rendered = render_final_document(
            context.executor,
            context.runtime_state,
            context.workspace_dir,
        );
        assert!(rendered.contains("Target"), "{rendered}");
        assert!(rendered.contains("other marker"), "{rendered}");

        let removal_workspace = temp_dir.path().join("RemovalTarget");
        std::fs::create_dir_all(removal_workspace.join("pages")).unwrap();
        context.move_page_dialog.open(
            "default".to_string(),
            current_workspace.clone(),
            "pages",
            &[],
        );
        context.move_page_dialog.toggle_keep_placeholder_page();
        for c in removal_workspace.display().to_string().chars() {
            context.move_page_dialog.insert_char(c, "pages", "default");
        }
        assert!(context.move_page_dialog.can_confirm);
        context.runtime_state.page_search.close();
        assert!(context.runtime_state.page_search.open(context.executor));
        for ch in "Target".chars() {
            context
                .runtime_state
                .page_search
                .insert_char(ch, context.executor);
        }
        assert_eq!(context.runtime_state.page_search.match_count(), 1);
        assert!(dispatch_dialog_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            &mut context,
        ));
        assert!(context.executor.document.get_page(&moved_key).is_none());
        assert_eq!(context.runtime_state.page_search.match_count(), 0);
        assert_eq!(
            context
                .runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(
            context.executor.pane_state.reference().unwrap(),
            &reference_before
        );
        assert!(removal_workspace.join("pages").join("default.md").exists());
        let rendered = render_final_document(
            context.executor,
            context.runtime_state,
            context.workspace_dir,
        );
        assert!(rendered.contains("other marker"), "{rendered}");
    }
}

#[cfg(test)]
#[path = "tests/move_dialog_tests.rs"]
mod move_dialog_tests;
#[cfg(test)]
#[path = "tests/rename_dialog_tests.rs"]
mod rename_dialog_tests;
