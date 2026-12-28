use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::main_loop_helpers::detect_link_for_statusbar;
use crate::app::runtime::input_dispatch::commands::{
    CommandDispatchOutcome, dispatch_command_key_event,
};
use crate::app::runtime::render_cycle::{
    RenderCycleContext, TestStatusBarRenderContext as StatusBarRenderContext, process_render_cycle,
    test_render_status_and_info_overlays as render_status_and_info_overlays,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::table_editor::{TableAlignment, TableEditorData};
use crate::core::commands::test_helpers::{set_cursor, set_selected_block};
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::BlockId;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::command_list::{CommandListEntry, CommandListState};
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderCommand,
    InlineImageRenderMachine,
};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::table_editor::TableEditorState;
use crate::ui::tui::Keymap;

use crate::ui::workspace_switcher::WorkspaceSwitcherState;

#[test]
fn page_search_overlay_suppresses_top_right_alert_box() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config =
        AppConfig::load_from_path(Path::new("/tmp/sinota-search-overlay-nonexistent.toml"));
    config.reload.enabled = false;
    config.visual.info_boxes.alerts.position = crate::core::config::InfoBoxPosition::TopRight;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    executor.set_status_warning("search warning".to_string());
    assert!(runtime_state.page_search.open(&mut executor));
    runtime_state.page_search.insert_char('x', &mut executor);

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 80, 3),
                Rect::new(0, 0, 80, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(
        rendered.contains("Page Search"),
        "expected page search overlay title"
    );
    assert!(
        rendered.contains("0/0"),
        "expected compact zero-match counter"
    );
    assert!(
        !rendered.contains("Warning"),
        "top-right alert box should be suppressed while page search is open"
    );
}

#[test]
fn page_search_overlay_uses_minimum_forty_percent_width() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-search-overlay-width.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    assert!(runtime_state.page_search.open(&mut executor));

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 80, 3),
                Rect::new(0, 0, 80, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(48, 0)].symbol(), "╭");
    assert_eq!(buffer[(79, 0)].symbol(), "╮");
}

#[test]
fn page_search_overlay_preserves_top_border_between_title_and_counter() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-search-overlay-border.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    assert!(runtime_state.page_search.open(&mut executor));
    runtime_state.page_search.insert_char('x', &mut executor);

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 80, 3),
                Rect::new(0, 0, 80, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(70, 0)].symbol(), "─");
}

#[test]
fn page_search_overlay_uses_configured_border_color() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-search-overlay-color.toml"));
    config.reload.enabled = false;
    config.visual.overlays.border_color = Some(ratatui::style::Color::Red);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    assert!(runtime_state.page_search.open(&mut executor));

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 80, 3),
                Rect::new(0, 0, 80, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(48, 0)].fg, ratatui::style::Color::Red);
    assert_eq!(buffer[(79, 0)].fg, ratatui::style::Color::Red);
}

#[test]
fn page_search_overlay_cursor_uses_global_text_color() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config =
        AppConfig::load_from_path(Path::new("/tmp/sinota-search-overlay-input-colors.toml"));
    config.reload.enabled = false;
    config.visual.text_color = Some(ratatui::style::Color::Green);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    assert!(runtime_state.page_search.open(&mut executor));
    runtime_state.page_search.insert_char('a', &mut executor);
    runtime_state.page_search.insert_char('b', &mut executor);
    runtime_state.page_search.insert_char('c', &mut executor);

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 80, 3),
                Rect::new(0, 0, 80, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(49, 1)].symbol(), "a");
    assert_eq!(buffer[(49, 1)].fg, ratatui::style::Color::Green);
    assert_eq!(buffer[(52, 1)].symbol(), " ");
    assert_eq!(buffer[(52, 1)].fg, ratatui::style::Color::White);
    assert_eq!(buffer[(52, 1)].bg, ratatui::style::Color::Green);
}

#[test]
fn unresolved_workspace_status_bar_hides_placeholder_page_stats_and_hints() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-unresolved-statusbar.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    runtime_state.workspace_ready = false;

    let backend = TestBackend::new(160, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 160, 3),
                Rect::new(0, 0, 160, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(
        !rendered.contains("default"),
        "placeholder page name should be hidden while no workspace is active"
    );
    assert!(
        !rendered.contains("chars"),
        "page stats should be hidden while no workspace is active"
    );
    assert!(
        !rendered.contains("backlinks"),
        "page stats should be hidden while no workspace is active"
    );
    assert!(
        !rendered.contains("Keymap"),
        "normal footer hints should be hidden while no workspace is active"
    );
}

