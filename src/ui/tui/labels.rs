use crate::core::commands::Command;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode};
use crate::ui::keymap_config::{
    AppAction, command_registry_entry_for_app_action, command_registry_entry_for_command,
};
use crate::ui::tui::KeyAction;
use rust_i18n::t;

fn registry_label(action: &KeyAction, long: bool) -> Option<String> {
    let labels = match action {
        KeyAction::Command(command) => command_registry_entry_for_command(command)?.labels,
        KeyAction::OpenQuickOpen => {
            command_registry_entry_for_app_action(AppAction::OpenQuickOpen)?.labels
        }
        KeyAction::OpenWorkspaceSwitcher => {
            command_registry_entry_for_app_action(AppAction::OpenWorkspaceSwitcher)?.labels
        }
        KeyAction::OpenTemplatePicker => {
            command_registry_entry_for_app_action(AppAction::OpenTemplatePicker)?.labels
        }
        KeyAction::OpenCommandList => {
            command_registry_entry_for_app_action(AppAction::OpenHelp)?.labels
        }
        KeyAction::Quit => command_registry_entry_for_app_action(AppAction::Quit)?.labels,
        KeyAction::None => return None,
    };
    let key = if long {
        labels.long_key
    } else {
        labels.short_key
    };
    Some(match labels.interpolation_index {
        Some(index) => t!(key, index = index).to_string(),
        None => t!(key).to_string(),
    })
}

