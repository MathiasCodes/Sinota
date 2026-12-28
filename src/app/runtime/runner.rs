use std::io;
use std::time::Instant;

use crate::app::entry_helpers::{CliRequest, effective_wrap_width};
use crate::app::main_loop_helpers::{
    PendingStreamScrollAnchor, current_scroll_follow_target, stream_row_anchor_key,
    wheel_anchor_position_for_stream,
};
use crate::app::runtime::command_execution as command_boundary;
use crate::app::runtime::event_loop::{discard_queued_mouse_scroll_events, poll_event_gate};
use crate::app::runtime::init::initialize_runtime;
use crate::app::runtime::input_dispatch::autocomplete::{
    dispatch_page_link_autocomplete_key_event, dispatch_quick_open_key_event,
};
use crate::app::runtime::input_dispatch::commands::{
    CommandDispatchOutcome, dispatch_command_key_event, dispatch_command_list_key_event,
    dispatch_terminal_paste,
};
use crate::app::runtime::input_dispatch::dialogs::{
    DialogDispatchContext, consume_plain_escape_for_dialogs, dispatch_dialog_key_event_with_keymap,
};
use crate::app::runtime::input_dispatch::page_search::dispatch_page_search_key_event;
use crate::app::runtime::input_dispatch::table_editor::dispatch_table_editor_key_event;
use crate::app::runtime::input_dispatch::{
    RootInputEvent, TaskDialogRootEventOwnership, dispatch_root_input_event,
    preprocess_task_dialog_root_event,
};
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::shutdown::process_shutdown;
use crate::app::runtime::terminal::setup_runtime_terminal;
use crate::app::runtime::workspace_switch::{WorkspaceUiState, process_pending_workspace_switch};
use crate::core::commands::Command;
use crate::core::commands::types::BoundaryDirection;
use crate::core::logging::LogLevel;
use crate::core::query_block::shows_query_result;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};
use crate::core::view_state::PaneId;
use crate::core::workspace_state::WorkspaceState;
use crate::ui::inline_images::{InlineImageBgLoader, InlineImageProtocolCache};
use crate::ui::input::NormalizedKeyCode;
use crate::ui::tui::Keymap;

pub(crate) fn should_render_after_gate(
    initial_render_done: bool,
    has_polled_event: bool,
    file_events_processed: bool,
    git_status_updated: bool,
    scroll_debounce_expired: bool,
    inline_image_followup_render_pending: bool,
    duration_repaint_requested: bool,
) -> bool {
    !initial_render_done
        || has_polled_event
        || file_events_processed
        || git_status_updated
        || scroll_debounce_expired
        || inline_image_followup_render_pending
        || duration_repaint_requested
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlainEscapePrecheckResult {
    NotApplicable,
    Consume,
    PassToDialog,
}

pub(crate) struct PlainEscapePrecheckContext<'a> {
    pub(crate) keymap: &'a mut Keymap,
    pub(crate) pending_alt_escape: &'a mut Option<Instant>,
    pub(crate) runtime_state: &'a mut crate::app::runtime::state::AppRuntimeState,
    pub(crate) rename_page_dialog: &'a mut crate::ui::page_lifecycle_dialog::RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a mut crate::ui::page_lifecycle_dialog::DeletePageDialogState,
    pub(crate) move_page_dialog:
        &'a mut crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState,
    pub(crate) workspace_switcher: &'a mut crate::ui::workspace_switcher::WorkspaceSwitcherState,
    pub(crate) command_list: &'a mut crate::ui::command_list::CommandListState,
    pub(crate) quick_open: &'a mut crate::ui::quick_open::QuickOpenState,
    pub(crate) should_render: &'a mut bool,
}

pub(crate) fn preprocess_plain_escape(
    root_event: &RootInputEvent,
    synthetic_escape: bool,
    context: PlainEscapePrecheckContext<'_>,
) -> PlainEscapePrecheckResult {
    let PlainEscapePrecheckContext {
        keymap,
        pending_alt_escape,
        runtime_state,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        workspace_switcher,
        command_list,
        quick_open,
        should_render,
    } = context;
    let RootInputEvent::KeyPress(key_event) = root_event else {
        return PlainEscapePrecheckResult::NotApplicable;
    };
    if synthetic_escape
        || key_event.code != crossterm::event::KeyCode::Esc
        || !key_event.modifiers.is_empty()
    {
        return PlainEscapePrecheckResult::NotApplicable;
    }

    if crate::app::runtime::input_dispatch::dialogs::task_property_dialog_is_open(runtime_state) {
        keymap.clear_pending();
        *pending_alt_escape = None;
        return PlainEscapePrecheckResult::PassToDialog;
    }

    if keymap.has_pending()
        && !rename_page_dialog.is_open()
        && !delete_page_dialog.is_open()
        && !move_page_dialog.is_open()
        && !workspace_switcher.is_open()
        && !command_list.is_open()
        && runtime_state.table_editor.is_none()
        && !quick_open.is_open()
        && runtime_state.template_picker.is_none()
        && !runtime_state.page_search.is_open()
    {
        keymap.clear_pending();
        return PlainEscapePrecheckResult::Consume;
    }

    if consume_plain_escape_for_dialogs(
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        runtime_state.table_editor.as_mut(),
    ) {
        *should_render = true;
        return PlainEscapePrecheckResult::Consume;
    }
    if workspace_switcher.is_open() {
        return PlainEscapePrecheckResult::PassToDialog;
    }
    if command_list.is_open() {
        command_list.close();
        return PlainEscapePrecheckResult::Consume;
    }
    if runtime_state.table_editor.is_some() {
        return PlainEscapePrecheckResult::PassToDialog;
    }
    if quick_open.is_open() {
        quick_open.close();
        return PlainEscapePrecheckResult::Consume;
    }
    if runtime_state.template_picker.is_some() {
        return PlainEscapePrecheckResult::PassToDialog;
    }

    *pending_alt_escape = Some(Instant::now());
    *should_render = false;
    PlainEscapePrecheckResult::Consume
}

/// Mouse handlers bypass the key-command dispatcher, which normally persists
/// the active runtime viewport before executor synchronization. Keep that
/// invariant for every direct mouse-triggered command.
fn execute_mouse_command(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
    command: Command,
) -> crate::core::commands::CommandResult {
    let execution = command_boundary::execute_command(&command, executor, runtime_state);
    command_boundary::log_command_end(&execution);
    command_boundary::integrate_command_result(&command, &execution, executor, runtime_state);
    let mut should_render = false;
    command_boundary::complete_command(&execution, executor, runtime_state, &mut should_render);
    command_boundary::log_slow_command(&execution);
    execution.result
}

fn execute_mouse_command_with_context(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
    command: Command,
    stream_context: Option<StreamCursorContext>,
    single_page_context: Option<SinglePageCursorContext>,
) -> crate::core::commands::CommandResult {
    if let Some(context) = stream_context {
        executor.set_stream_cursor_context(context);
    }
    if let Some(context) = single_page_context {
        executor.set_single_page_cursor_context(context);
    }
    execute_mouse_command(executor, runtime_state, command)
}

fn wrapped_block_for_click<'a>(
    runtime_state: &'a crate::app::runtime::state::AppRuntimeState,
    editor_config: &crate::core::config::EditorConfig,
    block_id: crate::core::document::BlockId,
    revision: u64,
    render_mode: crate::render::wrap::RenderMode,
) -> Option<&'a crate::render::wrap::WrappedBlock> {
    let wrap_width = effective_wrap_width(runtime_state.last_viewport_area.width, editor_config);
    runtime_state
        .wrap_cache
        .get(block_id, wrap_width, revision, render_mode)
}

/// Row and viewport column a click addresses: the top and bottom border of a
/// code block stand for the start of the adjacent code row
/// (`spec/40-rendering-pipeline.md` §17.3).
fn code_border_target<'a>(
    index: usize,
    column: u16,
    row_at: impl Fn(usize) -> Option<&'a crate::ui::renderer::VisualRow>,
) -> Option<(usize, u16)> {
    match row_at(index).and_then(crate::ui::renderer::VisualRow::code_border_step) {
        Some(step) => Some((index.checked_add_signed(step)?, 0)),
        None => Some((index, column)),
    }
}

fn activate_pointer_pane_on_primary_click(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
    column: u16,
    row: u16,
) -> bool {
    let Some(pointer_pane) = pane_under_pointer(executor, runtime_state, column, row) else {
        return false;
    };
    if pointer_pane == executor.pane_state.active_pane() {
        return false;
    }
    let result = execute_mouse_command(executor, runtime_state, Command::FocusOtherPane);
    if result.success {
        runtime_state.activate_pane_render_state(pointer_pane);
    }
    result.success
}