#[test]
fn workspace_confirmation_status_bar_shows_confirm_and_cancel_hints() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-confirm-statusbar.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    runtime_state.workspace_ready = false;

    let temp_dir = tempfile::tempdir().unwrap();
    std::fs::write(temp_dir.path().join("foreign.txt"), "hello").unwrap();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    workspace_switcher.open_for_startup(Vec::new());
    workspace_switcher.set_input(temp_dir.path().display().to_string());
    let _ = workspace_switcher.submit(&config, None);

    let backend = TestBackend::new(120, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 120, 3),
                Rect::new(0, 0, 120, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(rendered.contains("Use anyway: Enter"));
    assert!(rendered.contains("Back: Esc"));
}

#[test]
fn quick_open_status_bar_prioritizes_pin_hint() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-quick-open-statusbar.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    let keymap = Keymap::arrow_first();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut quick_open = QuickOpenState::default();
    executor.document.get_or_create_page("Alpha".to_string());
    quick_open.set_recent_targets(vec![crate::core::workspace_ui_state::RecentTarget::Page {
        page_key: crate::core::document::PageKey::from_name("Alpha"),
    }]);
    quick_open.open(&executor.document);

    let backend = TestBackend::new(120, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 120, 3),
                Rect::new(0, 0, 120, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(rendered.contains("Pin Page: A+p"));
    assert!(rendered.contains("Open: Enter"));
    assert!(rendered.contains("Close: Esc"));
}

#[test]
fn quick_open_status_bar_prioritizes_reorder_hints_for_pinned_pages() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-quick-open-reorder.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    let keymap = Keymap::arrow_first();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut quick_open = QuickOpenState::default();
    executor.document.get_or_create_page("Alpha".to_string());
    executor.document.get_or_create_page("Beta".to_string());
    quick_open.set_pinned_pages(vec![
        crate::core::document::PageKey::from_name("Alpha"),
        crate::core::document::PageKey::from_name("Beta"),
    ]);
    quick_open.open(&executor.document);

    let backend = TestBackend::new(140, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 140, 3),
                Rect::new(0, 0, 140, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(rendered.contains("Move Down: A+↓"));
    assert!(rendered.contains("Unpin Page: A+u"));
    assert!(!rendered.contains("Move Up: A+↑"));
}

fn sample_table_editor_state() -> TableEditorState {
    TableEditorState::open(
        TableEditorData {
            block_id: BlockId::new(),
            table_segment_byte_range: 0..48,
            original_block_text: "| Name | Role |\n| --- | --- |\n| Alice | Dev |\n| Bob | Ops |"
                .to_string(),
            headers: vec!["Name".to_string(), "Role".to_string()],
            alignments: vec![TableAlignment::Left, TableAlignment::Left],
            rows: vec![
                vec!["Alice".to_string(), "Dev".to_string()],
                vec!["Bob".to_string(), "Ops".to_string()],
            ],
            available_width: 40,
        },
        crate::core::config::TableConfig::default(),
    )
}

#[test]
fn table_editor_status_bar_shows_table_editor_navigation_hints() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config =
        AppConfig::load_from_path(Path::new("/tmp/sinota-table-editor-statusbar.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    runtime_state.table_editor = Some(sample_table_editor_state());

    let backend = TestBackend::new(140, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 140, 3),
                Rect::new(0, 0, 140, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(rendered.contains("Edit Cell: Enter"));
    assert!(rendered.contains("Save Table: Esc"));
    assert!(!rendered.contains("Commands: ?"));
}

#[test]
fn table_editor_status_bar_shows_confirm_and_cancel_while_cell_editing() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut config =
        AppConfig::load_from_path(Path::new("/tmp/sinota-table-editor-statusbar-edit.toml"));
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    let mut table_editor = sample_table_editor_state();
    table_editor.editing = true;
    runtime_state.table_editor = Some(table_editor);

    let backend = TestBackend::new(120, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let quick_open = QuickOpenState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();

    terminal
        .draw(|frame| {
            render_status_and_info_overlays(
                frame,
                Rect::new(0, 21, 120, 3),
                Rect::new(0, 0, 120, 21),
                StatusBarRenderContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut runtime_state,
                    keymap: &keymap,
                    quick_open: &quick_open,
                    command_list: &CommandListState::new(),
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &RenamePageDialogState::new(),
                    delete_page_dialog: &DeletePageDialogState::new(),
                    move_page_dialog: &move_page_dialog,
                    git_worker: None,
                },
            );
        })
        .expect("draw should succeed");

    let rendered =
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            });

    assert!(rendered.contains("Confirm: Enter"));
    assert!(rendered.contains("Cancel: Esc"));
    assert!(!rendered.contains("Edit Cell: Enter"));
}

