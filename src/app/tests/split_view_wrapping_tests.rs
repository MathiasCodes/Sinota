use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};

use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::input_dispatch::autocomplete::dispatch_quick_open_key_event;
use crate::app::runtime::input_dispatch::commands::{
    CommandDispatchOutcome, dispatch_command_key_event,
};
use crate::app::runtime::render_cycle::{
    RenderCycleContext, process_render_cycle, split_view_layout,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::text::TextBuffer;
use crate::core::view_state::{PaneId, ViewTarget};
use crate::core::workspace_ui_state::RecentTarget;
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::{QuickOpenResult, QuickOpenState};
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

fn edge_text(width: u16, marker: &str) -> String {
    assert!(marker.len() < width as usize);
    format!("{}{}", "x".repeat(width as usize - marker.len()), marker)
}

fn add_child(executor: &mut CommandExecutor, parent: crate::core::document::BlockId, text: &str) {
    let child = executor.document.create_block_with_text(text);
    assert!(executor.document.set_parent(&child, Some(parent)));
}

fn text_in_area(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| buffer[(x, y)].symbol()))
        .collect()
}

#[test]
fn split_view_focus_round_trip_keeps_normal_page_targets_and_rows() {
    const TERMINAL_WIDTH: u16 = 80;
    const TERMINAL_HEIGHT: u16 = 14;
    let viewport_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(Rect::new(0, 0, TERMINAL_WIDTH, TERMINAL_HEIGHT))[0];
    let (primary_area, _, reference_area) =
        split_view_layout(viewport_area).expect("test width should show Split View");
    let footer_area = Rect::new(0, TERMINAL_HEIGHT - 3, TERMINAL_WIDTH, 3);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let normal_page = PageKey::from_name("Normal Target");
    executor
        .document
        .get_or_create_page("Normal Target".to_string());
    let normal_block = executor
        .document
        .create_block_with_text("NORMAL_PAGE_TARGET_MARKER");
    assert!(
        executor
            .document
            .add_root_block_to_page(&normal_page, normal_block)
    );

    let journal_date = chrono::NaiveDate::from_ymd_opt(2026, 8, 12).expect("valid date");
    assert!(
        executor
            .execute(Command::OpenJournalAtDate { date: journal_date })
            .success
    );
    let journal_block = executor
        .active_block_id()
        .expect("journal stream should focus its first block");
    executor
        .document
        .get_block_mut(&journal_block)
        .expect("journal block should exist")
        .text = TextBuffer::from_str("JOURNAL_STREAM_ROW_MARKER");

    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    config.reload.enabled = false;
    let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime_state.workspace_ready = true;

    let mut terminal = Terminal::new(TestBackend::new(TERMINAL_WIDTH, TERMINAL_HEIGHT))
        .expect("terminal should initialise");
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = CommandListState::default();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut image_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();
    let current_wrap_width = effective_wrap_width(TERMINAL_WIDTH, &config.editor);
    let mut should_render: bool;

    macro_rules! render {
        () => {
            process_render_cycle(
                &mut terminal,
                RenderCycleContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width,
                    inline_image_machine: &image_machine,
                    inline_image_protocol_cache: &mut protocol_cache,
                    inline_image_bg_loader: &mut image_loader,
                    last_inline_image_commands: &mut image_commands,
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
    macro_rules! dispatch_ctrl_k {
        ($continuation:expr) => {{
            should_render = false;
            for key in [
                NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
                NormalizedKey::bare($continuation),
            ] {
                let outcome = dispatch_command_key_event(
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
                    current_wrap_width,
                    &mut should_render,
                );
                assert!(matches!(outcome, CommandDispatchOutcome::Handled));
            }
            assert!(should_render);
        }};
    }
    let assert_normal_split_buffer = |terminal: &Terminal<TestBackend>| {
        let primary_text = text_in_area(terminal, primary_area);
        let reference_text = text_in_area(terminal, reference_area);
        let footer_text = text_in_area(terminal, footer_area);
        assert!(primary_text.contains("NORMAL_PAGE_TARGET_MARKER"));
        assert!(reference_text.contains("NORMAL_PAGE_TARGET_MARKER"));
        assert!(!primary_text.contains("JOURNAL_STREAM_ROW_MARKER"));
        assert!(!reference_text.contains("JOURNAL_STREAM_ROW_MARKER"));
        assert!(footer_text.contains("Split · Normal Target"));
    };

    render!();
    assert!(text_in_area(&terminal, viewport_area).contains("JOURNAL_STREAM_ROW_MARKER"));

    quick_open.record_recent_target(RecentTarget::Page {
        page_key: normal_page.clone(),
    });
    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index(
            "Normal Target".to_string(),
            &executor.document,
            Some(&index_ref),
        );
    }
    quick_open.results = vec![QuickOpenResult::RecentTarget {
        display_name: "Normal Target".to_string(),
        target: RecentTarget::Page {
            page_key: normal_page.clone(),
        },
        origin_label: None,
    }];
    quick_open.selected = 0;
    assert!(matches!(
        quick_open.selected_result(),
        Some(QuickOpenResult::RecentTarget {
            target: RecentTarget::Page { page_key },
            ..
        }) if page_key == &normal_page
    ));
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        Path::new("/tmp"),
    ));
    render!();
    let single_page_text = text_in_area(&terminal, viewport_area);
    assert!(single_page_text.contains("NORMAL_PAGE_TARGET_MARKER"));
    assert!(!single_page_text.contains("JOURNAL_STREAM_ROW_MARKER"));

    let primary_target = executor.current_view_target();
    let primary_history = executor.navigation_history.clone();
    assert_eq!(primary_target, ViewTarget::SinglePage(normal_page));
    dispatch_ctrl_k!(NormalizedKeyCode::Char('o'));
    let reference_target = executor
        .pane_state
        .reference()
        .expect("reference pane should open")
        .target
        .clone();
    let reference_history = executor
        .pane_state
        .reference()
        .expect("reference pane should open")
        .navigation_history
        .clone();
    assert_eq!(reference_target, primary_target);
    render!();
    assert_normal_split_buffer(&terminal);
    let collections_after_open = runtime_state.prepared_row_collection_count;
    let reuses_after_open = runtime_state.prepared_row_reuse_count;

    dispatch_ctrl_k!(NormalizedKeyCode::Tab);
    render!();
    assert_normal_split_buffer(&terminal);
    assert_eq!(
        runtime_state.prepared_row_collection_count,
        collections_after_open + 2,
        "both panes should recollect after the real Quick Open mode transition"
    );
    assert_eq!(
        runtime_state.prepared_row_reuse_count, reuses_after_open,
        "the former active pane has no compatible inactive-mode rows yet"
    );

    dispatch_ctrl_k!(NormalizedKeyCode::Tab);
    render!();
    assert_normal_split_buffer(&terminal);
    assert_eq!(
        runtime_state.prepared_row_collection_count,
        collections_after_open + 3
    );
    assert_eq!(
        runtime_state.prepared_row_reuse_count,
        reuses_after_open + 1
    );

    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(executor.pane_state.primary().target, primary_target);
    assert_eq!(
        executor.pane_state.primary().navigation_history,
        primary_history
    );
    let reference = executor
        .pane_state
        .reference()
        .expect("reference pane should remain open");
    assert_eq!(reference.target, reference_target);
    assert_eq!(reference.navigation_history, reference_history);
}