fn dispatch_mouse_wheel(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
    column: u16,
    row: u16,
    delta: i32,
) -> bool {
    let Some(pointer_pane) = pane_under_pointer(executor, runtime_state, column, row) else {
        return false;
    };

    if pointer_pane != executor.pane_state.active_pane() {
        let boundary = if delta < 0 {
            BoundaryDirection::Newest
        } else {
            BoundaryDirection::Oldest
        };
        let command = if delta < 0 {
            Command::ScrollReferencePaneUp
        } else {
            Command::ScrollReferencePaneDown
        };
        let active_viewport = runtime_state.viewport.clone();
        let result = execute_mouse_command(executor, runtime_state, command);
        if result.success {
            // The reference scroll and projected stream extension do not alter
            // the active pane's viewport neighborhood; shared-boundary viewport
            // invalidation must not discard that independent active-pane cache.
            runtime_state.viewport = active_viewport;
            let inactive_pane = executor.pane_state.pane(pointer_pane).cloned();
            if let Some(mut pane) = inactive_pane {
                runtime_state.with_pane_render_state(pointer_pane, |state| {
                    state.viewport.set_scroll_offset(pane.state.scroll_top);
                });
                if matches!(
                    pane.target,
                    crate::core::view_state::ViewTarget::JournalStream
                ) {
                    let scroll_top = pane.state.scroll_top;
                    runtime_state.extend_inactive_stream_after_scroll(executor, boundary);
                    // The projected stream loader saves its legacy view state;
                    // retain the scroll just established by the wheel command.
                    pane = executor.pane_state.pane(pointer_pane).unwrap().clone();
                    pane.state.scroll_top = scroll_top;
                    executor.pane_state.set_pane(pointer_pane, pane);
                }
            }
        }
        return true;
    }

    runtime_state.wheel_scroll_suppressed_target = current_scroll_follow_target(executor);
    runtime_state.last_scroll_at = Some(Instant::now());
    runtime_state.scroll_delta = Some(delta);
    runtime_state.scroll_boundary_hint = Some(if delta < 0 {
        BoundaryDirection::Newest
    } else {
        BoundaryDirection::Oldest
    });
    runtime_state.pending_stream_scroll_anchor = None;
    if matches!(&executor.view_mode, ViewMode::JournalStream { .. })
        && !runtime_state.last_stream_rows.is_empty()
    {
        let current_offset = runtime_state.viewport.scroll_offset();
        let viewport_height = runtime_state.last_viewport_area.height as usize;
        if let Some((anchor_index, row_on_screen)) = wheel_anchor_position_for_stream(
            current_offset,
            viewport_height,
            runtime_state.last_stream_rows.len(),
            delta,
        ) {
            runtime_state.pending_stream_scroll_anchor =
                stream_row_anchor_key(&runtime_state.last_stream_rows, anchor_index)
                    .map(|key| PendingStreamScrollAnchor { key, row_on_screen });
        }
    }
    extend_active_stream_after_mouse_wheel(executor, runtime_state);
    true
}

fn dispatch_primary_click(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
    config: &crate::core::config::AppConfig,
    screen_col: u16,
    screen_row: u16,
) -> bool {
    if pane_under_pointer(executor, runtime_state, screen_col, screen_row).is_none() {
        return false;
    }
    if activate_pointer_pane_on_primary_click(executor, runtime_state, screen_col, screen_row) {
        return true;
    }
    if pane_under_pointer(executor, runtime_state, screen_col, screen_row)
        != Some(executor.pane_state.active_pane())
    {
        return false;
    }
    let scroll_offset = runtime_state.viewport.scroll_offset();
    if matches!(executor.view_mode, ViewMode::TasksOverview { .. }) {
        // A click on a cockpit task row, or on a row of its child subtree,
        // selects that task (spec 180 §3.5); child rows are never selected.
        let target = crate::ui::renderer::screen_to_page_visual_row_index(
            screen_row,
            runtime_state.last_viewport_area,
            scroll_offset,
            &runtime_state.last_page_rows,
        )
        .and_then(|index| match &runtime_state.last_page_rows[index] {
            crate::ui::renderer::PageVisualRow::Content(row)
                if row.kind == crate::ui::renderer::VisualRowKind::Content =>
            {
                Some(row.cockpit_click_target())
            }
            _ => None,
        });
        if let Some(block_id) = target {
            execute_mouse_command(
                executor,
                runtime_state,
                Command::ClickToPosition {
                    block_id,
                    char_offset: 0,
                },
            );
        }
        return false;
    }
    let (doc_position, stream_context, page_context) = match &executor.view_mode {
        ViewMode::SinglePage(_) => {
            let index = crate::ui::renderer::screen_to_page_visual_row_index(
                screen_row,
                runtime_state.last_viewport_area,
                scroll_offset,
                &runtime_state.last_page_rows,
            );
            let context = index.and_then(|i| {
                crate::ui::renderer::page_visual_row_context(i, &runtime_state.last_page_rows)
            });
            let rows = &runtime_state.last_page_rows;
            let column = screen_col.saturating_sub(runtime_state.last_viewport_area.x);
            let position = index
                .and_then(|i| {
                    code_border_target(i, column, |i| match rows.get(i) {
                        Some(crate::ui::renderer::PageVisualRow::Content(row)) => Some(row),
                        _ => None,
                    })
                })
                .and_then(|(i, column)| {
                    crate::ui::renderer::page_visual_row_to_document_position(
                        rows.get(i)?,
                        column,
                        &config.visual,
                    )
                });
            (position, None, context)
        }
        ViewMode::JournalStream { .. } => {
            let index = crate::ui::renderer::screen_to_stream_visual_row_index(
                screen_row,
                runtime_state.last_viewport_area,
                scroll_offset,
                &runtime_state.last_stream_rows,
            );
            let context = index.and_then(|i| {
                crate::ui::renderer::stream_visual_row_context(i, &runtime_state.last_stream_rows)
            });
            let rows = &runtime_state.last_stream_rows;
            let column = screen_col.saturating_sub(runtime_state.last_viewport_area.x);
            let position = index
                .and_then(|i| {
                    code_border_target(i, column, |i| match rows.get(i) {
                        Some(crate::ui::renderer::StreamVisualRow::Content(row)) => Some(row),
                        _ => None,
                    })
                })
                .and_then(|(i, column)| {
                    crate::ui::renderer::stream_visual_row_to_document_position(
                        rows.get(i)?,
                        column,
                        &config.visual,
                    )
                });
            (position, context, None)
        }
        ViewMode::TasksOverview { .. }
        | ViewMode::NamespaceTarget { .. }
        | ViewMode::TagTarget { .. }
        | ViewMode::PropertyKeyTarget { .. }
        | ViewMode::PropertyValueTarget { .. }
        | ViewMode::BlockExcerpt { .. } => (None, None, None),
    };
    if let Some((block_id, line_index, char_offset_in_line)) = doc_position
        && let Some(block) = executor.document.get_block(&block_id)
    {
        let revision = block.revision;
        let render_mode = match executor.editor_mode() {
            crate::core::commands::EditorMode::Edit { cursor, .. }
                if block_id == cursor.block_id =>
            {
                crate::render::wrap::RenderMode::FocusedRaw
            }
            _ => crate::render::wrap::RenderMode::NonFocusedDisplay,
        };
        let byte_offset = if render_mode == crate::render::wrap::RenderMode::NonFocusedDisplay
            && shows_query_result(&block.text_content())
        {
            // A place in the result has no counterpart in the text of the query.
            Some(0)
        } else {
            wrapped_block_for_click(
                runtime_state,
                &config.editor,
                block_id,
                revision,
                render_mode,
            )
            .and_then(|wrapped| {
                wrapped
                    .click_byte_offset(line_index, char_offset_in_line)
                    .ok()
            })
        };
        if let Some(byte_offset) = byte_offset {
            execute_mouse_command_with_context(
                executor,
                runtime_state,
                Command::ClickToPosition {
                    block_id,
                    char_offset: byte_offset,
                },
                stream_context,
                page_context,
            );
        }
    }
    false
}

fn extend_active_stream_after_mouse_wheel(
    executor: &mut crate::core::commands::CommandExecutor,
    runtime_state: &mut crate::app::runtime::state::AppRuntimeState,
) {
    if let (ViewMode::JournalStream { .. }, Some(delta), Some(boundary_hint)) = (
        &executor.view_mode,
        runtime_state.scroll_delta,
        runtime_state.scroll_boundary_hint,
    ) {
        let viewport_height = runtime_state.last_viewport_area.height as usize;
        let total_rows = runtime_state.last_stream_rows.len();
        if viewport_height > 0 && total_rows > 0 {
            let current_offset = runtime_state.viewport.scroll_offset();
            let max_offset = total_rows.saturating_sub(viewport_height);
            let target_offset = if delta < 0 {
                current_offset.saturating_sub(delta.unsigned_abs() as usize)
            } else {
                current_offset
                    .saturating_add(delta as usize)
                    .min(max_offset)
            };
            if let Some(extend_cmd) = executor.check_stream_extension_for_viewport(
                target_offset,
                viewport_height,
                total_rows,
                Some(boundary_hint),
            ) {
                execute_mouse_command(executor, runtime_state, extend_cmd);
            }
        }
    }
    runtime_state.scroll_boundary_hint = None;
}

fn root_mouse_input_allowed(runtime_state: &crate::app::runtime::state::AppRuntimeState) -> bool {
    runtime_state.code_copy_chooser.is_none() && runtime_state.template_picker.is_none()
}