fn pck8_pending_keymap() -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.quit]
keys = ["g a"]
"#,
    )
    .expect("test keymap config is valid");
    Keymap::from_config(&config)
}

fn pck8_select_only_pending_keymap() -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.quit]
keys = ["g a"]
when = { mode = ["select"] }
"#,
    )
    .expect("select-only keymap config is valid");
    Keymap::from_config(&config)
}

fn pck8_disjoint_equal_candidate_pending_keymap() -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_tasks_overview]
keys = ["g a"]
when = { mode = ["edit", "select"] }
"#,
    )
    .expect("disjoint equal-candidate keymap config is valid");
    Keymap::from_config(&config)
}

fn pck8_surviving_candidate_pending_keymap() -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_tasks_overview]
keys = ["g a"]

[commands.open_quick_open]
keys = ["g b"]
when = { has_link = true }
"#,
    )
    .expect("test keymap config is valid");
    Keymap::from_config(&config)
}

fn pck8_command_pending_keymap() -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_tasks_overview]
keys = ["g a"]
"#,
    )
    .expect("test keymap config is valid");
    Keymap::from_config(&config)
}

fn pck18b_pending_keymap(commands: &str) -> Keymap {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(&format!(
        r#"
[keymap]
disable_defaults = true

{commands}
"#
    ))
    .expect("test keymap config is valid");
    Keymap::from_config(&config)
}

fn pck8_keymap_with_test_defaults(user_config: &str, default_config: &str) -> Keymap {
    let user_config: crate::ui::keymap_config::KeymapConfig =
        toml::from_str(user_config).expect("test user keymap config is valid");
    let default_config: crate::ui::keymap_config::KeymapConfig =
        toml::from_str(default_config).expect("test default keymap config is valid");
    Keymap::from_config_with_test_defaults(&user_config, &default_config)
}