#[test]
fn split_view_preserves_root_and_indented_right_edge_text_across_focus_switch() {
    const TERMINAL_WIDTH: u16 = 80;
    const TERMINAL_HEIGHT: u16 = 16;
    let viewport_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(Rect::new(0, 0, TERMINAL_WIDTH, TERMINAL_HEIGHT))[0];
    let (primary_area, _, reference_area) =
        split_view_layout(viewport_area).expect("test width should show Split View");

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let primary_root = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&primary_root)
        .expect("primary root should exist")
        .text = TextBuffer::from_str(&edge_text(primary_area.width, "P_ROOT_Z"));
    add_child(
        &mut executor,
        primary_root,
        &edge_text(primary_area.width, "P_CHILD_Z"),
    );

    let reference_page = PageKey::from_name("Reference");
    executor
        .document
        .get_or_create_page("Reference".to_string());
    let reference_root = executor
        .document
        .create_block_with_text(&edge_text(reference_area.width, "R_ROOT_Z"));
    assert!(
        executor
            .document
            .add_root_block_to_page(&reference_page, reference_root)
    );
    add_child(
        &mut executor,
        reference_root,
        &edge_text(reference_area.width, "R_CHILD_Z"),
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(reference_page),
            })
            .success
    );

    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime_state.workspace_ready = true;
    let mut terminal = Terminal::new(TestBackend::new(TERMINAL_WIDTH, TERMINAL_HEIGHT))
        .expect("terminal should initialise");
    let keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = CommandListState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let rename_page_dialog = RenamePageDialogState::new();
    let delete_page_dialog = DeletePageDialogState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut image_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();
    let current_wrap_width = effective_wrap_width(TERMINAL_WIDTH, &config.editor);

    let mut render = |terminal: &mut Terminal<TestBackend>,
                      executor: &mut CommandExecutor,
                      runtime_state: &mut AppRuntimeState| {
        process_render_cycle(
            terminal,
            RenderCycleContext {
                config: &config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width,
                inline_image_machine: &image_machine,
                inline_image_protocol_cache: &mut protocol_cache,
                inline_image_bg_loader: &mut image_loader,
                last_inline_image_commands: &mut image_commands,
                link_index: &link_index,
                executor,
                runtime_state,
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
        .expect("Split View render should succeed");
    };

    for active_pane in [PaneId::Primary, PaneId::Reference] {
        render(&mut terminal, &mut executor, &mut runtime_state);
        let primary_text = text_in_area(&terminal, primary_area);
        let reference_text = text_in_area(&terminal, reference_area);
        assert!(primary_text.contains("P_ROOT_Z"));
        assert!(primary_text.contains("P_CHILD_Z"));
        assert!(reference_text.contains("R_ROOT_Z"));
        assert!(reference_text.contains("R_CHILD_Z"));

        if active_pane == PaneId::Primary {
            assert!(executor.execute(Command::FocusOtherPane).success);
            runtime_state.activate_pane_render_state(PaneId::Reference);
        }
    }
}

#[test]
fn reference_pane_renders_whitespace_prefixed_multiline_block_and_following_marker() {
    const TERMINAL_WIDTH: u16 = 80;
    const TERMINAL_HEIGHT: u16 = 18;
    let viewport_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(Rect::new(0, 0, TERMINAL_WIDTH, TERMINAL_HEIGHT))[0];
    let (_, _, reference_area) =
        split_view_layout(viewport_area).expect("test width should show Split View");

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let reference_page = PageKey::from_name("Reference Wrap Regression");
    executor
        .document
        .get_or_create_page("Reference Wrap Regression".to_string());
    let multiline = executor.document.create_block_with_text(
        "Context before the hard break\n    SupercalifragilisticexpialidociousReferenceText",
    );
    assert!(
        executor
            .document
            .add_root_block_to_page(&reference_page, multiline)
    );
    let following = executor
        .document
        .create_block_with_text("REFERENCE_AFTER_WRAP_MARKER");
    assert!(
        executor
            .document
            .add_root_block_to_page(&reference_page, following)
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(reference_page),
            })
            .success
    );

    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime_state.workspace_ready = true;
    let mut terminal = Terminal::new(TestBackend::new(TERMINAL_WIDTH, TERMINAL_HEIGHT))
        .expect("terminal should initialise");
    let keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = CommandListState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let rename_page_dialog = RenamePageDialogState::new();
    let delete_page_dialog = DeletePageDialogState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut image_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();

    process_render_cycle(
        &mut terminal,
        RenderCycleContext {
            config: &config,
            workspace_dir: Path::new("/tmp"),
            current_wrap_width: effective_wrap_width(TERMINAL_WIDTH, &config.editor),
            inline_image_machine: &image_machine,
            inline_image_protocol_cache: &mut protocol_cache,
            inline_image_bg_loader: &mut image_loader,
            last_inline_image_commands: &mut image_commands,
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
    .expect("reference-pane render should succeed");

    let reference_text = text_in_area(&terminal, reference_area);
    assert!(reference_text.contains("ReferenceText"));
    assert!(reference_text.contains("REFERENCE_AFTER_WRAP_MARKER"));
}

#[test]
fn split_view_renders_journal_mermaid_per_pane_width_across_resize_and_source_edit() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    assert!(
        executor
            .execute(Command::OpenJournalAtDate { date })
            .success
    );
    let block = executor
        .active_block_id()
        .expect("journal has a source block");
    executor.document.get_block_mut(&block).unwrap().text = TextBuffer::from_str(
        "Before\n```mermaid\nflowchart LR\nA[Primary] --> B[Reference]\n```\nAfter",
    );
    assert!(executor.execute(Command::EnterSelectionMode).success);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );

    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    config.reload.enabled = false;
    let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime_state.workspace_ready = true;
    let mut terminal = Terminal::new(TestBackend::new(121, 24)).unwrap();
    let keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = CommandListState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let rename_page_dialog = RenamePageDialogState::new();
    let delete_page_dialog = DeletePageDialogState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut image_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();
    let mut render = |terminal: &mut Terminal<TestBackend>,
                      executor: &mut CommandExecutor,
                      runtime_state: &mut AppRuntimeState,
                      width: usize| {
        process_render_cycle(
            terminal,
            RenderCycleContext {
                config: &config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: width,
                inline_image_machine: &image_machine,
                inline_image_protocol_cache: &mut protocol_cache,
                inline_image_bg_loader: &mut image_loader,
                last_inline_image_commands: &mut image_commands,
                link_index: &link_index,
                executor,
                runtime_state,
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
        .expect("Split View Journal Stream render should succeed");
    };
    let viewport = |width, height| {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(3)])
            .split(Rect::new(0, 0, width, height))[0]
    };

    render(&mut terminal, &mut executor, &mut runtime_state, 121);
    assert!(runtime_state.reference_pane_visible);
    let (primary_area, _, reference_area) =
        split_view_layout(viewport(121, 24)).expect("wide terminal shows both panes");
    let primary = text_in_area(&terminal, primary_area);
    let reference = text_in_area(&terminal, reference_area);
    assert!(primary.contains('→') || primary.contains('─'));
    assert!(reference.contains('→') || reference.contains('─'));
    assert!(!primary.contains("A[Primary] --> B[Reference]"));
    assert!(!reference.contains("A[Primary] --> B[Reference]"));
    assert_eq!(runtime_state.mermaid_cache.render_count(), 1);
    let runtime_mermaid_count = runtime_state.mermaid_cache.render_count();
    let active_prepared_key = runtime_state.prepared_rows_key.clone();
    let inactive_prepared_key = runtime_state
        .reference_pane_render
        .prepared_rows_key
        .clone();
    assert!(active_prepared_key.is_some());
    assert!(inactive_prepared_key.is_some());

    // Pane width changes via terminal resize must not reuse an incompatible
    // Mermaid runtime result (distinct from either pane's prepared-row key).
    terminal.backend_mut().resize(101, 24);
    terminal.autoresize().unwrap();
    render(&mut terminal, &mut executor, &mut runtime_state, 101);
    assert!(runtime_state.reference_pane_visible);
    assert!(runtime_state.mermaid_cache.render_count() > runtime_mermaid_count);

    terminal.backend_mut().resize(40, 24);
    terminal.autoresize().unwrap();
    render(&mut terminal, &mut executor, &mut runtime_state, 40);
    assert!(!runtime_state.reference_pane_visible);
    assert!(
        text_in_area(&terminal, viewport(40, 24)).contains('→')
            || text_in_area(&terminal, viewport(40, 24)).contains('─')
    );

    terminal.backend_mut().resize(121, 24);
    terminal.autoresize().unwrap();
    render(&mut terminal, &mut executor, &mut runtime_state, 121);
    assert!(runtime_state.reference_pane_visible);
    assert!(
        text_in_area(&terminal, primary_area).contains('→')
            || text_in_area(&terminal, primary_area).contains('─')
    );
    assert!(
        text_in_area(&terminal, reference_area).contains('→')
            || text_in_area(&terminal, reference_area).contains('─')
    );

    let primary_before_edit = text_in_area(&terminal, primary_area);
    let reference_before_edit = text_in_area(&terminal, reference_area);
    crate::app::runtime::command_execution::integrate_follow_up_command(
        &Command::EnterEditFromSelection,
        &mut executor,
        &mut runtime_state,
    );
    crate::app::runtime::command_execution::integrate_follow_up_command(
        &Command::DocumentHome,
        &mut executor,
        &mut runtime_state,
    );
    for _ in 0..3 {
        crate::app::runtime::command_execution::integrate_follow_up_command(
            &Command::MoveDown,
            &mut executor,
            &mut runtime_state,
        );
    }
    crate::app::runtime::command_execution::integrate_follow_up_command(
        &Command::End,
        &mut executor,
        &mut runtime_state,
    );
    crate::app::runtime::command_execution::integrate_follow_up_command(
        &Command::InsertText {
            text: "; A[Changed] --> B[Source]".to_string(),
        },
        &mut executor,
        &mut runtime_state,
    );
    assert!(
        executor
            .document
            .get_block(&block)
            .unwrap()
            .text_content()
            .contains("Changed")
    );
    crate::app::runtime::command_execution::integrate_follow_up_command(
        &Command::EnterSelectionMode,
        &mut executor,
        &mut runtime_state,
    );
    let before_source_edit = runtime_state.mermaid_cache.render_count();
    render(&mut terminal, &mut executor, &mut runtime_state, 121);
    assert!(runtime_state.mermaid_cache.render_count() > before_source_edit);
    let primary_after_edit = text_in_area(&terminal, primary_area);
    let reference_after_edit = text_in_area(&terminal, reference_area);
    assert_ne!(primary_after_edit, primary_before_edit);
    assert_ne!(reference_after_edit, reference_before_edit);
    let after_edit_count = runtime_state.mermaid_cache.render_count();
    render(&mut terminal, &mut executor, &mut runtime_state, 121);
    assert_eq!(
        runtime_state.mermaid_cache.render_count(),
        after_edit_count,
        "same-width redraw should reuse the changed-source Mermaid result"
    );
    assert_eq!(text_in_area(&terminal, primary_area), primary_after_edit);
    assert_eq!(
        text_in_area(&terminal, reference_area),
        reference_after_edit
    );
}
