use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Color;

use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::text::TextBuffer;
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
use crate::core::view_state::{JournalStreamViewState, PaneId, ViewTarget};
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;
use chrono::NaiveDate;

fn setup_split_search() -> (
    CommandExecutor,
    AppRuntimeState,
    AppConfig,
    Rc<RefCell<LinkIndex>>,
) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let primary_block = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&primary_block)
        .unwrap()
        .text = TextBuffer::from_str("alpha primary");

    let reference_page = PageKey::from_name("Reference");
    executor
        .document
        .get_or_create_page("Reference".to_string());
    for text in ["prefix one", "prefix two", "prefix three"] {
        let block = executor.document.create_block_with_text(text);
        executor
            .document
            .add_root_block_to_page(&reference_page, block);
    }
    let reference_block = executor
        .document
        .create_block_with_text("beta beta reference");
    executor
        .document
        .add_root_block_to_page(&reference_page, reference_block);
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
    (executor, runtime_state, config, link_index)
}

fn enter_search(runtime_state: &mut AppRuntimeState, executor: &mut CommandExecutor, query: &str) {
    assert!(runtime_state.page_search.open(executor));
    for ch in query.chars() {
        assert!(runtime_state.page_search.insert_char(ch, executor));
    }
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn count_cells_with_bg(terminal: &Terminal<TestBackend>, area: Rect, color: Color) -> usize {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| buffer[(x, y)].bg))
        .filter(|background| *background == color)
        .count()
}

fn count_cells_with_style(
    terminal: &Terminal<TestBackend>,
    area: Rect,
    foreground: Color,
    background: Color,
) -> usize {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| &buffer[(x, y)]))
        .filter(|cell| cell.fg == foreground && cell.bg == background)
        .count()
}

fn text_in_area(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| buffer[(x, y)].symbol()))
        .collect()
}

fn split_view_viewport_areas(terminal: &Terminal<TestBackend>) -> (Rect, Rect) {
    let size = terminal.size().expect("test terminal should have a size");
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(Rect::new(0, 0, size.width, size.height));
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(50),
            Constraint::Length(1),
            Constraint::Percentage(50),
        ])
        .split(layout[0]);
    (
        Rect::new(
            panes[0].x.saturating_add(1),
            panes[0].y,
            panes[0].width.saturating_sub(1),
            panes[0].height,
        ),
        Rect::new(
            panes[2].x.saturating_add(1),
            panes[2].y,
            panes[2].width.saturating_sub(1),
            panes[2].height,
        ),
    )
}

#[test]
fn split_view_search_is_pane_local_across_open_cycle_close_and_focus() {
    let (mut executor, mut runtime_state, _config, _link_index) = setup_split_search();

    enter_search(&mut runtime_state, &mut executor, "alpha");
    assert_eq!(runtime_state.page_search.match_count(), 1);
    runtime_state.snapshot_pane_render_state(PaneId::Primary);

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    assert!(!runtime_state.page_search.is_open());

    enter_search(&mut runtime_state, &mut executor, "beta");
    assert_eq!(runtime_state.page_search.match_count(), 2);
    assert!(runtime_state.page_search.find_next(&mut executor));
    assert_eq!(
        runtime_state.page_search.active_match_display_index(),
        Some(2)
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Primary);
    assert_eq!(runtime_state.page_search.query(), "alpha");
    assert_eq!(
        runtime_state.page_search.active_match_display_index(),
        Some(1)
    );
    runtime_state.page_search.close();
    assert!(!runtime_state.page_search.is_open());

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    assert!(runtime_state.page_search.is_open());
    assert_eq!(runtime_state.page_search.query(), "beta");
    assert_eq!(
        runtime_state.page_search.active_match_display_index(),
        Some(2)
    );
}