fn pck8_buffer_text(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn assert_pck8_pending_overlay_visible(rendered: &str) {
    assert!(
        rendered.contains("g →"),
        "pending prefix should be visible while Which-Key is active"
    );
    assert!(
        rendered.contains("a  Quit"),
        "Which-Key candidate row should be visible while pending"
    );
}

fn assert_pck8_pending_overlay_cleared(rendered: &str) {
    assert!(
        !rendered.contains("g →"),
        "pending prefix should be removed after pending exits"
    );
    assert!(
        !rendered.contains("a  Quit"),
        "Which-Key candidate row should not leave stale cells after pending exits"
    );
}

struct Pck8RenderHarness {
    config: AppConfig,
    link_index: Rc<RefCell<LinkIndex>>,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    keymap: Keymap,
    quick_open: QuickOpenState,
    command_list: CommandListState,
    workspace_switcher: WorkspaceSwitcherState,
    rename_page_dialog: RenamePageDialogState,
    delete_page_dialog: DeletePageDialogState,
    move_page_dialog: MovePageToWorkspaceDialogState,
    protocol_cache: InlineImageProtocolCache,
    image_loader: InlineImageBgLoader,
    image_commands: Vec<InlineImageRenderCommand>,
    image_machine: InlineImageRenderMachine,
    terminal: Terminal<TestBackend>,
    width: u16,
}

impl Pck8RenderHarness {
    fn new(mut config: AppConfig, keymap: Keymap, width: u16, height: u16) -> Self {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        config.reload.enabled = false;
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);

        Self {
            config,
            link_index,
            executor,
            runtime_state,
            keymap,
            quick_open: QuickOpenState::default(),
            command_list: CommandListState::new(),
            workspace_switcher: WorkspaceSwitcherState::new(),
            rename_page_dialog: RenamePageDialogState::new(),
            delete_page_dialog: DeletePageDialogState::new(),
            move_page_dialog: MovePageToWorkspaceDialogState::new(),
            protocol_cache: InlineImageProtocolCache::new(),
            image_loader: InlineImageBgLoader::new(),
            image_commands: Vec::new(),
            image_machine: InlineImageRenderMachine::Disabled,
            terminal: Terminal::new(TestBackend::new(width, height)).expect("terminal initializes"),
            width,
        }
    }

    fn render(&mut self) -> String {
        let autocomplete_ui = Default::default();
        let table_editor = self.runtime_state.table_editor.clone();
        process_render_cycle(
            &mut self.terminal,
            RenderCycleContext {
                config: &self.config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: self.width as usize,
                inline_image_machine: &self.image_machine,
                inline_image_protocol_cache: &mut self.protocol_cache,
                inline_image_bg_loader: &mut self.image_loader,
                last_inline_image_commands: &mut self.image_commands,
                link_index: &self.link_index,
                executor: &mut self.executor,
                runtime_state: &mut self.runtime_state,
                keymap: &self.keymap,
                quick_open: &mut self.quick_open,
                command_list: &mut self.command_list,
                table_editor,
                workspace_switcher: &self.workspace_switcher,
                rename_page_dialog: &self.rename_page_dialog,
                delete_page_dialog: &self.delete_page_dialog,
                move_page_dialog: &self.move_page_dialog,
                autocomplete_ui: &autocomplete_ui,
                git_worker: None,
            },
        )
        .expect("render cycle succeeds");
        pck8_buffer_text(&self.terminal)
    }

    fn map_key(&mut self, key: NormalizedKey) -> crate::ui::tui::KeyAction {
        let context = crate::ui::tui::KeymapContext::from_executor(
            &self.executor,
            detect_link_for_statusbar(&self.executor).is_some(),
            self.runtime_state.table_editor.is_some(),
            self.runtime_state
                .table_editor
                .as_ref()
                .is_some_and(|editor| editor.editing),
        );
        self.keymap.map_with_full_context(&key, &context)
    }

    fn dispatch_command_key(&mut self, key: NormalizedKey) -> CommandDispatchOutcome {
        let (outcome, should_render) = self.dispatch_command_key_raw(key);
        assert!(should_render || self.keymap.has_pending());
        outcome
    }

    fn dispatch_command_key_raw(&mut self, key: NormalizedKey) -> (CommandDispatchOutcome, bool) {
        let mut should_render = false;
        let outcome = dispatch_command_key_event(
            &key,
            &mut self.keymap,
            &mut self.executor,
            &mut self.runtime_state,
            &mut self.quick_open,
            &mut self.command_list,
            &mut self.workspace_switcher,
            &mut self.rename_page_dialog,
            &mut self.delete_page_dialog,
            &mut self.move_page_dialog,
            &[],
            Path::new("/tmp"),
            &self.config,
            None,
            self.width as usize,
            &mut should_render,
        );
        (outcome, should_render)
    }

    fn start_pending(&mut self) {
        assert!(matches!(
            self.map_key(NormalizedKey::char('g')),
            crate::ui::tui::KeyAction::None
        ));
        assert!(
            self.keymap.has_pending(),
            "test setup should produce pending state"
        );
    }

    fn set_cursor_on_page_link(&mut self, page_name: &str) {
        let block_id = self
            .executor
            .editor_mode()
            .cursor()
            .expect("default mode should be edit")
            .block_id;
        let text = format!("See [[{page_name}]] for overlap");
        let cursor_offset = text
            .find(page_name)
            .expect("page name should be part of the link target")
            .saturating_add(2);
        self.executor.execute(Command::InsertText { text });
        set_cursor(&mut self.executor, block_id, cursor_offset);
    }

    fn open_rename_dialog(&mut self) {
        let ViewMode::SinglePage(page_key) = &self.executor.view_mode else {
            panic!("rename dialog test expects single-page view");
        };
        let display_name = self
            .executor
            .document
            .get_page(page_key)
            .expect("active page exists")
            .display_name
            .clone();
        self.rename_page_dialog
            .open(page_key.clone(), display_name, &self.executor.document);
    }
}