/// Returns a message for the user to print once the terminal is restored.
pub(crate) fn run_app(
    cli_request: CliRequest,
    process_start: Instant,
) -> io::Result<Option<String>> {
    // Runtime decomposition map (MRS-1).
    // These seam tags define concrete extraction targets for Wave 9 without behavior changes.
    //
    // - [SEAM-INIT-STATE]      run_app init locals/state     -> app/runtime/state.rs (MRS-2)
    // - [SEAM-INIT-RUNTIME]    post-bootstrap init flow      -> app/runtime/init.rs (MRS-3)
    // - [SEAM-TERMINAL]        terminal setup and sizing      -> app/runtime/terminal.rs (MRS-4)
    // - [SEAM-BACKGROUND]      non-input periodic tick        -> app/runtime/background_tick.rs (MRS-5)
    // - [SEAM-PERSISTENCE]     recovery + autosave tick       -> app/runtime/persistence_tick.rs (MRS-6)
    // - [SEAM-EVENT-POLL]      poll/read gate + idle fastpath -> app/runtime/event_loop.rs (MRS-7)
    // - [SEAM-INPUT-ROOT]      root input routing             -> app/runtime/input_dispatch/mod.rs (MRS-8)
    // - [SEAM-INPUT-DIALOGS]   rename/delete/workspace keys   -> app/runtime/input_dispatch/dialogs.rs (MRS-9)
    // - [SEAM-INPUT-AUTO]      autocomplete + quick-open keys -> app/runtime/input_dispatch/autocomplete.rs (MRS-10)
    // - [SEAM-INPUT-COMMANDS]  keymap -> command pipeline     -> app/runtime/input_dispatch/commands.rs (MRS-11)
    // - [SEAM-WORKSPACE]       pending workspace switch flow  -> app/runtime/workspace_switch.rs (MRS-12)
    // - [SEAM-RENDER-ROOT]     terminal.draw orchestration    -> app/runtime/render_cycle/mod.rs (MRS-13)
    // - [SEAM-RENDER-OVERLAY]  overlay/dialog painting        -> app/runtime/render_cycle/overlays.rs (MRS-14)
    // - [SEAM-RENDER-VIEW]     viewport + status/info boxes   -> app/runtime/render_cycle/{viewport,statusbar}.rs (MRS-15)
    // - [SEAM-SHUTDOWN]        save-on-exit + watcher stop    -> app/runtime/shutdown.rs (MRS-16)
    //
    // === [SEAM-INIT-STATE | SEAM-INIT-RUNTIME] Component Initialisation (spec 2.1) ===
    let startup = crate::app::bootstrap::initialize_startup_context(cli_request, process_start);
    let mut config = startup.config;
    let base_visual_config = startup.base_visual_config;
    let mut workspace_state: WorkspaceState = startup.workspace_state;
    let workspace_state_path = startup.workspace_state_path;
    let mut workspace_dir = startup.workspace_dir;
    let startup_workspace_ready = startup.workspace_ready;
    let format_refusal_message = startup.format_refusal_message;
    let missing_workspace = startup.missing_workspace;
    let mut link_index = startup.link_index;
    let mut executor = startup.executor;
    let git_startup_state = startup.git_startup_state;
    // Only an ordinary start with a resolved workspace records timings (spec 90 §2.1.5).
    let mut startup_timing_record =
        startup_workspace_ready.then(|| (startup.startup_timings, workspace_dir.clone()));

    // 16. GitWorker - initialize if Git integration is enabled
    let mut git_worker = if startup_workspace_ready && config.git.enabled {
        use crate::core::git::GitWorker;
        match GitWorker::new(workspace_dir.clone(), config.git.poll_interval_seconds) {
            Ok(worker) => {
                // Set offline mode if auto-pull failed
                if git_startup_state.pull_failed {
                    worker.set_offline_mode(true);
                }
                for op_error in git_startup_state.operation_errors {
                    worker.send_operation_error(op_error);
                }
                Some(worker)
            }
            Err(e) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "GIT_WORKER_INIT",
                    "error" => e
                );
                None
            }
        }
    } else {
        None
    };

    // Workspace-open preparation completes startup Git before creating this document.
    let runtime_init = initialize_runtime(
        &config,
        base_visual_config,
        &workspace_dir,
        &mut executor,
        startup_workspace_ready,
    );
    let mut runtime_state = runtime_init.state;
    crate::app::runtime::conflict_resolution::show_resolved_conflicts(
        &config,
        &workspace_dir,
        &mut executor,
        &mut runtime_state,
        startup.recovered_conflicts,
    );
    crate::app::runtime::recovery_store::take_over_fallbacks(
        &mut executor,
        &mut runtime_state,
        startup.recovery_fallbacks,
    );
    let mut key_debug_writer = runtime_init.key_debug_writer;
    let mut keymap = runtime_init.keymap;
    let mut quick_open = runtime_init.quick_open;
    let mut command_list = runtime_init.command_list;
    let mut workspace_switcher = runtime_init.workspace_switcher;
    let mut rename_page_dialog = runtime_init.rename_page_dialog;
    let mut delete_page_dialog = runtime_init.delete_page_dialog;
    let mut move_page_dialog = runtime_init.move_page_dialog;
    let mut autocomplete_ui = runtime_init.autocomplete_ui;
    let mut pending_workspace_switch = runtime_init.pending_workspace_switch;
    let mut pending_alt_escape = runtime_init.pending_alt_escape;
    let alt_escape_timeout = runtime_init.alt_escape_timeout;
    let mut pending_terminal_event = None;

    if !startup_workspace_ready {
        workspace_switcher.open_for_startup(workspace_state.recent.clone());
        if let Some(message) = format_refusal_message {
            workspace_switcher.set_error(message);
        }
        if let Some(path) = missing_workspace {
            workspace_switcher.ask_for_missing_workspace(path);
        }
    }

    if let Some((timings, _)) = startup_timing_record.as_mut() {
        timings.mark(crate::app::startup_progress::Stage::Tui);
    }
    crate::app::startup_progress::emit(
        crate::app::startup_progress::Stage::Tui,
        &config.locale.language,
    );
    // === [SEAM-TERMINAL] Terminal Setup (spec 2.3) ===
    let terminal_runtime = setup_runtime_terminal(&config, &mut executor, &mut runtime_state)?;
    let mut terminal = terminal_runtime.terminal;
    let inline_image_machine = terminal_runtime.inline_image_machine;
    let mut last_inline_image_commands = runtime_init.last_inline_image_commands;
    let mut inline_image_protocol_cache = InlineImageProtocolCache::new();
    let mut inline_image_bg_loader = InlineImageBgLoader::new();

    // Track current terminal size for resize handling
    let mut current_wrap_width = terminal_runtime.current_wrap_width;

    // Track whether we have drawn at least one frame (used for initial render).
    let mut initial_render_done = false;

    // === Main Event Loop (spec 3.1) ===
    loop {
        // --- [SEAM-BACKGROUND | SEAM-PERSISTENCE] periodic maintenance ticks ---
        process_persistence_tick(
            &config,
            &workspace_dir,
            &mut executor,
            &mut runtime_state,
            git_worker.as_ref(),
        );

        // --- [SEAM-EVENT-POLL] event poll/read gate + idle fast-path ---
        let (
            polled_event,
            synthetic_escape,
            file_events_processed,
            git_status_updated,
            repaint_requested,
        ) = if let Some(event) = pending_terminal_event.take() {
            (Some(event), false, false, false, false)
        } else {
            let poll_gate = poll_event_gate(
                &mut config,
                &workspace_dir,
                &mut executor,
                &mut runtime_state,
                &link_index,
                git_worker.as_ref(),
                &mut pending_alt_escape,
                alt_escape_timeout,
                initial_render_done,
                &inline_image_machine,
            )?;
            if poll_gate.should_continue_without_render {
                continue;
            }
            (
                poll_gate.polled_event,
                poll_gate.synthetic_escape,
                poll_gate.file_events_processed,
                poll_gate.git_status_updated,
                poll_gate.duration_repaint_requested || poll_gate.alert_repaint_requested,
            )
        };

        // 2. Read and handle the event (if any)
        // Track whether we should render after handling the event
        // File events and Git status updates also trigger rendering (even without terminal events)
        // Force a re-render when the scroll debounce window has just
        // expired so that inline images "pop in" after scrolling stops.
        let scroll_debounce_expired =
            inline_image_machine.scroll_settle_expired(runtime_state.last_scroll_at);
        let mut should_render = should_render_after_gate(
            initial_render_done,
            polled_event.is_some(),
            file_events_processed,
            git_status_updated,
            scroll_debounce_expired,
            runtime_state.inline_image_followup_render_pending,
            repaint_requested,
        );

        // --- [SEAM-INPUT-ROOT] root input dispatch ---
        let mut should_quit = false;

        if let Some(event) = polled_event {
            let root_event = dispatch_root_input_event(
                event,
                &config,
                &mut executor,
                &mut runtime_state,
                &mut current_wrap_width,
                &mut should_render,
            );
            let escape_precheck = preprocess_plain_escape(
                &root_event,
                synthetic_escape,
                PlainEscapePrecheckContext {
                    keymap: &mut keymap,
                    pending_alt_escape: &mut pending_alt_escape,
                    runtime_state: &mut runtime_state,
                    rename_page_dialog: &mut rename_page_dialog,
                    delete_page_dialog: &mut delete_page_dialog,
                    move_page_dialog: &mut move_page_dialog,
                    workspace_switcher: &mut workspace_switcher,
                    command_list: &mut command_list,
                    quick_open: &mut quick_open,
                    should_render: &mut should_render,
                },
            );
            let task_dialog_event = preprocess_task_dialog_root_event(
                &root_event,
                &mut runtime_state,
                &mut keymap,
                &mut pending_alt_escape,
            );
            match root_event {
                RootInputEvent::Ignored => {}
                RootInputEvent::KeyPress(key_event) => {
                    let skip_key_processing = escape_precheck == PlainEscapePrecheckResult::Consume;

                    if !skip_key_processing {
                        let mut normalized =
                            crate::ui::input::NormalizedKey::from_crossterm(key_event);
                        if let Some(pending_at) = pending_alt_escape
                            && pending_at.elapsed() <= alt_escape_timeout
                            && matches!(normalized.code, NormalizedKeyCode::Char(_))
                            && !normalized.modifiers.alt
                        {
                            normalized.modifiers.alt = true;
                            pending_alt_escape = None;
                        }

                        if let Some(writer) = key_debug_writer.as_ref() {
                            let line = format!(
                                "[key-debug] raw={:?} normalized={:?} modifiers(ctrl={} alt={} shift={})\n",
                                key_event,
                                normalized,
                                normalized.modifiers.ctrl,
                                normalized.modifiers.alt,
                                normalized.modifiers.shift
                            );
                            writer.enqueue(line);
                        }

                        if rename_page_dialog.is_open()
                            || delete_page_dialog.is_open()
                            || move_page_dialog.is_open()
                            || workspace_switcher.is_open()
                            || command_list.is_open()
                            || runtime_state.table_editor.is_some()
                            || quick_open.is_open()
                            || runtime_state.template_picker.is_some()
                            || runtime_state.page_search.is_open()
                            || runtime_state.task_due_dialog.is_some()
                            || runtime_state.task_priority_dialog.is_some()
                        {
                            keymap.clear_pending();
                        }
                        let template_picker_open = runtime_state.template_picker.is_some();

                        // Event dispatch priority chain: dialogs > command-list > table-editor
                        // > quick-open > page-search > autocomplete > commands
                        let mut dialog_context = DialogDispatchContext {
                            executor: &mut executor,
                            config: &config,
                            runtime_state: &mut runtime_state,
                            workspace_state: &mut workspace_state,
                            quick_open: &mut quick_open,
                            workspace_dir: &workspace_dir,
                            workspace_state_path: &workspace_state_path,
                            rename_page_dialog: &mut rename_page_dialog,
                            delete_page_dialog: &mut delete_page_dialog,
                            move_page_dialog: &mut move_page_dialog,
                            workspace_switcher: &mut workspace_switcher,
                            pending_workspace_switch: &mut pending_workspace_switch,
                            should_quit: &mut should_quit,
                        };
                        let handled_by_dialog = !template_picker_open
                            && dispatch_dialog_key_event_with_keymap(
                                &normalized,
                                &keymap,
                                &mut dialog_context,
                            );
                        let handled_by_command_list = !handled_by_dialog
                            && !template_picker_open
                            && command_list.is_open()
                            && matches!(
                                dispatch_command_list_key_event(
                                    &normalized,
                                    &mut keymap,
                                    &mut executor,
                                    &mut runtime_state,
                                    &mut quick_open,
                                    &mut command_list,
                                    &mut workspace_switcher,
                                    &mut rename_page_dialog,
                                    &mut delete_page_dialog,
                                    &mut move_page_dialog,
                                    &workspace_state.recent,
                                    &workspace_dir,
                                    &config,
                                    git_worker.as_ref(),
                                    current_wrap_width,
                                    &mut should_render,
                                ),
                                CommandDispatchOutcome::Handled
                            );
                        let handled_by_table_editor = !handled_by_dialog
                            && !template_picker_open
                            && !handled_by_command_list
                            && dispatch_table_editor_key_event(
                                &normalized,
                                &mut keymap,
                                &mut executor,
                                &mut runtime_state,
                                &mut quick_open,
                                &mut command_list,
                                &mut workspace_switcher,
                                &mut rename_page_dialog,
                                &mut delete_page_dialog,
                                &mut move_page_dialog,
                                &workspace_state.recent,
                                &workspace_dir,
                                &config,
                                git_worker.as_ref(),
                                current_wrap_width,
                                &mut should_render,
                            );
                        let handled_by_quick_open = !handled_by_dialog
                            && !template_picker_open
                            && !handled_by_command_list
                            && !handled_by_table_editor
                            && dispatch_quick_open_key_event(
                                &normalized,
                                &mut executor,
                                &mut runtime_state,
                                &link_index,
                                &mut quick_open,
                                &workspace_dir,
                            );
                        let handled_by_page_search = !handled_by_dialog
                            && !template_picker_open
                            && !handled_by_command_list
                            && !handled_by_table_editor
                            && !handled_by_quick_open
                            && dispatch_page_search_key_event(
                                &normalized,
                                &mut keymap,
                                &mut executor,
                                &mut runtime_state,
                            );

                        if handled_by_dialog
                            || handled_by_command_list
                            || handled_by_table_editor
                            || handled_by_quick_open
                            || handled_by_page_search
                        {
                            // Event consumed by higher-priority UI state
                        } else {
                            let handled_autocomplete = !template_picker_open
                                && dispatch_page_link_autocomplete_key_event(
                                    &normalized,
                                    &mut executor,
                                    &mut runtime_state,
                                    &link_index,
                                    &mut autocomplete_ui,
                                    &mut should_render,
                                );
                            if !handled_autocomplete {
                                match dispatch_command_key_event(
                                    &normalized,
                                    &mut keymap,
                                    &mut executor,
                                    &mut runtime_state,
                                    &mut quick_open,
                                    &mut command_list,
                                    &mut workspace_switcher,
                                    &mut rename_page_dialog,
                                    &mut delete_page_dialog,
                                    &mut move_page_dialog,
                                    &workspace_state.recent,
                                    &workspace_dir,
                                    &config,
                                    git_worker.as_ref(),
                                    current_wrap_width,
                                    &mut should_render,
                                ) {
                                    CommandDispatchOutcome::Handled => {}
                                    CommandDispatchOutcome::Quit => {
                                        should_quit = true;
                                    }
                                }
                            }
                        }
                    }
                }
                RootInputEvent::Paste(payload) => {
                    if task_dialog_event == TaskDialogRootEventOwnership::Consumed {
                        should_render = true;
                    } else {
                        match dispatch_terminal_paste(
                            payload,
                            &mut keymap,
                            &mut executor,
                            &mut runtime_state,
                            &mut quick_open,
                            &mut command_list,
                            &mut workspace_switcher,
                            &mut rename_page_dialog,
                            &mut delete_page_dialog,
                            &mut move_page_dialog,
                            &workspace_state.recent,
                            &workspace_dir,
                            &config,
                            git_worker.as_ref(),
                            current_wrap_width,
                            &mut should_render,
                        ) {
                            CommandDispatchOutcome::Handled => {}
                            CommandDispatchOutcome::Quit => should_quit = true,
                        }
                    }
                }
                RootInputEvent::Mouse(mouse_event) => {
                    if task_dialog_event != TaskDialogRootEventOwnership::Consumed
                        && root_mouse_input_allowed(&runtime_state)
                    {
                        // MOUSE-5: Handle mouse events (click-to-position, scroll wheel)
                        use crossterm::event::{MouseButton, MouseEventKind};

                        match mouse_event.kind {
                            // SCROLL-1: Wheel routing is based on the rendered viewport role.
                            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                                let delta = if matches!(mouse_event.kind, MouseEventKind::ScrollUp)
                                {
                                    -3
                                } else {
                                    3
                                };
                                if dispatch_mouse_wheel(
                                    &mut executor,
                                    &mut runtime_state,
                                    mouse_event.column,
                                    mouse_event.row,
                                    delta,
                                ) {
                                    should_render = true;
                                    pending_terminal_event = discard_queued_mouse_scroll_events()?;
                                }
                            }

                            // Handle left click (down event)
                            MouseEventKind::Down(MouseButton::Left)
                                if dispatch_primary_click(
                                    &mut executor,
                                    &mut runtime_state,
                                    &config,
                                    mouse_event.column,
                                    mouse_event.row,
                                ) =>
                            {
                                should_render = true;
                            }

                            // Ignore other mouse events (right click, middle click, drag, etc.)
                            _ => {}
                        }

                        // Mouse-wheel lazy loading uses runtime_state.viewport position (not cursor position),
                        // because wheel scrolling does not move the cursor.
                        extend_active_stream_after_mouse_wheel(&mut executor, &mut runtime_state);
                    }
                }
            }
        }

        if should_quit {
            break;
        }

        // --- [SEAM-WORKSPACE] workspace switch pipeline ---
        process_pending_workspace_switch(
            &mut pending_workspace_switch,
            &config,
            &mut workspace_state,
            &workspace_state_path,
            &mut workspace_dir,
            &mut git_worker,
            current_wrap_width,
            &mut link_index,
            &mut executor,
            &mut runtime_state,
            WorkspaceUiState {
                quick_open: &mut quick_open,
                command_list: &mut command_list,
                workspace_switcher: &mut workspace_switcher,
                rename_page_dialog: &mut rename_page_dialog,
                delete_page_dialog: &mut delete_page_dialog,
                move_page_dialog: &mut move_page_dialog,
                autocomplete_ui: &mut autocomplete_ui,
            },
        );

        // Check if Git running state has changed (requires re-render)
        if let Some(ref worker) = git_worker {
            let current_running = worker.is_running();
            if current_running != runtime_state.last_git_running {
                runtime_state.last_git_running = current_running;
                should_render = true;
            }
        }
        // --- [SEAM-RENDER-ROOT] render cycle root ---
        // 3. Render after event handling (only if should_render is true)
        if should_render {
            let table_editor = runtime_state.table_editor.clone();
            process_render_cycle(
                &mut terminal,
                RenderCycleContext {
                    config: &config,
                    workspace_dir: &workspace_dir,
                    current_wrap_width,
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
                    table_editor,
                    workspace_switcher: &workspace_switcher,
                    rename_page_dialog: &rename_page_dialog,
                    delete_page_dialog: &delete_page_dialog,
                    move_page_dialog: &move_page_dialog,
                    autocomplete_ui: &autocomplete_ui,
                    git_worker: git_worker.as_ref(),
                },
            )?;

            // Clear the scroll debounce timestamp once the debounce
            // window has expired and images were rendered. This prevents
            // the expired debounce from forcing renders indefinitely.
            if scroll_debounce_expired {
                runtime_state.last_scroll_at = None;
            }

            // Mark that at least one frame has been rendered
            initial_render_done = true;
            if let Some((timings, timing_workspace_dir)) = startup_timing_record.take() {
                timings.write_after_first_frame(&timing_workspace_dir, Instant::now());
            }
        }
    }

    // === [SEAM-SHUTDOWN] save-on-exit + watcher stop ===
    if let Some(mut table_editor) = runtime_state.table_editor.take() {
        table_editor.cancel();
    }

    if let Some(writer) = key_debug_writer.take() {
        writer.shutdown();
    }

    Ok(process_shutdown(
        &config,
        &workspace_dir,
        &mut executor,
        &mut runtime_state,
    ))
}

