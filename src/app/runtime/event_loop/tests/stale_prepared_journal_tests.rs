use super::wrapped_duration_tests::{assert_single_wrapped_value, compact_lines, painted_lines};
use super::*;

/// A redraw of a prepared inactive journal after a minute boundary, before any
/// quiet poll, must paint the current value instead of the previous minute's.
#[test]
fn narrow_prepared_inactive_journal_redraw_after_boundary_paints_current_duration() {
    use crate::core::commands::EditorMode;
    use crate::core::view_mode::{DateRange, StreamCursorContext};
    use crate::core::view_state::{
        JournalStreamViewState, PaneId, PaneViewState, ViewState, ViewTarget,
    };

    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = crate::core::commands::CommandExecutor::new(Rc::clone(&link_index), 1000);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 11).unwrap();
    let name = crate::core::journal::format_journal_filename(date);
    let (_, task, _) = executor
        .document
        .ensure_page_with_root_block(&name)
        .unwrap();
    executor.document.get_block_mut(&task).unwrap().text = crate::core::text::TextBuffer::from_str(
        "DOING inactive journal task\ntime:: 2026-11-11T09:59:00+00:00",
    );
    executor.set_clock_for_tests(
        running_duration_before,
        chrono::FixedOffset::east_opt(0).unwrap(),
    );
    executor.document.clear_all_dirty_flags();
    let select = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let active = PaneViewState::new(
        ViewTarget::TasksOverview,
        ViewState::new(select.clone(), 0, None),
    );
    let reference_state =
        ViewState::new(select, 0, None).with_journal_stream_state(Some(JournalStreamViewState {
            anchor_date: date,
            loaded_range: DateRange::new(date, date),
            stream_cursor_context: StreamCursorContext::MainContent,
        }));
    let reference = PaneViewState::new(ViewTarget::JournalStream, reference_state);
    executor.pane_state =
        crate::core::view_state::PaneState::with_reference(active, reference, PaneId::Primary);

    let mut config = crate::core::config::AppConfig::default();
    config.reload.enabled = false;
    let mut state = crate::app::runtime::state::AppRuntimeState::new(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
    );
    state.workspace_ready = true;
    state.reference_pane_visible = true;
    state.render_clock_override = Some(running_duration_before());
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(12, 30)).unwrap();
    let draw_config = config.clone();
    let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                executor: &mut crate::core::commands::CommandExecutor,
                state: &mut crate::app::runtime::state::AppRuntimeState| {
        terminal
            .draw(|frame| {
                let pane = executor.pane_state.reference().unwrap().clone();
                state.with_pane_render_state(PaneId::Reference, |state| {
                    executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame,
                            ratatui::layout::Rect::new(0, 0, 12, 30),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &draw_config,
                                workspace_dir: Path::new("/tmp"),
                                current_wrap_width: 12,
                                allow_prepared_rows_reuse: true,
                                source_reveal_block: None,
                                inline_image_machine: &InlineImageRenderMachine::Disabled,
                                link_index: &link_index,
                                executor,
                                runtime_state: state,
                            },
                        );
                    });
                });
            })
            .unwrap();
        painted_lines(terminal)
    };
    let set_clock = |executor: &mut crate::core::commands::CommandExecutor,
                     state: &mut crate::app::runtime::state::AppRuntimeState,
                     clock: fn() -> chrono::DateTime<chrono::Utc>| {
        executor.set_clock_for_tests(clock, chrono::FixedOffset::east_opt(0).unwrap());
        state.render_clock_override = Some(clock());
    };

    let source = executor.document.get_block(&task).unwrap().text.to_string();
    let revision = executor.document.get_block(&task).unwrap().revision;
    let generation = executor.document.workspace_generation();
    let undo = executor.undo_stack_len();

    let before_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(&before_lines, &["Duration:", "> 1m"], &["Check"]);
    assert!(state.reference_pane_render.prepared_rows_key.is_some());
    assert!(
        state
            .reference_pane_render
            .last_stream_rows
            .iter()
            .filter(|row| matches!(
                row,
                crate::ui::renderer::StreamVisualRow::Content(content)
                    if content.block_id == task
                        && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration
            ))
            .count()
            > 1,
        "inactive journal duration must wrap across physical rows"
    );

    // Unchanged values keep prepared reuse.
    let reuse_before = state.prepared_row_reuse_count;
    let unchanged_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_eq!(unchanged_lines, before_lines);
    assert!(
        state.prepared_row_reuse_count > reuse_before,
        "unchanged-clock draw did not reuse prepared rows"
    );

    // The minute boundary passes and a redraw happens before any quiet poll.
    set_clock(&mut executor, &mut state, running_duration_after);
    let reuse_before_stale = state.prepared_row_reuse_count;
    let stale_redraw_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(
        &stale_redraw_lines,
        &["Duration:", "> 2m"],
        &["Check", "1m"],
    );
    assert_eq!(
        state.prepared_row_reuse_count, reuse_before_stale,
        "stale prepared journal rows must be rebuilt, not reused"
    );
    assert!(
        compact_lines(&stale_redraw_lines).contains("time::2026-11-11"),
        "raw journal property disappeared: {stale_redraw_lines:?}"
    );

    // The following quiet poll finds the pane current, and the rebuilt rows
    // are reused again with the same physical lines.
    let mut pending = None;
    let gate = poll_event_gate_with_event_source(
        &mut config,
        Path::new("/tmp"),
        &mut executor,
        &mut state,
        &link_index,
        None,
        &mut pending,
        Duration::from_millis(100),
        true,
        &InlineImageRenderMachine::Disabled,
        |_| Ok(false),
        || unreachable!(),
    )
    .unwrap();
    assert!(!gate.duration_repaint_requested);
    let reuse_before_polled = state.prepared_row_reuse_count;
    let polled_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_eq!(polled_lines, stale_redraw_lines);
    assert!(state.prepared_row_reuse_count > reuse_before_polled);

    // A future start and its catch-up behave the same without a quiet poll.
    set_clock(&mut executor, &mut state, running_duration_before_start);
    let warning_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(&warning_lines, &["Check"], &["Duration:", ">", "2m"]);
    set_clock(&mut executor, &mut state, running_duration_at_start);
    let caught_up_lines = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(&caught_up_lines, &["Duration:", "> 1m"], &["Check"]);

    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        source
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().revision,
        revision
    );
    assert_eq!(executor.document.workspace_generation(), generation);
    assert_eq!(executor.undo_stack_len(), undo);
    assert!(executor.document.pages().all(|page| !page.dirty));
}