#[test]
fn dual_journal_stream_search_reveal_restores_only_its_own_range_scroll_and_context() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let primary_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let reference_date = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let revealed_date = NaiveDate::from_ymd_opt(2025, 11, 30).unwrap();
    let missing_date = NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let primary_page =
        PageKey::from_name(&crate::core::journal::format_journal_filename(primary_date));
    let reference_page = PageKey::from_name(&crate::core::journal::format_journal_filename(
        reference_date,
    ));
    let revealed_page = PageKey::from_name(&crate::core::journal::format_journal_filename(
        revealed_date,
    ));
    let primary_block = executor
        .document
        .create_block_with_text("primary stream needle");
    let reference_block = executor
        .document
        .create_block_with_text("reference stream needle");
    let revealed_block = executor
        .document
        .create_block_with_text("reference reveal needle");
    executor
        .document
        .get_or_create_page(primary_page.as_str().to_string());
    executor
        .document
        .get_or_create_page(reference_page.as_str().to_string());
    executor
        .document
        .get_or_create_page(revealed_page.as_str().to_string());
    assert!(
        executor
            .document
            .add_root_block_to_page(&primary_page, primary_block)
    );
    assert!(
        executor
            .document
            .add_root_block_to_page(&reference_page, reference_block)
    );
    assert!(
        executor
            .document
            .add_root_block_to_page(&revealed_page, revealed_block)
    );

    let primary_range =
        DateRange::new(NaiveDate::from_ymd_opt(2025, 12, 18).unwrap(), primary_date);
    let reference_range = DateRange::single(reference_date);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: primary_date,
        loaded_range: primary_range.clone(),
    };
    let backlink_block = executor
        .document
        .create_block_with_text(&format!("See [[{}]]", primary_page.as_str()));
    assert!(
        executor
            .document
            .add_root_block_to_page(&revealed_page, backlink_block)
    );
    executor.rebuild_link_index();
    executor.set_editor_mode(crate::core::commands::EditorMode::Select {
        selected_block: Some(backlink_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: primary_page.clone(),
    });
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    executor.save_current_view_state(17);
    let mut primary = executor.pane_state.primary().clone();
    primary.state.scroll_top = 17;
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 41;
    reference.state.journal_stream_state = Some(JournalStreamViewState {
        anchor_date: reference_date,
        loaded_range: reference_range.clone(),
        stream_cursor_context: StreamCursorContext::MainContent,
    });
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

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
    runtime_state
        .reference_pane_render
        .viewport
        .set_scroll_offset(41);

    enter_search(&mut runtime_state, &mut executor, "primary");
    assert_eq!(
        runtime_state.page_search.active_match().unwrap().block_id,
        primary_block
    );
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: primary_page.clone(),
    });
    executor.save_current_view_state(17);
    let mut primary = executor.pane_state.primary().clone();
    primary.state.journal_stream_state = executor
        .view_state_store
        .get(&ViewTarget::JournalStream)
        .unwrap()
        .journal_stream_state
        .clone();
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    runtime_state.snapshot_pane_render_state(PaneId::Primary);

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    assert_eq!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date: reference_date,
            loaded_range: reference_range.clone(),
        }
    );
    enter_search(&mut runtime_state, &mut executor, "reveal");
    assert_eq!(
        runtime_state.page_search.active_match().unwrap().block_id,
        revealed_block
    );
    let revealed_reference_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
        _ => unreachable!("search remains in the reference Journal Stream"),
    };
    assert_eq!(revealed_reference_range.start, revealed_date);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Primary);
    assert_eq!(runtime_state.page_search.query(), "primary");
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        41,
        "revealing a global Journal search match must not move the other pane's scroll"
    );
    // The primary pane's selection was cleared while it was inactive, so
    // restoring it finds no selected backlink row and resets the context.
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
    assert_eq!(
        executor
            .pane_state
            .primary()
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range,
        primary_range
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range,
        revealed_reference_range
    );
    assert!(
        executor
            .document
            .get_page_by_name(&crate::core::journal::format_journal_filename(missing_date))
            .is_none()
    );
}

