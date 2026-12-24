use super::super::commands::dispatch_command_key_event;
use super::super::table_editor::dispatch_table_editor_key_event;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::Command;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::BlockId;
use crate::core::index::LinkIndex;
use crate::ui::command_list::CommandListState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::keymap_config::KeymapConfig;
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::text_input::SingleLineTextInputState;
use crate::ui::tui::{KeyAction, Keymap, KeymapContext};
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

fn test_runtime_state_and_executor() -> (CommandExecutor, AppRuntimeState, AppConfig, BlockId) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(link_index, 1000);
    let block_id = executor.cursor_block_id();
    let block = executor
        .document
        .get_block_mut(&block_id)
        .expect("default block exists");
    let len = block.text_content().len();
    block.delete_text(0, len);
    block.insert_text(0, "| Name | Role |\n| --- | --- |\n| Alice | Dev |");
    executor.execute(Command::EnterSelectionMode);

    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-table-editor-nonexistent-config.toml",
    ));
    config.reload.enabled = false;
    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    (executor, runtime_state, config, block_id)
}

fn test_overlay_states() -> (
    QuickOpenState,
    CommandListState,
    WorkspaceSwitcherState,
    RenamePageDialogState,
    DeletePageDialogState,
    MovePageToWorkspaceDialogState,
) {
    (
        QuickOpenState::new(20),
        CommandListState::new(),
        WorkspaceSwitcherState::new(),
        RenamePageDialogState::new(),
        DeletePageDialogState::new(),
        MovePageToWorkspaceDialogState::new(),
    )
}

fn replace_selected_table_with_plain_text(executor: &mut CommandExecutor, block_id: BlockId) {
    let block = executor
        .document
        .get_block_mut(&block_id)
        .expect("selected block exists");
    let len = block.text_content().len();
    block.delete_text(0, len);
    block.insert_text(0, "Plain text without a table");
}

#[allow(clippy::too_many_arguments)]
fn open_table_editor(
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    quick_open: &mut QuickOpenState,
    command_list: &mut CommandListState,
    workspace_switcher: &mut WorkspaceSwitcherState,
    rename_page_dialog: &mut RenamePageDialogState,
    delete_page_dialog: &mut DeletePageDialogState,
    move_page_dialog: &mut MovePageToWorkspaceDialogState,
    config: &AppConfig,
    should_render: &mut bool,
) {
    for key in [
        NormalizedKey::new(
            NormalizedKeyCode::Char('k'),
            crate::ui::input::NormalizedModifiers::ctrl(),
        ),
        NormalizedKey::bare(NormalizedKeyCode::Char('s')),
    ] {
        let _ = dispatch_command_key_event(
            &key,
            keymap,
            executor,
            runtime_state,
            quick_open,
            command_list,
            workspace_switcher,
            rename_page_dialog,
            delete_page_dialog,
            move_page_dialog,
            &[],
            Path::new("/tmp"),
            config,
            None,
            40,
            should_render,
        );
    }
}

fn assert_table_editor_action_is_dispatched(
    key: NormalizedKey,
    expected_action: Command,
    closes_editor: bool,
) {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;
    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    let context = KeymapContext::from_executor(&executor, false, true, false);
    assert_eq!(
        keymap.map_direct_with_full_context(&key, &context),
        KeyAction::Command(expected_action)
    );
    assert!(dispatch_table_editor_key_event(
        &key,
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert_eq!(runtime_state.table_editor.is_none(), closes_editor);
}

#[test]
fn open_table_editor_command_opens_runtime_dialog_state() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );
    assert!(should_render);
    let table_editor = runtime_state
        .table_editor
        .as_ref()
        .expect("table editor opened");
    assert_eq!(table_editor.data.available_width, 40);
}

#[test]
fn pck15r_default_ctrl_k_s_rejects_selected_non_table_with_english_flash_and_no_state_change() {
    let expected_flash = "Open Table Editor is not available in the current context";
    let (mut executor, mut runtime_state, config, block_id) = test_runtime_state_and_executor();
    replace_selected_table_with_plain_text(&mut executor, block_id);
    let text_before = executor
        .document
        .get_block(&block_id)
        .expect("selected block exists")
        .text_content();
    let selection_before = executor.selected_block();
    let mode_before = executor.editor_mode();
    let view_before = executor.view_mode.clone();
    let history_before = executor.navigation_history.clone();
    let can_undo_before = executor.can_undo();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    assert!(should_render);
    assert!(!keymap.has_pending());
    assert!(keymap.get_pending_info(&executor.view_mode).is_none());
    assert!(runtime_state.flash_pending_clear);
    assert_eq!(runtime_state.flash_message.as_deref(), Some(expected_flash));
    assert!(runtime_state.table_editor.is_none());
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("selected block exists")
            .text_content(),
        text_before
    );
    assert_eq!(executor.selected_block(), selection_before);
    assert_eq!(executor.editor_mode(), mode_before);
    assert_eq!(executor.view_mode, view_before);
    assert_eq!(executor.navigation_history, history_before);
    assert_eq!(executor.can_undo(), can_undo_before);
    assert!(executor.status_alert().is_none());
}