#[test]
fn pck8_which_key_final_buffer_wins_overlap_over_passive_alert_box() {
    let mut config = AppConfig::default();
    config.visual.info_boxes.alerts.position = crate::core::config::InfoBoxPosition::BottomLeft;

    let mut harness = Pck8RenderHarness::new(config, pck8_pending_keymap(), 80, 24);
    harness
        .executor
        .set_status_warning("PCK8_ALERT_OVERLAP_MARKER".to_string());

    let without_pending = harness.render();
    assert!(without_pending.contains("Warning"));
    assert!(without_pending.contains("PCK8_ALERT_OVERLAP_MARKER"));

    harness.start_pending();
    let with_pending = harness.render();
    assert!(with_pending.contains("Quit"));
    assert!(!with_pending.contains("Warning"));
    assert!(!with_pending.contains("PCK8_ALERT_OVERLAP_MARKER"));
}

#[test]
fn pck8_which_key_final_buffer_wins_overlap_over_passive_link_target_box() {
    let mut config = AppConfig::default();
    config.visual.info_boxes.link_target.position =
        crate::core::config::InfoBoxPosition::BottomLeft;

    let mut harness = Pck8RenderHarness::new(config, pck8_pending_keymap(), 80, 24);
    harness.set_cursor_on_page_link("PCK8_LINK_OVERLAP_TARGET");

    let without_pending = harness.render();
    assert!(without_pending.contains("Link"));
    assert!(without_pending.contains("PCK8_LINK_OVERLAP_TARGET"));

    harness.start_pending();
    let with_pending = harness.render();
    assert!(with_pending.contains("Quit"));
    assert!(
        !with_pending.contains("Link"),
        "Which-Key should win the overlapped Link-Target title cells"
    );
}

#[test]
fn pck8_which_key_input_owner_suppresses_view_search_dialog_palette_and_table_editor() {
    let mut view_search =
        Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    view_search.start_pending();
    assert!(
        view_search
            .runtime_state
            .page_search
            .open(&mut view_search.executor)
    );
    let rendered = view_search.render();
    assert!(!rendered.contains("Quit"));

    let mut dialog = Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    dialog.start_pending();
    dialog.open_rename_dialog();
    let rendered = dialog.render();
    assert!(!rendered.contains("Quit"));

    let mut quick_open_palette =
        Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    quick_open_palette.start_pending();
    quick_open_palette
        .quick_open
        .open(&quick_open_palette.executor.document);
    let rendered = quick_open_palette.render();
    assert!(!rendered.contains("Quit"));

    let mut command_list_palette =
        Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    command_list_palette.start_pending();
    command_list_palette
        .command_list
        .open(vec![CommandListEntry::binding(
            "Command List Entry".to_string(),
            "Ctrl+K".to_string(),
        )]);
    let rendered = command_list_palette.render();
    assert!(!rendered.contains("Quit"));

    let mut table_editor =
        Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    table_editor.start_pending();
    table_editor.runtime_state.table_editor = Some(sample_table_editor_state());
    let rendered = table_editor.render();
    assert!(!rendered.contains("Quit"));
}

#[test]
fn pck8_which_key_final_buffer_uses_zero_row_status_bar_fallback_with_pending_prefix() {
    let mut harness = Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 5);

    harness.start_pending();
    let rendered = harness.render();

    assert!(
        rendered.contains("g →"),
        "status bar should keep the pending prefix"
    );
    assert!(
        !rendered.contains("Quit"),
        "Which-Key overlay should be suppressed when no overlay row is usable"
    );
}