pub(crate) fn action_label(action: &KeyAction) -> String {
    if let Some(label) = registry_label(action, false) {
        return label;
    }

    match action {
        KeyAction::Command(command) => match command {
            Command::MoveUp => t!("commands.short.move_up").to_string(),
            Command::MoveDown => t!("commands.short.move_down").to_string(),
            Command::MoveLeft => t!("commands.short.move_left").to_string(),
            Command::MoveRight => t!("commands.short.move_right").to_string(),
            Command::SelectPrevBlock => t!("commands.short.select_prev_block").to_string(),
            Command::SelectNextBlock => t!("commands.short.select_next_block").to_string(),
            Command::SelectPageUp => t!("commands.short.select_page_up").to_string(),
            Command::SelectPageDown => t!("commands.short.select_page_down").to_string(),
            Command::MoveSelectionUp => t!("commands.short.move_selection_up").to_string(),
            Command::MoveSelectionDown => t!("commands.short.move_selection_down").to_string(),
            Command::ExtendSelectionLeft => t!("commands.short.extend_selection_left").to_string(),
            Command::ExtendSelectionRight => {
                t!("commands.short.extend_selection_right").to_string()
            }
            Command::ExtendSelectionUp => t!("commands.short.extend_selection_up").to_string(),
            Command::ExtendSelectionDown => t!("commands.short.extend_selection_down").to_string(),
            Command::ExtendBlockSelectionUp => {
                t!("commands.short.extend_block_selection_up").to_string()
            }
            Command::ExtendBlockSelectionDown => {
                t!("commands.short.extend_block_selection_down").to_string()
            }
            Command::MoveWordLeft => t!("commands.short.move_word_left").to_string(),
            Command::MoveWordRight => t!("commands.short.move_word_right").to_string(),
            Command::ExtendSelectionWordLeft => {
                t!("commands.short.extend_selection_word_left").to_string()
            }
            Command::ExtendSelectionWordRight => {
                t!("commands.short.extend_selection_word_right").to_string()
            }
            Command::ExtendSelectionHome => t!("commands.short.extend_selection_home").to_string(),
            Command::ExtendSelectionEnd => t!("commands.short.extend_selection_end").to_string(),
            Command::Home => t!("commands.short.home").to_string(),
            Command::End => t!("commands.short.end").to_string(),
            Command::DocumentHome => t!("commands.short.document_home").to_string(),
            Command::DocumentEnd => t!("commands.short.document_end").to_string(),
            Command::SplitBlock => t!("commands.short.split_block").to_string(),
            Command::EnterEditFromSelection => {
                t!("commands.short.enter_edit_from_selection").to_string()
            }
            Command::OpenTaskSourceFromSelection => {
                t!("commands.short.open_task_source_from_selection").to_string()
            }
            Command::DeleteBackward => t!("commands.short.delete_backward").to_string(),
            Command::DeleteForward => t!("commands.short.delete_forward").to_string(),
            Command::DeleteWordBackward => t!("commands.short.delete_word_backward").to_string(),
            Command::DeleteWordForward => t!("commands.short.delete_word_forward").to_string(),
            Command::DeleteSelectionSubtree => {
                t!("commands.short.delete_selection_subtree").to_string()
            }
            Command::DeleteMultiBlockSelection => {
                t!("commands.short.delete_multi_block_selection").to_string()
            }
            Command::Indent => t!("commands.short.indent").to_string(),
            Command::Outdent => t!("commands.short.outdent").to_string(),
            Command::IndentMultiBlockSelection => {
                t!("commands.short.indent_multi_block_selection").to_string()
            }
            Command::OutdentMultiBlockSelection => {
                t!("commands.short.outdent_multi_block_selection").to_string()
            }
            Command::Undo => t!("commands.short.undo").to_string(),
            Command::Redo => t!("commands.short.redo").to_string(),
            Command::CopySelection => t!("commands.short.copy_selection").to_string(),
            Command::CutSelection => t!("commands.short.cut_selection").to_string(),
            Command::PasteFromClipboard => t!("commands.short.paste_from_clipboard").to_string(),
            Command::CopyCodeBlockToClipboard => {
                t!("commands.short.copy_code_block_to_clipboard").to_string()
            }
            Command::CopyBlockSelection => t!("commands.short.copy_block_selection").to_string(),
            Command::CutBlockSelection => t!("commands.short.cut_block_selection").to_string(),
            Command::PasteBlocksFromClipboard => {
                t!("commands.short.paste_blocks_from_clipboard").to_string()
            }
            Command::DeleteSelection => t!("commands.short.delete_selection").to_string(),
            Command::ReplaceSelection { .. } => t!("commands.short.replace_selection").to_string(),
            Command::GoToPageProperty => t!("commands.short.go_to_page_property").to_string(),
            Command::CycleTaskStatus => t!("commands.short.cycle_task_status").to_string(),
            Command::ToggleBlockCollapse => t!("commands.short.toggle_block_collapse").to_string(),
            Command::CollapseBlock => t!("commands.short.collapse_block").to_string(),
            Command::ExpandBlock => t!("commands.short.expand_block").to_string(),
            Command::ToggleNumberedList => t!("commands.short.toggle_numbered_list").to_string(),
            Command::EnterSelectionMode => t!("commands.short.enter_selection_mode").to_string(),
            Command::ClearSelection => t!("commands.short.clear_selection").to_string(),
            Command::CopyBlockReference => t!("commands.short.copy_block_reference").to_string(),
            Command::OpenPageSearch => t!("commands.short.open_page_search").to_string(),
            Command::FindNextMatch => t!("commands.short.find_next_match").to_string(),
            Command::FindPreviousMatch => t!("commands.short.find_previous_match").to_string(),
            Command::OpenFirstLink => t!("commands.short.open_first_link").to_string(),
            Command::OpenLinkAtIndex { index } => {
                t!("commands.short.open_link_at_index", index = index + 1).to_string()
            }
            Command::DismissAlerts => t!("commands.short.dismiss_alerts").to_string(),
            Command::OpenConfigFile => t!("commands.short.open_config_file").to_string(),
            Command::OpenTasksOverview => t!("commands.short.open_tasks_overview").to_string(),
            Command::StartTaskTracking => t!("commands.short.start_task_tracking").to_string(),
            Command::PauseTaskTracking => t!("commands.short.pause_task_tracking").to_string(),
            Command::FinishTaskTracking => t!("commands.short.finish_task_tracking").to_string(),
            Command::OpenTaskDueDialog => t!("commands.short.open_task_due_dialog").to_string(),
            Command::OpenTaskPriorityDialog => {
                t!("commands.short.open_task_priority_dialog").to_string()
            }
            Command::ToggleTasksOverviewGrouping => {
                t!("commands.short.toggle_task_grouping").to_string()
            }
            Command::ToggleTasksOverviewCompleted => {
                t!("commands.short.toggle_task_completed").to_string()
            }
            Command::OpenBlockExcerpt => t!("commands.short.open_block_excerpt").to_string(),
            Command::ToggleJournalStream => t!("commands.short.open_journal_stream").to_string(),
            Command::JumpToTodayAndEdit => t!("commands.short.jump_to_today_and_edit").to_string(),
            Command::JumpToPreviousDay => t!("commands.short.jump_to_previous_day").to_string(),
            Command::JumpToNextDay => t!("commands.short.jump_to_next_day").to_string(),
            Command::NavigateBack => t!("commands.short.navigate_back").to_string(),
            Command::NavigateForward => t!("commands.short.navigate_forward").to_string(),
            Command::OpenCurrentTargetInReferencePane => {
                t!("commands.short.open_current_target_in_reference_pane").to_string()
            }
            Command::OpenSelectedSourceInReferencePane => {
                t!("commands.short.open_selected_source_in_reference_pane").to_string()
            }
            Command::OpenInReferencePane { .. } => {
                t!("commands.short.open_in_reference_pane").to_string()
            }
            Command::CloseReferencePane => t!("commands.short.close_reference_pane").to_string(),
            Command::FocusOtherPane => t!("commands.short.focus_other_pane").to_string(),
            Command::ScrollReferencePaneUp => {
                t!("commands.short.scroll_reference_pane_up").to_string()
            }
            Command::ScrollReferencePaneDown => {
                t!("commands.short.scroll_reference_pane_down").to_string()
            }
            Command::FollowLink => t!("commands.short.follow_link").to_string(),
            Command::FollowLinkInReferencePane => {
                t!("commands.short.follow_link_in_reference_pane").to_string()
            }
            Command::OpenRenamePageDialog => {
                t!("commands.short.open_rename_page_dialog").to_string()
            }
            Command::OpenDeletePageDialog => {
                t!("commands.short.open_delete_page_dialog").to_string()
            }
            Command::OpenMovePageToWorkspaceDialog => {
                t!("commands.short.open_move_page_to_workspace_dialog").to_string()
            }
            Command::MovePageToWorkspaceSelectAllLinkedPages => {
                t!("commands.short.move_page_to_workspace_select_all_linked_pages").to_string()
            }
            Command::MovePageToWorkspaceDeselectAllLinkedPages => {
                t!("commands.short.move_page_to_workspace_deselect_all_linked_pages").to_string()
            }
            Command::GitCommit => t!("commands.short.git_commit").to_string(),
            Command::GitPullRebase => t!("commands.short.git_pull_rebase").to_string(),
            Command::GitFetch => t!("commands.short.git_fetch").to_string(),
            Command::TableMoveCursorUp => t!("commands.short.table_move_cursor_up").to_string(),
            Command::TableMoveCursorDown => t!("commands.short.table_move_cursor_down").to_string(),
            Command::TableMoveCursorLeft => t!("commands.short.table_move_cursor_left").to_string(),
            Command::TableMoveCursorRight => {
                t!("commands.short.table_move_cursor_right").to_string()
            }
            Command::TableNextCell => t!("commands.short.table_next_cell").to_string(),
            Command::TablePrevCell => t!("commands.short.table_prev_cell").to_string(),
            Command::TableEnterCellEdit => t!("commands.short.table_enter_cell_edit").to_string(),
            Command::TableCloseEditor => t!("commands.short.table_close_editor").to_string(),
            Command::TableInsertRowBelow => t!("commands.short.table_insert_row_below").to_string(),
            Command::TableInsertRowAbove => t!("commands.short.table_insert_row_above").to_string(),
            Command::TableInsertColRight => t!("commands.short.table_insert_col_right").to_string(),
            Command::TableInsertColLeft => t!("commands.short.table_insert_col_left").to_string(),
            Command::TableDeleteRow => t!("commands.short.table_delete_row").to_string(),
            Command::TableDeleteCol => t!("commands.short.table_delete_col").to_string(),
            Command::TableMoveRowUp => t!("commands.short.table_move_row_up").to_string(),
            Command::TableMoveRowDown => t!("commands.short.table_move_row_down").to_string(),
            Command::TableMoveColLeft => t!("commands.short.table_move_col_left").to_string(),
            Command::TableMoveColRight => t!("commands.short.table_move_col_right").to_string(),
            Command::TableCycleAlignment => t!("commands.short.table_cycle_alignment").to_string(),
            Command::InsertText { text } => {
                if text == "\n" {
                    t!("commands.short.insert_hard_line_break").to_string()
                } else {
                    t!("commands.short.insert_text").to_string()
                }
            }
            _ => format!("{:?}", command),
        },
        KeyAction::OpenQuickOpen => t!("commands.short.open_quick_open").to_string(),
        KeyAction::OpenWorkspaceSwitcher => {
            t!("commands.short.open_workspace_switcher").to_string()
        }
        KeyAction::OpenTemplatePicker => t!("commands.short.insert_template").to_string(),
        KeyAction::OpenCommandList => t!("commands.short.open_command_list").to_string(),
        KeyAction::Quit => t!("commands.short.quit").to_string(),
        KeyAction::None => t!("commands.short.none").to_string(),
    }
}