#[test]
fn pck15r_default_ctrl_k_s_opens_valid_selected_table_without_rejection() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    assert!(should_render);
    assert!(!keymap.has_pending());
    assert!(runtime_state.flash_message.is_none());
    assert!(!runtime_state.flash_pending_clear);
    assert_eq!(
        runtime_state
            .table_editor
            .as_ref()
            .expect("table editor opened")
            .data
            .available_width,
        40
    );
}

#[test]
fn pck6_table_editor_owner_consumes_configured_prefix_without_pending_presentation() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let keymap_config: KeymapConfig = toml::from_str(
        r#"
[commands.table_move_cursor_up]
keys = ["g a"]
when = { table_editor = "active" }
"#,
    )
    .expect("valid table-editor keymap config");
    let mut keymap = Keymap::from_config(&keymap_config);
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );
    assert!(runtime_state.table_editor.is_some());

    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Char('g')),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert!(
        runtime_state.table_editor.is_some(),
        "the owner consumed its navigation key"
    );
    assert!(!keymap.has_pending());
    assert!(keymap.get_pending_info(&executor.view_mode).is_none());
}

#[test]
fn table_editor_edit_mode_keys_are_consumed_without_mutating_until_confirm() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert!(runtime_state.table_editor.as_ref().unwrap().editing);

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Char('X')),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert_eq!(
        runtime_state.table_editor.as_ref().unwrap().data.headers[0],
        "Name"
    );
    assert_eq!(
        runtime_state
            .table_editor
            .as_ref()
            .unwrap()
            .edit_input_state()
            .value(),
        "NameX"
    );

    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert!(!runtime_state.table_editor.as_ref().unwrap().editing);
    assert_eq!(
        runtime_state.table_editor.as_ref().unwrap().data.headers[0],
        "Name"
    );
}

/// Acceptance criterion TQ8 (`spec/190-typographic-quotes.md` §6): the cell and
/// the saved block keep the straight quotes.
#[test]
fn tq8_table_editor_types_straight_quotes_with_smart_quotes_enabled() {
    use crate::core::config::SmartQuotes;

    let (mut executor, mut runtime_state, mut config, block_id) = test_runtime_state_and_executor();
    executor.set_smart_quotes(SmartQuotes::De);
    config.editor.smart_quotes = SmartQuotes::De;
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    // Edit the header cell, type quotes after a letter and at an opening
    // position, confirm the cell and close the editor.
    for code in [
        NormalizedKeyCode::Enter,
        NormalizedKeyCode::Char('"'),
        NormalizedKeyCode::Char('\''),
        NormalizedKeyCode::Char(' '),
        NormalizedKeyCode::Char('"'),
        NormalizedKeyCode::Char('\''),
        NormalizedKeyCode::Enter,
        NormalizedKeyCode::Escape,
    ] {
        assert!(dispatch_table_editor_key_event(
            &NormalizedKey::bare(code),
            &mut keymap,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &[],
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        ));
    }

    assert!(runtime_state.table_editor.is_none());
    let saved_text = executor
        .document
        .get_block(&block_id)
        .expect("block exists")
        .text_content();
    assert!(saved_text.contains("| Name\"' \"' |"), "{saved_text}");
}

#[test]
fn table_editor_edit_mode_home_and_end_use_shared_input_cursor_semantics() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    let table_editor = runtime_state
        .table_editor
        .as_mut()
        .expect("table editor opened");
    table_editor.cursor_row = 0;
    table_editor.cursor_col = 0;
    table_editor.editing = true;
    table_editor.edit_input = SingleLineTextInputState::with_value("Name".to_string());
    table_editor.edit_input.move_left();
    table_editor.edit_input.move_left();

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Home),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert_eq!(
        runtime_state
            .table_editor
            .as_ref()
            .unwrap()
            .edit_input_state()
            .cursor(),
        0
    );

    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::End),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));
    assert_eq!(
        runtime_state
            .table_editor
            .as_ref()
            .unwrap()
            .edit_input_state()
            .cursor(),
        4
    );
}