#[test]
fn pck8_which_key_lifecycle_clears_stale_cells_after_escape_invalid_input_and_context_change() {
    let mut harness = Pck8RenderHarness::new(AppConfig::default(), pck8_pending_keymap(), 80, 24);
    let baseline = harness.render();

    harness.start_pending();
    let pending_render = harness.render();
    assert_pck8_pending_overlay_visible(&pending_render);
    assert!(matches!(
        harness.map_key(NormalizedKey::bare(NormalizedKeyCode::Escape)),
        crate::ui::tui::KeyAction::None
    ));
    assert!(!harness.keymap.has_pending());
    let after_escape = harness.render();
    assert_pck8_pending_overlay_cleared(&after_escape);
    assert_eq!(
        after_escape, baseline,
        "Esc cancellation clears stale cells"
    );

    harness.start_pending();
    let pending_render = harness.render();
    assert_pck8_pending_overlay_visible(&pending_render);
    assert!(matches!(
        harness.map_key(NormalizedKey::char('x')),
        crate::ui::tui::KeyAction::None
    ));
    assert!(!harness.keymap.has_pending());
    let after_invalid_input = harness.render();
    assert_pck8_pending_overlay_cleared(&after_invalid_input);
    assert_eq!(
        after_invalid_input, baseline,
        "invalid input clears stale cells"
    );

    let mut context_change = Pck8RenderHarness::new(
        AppConfig::default(),
        pck8_select_only_pending_keymap(),
        80,
        24,
    );
    let block_id = context_change
        .executor
        .editor_mode()
        .cursor()
        .expect("default mode should be edit")
        .block_id;
    set_selected_block(&mut context_change.executor, Some(block_id));
    let select_baseline = context_change.render();
    context_change.start_pending();
    let pending_render = context_change.render();
    assert_pck8_pending_overlay_visible(&pending_render);

    set_cursor(&mut context_change.executor, block_id, 0);
    let after_context_change = context_change.render();
    assert!(
        !context_change.keymap.has_pending(),
        "render-time context reevaluation clears zero-candidate pending state"
    );
    assert_pck8_pending_overlay_cleared(&after_context_change);
    assert!(
        select_baseline.contains("Commands: F1 | Quit: g a"),
        "select-mode baseline should include the select-only command hint"
    );
    assert!(
        after_context_change.contains("Commands: F1"),
        "post-context-change frame should still render the status bar"
    );
}

#[test]
fn pck8_which_key_context_change_refreshes_surviving_candidates_before_next_frame() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck8_surviving_candidate_pending_keymap(),
        80,
        24,
    );
    harness.set_cursor_on_page_link("PCK8_SURVIVING_LINK");
    harness.start_pending();
    let before_context_change = harness.render();
    assert!(before_context_change.contains("a  Tasks"));
    assert!(before_context_change.contains("b  QuickOpen"));

    let block_id = harness
        .executor
        .editor_mode()
        .cursor()
        .expect("link context is in edit mode")
        .block_id;
    set_cursor(&mut harness.executor, block_id, 0);
    let after_context_change = harness.render();

    let snapshot = harness
        .keymap
        .effective_pending_snapshot(&|_| true)
        .expect("one original candidate survives the context change");
    assert_eq!(snapshot.candidates().len(), 1);
    assert_eq!(snapshot.candidates()[0].command_id(), "open_tasks_overview");
    assert!(after_context_change.contains("a  Tasks"));
    assert!(!after_context_change.contains("b  QuickOpen"));
}

#[test]
fn pck8_which_key_disjoint_equal_action_row_cannot_substitute_original_candidate() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck8_disjoint_equal_candidate_pending_keymap(),
        80,
        24,
    );
    let block_id = harness
        .executor
        .editor_mode()
        .cursor()
        .expect("default mode should be edit")
        .block_id;
    harness.start_pending();
    let original_snapshot = harness
        .keymap
        .effective_pending_snapshot(&|_| true)
        .expect("the edit row should start pending");
    assert_eq!(original_snapshot.candidates().len(), 1);
    assert_eq!(
        original_snapshot.candidates()[0].command_id(),
        "open_tasks_overview"
    );
    let pending_render = harness.render();
    assert!(pending_render.contains("a  Tasks"));

    set_selected_block(&mut harness.executor, Some(block_id));
    let after_context_change = harness.render();

    assert!(!harness.keymap.has_pending());
    assert!(!after_context_change.contains("g →"));
    assert!(!after_context_change.contains("a  Tasks"));
    assert!(matches!(
        harness.executor.view_mode,
        ViewMode::SinglePage(_)
    ));
}