#[test]
fn closing_split_view_discards_the_former_reference_search_before_reopening() {
    let (mut executor, mut runtime_state, config, link_index) = setup_split_search();
    let reopened_reference = PageKey::from_name("Reopened Reference");
    executor
        .document
        .get_or_create_page("Reopened Reference".to_string());
    let block = executor
        .document
        .create_block_with_text("beta reopened reference");
    assert!(
        executor
            .document
            .add_root_block_to_page(&reopened_reference, block)
    );

    let backend = TestBackend::new(120, 40);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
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
                      runtime_state: &mut AppRuntimeState| {
        process_render_cycle(
            terminal,
            RenderCycleContext {
                config: &config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: 120,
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
        .expect("split-view render should succeed");
    };

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    enter_search(&mut runtime_state, &mut executor, "beta");
    assert_eq!(runtime_state.page_search.match_count(), 2);

    render(&mut terminal, &mut executor, &mut runtime_state);
    let (_primary_area, former_reference_area) = split_view_viewport_areas(&terminal);
    assert!(
        text_in_area(&terminal, former_reference_area).contains("beta beta reference"),
        "the former reference content must be visible before closing it"
    );
    let former_reference_active = count_cells_with_style(
        &terminal,
        former_reference_area,
        Color::Black,
        config.visual.selection_bg,
    );
    assert!(
        former_reference_active >= 4,
        "the former focused reference must render beta's active search highlight before closing (found {former_reference_active})"
    );
    let rendered = buffer_text(&terminal);
    assert!(
        rendered.contains("Page Search"),
        "the former focused reference must render the page-search overlay before closing"
    );
    assert!(
        rendered.contains("1/2"),
        "the former focused reference must render its active page-search counter before closing"
    );

    let collections_after_first_frame = runtime_state.prepared_row_collection_count;
    let reuses_after_first_frame = runtime_state.prepared_row_reuse_count;
    render(&mut terminal, &mut executor, &mut runtime_state);
    assert_eq!(
        runtime_state.prepared_row_collection_count,
        collections_after_first_frame + 1,
        "the active pane must rebuild while the unchanged inactive pane does not"
    );
    assert_eq!(
        runtime_state.prepared_row_reuse_count,
        reuses_after_first_frame + 1,
        "the visible inactive pane must redraw its prepared rows"
    );
    assert!(text_in_area(&terminal, former_reference_area).contains("beta beta reference"));
    assert!(text_in_area(&terminal, _primary_area).contains("alpha primary"));

    assert!(executor.execute(Command::CloseReferencePane).success);
    runtime_state.close_reference_pane_render_state();
    assert!(
        runtime_state.page_search.is_open(),
        "closing Split View must preserve the promoted active pane's search"
    );
    assert_eq!(runtime_state.page_search.query(), "beta");
    assert!(!runtime_state.reference_pane_render.page_search.is_open());
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .query()
            .is_empty()
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        0
    );

    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(reopened_reference),
            })
            .success
    );

    render(&mut terminal, &mut executor, &mut runtime_state);
    let (_primary_area, reference_area) = split_view_viewport_areas(&terminal);
    assert!(
        text_in_area(&terminal, reference_area).contains("beta reopened reference"),
        "the newly opened inactive reference content must be visible before checking its styles"
    );
    assert_eq!(
        count_cells_with_bg(&terminal, reference_area, Color::Yellow),
        0,
        "the inactive reopened reference must not inherit the former reference search's active highlight"
    );
    assert_eq!(
        count_cells_with_bg(&terminal, reference_area, Color::DarkGray),
        0,
        "the inactive reopened reference must not inherit the former reference search's passive highlight"
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);

    assert!(
        !runtime_state.page_search.is_open(),
        "focusing the newly opened reference must not reopen the global search overlay"
    );
    assert!(runtime_state.page_search.query().is_empty());
    assert_eq!(runtime_state.page_search.match_count(), 0);

    render(&mut terminal, &mut executor, &mut runtime_state);
    let rendered = buffer_text(&terminal);
    assert!(
        !rendered.contains("Page Search"),
        "the full-layout page-search overlay title must disappear after focusing the reopened pane"
    );
    assert!(
        !rendered.contains("1/1"),
        "the full-layout page-search overlay must not render the reopened page's stale 1/1 counter"
    );
}