pub fn action_label_long(action: &KeyAction) -> String {
    if let Some(label) = registry_label(action, true) {
        return label;
    }

    match action {
        KeyAction::Command(command) => match command {
            Command::MoveUp => t!("commands.long.move_up").to_string(),
            Command::MoveDown => t!("commands.long.move_down").to_string(),
            Command::MoveLeft => t!("commands.long.move_left").to_string(),
            Command::MoveRight => t!("commands.long.move_right").to_string(),
            Command::MoveWordLeft => t!("commands.long.move_word_left").to_string(),
            Command::MoveWordRight => t!("commands.long.move_word_right").to_string(),
            Command::Home => t!("commands.long.home").to_string(),
            Command::End => t!("commands.long.end").to_string(),
            Command::DocumentHome => t!("commands.long.document_home").to_string(),
            Command::DocumentEnd => t!("commands.long.document_end").to_string(),
            Command::SelectPrevBlock => t!("commands.long.select_prev_block").to_string(),
            Command::SelectNextBlock => t!("commands.long.select_next_block").to_string(),
            Command::SelectPageUp => t!("commands.long.select_page_up").to_string(),
            Command::SelectPageDown => t!("commands.long.select_page_down").to_string(),
            Command::MoveSelectionUp => t!("commands.long.move_selection_up").to_string(),
            Command::MoveSelectionDown => t!("commands.long.move_selection_down").to_string(),
            Command::ExtendSelectionLeft => t!("commands.long.extend_selection_left").to_string(),
            Command::ExtendSelectionRight => t!("commands.long.extend_selection_right").to_string(),
            Command::ExtendSelectionUp => t!("commands.long.extend_selection_up").to_string(),
            Command::ExtendSelectionDown => t!("commands.long.extend_selection_down").to_string(),
            Command::ExtendSelectionWordLeft => {
                t!("commands.long.extend_selection_word_left").to_string()
            }
            Command::ExtendSelectionWordRight => {
                t!("commands.long.extend_selection_word_right").to_string()
            }
            Command::ExtendSelectionHome => t!("commands.long.extend_selection_home").to_string(),
            Command::ExtendSelectionEnd => t!("commands.long.extend_selection_end").to_string(),
            Command::ExtendBlockSelectionUp => {
                t!("commands.long.extend_block_selection_up").to_string()
            }
            Command::ExtendBlockSelectionDown => {
                t!("commands.long.extend_block_selection_down").to_string()
            }
            Command::InsertText { text } => {
                if text == "\n" {
                    t!("commands.long.insert_hard_line_break").to_string()
                } else {
                    t!("commands.long.insert_text").to_string()
                }
            }
            Command::DeleteBackward => t!("commands.long.delete_backward").to_string(),
            Command::DeleteForward => t!("commands.long.delete_forward").to_string(),
            Command::DeleteWordBackward => t!("commands.long.delete_word_backward").to_string(),
            Command::DeleteWordForward => t!("commands.long.delete_word_forward").to_string(),
            Command::DeleteSelection => t!("commands.long.delete_selection").to_string(),
            Command::DeleteSelectionSubtree => {
                t!("commands.long.delete_selection_subtree").to_string()
            }
            Command::DeleteMultiBlockSelection => {
                t!("commands.long.delete_multi_block_selection").to_string()
            }
            Command::ReplaceSelection { .. } => t!("commands.long.replace_selection").to_string(),
            Command::SplitBlock => t!("commands.long.split_block").to_string(),
            Command::Indent => t!("commands.long.indent").to_string(),
            Command::Outdent => t!("commands.long.outdent").to_string(),
            Command::IndentMultiBlockSelection => {
                t!("commands.long.indent_multi_block_selection").to_string()
            }
            Command::OutdentMultiBlockSelection => {
                t!("commands.long.outdent_multi_block_selection").to_string()
            }
            Command::CopySelection => t!("commands.long.copy_selection").to_string(),
            Command::CutSelection => t!("commands.long.cut_selection").to_string(),
            Command::PasteFromClipboard => t!("commands.long.paste_from_clipboard").to_string(),
            Command::CopyCodeBlockToClipboard => {
                t!("commands.long.copy_code_block_to_clipboard").to_string()
            }
            Command::CopyBlockSelection => t!("commands.long.copy_block_selection").to_string(),
            Command::CutBlockSelection => t!("commands.long.cut_block_selection").to_string(),
            Command::PasteBlocksFromClipboard => {
                t!("commands.long.paste_blocks_from_clipboard").to_string()
            }
            Command::CopyBlockReference => t!("commands.long.copy_block_reference").to_string(),
            Command::OpenPageSearch => t!("commands.long.open_page_search").to_string(),
            Command::FindNextMatch => t!("commands.long.find_next_match").to_string(),
            Command::FindPreviousMatch => t!("commands.long.find_previous_match").to_string(),
            Command::EnterSelectionMode => t!("commands.long.enter_selection_mode").to_string(),
            Command::EnterEditFromSelection => {
                t!("commands.long.enter_edit_from_selection").to_string()
            }
            Command::OpenTaskSourceFromSelection => {
                t!("commands.long.open_task_source_from_selection").to_string()
            }
            Command::ClearSelection => t!("commands.long.clear_selection").to_string(),
            Command::GoToPageProperty => t!("commands.long.go_to_page_property").to_string(),
            Command::CycleTaskStatus => t!("commands.long.cycle_task_status").to_string(),
            Command::ToggleBlockCollapse => t!("commands.long.toggle_block_collapse").to_string(),
            Command::CollapseBlock => t!("commands.long.collapse_block").to_string(),
            Command::ExpandBlock => t!("commands.long.expand_block").to_string(),
            Command::ToggleNumberedList => t!("commands.long.toggle_numbered_list").to_string(),
            Command::FollowLink => t!("commands.long.follow_link").to_string(),
            Command::FollowLinkInReferencePane => {
                t!("commands.long.follow_link_in_reference_pane").to_string()
            }
            Command::OpenRenamePageDialog => {
                t!("commands.long.open_rename_page_dialog").to_string()
            }
            Command::OpenDeletePageDialog => {
                t!("commands.long.open_delete_page_dialog").to_string()
            }
            Command::OpenMovePageToWorkspaceDialog => {
                t!("commands.long.open_move_page_to_workspace_dialog").to_string()
            }
            Command::MovePageToWorkspaceSelectAllLinkedPages => {
                t!("commands.long.move_page_to_workspace_select_all_linked_pages").to_string()
            }
            Command::MovePageToWorkspaceDeselectAllLinkedPages => {
                t!("commands.long.move_page_to_workspace_deselect_all_linked_pages").to_string()
            }
            Command::OpenFirstLink => t!("commands.long.open_first_link").to_string(),
            Command::OpenLinkAtIndex { index } => {
                t!("commands.long.open_link_at_index", index = index + 1).to_string()
            }
            Command::DismissAlerts => t!("commands.long.dismiss_alerts").to_string(),
            Command::OpenConfigFile => t!("commands.long.open_config_file").to_string(),
            Command::OpenTasksOverview => t!("commands.long.open_tasks_overview").to_string(),
            Command::StartTaskTracking => t!("commands.long.start_task_tracking").to_string(),
            Command::PauseTaskTracking => t!("commands.long.pause_task_tracking").to_string(),
            Command::FinishTaskTracking => t!("commands.long.finish_task_tracking").to_string(),
            Command::OpenTaskDueDialog => t!("commands.long.open_task_due_dialog").to_string(),
            Command::OpenTaskPriorityDialog => {
                t!("commands.long.open_task_priority_dialog").to_string()
            }
            Command::ToggleTasksOverviewGrouping => {
                t!("commands.long.toggle_task_grouping").to_string()
            }
            Command::ToggleTasksOverviewCompleted => {
                t!("commands.long.toggle_task_completed").to_string()
            }
            Command::OpenBlockExcerpt => t!("commands.long.open_block_excerpt").to_string(),
            Command::ToggleJournalStream => t!("commands.long.open_journal_stream").to_string(),
            Command::JumpToTodayAndEdit => t!("commands.long.jump_to_today_and_edit").to_string(),
            Command::JumpToPreviousDay => t!("commands.long.jump_to_previous_day").to_string(),
            Command::JumpToNextDay => t!("commands.long.jump_to_next_day").to_string(),
            Command::NavigateBack => t!("commands.long.navigate_back").to_string(),
            Command::NavigateForward => t!("commands.long.navigate_forward").to_string(),
            Command::OpenCurrentTargetInReferencePane => {
                t!("commands.long.open_current_target_in_reference_pane").to_string()
            }
            Command::OpenSelectedSourceInReferencePane => {
                t!("commands.long.open_selected_source_in_reference_pane").to_string()
            }
            Command::OpenInReferencePane { .. } => {
                t!("commands.long.open_in_reference_pane").to_string()
            }
            Command::CloseReferencePane => t!("commands.long.close_reference_pane").to_string(),
            Command::FocusOtherPane => t!("commands.long.focus_other_pane").to_string(),
            Command::ScrollReferencePaneUp => {
                t!("commands.long.scroll_reference_pane_up").to_string()
            }
            Command::ScrollReferencePaneDown => {
                t!("commands.long.scroll_reference_pane_down").to_string()
            }
            Command::Undo => t!("commands.long.undo").to_string(),
            Command::Redo => t!("commands.long.redo").to_string(),
            Command::GitCommit => t!("commands.long.git_commit").to_string(),
            Command::GitPullRebase => t!("commands.long.git_pull_rebase").to_string(),
            Command::GitFetch => t!("commands.long.git_fetch").to_string(),
            Command::TableMoveCursorUp => t!("commands.long.table_move_cursor_up").to_string(),
            Command::TableMoveCursorDown => t!("commands.long.table_move_cursor_down").to_string(),
            Command::TableMoveCursorLeft => t!("commands.long.table_move_cursor_left").to_string(),
            Command::TableMoveCursorRight => {
                t!("commands.long.table_move_cursor_right").to_string()
            }
            Command::TableNextCell => t!("commands.long.table_next_cell").to_string(),
            Command::TablePrevCell => t!("commands.long.table_prev_cell").to_string(),
            Command::TableEnterCellEdit => t!("commands.long.table_enter_cell_edit").to_string(),
            Command::TableCloseEditor => t!("commands.long.table_close_editor").to_string(),
            Command::TableInsertRowBelow => t!("commands.long.table_insert_row_below").to_string(),
            Command::TableInsertRowAbove => t!("commands.long.table_insert_row_above").to_string(),
            Command::TableInsertColRight => t!("commands.long.table_insert_col_right").to_string(),
            Command::TableInsertColLeft => t!("commands.long.table_insert_col_left").to_string(),
            Command::TableDeleteRow => t!("commands.long.table_delete_row").to_string(),
            Command::TableDeleteCol => t!("commands.long.table_delete_col").to_string(),
            Command::TableMoveRowUp => t!("commands.long.table_move_row_up").to_string(),
            Command::TableMoveRowDown => t!("commands.long.table_move_row_down").to_string(),
            Command::TableMoveColLeft => t!("commands.long.table_move_col_left").to_string(),
            Command::TableMoveColRight => t!("commands.long.table_move_col_right").to_string(),
            Command::TableCycleAlignment => t!("commands.long.table_cycle_alignment").to_string(),
            _ => action_label(action),
        },
        KeyAction::OpenQuickOpen => t!("commands.long.open_quick_open").to_string(),
        KeyAction::OpenWorkspaceSwitcher => t!("commands.long.open_workspace_switcher").to_string(),
        KeyAction::OpenTemplatePicker => t!("commands.long.insert_template").to_string(),
        KeyAction::OpenCommandList => t!("commands.long.open_command_list").to_string(),
        KeyAction::Quit => t!("commands.long.quit").to_string(),
        KeyAction::None => t!("commands.long.none").to_string(),
    }
}

