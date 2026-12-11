//! Render-buffer coverage for the transient status-bar flash lifecycle.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;

use crate::app::runtime::input_dispatch::commands::dispatch_command_key_event;
use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::index::LinkIndex;
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

const TERMINAL_WIDTH: u16 = 120;
const TERMINAL_HEIGHT: u16 = 24;
/// First of the two visible status-bar lines, below the separator.
const STATUS_LINE1_Y: u16 = TERMINAL_HEIGHT - 2;
const STATUS_LINE2_Y: u16 = TERMINAL_HEIGHT - 1;

#[test]
fn unavailable_command_flash_is_visible_in_first_frame_and_gone_in_the_next() {
    render_flash_lifecycle(false);
}

#[test]
fn invalid_status_cycle_feedback_is_painted_in_first_frame_and_cleared_next() {
    render_flash_lifecycle(true);
}

fn render_flash_lifecycle(invalid_status_cycle: bool) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let block_id = executor.cursor_block_id();
    let block = executor
        .document
        .get_block_mut(&block_id)
        .expect("default block exists");
    if invalid_status_cycle {
        block.text = crate::core::text::TextBuffer::from_str("DOING Repair\ntime:: malformed");
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        });
    } else {
        let len = block.text_content().len();
        block.delete_text(0, len);
        block.insert_text(0, "Plain text without a table");
        executor.execute(crate::core::commands::Command::EnterSelectionMode);
    }

    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-flash-render-nonexistent-config.toml",
    ));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    let mut terminal = Terminal::new(TestBackend::new(TERMINAL_WIDTH, TERMINAL_HEIGHT))
        .expect("terminal should initialize");
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut inline_image_protocol_cache = InlineImageProtocolCache::new();
    let mut inline_image_bg_loader = InlineImageBgLoader::new();
    let mut last_inline_image_commands = Vec::new();
    let inline_image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();
    let mut should_render = false;

    {
        let keys = if invalid_status_cycle {
            vec![NormalizedKey::new(
                NormalizedKeyCode::Char('t'),
                NormalizedModifiers::ctrl(),
            )]
        } else {
            vec![
                NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
                NormalizedKey::bare(NormalizedKeyCode::Char('s')),
            ]
        };
        for key in keys {
            let _ = dispatch_command_key_event(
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
                TERMINAL_WIDTH as usize,
                &mut should_render,
            );
        }
    }

    let expected = if invalid_status_cycle {
        rust_i18n::t!("time_tracking.invalid_entries").to_string()
    } else {
        "Open Table Editor is not available in the current context".to_string()
    };
    assert_eq!(
        runtime_state.flash_message.as_deref(),
        Some(expected.as_str())
    );

    macro_rules! render_frame {
        () => {
            process_render_cycle(
                &mut terminal,
                RenderCycleContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: TERMINAL_WIDTH as usize,
                    inline_image_machine: &inline_image_machine,
                    inline_image_protocol_cache: &mut inline_image_protocol_cache,
                    inline_image_bg_loader: &mut inline_image_bg_loader,
                    last_inline_image_commands: &mut last_inline_image_commands,
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &mut quick_open,
                    command_list: &mut command_list,
                    table_editor: None,
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &rename_page_dialog,
                    delete_page_dialog: &delete_page_dialog,
                    move_page_dialog: &move_page_dialog,
                    autocomplete_ui: &autocomplete_ui,
                    git_worker: None,
                },
            )
            .expect("render cycle should succeed")
        };
    }

    render_frame!();

    let buffer = terminal.backend().buffer();
    let flash_line = crate::ui::test_utils::get_buffer_line(buffer, STATUS_LINE1_Y);
    let shortcut_line_first_frame = crate::ui::test_utils::get_buffer_line(buffer, STATUS_LINE2_Y);
    let flash_color = buffer
        .cell((0, STATUS_LINE1_Y))
        .expect("status line cell exists")
        .fg;

    assert!(
        flash_line.contains(&expected),
        "first frame must show the rejection flash on status line 1; got {flash_line:?}"
    );
    assert_eq!(flash_color, Color::Yellow);
    assert!(!shortcut_line_first_frame.trim().is_empty());

    render_frame!();

    let buffer = terminal.backend().buffer();
    let cleared_line = crate::ui::test_utils::get_buffer_line(buffer, STATUS_LINE1_Y);
    assert!(
        !cleared_line.contains(&expected),
        "second frame must no longer show the flash; got {cleared_line:?}"
    );
    assert!(runtime_state.flash_message.is_none());
    assert!(!runtime_state.flash_pending_clear);
}