#[test]
fn narrow_resize_hides_then_restores_reference_without_rendering_it() {
    let (mut executor, mut runtime_state, config, link_index) = setup_split_search();
    let reference_page = PageKey::from_name("Reference");
    for index in 0..30 {
        let text = format!("reference filler {index}");
        let block = executor.document.create_block_with_text(&text);
        assert!(
            executor
                .document
                .add_root_block_to_page(&reference_page, block)
        );
    }
    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    enter_search(&mut runtime_state, &mut executor, "beta");
    runtime_state.viewport.set_scroll_offset(3);
    runtime_state.snapshot_pane_render_state(PaneId::Reference);
    let active_mode_before_resize = executor.editor_mode();
    let mut reference_pane = executor
        .pane_state
        .pane(PaneId::Reference)
        .expect("reference pane remains open")
        .clone();
    reference_pane.state.scroll_top = 3;
    assert!(
        executor
            .pane_state
            .set_pane(PaneId::Reference, reference_pane)
    );

    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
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
    macro_rules! render {
        ($terminal:expr, $width:expr) => {
            process_render_cycle(
                $terminal,
                RenderCycleContext {
                    config: &config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: $width,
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
            .expect("render should succeed");
        };
    }

    render!(&mut terminal, 80);
    assert!(runtime_state.reference_pane_visible);
    assert!(buffer_text(&terminal).contains("beta beta reference"));
    let (_, reference_area) = split_view_viewport_areas(&terminal);
    assert_eq!(runtime_state.last_viewport_area, reference_area);
    let primary_rows_before_hide = runtime_state.primary_pane_render.last_page_rows.clone();
    let reference_scroll_before_hide = runtime_state.viewport.scroll_offset();

    terminal.backend_mut().resize(40, 24);
    terminal.autoresize().expect("test resize should succeed");
    render!(&mut terminal, 40);
    assert!(!runtime_state.reference_pane_visible);
    assert!(
        buffer_text(&terminal).contains("beta beta reference"),
        "the one visible narrow viewport must continue to show the active Reference target"
    );
    assert!(Rc::ptr_eq(
        &runtime_state.primary_pane_render.last_page_rows,
        &primary_rows_before_hide,
    ));
    assert_eq!(
        runtime_state.reference_pane_render.viewport.scroll_offset(),
        reference_scroll_before_hide
    );
    assert_eq!(
        runtime_state.reference_pane_render.page_search.query(),
        "beta"
    );

    // A second hidden frame must not rebuild/evaluate the inactive pane.
    render!(&mut terminal, 40);
    assert!(Rc::ptr_eq(
        &runtime_state.primary_pane_render.last_page_rows,
        &primary_rows_before_hide,
    ));

    terminal.backend_mut().resize(80, 24);
    terminal.autoresize().expect("test resize should succeed");
    render!(&mut terminal, 80);
    assert!(runtime_state.reference_pane_visible);
    assert!(buffer_text(&terminal).contains("beta beta reference"));
    assert_eq!(
        runtime_state.reference_pane_render.viewport.scroll_offset(),
        reference_scroll_before_hide
    );
    assert_eq!(
        runtime_state.reference_pane_render.page_search.query(),
        "beta"
    );
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.editor_mode(), active_mode_before_resize);
}

#[test]
fn split_view_renders_each_panes_search_highlights_and_active_global_counter() {
    let (mut executor, mut runtime_state, config, link_index) = setup_split_search();
    enter_search(&mut runtime_state, &mut executor, "alpha");
    runtime_state.snapshot_pane_render_state(PaneId::Primary);
    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Reference);
    enter_search(&mut runtime_state, &mut executor, "beta");
    assert!(runtime_state.page_search.find_next(&mut executor));

    let backend = TestBackend::new(120, 40);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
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
                      runtime_state: &mut AppRuntimeState| {
        process_render_cycle(
            terminal,
            RenderCycleContext {
                config: &config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: 120,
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
        .expect("split-view render should succeed");
    };

    render(&mut terminal, &mut executor, &mut runtime_state);
    let rendered = buffer_text(&terminal);
    assert!(rendered.contains("beta"));
    assert!(rendered.contains("2/2"));
    let (primary_area, reference_area) = split_view_viewport_areas(&terminal);
    assert!(
        text_in_area(&terminal, reference_area).contains("beta"),
        "the reference page content should be visible in its pane"
    );
    let primary_yellow = count_cells_with_bg(&terminal, primary_area, Color::Yellow);
    // Focused beta is selected by `find_next`. Selection intentionally owns the
    // background, while page-search owns the active/passive foreground: black
    // for the active match and white for the other match.
    let reference_active = count_cells_with_style(
        &terminal,
        reference_area,
        Color::Black,
        config.visual.selection_bg,
    );
    let reference_passive = count_cells_with_style(
        &terminal,
        reference_area,
        Color::White,
        config.visual.selection_bg,
    );
    assert!(
        primary_yellow >= 5,
        "the primary pane must retain its active alpha highlight (found {primary_yellow})"
    );
    assert!(
        reference_active >= 4,
        "the reference pane must render its active beta highlight with the \
         selected-search style (found {reference_active}; query {:?}, matches {})",
        runtime_state.page_search.query(),
        runtime_state.page_search.match_count()
    );
    assert!(
        reference_passive >= 4,
        "the reference pane must render its passive beta highlight with the \
         selected-search style (found {reference_passive})"
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    runtime_state.activate_pane_render_state(PaneId::Primary);
    render(&mut terminal, &mut executor, &mut runtime_state);
    let rendered = buffer_text(&terminal);
    assert!(rendered.contains("alpha"));
    assert!(rendered.contains("1/1"));
    assert!(
        count_cells_with_bg(&terminal, primary_area, Color::Yellow) >= 5,
        "the restored active pane must still render alpha highlights"
    );
    assert!(
        count_cells_with_bg(&terminal, reference_area, Color::Yellow) >= 4,
        "the inactive pane must retain beta's active search highlight"
    );
    assert!(
        count_cells_with_bg(&terminal, reference_area, Color::DarkGray) >= 4,
        "the inactive pane must retain beta's passive search highlight"
    );
}