fn format_modifier_key(modifier: &str) -> String {
    match modifier {
        "ctrl" => t!("modifiers.ctrl").to_string(),
        "alt" => t!("modifiers.alt").to_string(),
        "shift" => t!("modifiers.shift").to_string(),
        _ => modifier.to_string(),
    }
}

pub(super) fn format_key(key: &NormalizedKey) -> String {
    let mut parts: Vec<String> = Vec::new();
    if key.modifiers.ctrl {
        parts.push(format_modifier_key("ctrl"));
    }
    if key.modifiers.alt {
        parts.push(format_modifier_key("alt"));
    }
    if key.modifiers.shift {
        parts.push(format_modifier_key("shift"));
    }

    let code = match &key.code {
        NormalizedKeyCode::Char(' ') => "Space".to_string(),
        NormalizedKeyCode::Char(c) => c.to_string(),
        NormalizedKeyCode::Enter => "Enter".to_string(),
        NormalizedKeyCode::Backspace => "Backspace".to_string(),
        NormalizedKeyCode::Tab => "Tab".to_string(),
        NormalizedKeyCode::Escape => "Esc".to_string(),
        NormalizedKeyCode::Left => "Left".to_string(),
        NormalizedKeyCode::Right => "Right".to_string(),
        NormalizedKeyCode::Up => "Up".to_string(),
        NormalizedKeyCode::Down => "Down".to_string(),
        NormalizedKeyCode::Home => "Home".to_string(),
        NormalizedKeyCode::End => "End".to_string(),
        NormalizedKeyCode::PageUp => "PageUp".to_string(),
        NormalizedKeyCode::PageDown => "PageDown".to_string(),
        NormalizedKeyCode::Delete => "Delete".to_string(),
        NormalizedKeyCode::Insert => "Insert".to_string(),
        NormalizedKeyCode::F(n) => format!("F{}", n),
        NormalizedKeyCode::Unknown => "Unknown".to_string(),
    };

    parts.push(code);
    parts.join("+")
}

pub(super) fn format_key_sequence(sequence: &[NormalizedKey]) -> String {
    sequence
        .iter()
        .map(format_key)
        .collect::<Vec<_>>()
        .join(" ")
}