#[test]
fn table_editor_escape_saves_changes_and_undo_restores_original_block_text() {
    let (mut executor, mut runtime_state, config, block_id) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    runtime_state
        .table_editor
        .as_mut()
        .expect("table editor opened")
        .data
        .headers[0] = "Person".to_string();

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));

    assert!(runtime_state.table_editor.is_none());
    let saved_text = executor
        .document
        .get_block(&block_id)
        .expect("block exists")
        .text_content();
    assert!(saved_text.contains("| Person"));

    let _ = executor.execute(Command::Undo);
    let restored_text = executor
        .document
        .get_block(&block_id)
        .expect("block exists")
        .text_content();
    assert_eq!(
        restored_text,
        "| Name | Role |\n| --- | --- |\n| Alice | Dev |"
    );
}

#[test]
fn table_editor_f1_opens_command_list_in_navigation_mode() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::F(1)),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));

    assert!(should_render);
    assert!(runtime_state.table_editor.is_some());
    assert!(command_list.is_open());
}

#[test]
fn table_editor_f1_opens_command_list_while_editing_cell() {
    let (mut executor, mut runtime_state, config, _) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );
    let _ = dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::F(1)),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));

    assert!(should_render);
    assert!(
        runtime_state
            .table_editor
            .as_ref()
            .is_some_and(|state| state.editing)
    );
    assert!(command_list.is_open());
}

#[test]
fn table_editor_save_aborts_when_block_changed_while_dialog_was_open() {
    let (mut executor, mut runtime_state, config, block_id) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let (
        mut quick_open,
        mut command_list,
        mut workspace_switcher,
        mut rename_page_dialog,
        mut delete_page_dialog,
        mut move_page_dialog,
    ) = test_overlay_states();
    let mut should_render = false;

    open_table_editor(
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &config,
        &mut should_render,
    );

    runtime_state
        .table_editor
        .as_mut()
        .expect("table editor opened")
        .data
        .headers[0] = "Person".to_string();

    let block = executor
        .document
        .get_block_mut(&block_id)
        .expect("block exists");
    let len = block.text_content().len();
    block.delete_text(0, len);
    block.insert_text(0, "| Name | Role |\n| --- | --- |\n| Eve | Ops |");

    should_render = false;
    assert!(dispatch_table_editor_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    ));

    assert!(should_render);
    assert!(runtime_state.table_editor.is_some());
    assert_eq!(
        runtime_state.flash_message.as_deref(),
        Some("Table editor save aborted: the block changed outside the dialog.")
    );
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .expect("block exists")
            .text_content(),
        "| Name | Role |\n| --- | --- |\n| Eve | Ops |"
    );
}

#[test]
fn pck18d_table_editor_actions_pass_the_shared_predicate_without_behavior_change() {
    let actions = [
        (
            NormalizedKey::bare(NormalizedKeyCode::Up),
            Command::TableMoveCursorUp,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Down),
            Command::TableMoveCursorDown,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Left),
            Command::TableMoveCursorLeft,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Right),
            Command::TableMoveCursorRight,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Tab),
            Command::TableNextCell,
            false,
        ),
        (
            NormalizedKey::new(NormalizedKeyCode::Tab, NormalizedModifiers::shift()),
            Command::TablePrevCell,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Enter),
            Command::TableEnterCellEdit,
            false,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Escape),
            Command::TableCloseEditor,
            true,
        ),
        (
            NormalizedKey::char('r'),
            Command::TableInsertRowBelow,
            false,
        ),
        (
            NormalizedKey::char('R'),
            Command::TableInsertRowAbove,
            false,
        ),
        (
            NormalizedKey::char('c'),
            Command::TableInsertColRight,
            false,
        ),
        (NormalizedKey::char('C'), Command::TableInsertColLeft, false),
        (NormalizedKey::char('x'), Command::TableDeleteRow, false),
        (NormalizedKey::char('X'), Command::TableDeleteCol, false),
        (
            NormalizedKey::new(NormalizedKeyCode::Up, NormalizedModifiers::alt()),
            Command::TableMoveRowUp,
            false,
        ),
        (
            NormalizedKey::new(NormalizedKeyCode::Down, NormalizedModifiers::alt()),
            Command::TableMoveRowDown,
            false,
        ),
        (
            NormalizedKey::new(NormalizedKeyCode::Left, NormalizedModifiers::alt()),
            Command::TableMoveColLeft,
            false,
        ),
        (
            NormalizedKey::new(NormalizedKeyCode::Right, NormalizedModifiers::alt()),
            Command::TableMoveColRight,
            false,
        ),
        (
            NormalizedKey::new(NormalizedKeyCode::Char('a'), NormalizedModifiers::alt()),
            Command::TableCycleAlignment,
            false,
        ),
    ];

    for (key, action, closes_editor) in actions {
        assert_table_editor_action_is_dispatched(key, action, closes_editor);
    }
}