#[test]
fn pck8_which_key_contextual_disable_clears_original_default_without_substitution_or_execution() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck8_keymap_with_test_defaults(
            r#"
[commands.open_tasks_overview]
disabled = true
when = { has_link = true }

[commands.open_quick_open]
keys = ["g a"]
when = { has_link = true }
"#,
            r#"
[commands.open_tasks_overview]
keys = ["g a"]
"#,
        ),
        80,
        24,
    );
    harness.set_cursor_on_page_link("PCK8_CONTEXTUAL_DISABLE");
    let cursor = harness
        .executor
        .editor_mode()
        .cursor()
        .expect("link setup remains in edit mode")
        .clone();
    set_cursor(&mut harness.executor, cursor.block_id, 0);
    harness.start_pending();
    let pending_render = harness.render();
    assert!(pending_render.contains("a  Tasks"));

    set_cursor(&mut harness.executor, cursor.block_id, cursor.byte_offset);
    let after_context_change = harness.render();

    assert!(!harness.keymap.has_pending());
    assert!(!after_context_change.contains("g →"));
    assert!(!after_context_change.contains("a  Tasks"));
    assert!(!after_context_change.contains("a  QuickOpen"));
    assert!(
        !harness.quick_open.is_open(),
        "reevaluation must not execute the newly applicable command"
    );
    assert!(matches!(
        harness.executor.view_mode,
        ViewMode::SinglePage(_)
    ));
}

#[test]
fn pck8_which_key_injected_default_uses_production_table_editor_normalisation() {
    let keymap = pck8_keymap_with_test_defaults(
        "",
        r#"
[commands.open_help]
keys = ["F12"]
when = { table_editor = "inactive" }
"#,
    );
    let key = NormalizedKey::bare(NormalizedKeyCode::F(12));
    let view_mode = ViewMode::SinglePage(crate::core::document::PageKey::from_name("Test"));
    let mode = crate::core::commands::EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    let ordinary_context = crate::ui::tui::KeymapContext::ordinary(&mode, &view_mode);
    let mut table_context = ordinary_context.clone();
    table_context.in_table_editor = true;
    let table_editor_action = keymap.map_direct_with_full_context(&key, &table_context);
    let ordinary_action = keymap.map_direct_with_full_context(&key, &ordinary_context);

    assert!(matches!(
        table_editor_action,
        crate::ui::tui::KeyAction::None
    ));
    assert!(matches!(
        ordinary_action,
        crate::ui::tui::KeyAction::OpenCommandList
    ));
}

#[test]
fn pck8_which_key_contextual_replacement_keeps_only_original_default_survivor() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck8_keymap_with_test_defaults(
            r#"
[commands.open_tasks_overview]
keys = ["z"]
when = { has_link = true }
"#,
            r#"
[commands.open_tasks_overview]
keys = ["g a"]

[commands.open_help]
keys = ["g b"]
"#,
        ),
        80,
        24,
    );
    harness.set_cursor_on_page_link("PCK8_CONTEXTUAL_REPLACEMENT");
    let cursor = harness
        .executor
        .editor_mode()
        .cursor()
        .expect("link setup remains in edit mode")
        .clone();
    set_cursor(&mut harness.executor, cursor.block_id, 0);
    harness.start_pending();
    let pending_render = harness.render();
    assert!(pending_render.contains("a  Tasks"));
    assert!(pending_render.contains("b  Commands"));

    set_cursor(&mut harness.executor, cursor.block_id, cursor.byte_offset);
    let after_context_change = harness.render();
    let snapshot = harness
        .keymap
        .effective_pending_snapshot(&|_| true)
        .expect("the unaffected original default candidate survives");

    assert!(harness.keymap.has_pending());
    assert_eq!(snapshot.candidates().len(), 1);
    assert_eq!(snapshot.candidates()[0].command_id(), "open_help");
    assert!(after_context_change.contains("g →"));
    assert!(after_context_change.contains("b  Commands"));
    assert!(!after_context_change.contains("a  Tasks"));
    assert!(matches!(
        harness.executor.view_mode,
        ViewMode::SinglePage(_)
    ));
}

#[test]
fn pck8_which_key_production_dispatch_executes_command_and_clears_next_frame() {
    let mut harness =
        Pck8RenderHarness::new(AppConfig::default(), pck8_command_pending_keymap(), 80, 24);

    assert!(matches!(
        harness.dispatch_command_key(NormalizedKey::char('g')),
        CommandDispatchOutcome::Handled
    ));
    let pending_render = harness.render();
    assert!(pending_render.contains("a  Tasks"));

    assert!(matches!(
        harness.dispatch_command_key(NormalizedKey::char('a')),
        CommandDispatchOutcome::Handled
    ));
    assert!(matches!(
        harness.executor.view_mode,
        ViewMode::TasksOverview { .. }
    ));
    assert!(!harness.keymap.has_pending());

    let post_command_render = harness.render();
    assert!(!post_command_render.contains("g →"));
    assert!(!post_command_render.contains("a  Tasks"));
}