fn pane_under_pointer(
    executor: &crate::core::commands::CommandExecutor,
    runtime_state: &crate::app::runtime::state::AppRuntimeState,
    column: u16,
    row: u16,
) -> Option<PaneId> {
    let point = ratatui::layout::Position::new(column, row);
    if executor.pane_state.reference().is_none() || !runtime_state.reference_pane_visible {
        // A narrow layout has one visible viewport. It represents the currently
        // active role, which may be the otherwise-hidden Reference pane.
        return runtime_state
            .last_viewport_area
            .contains(point)
            .then_some(executor.pane_state.active_pane());
    }
    if runtime_state
        .primary_pane_render
        .last_viewport_area
        .contains(point)
    {
        Some(PaneId::Primary)
    } else if runtime_state
        .reference_pane_render
        .last_viewport_area
        .contains(point)
    {
        Some(PaneId::Reference)
    } else {
        None
    }
}

#[cfg(test)]
mod block_reference_click_tests;
#[cfg(test)]
mod code_block_click_tests;

#[cfg(test)]
mod tests {
    use super::{
        activate_pointer_pane_on_primary_click, dispatch_mouse_wheel, dispatch_primary_click,
        execute_mouse_command, execute_mouse_command_with_context, root_mouse_input_allowed,
        wrapped_block_for_click,
    };
    use crate::app::entry_helpers::effective_wrap_width;
    use crate::app::runtime::state::AppRuntimeState;
    use crate::core::commands::{Command, CommandExecutor, EditorMode};
    use crate::core::config::AppConfig;
    use crate::core::document::PageKey;
    use crate::core::index::LinkIndex;
    use crate::core::view_mode::SinglePageCursorContext;
    use crate::core::view_mode::{DateRange, StreamBlock, ViewMode};
    use crate::core::view_state::{PaneId, ViewTarget};
    use crate::render::wrap::RenderMode;
    use crate::ui::renderer::ViewportRenderer;
    use chrono::{Duration, Utc};
    use ratatui::layout::Rect;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    #[test]
    fn root_mouse_route_is_disabled_while_code_copy_chooser_is_open() {
        let config = AppConfig::default();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let block_id = executor.active_block_id().unwrap();
        let source = "`first` and `second`";
        executor.document.get_block_mut(&block_id).unwrap().text =
            crate::core::text::TextBuffer::from_str(source);
        executor.set_editor_mode(EditorMode::Edit {
            cursor: crate::core::cursor::Cursor::new(block_id, 5),
            char_selection: Some(crate::core::commands::types::CharSelection { anchor_offset: 0 }),
        });
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime.code_copy_chooser =
            crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, source);
        let document_before = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content();
        let mode_before = executor.editor_mode().clone();
        let undo_before = executor.undo_stack_len();

