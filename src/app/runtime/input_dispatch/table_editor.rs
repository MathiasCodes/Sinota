use std::path::{Path, PathBuf};

use crate::app::main_loop_helpers::{
    detect_link_for_statusbar, live_focused_command_capabilities, registry_action_permitted,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::git::GitWorker;
use crate::ui::command_list::CommandListState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::{KeyAction, Keymap, KeymapDialog};
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

use super::commands::dispatch_key_action;

const STATUS_BAR_HEIGHT: usize = 3;

#[allow(clippy::too_many_arguments)] // Shares the runtime dispatch context with command handling.
pub(crate) fn dispatch_table_editor_key_event(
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
) -> bool {
    let terminal_height = runtime_state.last_viewport_area.height as usize + STATUS_BAR_HEIGHT;
    let Some(table_editor) = runtime_state.table_editor.as_mut() else {
        return false;
    };
    keymap.clear_pending();
    table_editor.set_terminal_height(terminal_height);

    if matches!(normalized.code, NormalizedKeyCode::F(1)) {
        let _ = dispatch_key_action(
            KeyAction::OpenCommandList,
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
        *should_render = true;
        return true;
    }

    if table_editor.editing {
        let handled = match (&normalized.code, &normalized.modifiers) {
            (NormalizedKeyCode::Left, m) if !m.ctrl && !m.alt && !m.shift => {
                table_editor.move_cell_cursor_left();
                true
            }
            (NormalizedKeyCode::Right, m) if !m.ctrl && !m.alt && !m.shift => {
                table_editor.move_cell_cursor_right();
                true
            }
            (NormalizedKeyCode::Home, m) if !m.ctrl && !m.alt => {
                table_editor.edit_input.move_home();
                true
            }
            (NormalizedKeyCode::End, m) if !m.ctrl && !m.alt => {
                table_editor.edit_input.move_end();
                true
            }
            (NormalizedKeyCode::Backspace, m) if !m.ctrl && !m.alt => {
                table_editor.delete_backward();
                true
            }
            (NormalizedKeyCode::Delete, m) if !m.ctrl && !m.alt => {
                table_editor.delete_forward();
                true
            }
            (NormalizedKeyCode::Enter, m) if !m.ctrl && !m.alt && !m.shift => {
                table_editor.confirm_cell_edit();
                true
            }
            (NormalizedKeyCode::Tab, m) if !m.ctrl && !m.alt && !m.shift => {
                table_editor.confirm_cell_edit();
                table_editor.next_cell();
                true
            }
            (NormalizedKeyCode::Escape, m) if !m.ctrl && !m.alt && !m.shift => {
                table_editor.cancel_cell_edit();
                true
            }
            (NormalizedKeyCode::Char(ch), m) => {
                let is_normal_typing = !m.ctrl && !m.alt;
                let is_shift_only = m.shift && !m.ctrl && !m.alt;
                let is_altgr = m.ctrl && m.alt;

                if (is_normal_typing || is_shift_only || is_altgr) && is_printable_char(*ch) {
                    table_editor.insert_char(*ch);
                }
                true
            }
            _ => true,
        };

        if handled {
            *should_render = true;
        }
        return true;
    }

    let has_link = detect_link_for_statusbar(executor).is_some();
    let context = crate::ui::tui::KeymapContext::from_executor(executor, has_link, true, false);
    let action = keymap.map_direct_with_full_context(normalized, &context);

    if matches!(action, KeyAction::OpenCommandList) {
        let _ = dispatch_key_action(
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
        *should_render = true;
        return true;
    }

    if matches!(
        action,
        KeyAction::Command(
            Command::TableMoveCursorUp
                | Command::TableMoveCursorDown
                | Command::TableMoveCursorLeft
                | Command::TableMoveCursorRight
                | Command::TableNextCell
                | Command::TablePrevCell
                | Command::TableEnterCellEdit
                | Command::TableCloseEditor
                | Command::TableInsertRowBelow
                | Command::TableInsertRowAbove
                | Command::TableInsertColRight
                | Command::TableInsertColLeft
                | Command::TableDeleteRow
                | Command::TableDeleteCol
                | Command::TableMoveRowUp
                | Command::TableMoveRowDown
                | Command::TableMoveColLeft
                | Command::TableMoveColRight
                | Command::TableCycleAlignment
        )
    ) {
        let link_info = detect_link_for_statusbar(executor);
        let capabilities = live_focused_command_capabilities(
            executor,
            &link_info,
            true,
            &runtime_state.page_search,
            KeymapDialog::None,
        );
        if !registry_action_permitted(&action, &capabilities) {
            return true;
        }
    }

    if matches!(action, KeyAction::Command(Command::TableCloseEditor)) {
        let Some(table_editor_state) = runtime_state.table_editor.as_ref() else {
            return true;
        };
        let block_changed_externally = executor
            .document
            .get_block(&table_editor_state.data.block_id)
            .map(|block| block.text_content() != table_editor_state.data.original_block_text)
            .unwrap_or(true);
        if block_changed_externally {
            runtime_state.flash_message = Some(
                "Table editor save aborted: the block changed outside the dialog.".to_string(),
            );
            runtime_state.flash_pending_clear = true;
            *should_render = true;
            return true;
        }

        let (block_id, byte_range, new_table_markdown) = runtime_state
            .table_editor
            .as_mut()
            .expect("table editor is open")
            .close();
        runtime_state.table_editor = None;
        let _ = dispatch_key_action(
            KeyAction::Command(Command::ConfirmTableEdit {
                block_id,
                byte_range,
                new_table_markdown,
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
        return true;
    }

    let table_editor = runtime_state
        .table_editor
        .as_mut()
        .expect("table editor remains open");
    match action {
        KeyAction::Command(Command::TableMoveCursorUp) => table_editor.move_up(),
        KeyAction::Command(Command::TableMoveCursorDown) => table_editor.move_down(),
        KeyAction::Command(Command::TableMoveCursorLeft) => table_editor.move_left(),
        KeyAction::Command(Command::TableMoveCursorRight) => table_editor.move_right(),
        KeyAction::Command(Command::TableNextCell) => table_editor.next_cell(),
        KeyAction::Command(Command::TablePrevCell) => table_editor.prev_cell(),
        KeyAction::Command(Command::TableEnterCellEdit) => table_editor.enter_cell_edit(),
        KeyAction::Command(Command::TableInsertRowBelow) => table_editor.insert_row_below(),
        KeyAction::Command(Command::TableInsertRowAbove) => table_editor.insert_row_above(),
        KeyAction::Command(Command::TableInsertColRight) => table_editor.insert_col_right(),
        KeyAction::Command(Command::TableInsertColLeft) => table_editor.insert_col_left(),
        KeyAction::Command(Command::TableDeleteRow) => table_editor.delete_row(),
        KeyAction::Command(Command::TableDeleteCol) => table_editor.delete_col(),
        KeyAction::Command(Command::TableMoveRowUp) => table_editor.move_row_up(),
        KeyAction::Command(Command::TableMoveRowDown) => table_editor.move_row_down(),
        KeyAction::Command(Command::TableMoveColLeft) => table_editor.move_col_left(),
        KeyAction::Command(Command::TableMoveColRight) => table_editor.move_col_right(),
        KeyAction::Command(Command::TableCycleAlignment) => table_editor.cycle_alignment(),
        KeyAction::Command(Command::TableCloseEditor) => {
            return true;
        }
        _ => {
            *should_render = true;
            return true;
        }
    }

    *should_render = true;
    true
}

#[cfg(test)]
#[path = "tests/table_editor_tests.rs"]
mod tests;