#[test]
fn pck18b_overlay_offers_available_and_hides_unavailable_in_one_frame() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_tasks_overview]
keys = ["g a"]

[commands.open_quick_open]
keys = ["g q"]

[commands.open_table_editor]
keys = ["g t"]

[commands.confirm_delete_page]
keys = ["g d"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    let rendered = harness.render();

    assert!(rendered.contains("a  Tasks"));
    assert!(rendered.contains("q  QuickOpen"));
    assert!(!rendered.contains("t  Open Table Editor"));
    assert!(!rendered.contains("d  Confirm Delete Page"));
}

#[test]
fn pck18b_overlay_is_absent_without_available_candidate_and_pending_prefix_remains() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_table_editor]
keys = ["g t"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    let rendered = harness.render();

    assert!(harness.keymap.has_pending());
    assert!(rendered.contains("g →"));
    assert!(!rendered.contains("t  Open Table Editor"));
}

#[test]
fn pck18b_overlay_leaves_no_stale_cells_when_a_context_change_filters_candidates() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_tasks_overview]
keys = ["g a"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    assert!(harness.render().contains("a  Tasks"));
    harness
        .executor
        .set_tasks_config(crate::core::config::TasksConfig {
            enabled: false,
            page_title: "Tasks".to_string(),
        });
    let rendered = harness.render();

    assert!(harness.keymap.has_pending());
    assert!(rendered.contains("g →"));
    assert!(!rendered.contains("a  Tasks"));
}

#[test]
fn pck18b_two_key_continuation_survives_only_with_an_available_descendant() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_tasks_overview]
keys = ["g a"]

[commands.open_table_editor]
keys = ["g b"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    let rendered = harness.render();

    assert!(rendered.contains("a  Tasks"));
    assert!(!rendered.contains("b  Open Table Editor"));
}

#[test]
fn pck18b_three_key_continuation_survives_only_with_an_available_descendant() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_tasks_overview]
keys = ["g x a"]

[commands.open_table_editor]
keys = ["g x b"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    assert!(harness.render().contains("x  Tasks"));
    assert!(matches!(
        harness.map_key(NormalizedKey::char('x')),
        crate::ui::tui::KeyAction::None
    ));
    let rendered = harness.render();

    assert!(rendered.contains("a  Tasks"));
    assert!(!rendered.contains("b  Open Table Editor"));
}

#[test]
fn pck18b_git_sequence_and_boundary_noop_commands_remain_offered() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.git_fetch]
keys = ["g f"]

[commands.dismiss_alerts]
keys = ["g d"]
"#,
        ),
        80,
        24,
    );

    harness.start_pending();
    let rendered = harness.render();

    assert!(rendered.contains("f  Git Fetch"));
    assert!(rendered.contains("d  Dismiss Alert"));
}

#[test]
fn pck18b_candidate_labels_follow_existing_rules_over_the_filtered_set() {
    let mut shared_namespace = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.git_fetch]
keys = ["g x f"]

[commands.git_commit]
keys = ["g x c"]
"#,
        ),
        80,
        24,
    );
    shared_namespace.start_pending();
    assert!(shared_namespace.render().contains("x  Git"));

    let mut single_descendant = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.git_fetch]
keys = ["g x f"]

[commands.open_table_editor]
keys = ["g x t"]
"#,
        ),
        80,
        24,
    );
    single_descendant.start_pending();
    let rendered = single_descendant.render();

    assert!(rendered.contains("x  Git Fetch"));
    assert!(!rendered.contains("Commands …"));
}

#[test]
fn pck18b_filtered_continuation_still_dispatches_its_command() {
    let mut harness = Pck8RenderHarness::new(
        AppConfig::default(),
        pck18b_pending_keymap(
            r#"
[commands.open_table_editor]
keys = ["g t"]
"#,
        ),
        80,
        24,
    );

    assert!(matches!(
        harness.dispatch_command_key(NormalizedKey::char('g')),
        CommandDispatchOutcome::Handled
    ));
    assert!(!harness.render().contains("t  Open Table Editor"));
    let (outcome, should_render) = harness.dispatch_command_key_raw(NormalizedKey::char('t'));
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    assert!(!harness.keymap.has_pending());
    assert_eq!(
        harness.runtime_state.flash_message,
        Some("Open Table Editor is not available in the current context".to_string())
    );
}