        assert!(!root_mouse_input_allowed(&runtime));
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            document_before
        );
        assert_eq!(executor.editor_mode(), mode_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
    }

    #[test]
    fn root_mouse_route_is_disabled_while_template_picker_is_open() {
        let config = AppConfig::default();
        let executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        assert!(root_mouse_input_allowed(&runtime));
        let mut runtime = runtime;
        runtime.template_picker = Some(crate::ui::template_picker::TemplatePickerState::new(
            &executor.document,
        ));
        assert!(!root_mouse_input_allowed(&runtime));
    }

    #[test]
    fn active_wheel_extends_once_with_anchor_and_suppression() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let end = Utc::now().date_naive() - Duration::days(5);
        let start = end - Duration::days(9);
        for days in 1..=14 {
            let name = crate::core::journal::format_journal_filename(start - Duration::days(days));
            executor
                .document
                .ensure_page_with_root_block(&name)
                .unwrap();
        }
        executor.view_mode = ViewMode::JournalStream {
            anchor_date: end,
            loaded_range: DateRange::new(start, end),
        };
        let config = AppConfig::default();
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime.last_viewport_area = Rect::new(0, 0, 40, 4);
        let mode = executor.editor_mode();
        let index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &mode,
            &mut runtime.wrap_cache,
            &mut runtime.format_cache,
            &mut runtime.highlight_cache,
            &mut runtime.viewport,
            40,
            &config.visual,
            &index,
        );
        let blocks: Vec<_> = DateRange::new(start, end)
            .iter_newest_first()
            .map(StreamBlock::date_header)
            .collect();
        let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        assert!(!rows.is_empty());
        runtime.last_stream_rows = rows.into();
        runtime
            .viewport
            .set_scroll_offset(runtime.last_stream_rows.len().saturating_sub(4));
        let before_scroll = runtime.viewport.scroll_offset();
        assert!(dispatch_mouse_wheel(&mut executor, &mut runtime, 3, 2, 3));
        assert!(
            matches!(&executor.view_mode, ViewMode::JournalStream { loaded_range, .. } if loaded_range.start == start - Duration::days(7) && loaded_range.end == end),
            "view={:?} rows={} offset={}",
            executor.view_mode,
            runtime.last_stream_rows.len(),
            before_scroll
        );
        assert!(runtime.pending_stream_scroll_anchor.is_some());
        assert!(runtime.wheel_scroll_suppressed_target.is_some());
        assert_eq!(runtime.viewport.scroll_offset(), before_scroll);
        assert!(runtime.scroll_boundary_hint.is_none());
        let first_start = match &executor.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range.start,
            _ => unreachable!(),
        };
        assert!(first_start < start);
        assert!(dispatch_mouse_wheel(&mut executor, &mut runtime, 3, 2, 3));
        // A second event extends the next seven available journal entries.
        assert!(
            matches!(&executor.view_mode, ViewMode::JournalStream { loaded_range, .. } if loaded_range.start == first_start - Duration::days(7))
        );
    }

    #[test]
    fn inactive_stream_wheel_projects_extension_without_stealing_focus() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let end = Utc::now().date_naive() - Duration::days(5);
        let start = end - Duration::days(9);
        let older = crate::core::journal::format_journal_filename(start - Duration::days(1));
        let (_, older_block, _) = executor
            .document
            .ensure_page_with_root_block(&older)
            .unwrap();
        executor
            .document
            .get_block_mut(&older_block)
            .unwrap()
            .insert_text(0, "older reference-pane content");
        let current_journal = crate::core::journal::format_journal_filename(end);
        let (_, current_journal_block, _) = executor
            .document
            .ensure_page_with_root_block(&current_journal)
            .unwrap();
        executor
            .document
            .get_block_mut(&current_journal_block)
            .unwrap()
            .insert_text(0, "reference stream content");
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::JournalStream
                })
                .success
        );
        let primary_block = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&primary_block)
            .unwrap()
            .insert_text(0, "quartz active-pane text");
        assert!(executor.execute(Command::EnterSelectionMode).success);
        let mut reference = executor.pane_state.reference().unwrap().clone();
        reference.state.journal_stream_state =
            Some(crate::core::view_state::JournalStreamViewState {
                anchor_date: end,
                loaded_range: DateRange::new(start, end),
                stream_cursor_context: crate::core::view_mode::StreamCursorContext::MainContent,
            });
        executor
            .pane_state
            .set_pane(PaneId::Reference, reference.clone());
        let config = AppConfig::default();
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime.reference_pane_visible = true;
        runtime.last_viewport_area = Rect::new(0, 0, 40, 4);
        runtime.reference_pane_render.last_viewport_area = Rect::new(40, 0, 40, 4);
        let active_mode = executor.editor_mode();
        let active_index = LinkIndex::new();
        let mut active_renderer = ViewportRenderer::new(
            &executor.document,
            &active_mode,
            &mut runtime.wrap_cache,
            &mut runtime.format_cache,
            &mut runtime.highlight_cache,
            &mut runtime.viewport,
            40,
            &config.visual,
            &active_index,
        );
        let (active_rows, _, error) = active_renderer.build_page_visual_rows(None);
        assert!(!error);
        assert!(!active_rows.is_empty());
        runtime.last_page_rows = active_rows.into();
        runtime.viewport.set_scroll_offset(6);
        runtime.viewport.set_focus(primary_block);
        runtime
            .viewport
            .cache_neighborhood(&PageKey::from_name("default"), vec![primary_block]);
        assert!(runtime.viewport.has_cached_neighborhood());
        assert!(runtime.page_search.open(&mut executor));
        assert!(runtime.page_search.insert_char('p', &mut executor));
        assert_eq!(runtime.page_search.match_count(), 1);
        assert_ne!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            "[]"
        );
        let mode = reference.state.editor_mode.clone();
        let index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &mode,
            &mut runtime.wrap_cache,
            &mut runtime.format_cache,
            &mut runtime.highlight_cache,
            &mut runtime.reference_pane_render.viewport,
            40,
            &config.visual,
            &index,
        );
        let blocks: Vec<_> = DateRange::new(start, end)
            .iter_newest_first()
            .map(StreamBlock::date_header)
            .collect();
        let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        assert!(!rows.is_empty());
        runtime.reference_pane_render.last_stream_rows = rows.into();
        let scroll = runtime
            .reference_pane_render
            .last_stream_rows
            .len()
            .saturating_sub(4);
        reference.state.scroll_top = scroll;
        executor.pane_state.set_pane(PaneId::Reference, reference);
        runtime
            .reference_pane_render
            .viewport
            .set_scroll_offset(scroll);
        runtime
            .reference_pane_render
            .viewport
            .set_focus(current_journal_block);
        runtime.reference_pane_render.viewport.cache_neighborhood(
            &PageKey::from_name(&current_journal),
            vec![current_journal_block],
        );
        assert!(executor.execute(Command::FocusOtherPane).success);
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .open(&mut executor)
        );
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .insert_char('r', &mut executor)
        );
        let reference_query_before = runtime
            .reference_pane_render
            .page_search
            .query()
            .to_string();
        let reference_matches_before = runtime.reference_pane_render.page_search.match_count();
        assert_ne!(reference_query_before, "p");
        assert!(reference_matches_before > 0);
        assert!(executor.execute(Command::FocusOtherPane).success);
        let reference_cache_before = runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood();
        assert!(reference_cache_before);
        // This harness builds last_stream_rows directly, not through the
        // prepared-row collector; no prepared-row cache key is applicable.
        assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
        let active_target_before = executor.pane_state.primary().target.clone();
        let active_mode_before = executor.view_mode.clone();
        let active_editor_mode_before = executor.editor_mode().clone();
        let active_history_before =
            format!("{:?}", executor.pane_state.primary().navigation_history);
        let active_scroll_before = runtime.viewport.scroll_offset();
        let active_query_before = runtime.page_search.query().to_string();
        let active_matches_before = runtime.page_search.match_count();
        let active_rows_before = format!("{:?}", runtime.last_page_rows);
        let active_search_state_before = runtime.page_search.is_open();
        let active_neighborhood_before = runtime.viewport.has_cached_neighborhood();
        let active_mode = executor.editor_mode().clone();
        let active_target = executor.pane_state.primary().target.clone();
        let active_scroll = runtime.viewport.scroll_offset();
        assert!(dispatch_mouse_wheel(&mut executor, &mut runtime, 43, 2, 3));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(executor.editor_mode(), active_mode);
        assert_eq!(executor.pane_state.primary().target, active_target);
        assert_eq!(runtime.viewport.scroll_offset(), active_scroll);
        assert!(
            matches!(&executor.pane_state.reference().unwrap().state.journal_stream_state, Some(state) if state.loaded_range.start < start && state.loaded_range.end == end)
        );
        assert_eq!(
            runtime.reference_pane_render.viewport.scroll_offset(),
            scroll.saturating_add(3)
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.query(),
            reference_query_before
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.match_count(),
            reference_matches_before
        );
        assert_eq!(
            runtime
                .reference_pane_render
                .viewport
                .has_cached_neighborhood(),
            reference_cache_before
        );
        assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
        assert_eq!(executor.view_mode, active_mode_before);
        assert_eq!(executor.pane_state.primary().target, active_target_before);
        assert_eq!(executor.editor_mode(), active_editor_mode_before);
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            active_history_before
        );
        assert_eq!(runtime.viewport.scroll_offset(), active_scroll_before);
        assert_eq!(runtime.page_search.query(), active_query_before);
        assert_eq!(runtime.page_search.match_count(), active_matches_before);
        assert_eq!(runtime.page_search.is_open(), active_search_state_before);
        assert_eq!(format!("{:?}", runtime.last_page_rows), active_rows_before);
        assert_eq!(
            runtime.viewport.has_cached_neighborhood(),
            active_neighborhood_before
        );
        assert_eq!(
            executor.pane_state.reference().unwrap().state.scroll_top,
            scroll.saturating_add(3)
        );

        let exhausted_range = executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range
            .clone();
        let document_pages_after_extension = executor.document.pages().count();
        let reference_history_after_extension = executor
            .pane_state
            .reference()
            .unwrap()
            .navigation_history
            .clone();
        let reference_scroll_after_extension =
            runtime.reference_pane_render.viewport.scroll_offset();
        // The sole older journal was loaded by the first wheel. A further
        // boundary wheel is a no-op for the stream range and history.
        assert!(dispatch_mouse_wheel(&mut executor, &mut runtime, 43, 2, 1));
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
            exhausted_range
        );
        assert_eq!(
            executor.document.pages().count(),
            document_pages_after_extension
        );
        assert_eq!(
            executor.pane_state.reference().unwrap().navigation_history,
            reference_history_after_extension
        );
        assert!(
            runtime.reference_pane_render.viewport.scroll_offset()
                >= reference_scroll_after_extension
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.query(),
            reference_query_before
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.match_count(),
            reference_matches_before
        );
        assert_eq!(
            runtime
                .reference_pane_render
                .viewport
                .has_cached_neighborhood(),
            reference_cache_before
        );
        assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(executor.pane_state.primary().target, active_target_before);
        assert_eq!(runtime.viewport.scroll_offset(), active_scroll_before);
        assert_eq!(runtime.page_search.query(), active_query_before);
        assert_eq!(runtime.page_search.match_count(), active_matches_before);
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            active_history_before
        );
    }

    #[test]
    fn visible_pane_click_only_activates_then_positions_in_each_role() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let reference_block = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&reference_block)
            .unwrap()
            .insert_text(0, "reference target");
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Primary".into()
                })
                .success
        );
        let block = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "click target");
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(PageKey::from_name("default")),
                })
                .success
        );
        assert!(executor.execute(Command::EnterSelectionMode).success);
        let config = AppConfig::default();
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime.reference_pane_visible = true;
        runtime.last_viewport_area = Rect::new(0, 0, 40, 12);
        runtime.primary_pane_render.last_viewport_area = runtime.last_viewport_area;
        runtime.reference_pane_render.last_viewport_area = Rect::new(40, 0, 40, 12);
        let width = effective_wrap_width(40, &config.editor);
        let index = LinkIndex::new();
        let primary_mode = executor.editor_mode();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &primary_mode,
            &mut runtime.wrap_cache,
            &mut runtime.format_cache,
            &mut runtime.highlight_cache,
            &mut runtime.viewport,
            width,
            &config.visual,
            &index,
        );
        let (rows, _, error) = renderer.build_page_visual_rows(None);
        assert!(!error);
        runtime.last_page_rows = rows.into();
        let reference_mode = executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .editor_mode
            .clone();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &reference_mode,
            &mut runtime.wrap_cache,
            &mut runtime.format_cache,
            &mut runtime.highlight_cache,
            &mut runtime.reference_pane_render.viewport,
            width,
            &config.visual,
            &index,
        );
        let (rows, _, error) =
            renderer.build_page_visual_rows(Some(&PageKey::from_name("default")));
        assert!(!error);
        assert!(!rows.is_empty());
        runtime.reference_pane_render.last_page_rows = rows.into();
        let text_before = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        let primary_history = format!("{:?}", executor.pane_state.primary().navigation_history);
        let reference_history = format!(
            "{:?}",
            executor.pane_state.reference().unwrap().navigation_history
        );
        let primary_mode_before = executor.pane_state.primary().state.editor_mode.clone();
        assert_eq!(executor.editor_mode(), primary_mode_before);
        assert!(dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            43,
            3
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(runtime.last_viewport_area.x, 40);
        assert_eq!(executor.editor_mode(), reference_mode);
        // Inactive panes deliberately shed active input selection in PaneState.
        assert!(matches!(
            executor.pane_state.primary().state.editor_mode,
            EditorMode::Select {
                selected_block: None,
                ..
            }
        ));
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            text_before
        );
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            primary_history
        );
        assert_eq!(
            format!(
                "{:?}",
                executor.pane_state.reference().unwrap().navigation_history
            ),
            reference_history
        );
        let revision = executor
            .document
            .get_block(&reference_block)
            .unwrap()
            .revision;
        let parsed = crate::core::format::ParsedBlock::new(reference_block, revision, None, vec![]);
        let mapping =
            crate::core::format::build_display_mapping("reference target", &parsed, None, false);
        runtime.wrap_cache.insert(
            crate::render::wrap::WrappedBlock::from_text(
                reference_block,
                revision,
                width,
                RenderMode::NonFocusedDisplay,
                "reference target",
                Some(mapping),
            )
            .unwrap(),
        );
        assert_eq!(
            crate::ui::renderer::screen_to_page_visual_row_index(
                3,
                runtime.last_viewport_area,
                runtime.viewport.scroll_offset(),
                &runtime.last_page_rows
            ),
            Some(3)
        );
        assert!(
            wrapped_block_for_click(
                &runtime,
                &config.editor,
                reference_block,
                executor
                    .document
                    .get_block(&reference_block)
                    .unwrap()
                    .revision,
                RenderMode::NonFocusedDisplay
            )
            .is_some()
        );
        assert!(!dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            43,
            3
        ));
        assert!(
            matches!(executor.editor_mode(), EditorMode::Select { selected_block: Some(id), .. } if id == reference_block),
            "mode={:?} expected={:?} rows={:?}",
            executor.editor_mode(),
            reference_block,
            runtime.last_page_rows
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            text_before
        );
        assert!(dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            3,
            3
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(runtime.last_viewport_area.x, 0);
        assert!(matches!(
            executor.editor_mode(),
            EditorMode::Select {
                selected_block: None,
                ..
            }
        ));
        let revision = executor.document.get_block(&block).unwrap().revision;
        let parsed = crate::core::format::ParsedBlock::new(block, revision, None, vec![]);
        let mapping =
            crate::core::format::build_display_mapping("click target", &parsed, None, false);
        runtime.wrap_cache.insert(
            crate::render::wrap::WrappedBlock::from_text(
                block,
                revision,
                width,
                RenderMode::NonFocusedDisplay,
                "click target",
                Some(mapping),
            )
            .unwrap(),
        );
        assert!(!dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            3,
            3
        ));
        assert!(
            matches!(executor.editor_mode(), EditorMode::Select { selected_block: Some(id), .. } if id == block)
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            text_before
        );
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            primary_history
        );
        assert_eq!(
            format!(
                "{:?}",
                executor.pane_state.reference().unwrap().navigation_history
            ),
            reference_history
        );
    }

    #[test]
    fn narrow_reference_active_pointer_events_stay_with_the_visible_reference() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Primary".to_string(),
                })
                .success
        );
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
                })
                .success
        );
        assert!(executor.execute(Command::FocusOtherPane).success);

        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime_state.last_viewport_area = Rect::new(0, 0, 40, 12);
        runtime_state.reference_pane_visible = false;
        let primary_target = executor.pane_state.primary().target.clone();
        let primary_scroll = executor.pane_state.primary().state.scroll_top;

        assert!(dispatch_mouse_wheel(
            &mut executor,
            &mut runtime_state,
            5,
            5,
            3,
        ));
        assert_eq!(runtime_state.scroll_delta, Some(3));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(executor.pane_state.primary().target, primary_target);
        assert_eq!(
            executor.pane_state.primary().state.scroll_top,
            primary_scroll
        );

        assert!(!activate_pointer_pane_on_primary_click(
            &mut executor,
            &mut runtime_state,
            5,
            5,
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(executor.pane_state.primary().target, primary_target);
        assert_eq!(
            executor.pane_state.primary().state.scroll_top,
            primary_scroll
        );
    }

    #[test]
    fn mouse_commands_persist_active_wheel_scroll_before_inactive_scroll_and_activation() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Primary".to_string(),
                })
                .success
        );
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
                })
                .success
        );
        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );

        // Simulate an active-pane wheel render before the next mouse event.
        runtime_state.viewport.set_scroll_offset(27);
        assert!(
            execute_mouse_command(
                &mut executor,
                &mut runtime_state,
                Command::ScrollReferencePaneDown,
            )
            .success
        );
        assert_eq!(executor.pane_state.primary().state.scroll_top, 27);

        // Both inactive-wheel routing and an inactive activation click execute
        // directly from the mouse path; neither may restore the stale offset.
        assert!(
            execute_mouse_command(&mut executor, &mut runtime_state, Command::FocusOtherPane)
                .success
        );
        let back =
            execute_mouse_command(&mut executor, &mut runtime_state, Command::FocusOtherPane);
        assert_eq!(back.restored_scroll_top, Some(27));
    }

    #[test]
    fn visible_inactive_wheel_preserves_active_pane_and_focus_round_trip() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let (_, reference_block, _) = executor
            .document
            .ensure_page_with_root_block("Reference")
            .unwrap();
        executor
            .document
            .get_block_mut(&reference_block)
            .unwrap()
            .insert_text(0, "raven");
        let (_, primary_block, _) = executor
            .document
            .ensure_page_with_root_block("Primary")
            .unwrap();
        executor
            .document
            .get_block_mut(&primary_block)
            .unwrap()
            .insert_text(0, "pear");
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Primary".into()
                })
                .success
        );
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
                })
                .success
        );
        let config = AppConfig::default();
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime.reference_pane_visible = true;
        runtime.last_viewport_area = Rect::new(0, 0, 40, 12);
        runtime.reference_pane_render.last_viewport_area = Rect::new(40, 0, 40, 12);
        assert!(executor.execute(Command::FocusOtherPane).success);
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .open(&mut executor)
        );
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .insert_char('r', &mut executor)
        );
        assert_eq!(runtime.reference_pane_render.page_search.match_count(), 1);
        assert_eq!(
            runtime
                .reference_pane_render
                .page_search
                .active_match_display_index(),
            Some(1)
        );
        assert!(executor.execute(Command::FocusOtherPane).success);
        assert!(runtime.page_search.open(&mut executor));
        assert!(runtime.page_search.insert_char('p', &mut executor));
        assert_eq!(runtime.page_search.match_count(), 1);
        assert_eq!(runtime.page_search.active_match_display_index(), Some(1));
        runtime.viewport.set_scroll_offset(7);
        let active_mode = executor.editor_mode().clone();
        let target = executor.pane_state.primary().target.clone();
        let reference_target = executor.pane_state.reference().unwrap().target.clone();
        let primary_history = format!("{:?}", executor.pane_state.primary().navigation_history);
        let reference_history = format!(
            "{:?}",
            executor.pane_state.reference().unwrap().navigation_history
        );
        assert_ne!(target, reference_target);
        let active_search = runtime.page_search.query().to_string();
        let inactive_search = runtime
            .reference_pane_render
            .page_search
            .query()
            .to_string();
        assert_ne!(active_search, inactive_search);
        assert!(dispatch_mouse_wheel(&mut executor, &mut runtime, 43, 3, 3));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(executor.pane_state.primary().target, target);
        assert_eq!(
            executor.pane_state.reference().unwrap().target,
            reference_target
        );
        assert_eq!(executor.editor_mode(), active_mode);
        assert_eq!(runtime.viewport.scroll_offset(), 7);
        assert_eq!(executor.pane_state.primary().state.scroll_top, 7);
        assert_eq!(runtime.page_search.query(), active_search);
        assert_eq!(
            runtime.reference_pane_render.page_search.query(),
            inactive_search
        );
        assert_eq!(executor.pane_state.reference().unwrap().state.scroll_top, 3);
        assert_eq!(runtime.reference_pane_render.viewport.scroll_offset(), 3);
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            primary_history
        );
        assert_eq!(
            format!(
                "{:?}",
                executor.pane_state.reference().unwrap().navigation_history
            ),
            reference_history
        );
        assert!(dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            43,
            3
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(runtime.viewport.scroll_offset(), 3);
        assert_eq!(runtime.page_search.query(), inactive_search);
        assert!(dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            3,
            3
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(runtime.viewport.scroll_offset(), 7);
        assert_eq!(runtime.page_search.query(), active_search);
        assert_eq!(
            format!("{:?}", executor.pane_state.primary().navigation_history),
            primary_history
        );
        assert_eq!(
            format!(
                "{:?}",
                executor.pane_state.reference().unwrap().navigation_history
            ),
            reference_history
        );
        // A narrow terminal renders only the active role across the whole slot.
        runtime.reference_pane_visible = false;
        runtime.last_viewport_area = Rect::new(0, 0, 80, 12);
        let mode = executor.editor_mode().clone();
        assert!(!dispatch_primary_click(
            &mut executor,
            &mut runtime,
            &config,
            43,
            3
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
        assert_eq!(executor.editor_mode(), mode);
        assert_eq!(runtime.viewport.scroll_offset(), 7);
        assert_eq!(runtime.reference_pane_render.viewport.scroll_offset(), 3);
    }

    #[test]
    fn mouse_dispatch_installs_single_page_occurrence_context_before_click() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let page = PageKey::from_name("default");
        let block = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "See [[default]]");
        executor.rebuild_link_index();
        executor.view_mode = ViewMode::single_page(page);
        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );

        let result = execute_mouse_command_with_context(
            &mut executor,
            &mut runtime_state,
            Command::ClickToPosition {
                block_id: block,
                char_offset: 0,
            },
            None,
            Some(SinglePageCursorContext::Backlinks),
        );

        assert!(result.success);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
        assert_eq!(executor.cursor_block_id(), block);
    }

    #[test]
    fn rendered_active_pane_wrap_width_maps_runtime_click() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let block_id = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&block_id)
            .unwrap()
            .insert_text(0, "click target");

        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime_state.last_viewport_area = Rect::new(40, 0, 40, 12);
        let rendered_wrap_width =
            effective_wrap_width(runtime_state.last_viewport_area.width, &config.editor);
        let editor_mode = executor.editor_mode();
        let render_link_index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &editor_mode,
            &mut runtime_state.wrap_cache,
            &mut runtime_state.format_cache,
            &mut runtime_state.highlight_cache,
            &mut runtime_state.viewport,
            rendered_wrap_width,
            &config.visual,
            &render_link_index,
        );
        let (rows, _, had_error) = renderer.build_page_visual_rows(None);
        assert!(!had_error);
        assert!(!rows.is_empty());
        drop(renderer);

        let revision = executor.document.get_block(&block_id).unwrap().revision;
        assert!(
            runtime_state
                .wrap_cache
                .get(
                    block_id,
                    runtime_state.last_viewport_area.width as usize,
                    revision,
                    RenderMode::FocusedRaw,
                )
                .is_none()
        );
        let byte_offset = wrapped_block_for_click(
            &runtime_state,
            &config.editor,
            block_id,
            revision,
            RenderMode::FocusedRaw,
        )
        .expect("runtime click lookup should reuse the renderer's effective-width cache entry")
        .visual_pos_to_byte_offset(0, 5)
        .expect("rendered visual position should map to a byte offset");

        assert!(
            execute_mouse_command(
                &mut executor,
                &mut runtime_state,
                Command::ClickToPosition {
                    block_id,
                    char_offset: byte_offset,
                },
            )
            .success
        );
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 5);
    }

    #[test]
    fn mouse_click_to_collapsed_child_refreshes_both_panes_without_moving_scrolls() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let parent = executor.cursor_block_id();
        executor
            .document
            .get_block_mut(&parent)
            .unwrap()
            .insert_text(0, "needle");
        let child = executor.document.create_block();
        assert!(executor.document.set_parent(&child, Some(parent)));
        executor.document.get_block_mut(&parent).unwrap().collapsed = true;
        assert!(
            executor
                .execute(Command::OpenCurrentTargetInReferencePane)
                .success
        );
        for (pane_id, scroll_top) in [(PaneId::Primary, 17), (PaneId::Reference, 29)] {
            let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
            pane.state.scroll_top = scroll_top;
            assert!(executor.pane_state.set_pane(pane_id, pane));
        }

        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime_state.viewport.set_scroll_offset(17);
        runtime_state.viewport.set_focus(parent);
        runtime_state
            .viewport
            .cache_neighborhood(&PageKey::from_name("default"), vec![parent, child]);
        runtime_state
            .reference_pane_render
            .viewport
            .set_focus(parent);
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(&PageKey::from_name("default"), vec![parent, child]);
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert!(runtime_state.page_search.open(&mut executor));
        assert!(runtime_state.page_search.insert_char('n', &mut executor));
        assert!(
            runtime_state
                .reference_pane_render
                .page_search
                .open(&mut executor)
        );
        assert!(
            runtime_state
                .reference_pane_render
                .page_search
                .insert_char('n', &mut executor)
        );
        runtime_state
            .reference_pane_render
            .viewport
            .cache_neighborhood(&PageKey::from_name("default"), vec![parent, child]);
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );

        let missing = crate::core::document::BlockId::new();
        let failed = execute_mouse_command(
            &mut executor,
            &mut runtime_state,
            Command::ClickToPosition {
                block_id: missing,
                char_offset: 0,
            },
        );
        assert!(!failed.success);
        assert!(executor.document.get_block(&parent).unwrap().collapsed);
        assert!(runtime_state.viewport.has_cached_neighborhood());
        assert!(
            runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
        assert_eq!(
            executor.pane_state.reference().unwrap().state.scroll_top,
            29
        );

        runtime_state.reference_pane_visible = true;
        runtime_state.last_viewport_area = Rect::new(0, 0, 40, 12);
        runtime_state.reference_pane_render.last_viewport_area = Rect::new(40, 0, 40, 12);
        assert!(dispatch_mouse_wheel(
            &mut executor,
            &mut runtime_state,
            43,
            3,
            3
        ));
        assert!(executor.document.get_block(&parent).unwrap().collapsed);
        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
        assert_eq!(
            executor.pane_state.reference().unwrap().state.scroll_top,
            32
        );

        assert!(
            execute_mouse_command(
                &mut executor,
                &mut runtime_state,
                Command::ClickToPosition {
                    block_id: child,
                    char_offset: 0
                },
            )
            .success
        );

        assert!(!executor.document.get_block(&parent).unwrap().collapsed);
        assert!(!runtime_state.viewport.has_cached_neighborhood());
        assert!(
            !runtime_state
                .reference_pane_render
                .viewport
                .has_cached_neighborhood()
        );
        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert_eq!(
            runtime_state
                .reference_pane_render
                .page_search
                .match_count(),
            1
        );
        assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
        assert_eq!(
            executor.pane_state.reference().unwrap().state.scroll_top,
            32
        );
    }

    /// A numbered query block too: its numbering line is hidden.
    #[test]
    fn a_click_on_a_query_result_reaches_the_query_block() {
        let query = "{{query\nFROM pages\nVIEW LIST\n}}";
        for text in [query.to_string(), format!("{query}\nlist:: numbered")] {
            let mut document = crate::core::document::Document::new();
            let page = PageKey::from_name("Page");
            document.get_or_create_page("Page".to_string());
            let first = document.create_block_with_text("text");
            let result = document.create_block_with_text(&text);
            document.add_root_block_to_page(&page, first);
            document.add_root_block_to_page(&page, result);
            let mut executor = CommandExecutor::with_document_and_cursor(
                document,
                crate::core::cursor::Cursor::new(first, 0),
                Rc::new(RefCell::new(LinkIndex::new())),
                1000,
            );
            let config = AppConfig::default();
            let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
                &config,
                config.visual.clone(),
                Path::new("/tmp"),
                &executor,
                false,
            );
            runtime_state.workspace_ready = true;
            let link_index = Rc::new(RefCell::new(LinkIndex::new()));

            for select in [true, false] {
                if select {
                    assert!(executor.execute(Command::EnterSelectionMode).success);
                } else {
                    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
                        cursor: crate::core::cursor::Cursor::new(first, 0),
                        char_selection: None,
                    });
                }
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
                terminal
                    .draw(|frame| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame,
                            Rect::new(0, 0, 100, 20),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &config,
                                workspace_dir: Path::new("/tmp"),
                                current_wrap_width: 100,
                                allow_prepared_rows_reuse: false,
                                source_reveal_block: None,
                                inline_image_machine:
                                    &crate::ui::inline_images::InlineImageRenderMachine::Disabled,
                                link_index: &link_index,
                                executor: &mut executor,
                                runtime_state: &mut runtime_state,
                            },
                        );
                    })
                    .unwrap();
                let row = runtime_state
                    .last_page_rows
                    .iter()
                    .position(|row| {
                        matches!(row, crate::ui::renderer::PageVisualRow::Content(content)
                            if content.block_id == result)
                    })
                    .expect("row of the query result");

                dispatch_primary_click(&mut executor, &mut runtime_state, &config, 6, row as u16);

                if select {
                    assert_eq!(executor.selected_block(), Some(result), "{text}");
                } else {
                    let mode = executor.editor_mode();
                    let cursor = mode.cursor().unwrap();
                    assert_eq!((cursor.block_id, cursor.byte_offset), (result, 0));
                }
            }
        }
    }

    /// Spec 180 §3.5, TC-28: a click on a cockpit child row selects the task
    /// whose subtree contains it, never the child, and expands nothing.
    #[test]
    fn cockpit_click_on_a_child_row_selects_its_task_without_expanding() {
        let mut document = crate::core::document::Document::new();
        let page = PageKey::from_name("tasks");
        document.get_or_create_page("tasks".to_string());
        let first = document.create_block_with_text("TODO first task");
        let second = document.create_block_with_text("TODO second task");
        let folded = document.create_block_with_text("folded child");
        let hidden = document.create_block_with_text("hidden grandchild");
        document.add_root_block_to_page(&page, first);
        document.add_root_block_to_page(&page, second);
        document.set_parent(&folded, Some(second));
        document.set_parent(&hidden, Some(folded));
        document.get_block_mut(&folded).unwrap().collapsed = true;
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            crate::core::cursor::Cursor::new(first, 0),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        assert!(executor.execute(Command::OpenTasksOverview).success);
        assert_eq!(executor.selected_block(), Some(first));

        let config = AppConfig::default();
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime_state.workspace_ready = true;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        terminal
            .draw(|frame| {
                let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                    frame,
                    Rect::new(0, 0, 100, 20),
                    crate::app::runtime::render_cycle::TestViewportRenderContext {
                        config: &config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: 100,
                        allow_prepared_rows_reuse: false,
                        source_reveal_block: None,
                        inline_image_machine:
                            &crate::ui::inline_images::InlineImageRenderMachine::Disabled,
                        link_index: &link_index,
                        executor: &mut executor,
                        runtime_state: &mut runtime_state,
                    },
                );
            })
            .unwrap();

        let row_of = |runtime_state: &AppRuntimeState, block: crate::core::document::BlockId| {
            runtime_state
                .last_page_rows
                .iter()
                .position(|row| {
                    matches!(row, crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == block)
                })
                .map(|index| index as u16)
                .expect("row of block")
        };
        let child_row = row_of(&runtime_state, folded);
        assert!(runtime_state.last_page_rows.iter().any(|row| matches!(
            row,
            crate::ui::renderer::PageVisualRow::Content(content)
                if content.block_id == folded && content.is_cockpit_child_row()
        )));
        assert!(
            !runtime_state.last_page_rows.iter().any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.block_id == hidden
            )),
            "a collapsed descendant shows no descendants"
        );

        dispatch_primary_click(&mut executor, &mut runtime_state, &config, 20, child_row);
        assert_eq!(executor.selected_block(), Some(second));
        assert!(executor.document.get_block(&folded).unwrap().collapsed);
        assert!(!executor.document.get_block(&second).unwrap().collapsed);

        // A click on a task row selects that task; one on a header does nothing.
        let first_row = row_of(&runtime_state, first);
        dispatch_primary_click(&mut executor, &mut runtime_state, &config, 20, first_row);
        assert_eq!(executor.selected_block(), Some(first));
        dispatch_primary_click(&mut executor, &mut runtime_state, &config, 20, 0);
        assert_eq!(executor.selected_block(), Some(first));
    }
}
