use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use unicode_width::UnicodeWidthStr;

use crate::app::runtime::background_tick::process_background_tick;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::git::GitWorker;
use crate::core::index::LinkIndex;
use crate::ui::inline_images::InlineImageRenderMachine;

pub(crate) struct EventLoopGateResult {
    pub(crate) polled_event: Option<Event>,
    pub(crate) synthetic_escape: bool,
    pub(crate) file_events_processed: bool,
    pub(crate) git_status_updated: bool,
    pub(crate) should_continue_without_render: bool,
    pub(crate) duration_repaint_requested: bool,
    pub(crate) alert_repaint_requested: bool,
}

pub(crate) fn tasks_overview_day_rollover(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    let local_day = executor.tasks_overview_options().reference_date;
    let changed = std::mem::replace(&mut runtime_state.tasks_overview_reference_date, local_day)
        .is_some_and(|previous| Some(previous) != local_day);
    let inactive_pane = match executor.pane_state.active_pane() {
        crate::core::view_state::PaneId::Primary => crate::core::view_state::PaneId::Reference,
        crate::core::view_state::PaneId::Reference => crate::core::view_state::PaneId::Primary,
    };
    let cockpit_visible = executor.view_mode.is_tasks_overview()
        || executor.pane_state.pane(inactive_pane).is_some_and(|pane| {
            matches!(
                pane.target,
                crate::core::view_state::ViewTarget::TasksOverview
            )
        });
    let should_refresh = changed && cockpit_visible;
    if should_refresh {
        executor.invalidate_tasks_overview_projection_cache();
        runtime_state.tasks_overview_visual_rows_cache = None;
        runtime_state.tasks_overview_visual_rows_variants.clear();
        runtime_state.invalidate_all_prepared_rows();
    }
    should_refresh
}

fn refresh_duration_targets(
    executor: &CommandExecutor,
    targets: &mut [crate::app::runtime::state::RunningDurationTarget],
    next_due: &mut Option<chrono::DateTime<chrono::Utc>>,
    force: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> (bool, bool) {
    if !force && next_due.is_none_or(|deadline| now < deadline) {
        return (false, false);
    }
    let mut changed = false;
    let mut width_changed = false;
    for target in targets.iter_mut() {
        if !force && now < target.next_refresh {
            continue;
        }
        let Some(block) = executor.document.get_block(&target.block_id) else {
            target.next_refresh = now + chrono::Duration::minutes(1);
            continue;
        };
        let parsed = crate::core::format::TimeTracking::parse(&block.text.to_string());
        let state = parsed.evaluate(now);
        let (value, next_refresh, warning) = match state {
            crate::core::format::TimeTrackingState::Valid { open: true, .. } => {
                let Some(duration) = state.rounded_duration() else {
                    target.next_refresh = now + chrono::Duration::minutes(1);
                    continue;
                };
                let amount = if duration.hours == 0 {
                    format!("{}m", duration.minutes)
                } else if duration.minutes == 0 {
                    format!("{}h", duration.hours)
                } else {
                    format!("{}h {}m", duration.hours, duration.minutes)
                };
                let Some(seconds) = state.seconds_until_next_rounded_minute_change() else {
                    target.next_refresh = now + chrono::Duration::minutes(1);
                    continue;
                };
                (
                    format!("{}> {amount}", target.duration_prefix),
                    now + chrono::Duration::seconds(seconds),
                    false,
                )
            }
            crate::core::format::TimeTrackingState::Invalid(
                crate::core::format::TimeTrackingError::FutureOpenStart,
            ) => {
                let next = parsed
                    .intervals
                    .iter()
                    .find(|interval| interval.end.is_none())
                    .map(|interval| interval.start.with_timezone(&chrono::Utc))
                    .unwrap_or_else(|| now + chrono::Duration::minutes(1));
                (target.warning_display.clone(), next, true)
            }
            crate::core::format::TimeTrackingState::Invalid(_) => (
                target.warning_display.clone(),
                now + chrono::Duration::minutes(1),
                true,
            ),
            _ => {
                target.next_refresh = now + chrono::Duration::minutes(1);
                continue;
            }
        };
        target.next_refresh = next_refresh;
        if target.display != value || target.warning != warning {
            width_changed |= value.width() != target.display.width();
            target.display = value;
            target.warning = warning;
            changed = true;
        }
    }
    *next_due = targets.iter().map(|target| target.next_refresh).min();
    (changed, width_changed)
}

fn refresh_running_cockpit_duration(
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    let now = {
        #[cfg(test)]
        {
            runtime_state
                .render_clock_override
                .unwrap_or_else(chrono::Utc::now)
        }
        #[cfg(not(test))]
        {
            chrono::Utc::now()
        }
    };
    let clock_rollback = runtime_state
        .running_duration_last_sample
        .is_some_and(|previous| now < previous);
    runtime_state.running_duration_last_sample = Some(now);
    let (changed, mut table_width_changed) = refresh_duration_targets(
        executor,
        &mut runtime_state.running_duration_targets,
        &mut runtime_state.running_duration_next_due,
        clock_rollback,
        now,
    );
    let active_pane = executor.pane_state.active_pane();
    let inactive_pane = match active_pane {
        crate::core::view_state::PaneId::Primary => crate::core::view_state::PaneId::Reference,
        crate::core::view_state::PaneId::Reference => crate::core::view_state::PaneId::Primary,
    };
    let inactive_is_visible_view = runtime_state.reference_pane_visible
        && executor.pane_state.pane(inactive_pane).is_some_and(|pane| {
            matches!(
                pane.target,
                crate::core::view_state::ViewTarget::TasksOverview
                    | crate::core::view_state::ViewTarget::SinglePage(_)
                    | crate::core::view_state::ViewTarget::JournalStream
            )
        });
    let inactive_changed = if inactive_is_visible_view {
        let targets = match inactive_pane {
            crate::core::view_state::PaneId::Primary => {
                &mut runtime_state.primary_pane_render.running_duration_targets
            }
            crate::core::view_state::PaneId::Reference => {
                &mut runtime_state.reference_pane_render.running_duration_targets
            }
        };
        let next_due = match inactive_pane {
            crate::core::view_state::PaneId::Primary => {
                &mut runtime_state.primary_pane_render.running_duration_next_due
            }
            crate::core::view_state::PaneId::Reference => {
                &mut runtime_state
                    .reference_pane_render
                    .running_duration_next_due
            }
        };
        let (inactive_changed, inactive_width_changed) =
            refresh_duration_targets(executor, targets, next_due, clock_rollback, now);
        table_width_changed |= inactive_width_changed;
        inactive_changed
    } else {
        false
    };
    let changed = changed || inactive_changed;
    if changed {
        runtime_state.invalidate_all_prepared_rows();
    }
    if table_width_changed {
        let has_table_rows = |rows: &[crate::ui::renderer::PageVisualRow]| {
            rows.iter().any(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.task_table.as_deref().is_some_and(|columns| !columns.is_child())
                )
            })
        };
        let inactive_rows = match inactive_pane {
            crate::core::view_state::PaneId::Primary => {
                &runtime_state.primary_pane_render.last_page_rows
            }
            crate::core::view_state::PaneId::Reference => {
                &runtime_state.reference_pane_render.last_page_rows
            }
        };
        let table_layout_visible = has_table_rows(&runtime_state.last_page_rows)
            || (inactive_is_visible_view && has_table_rows(inactive_rows));
        if table_layout_visible {
            runtime_state.tasks_overview_table_geometry_dirty = true;
        }
    }
    changed
}

#[allow(clippy::too_many_arguments)] // Event loop polling requires access to multiple runtime components
pub(crate) fn poll_event_gate(
    config: &mut AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    git_worker: Option<&GitWorker>,
    pending_alt_escape: &mut Option<Instant>,
    alt_escape_timeout: Duration,
    initial_render_done: bool,
    inline_image_machine: &InlineImageRenderMachine,
) -> io::Result<EventLoopGateResult> {
    poll_event_gate_with_event_source(
        config,
        workspace_dir,
        executor,
        runtime_state,
        link_index,
        git_worker,
        pending_alt_escape,
        alt_escape_timeout,
        initial_render_done,
        inline_image_machine,
        event::poll,
        event::read,
    )
}

#[allow(clippy::too_many_arguments)]
fn poll_event_gate_with_event_source<P, R>(
    config: &mut AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    git_worker: Option<&GitWorker>,
    pending_alt_escape: &mut Option<Instant>,
    alt_escape_timeout: Duration,
    initial_render_done: bool,
    inline_image_machine: &InlineImageRenderMachine,
    mut poll_event: P,
    mut read_event: R,
) -> io::Result<EventLoopGateResult>
where
    P: FnMut(Duration) -> io::Result<bool>,
    R: FnMut() -> io::Result<Event>,
{
    let mut polled_event: Option<Event> = None;
    let mut synthetic_escape = false;

    if let Some(pending_at) = *pending_alt_escape
        && pending_at.elapsed() >= alt_escape_timeout
    {
        *pending_alt_escape = None;
        synthetic_escape = true;
        polled_event = Some(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
    }

    let mut file_events_processed = false;
    let mut git_status_updated = false;
    let mut should_continue_without_render = false;
    let mut duration_repaint_requested = false;
    let mut alert_repaint_requested = false;

    if polled_event.is_none() {
        if poll_event(Duration::from_millis(16))? {
            polled_event = Some(read_event()?);
        } else {
            let background_tick = process_background_tick(
                config,
                workspace_dir,
                executor,
                runtime_state,
                link_index,
                git_worker,
            );
            file_events_processed = background_tick.file_events_processed;
            git_status_updated = background_tick.git_status_updated;

            let tasks_overview_day_changed = tasks_overview_day_rollover(executor, runtime_state);

            if initial_render_done {
                let git_running_changed = if let Some(worker) = git_worker {
                    worker.is_running() != runtime_state.last_git_running
                } else {
                    false
                };

                // When the status bar's "last modified" relative-time string
                // is due to change (e.g., "just now" → "1m ago"), force a
                // render so the label refreshes on a quiet page.
                let statusbar_time_refresh_due = runtime_state
                    .statusbar_time_refresh_deadline
                    .is_some_and(|deadline| Instant::now() >= deadline);

                // When a scroll debounce is active and has just expired,
                // force a render so that inline images "pop in" after
                // scrolling settles.
                let scroll_debounce_expired =
                    inline_image_machine.scroll_settle_expired(runtime_state.last_scroll_at);
                let inline_image_followup_render_due =
                    runtime_state.inline_image_followup_render_pending;

                duration_repaint_requested =
                    refresh_running_cockpit_duration(executor, runtime_state);
                // Raised by the persistence or the background tick.
                alert_repaint_requested = runtime_state.alert_frame_requested;

                if !git_running_changed
                    && !git_status_updated
                    && !file_events_processed
                    && !statusbar_time_refresh_due
                    && !scroll_debounce_expired
                    && !inline_image_followup_render_due
                    && !tasks_overview_day_changed
                    && !duration_repaint_requested
                    && !alert_repaint_requested
                {
                    should_continue_without_render = true;
                }
            }
        }
    }

    Ok(EventLoopGateResult {
        polled_event,
        synthetic_escape,
        file_events_processed,
        git_status_updated,
        should_continue_without_render,
        duration_repaint_requested,
        alert_repaint_requested,
    })
}

pub(crate) fn discard_queued_mouse_scroll_events() -> io::Result<Option<Event>> {
    discard_queued_mouse_scroll_events_with(event::poll, event::read)
}

fn discard_queued_mouse_scroll_events_with<P, R>(
    mut poll_fn: P,
    mut read_fn: R,
) -> io::Result<Option<Event>>
where
    P: FnMut(Duration) -> io::Result<bool>,
    R: FnMut() -> io::Result<Event>,
{
    while poll_fn(Duration::ZERO)? {
        let event = read_fn()?;
        if !matches!(
            event,
            Event::Mouse(mouse_event)
                if matches!(
                    mouse_event.kind,
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                )
        ) {
            return Ok(Some(event));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::Path;
    use std::rc::Rc;

    use super::*;
    use crate::ui::inline_images::InlineImageRenderMachine;

    #[path = "save_alert_tests.rs"]
    mod save_alert_tests;

    #[path = "wrapped_duration_tests.rs"]
    mod wrapped_duration_tests;

    #[path = "stale_prepared_journal_tests.rs"]
    mod stale_prepared_journal_tests;

    fn before_midnight() -> chrono::DateTime<chrono::Utc> {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 31)
            .unwrap()
            .and_hms_opt(23, 59, 0)
            .unwrap()
            .and_utc()
    }

    fn after_midnight() -> chrono::DateTime<chrono::Utc> {
        chrono::NaiveDate::from_ymd_opt(2027, 1, 1)
            .unwrap()
            .and_hms_opt(0, 1, 0)
            .unwrap()
            .and_utc()
    }

    fn simulated_berlin_offset(now: chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset {
        let dst_ends = chrono::NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        let transition = dst_ends.and_hms_opt(1, 0, 0).unwrap().and_utc();
        chrono::FixedOffset::east_opt(if now < transition { 2 } else { 1 } * 3600).unwrap()
    }

    fn utc_offset(_: chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset {
        chrono::FixedOffset::east_opt(0).unwrap()
    }

    fn running_duration_before() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T10:00:00Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_after() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T10:00:01Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_hour_boundary() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T10:00:31Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_same_width_next() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T10:01:31Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_second_boundary() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T10:00:31Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_rollback() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T09:59:59Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_before_start() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T09:58:00Z")
            .unwrap()
            .to_utc()
    }

    fn running_duration_at_start() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-11-11T09:59:30Z")
            .unwrap()
            .to_utc()
    }

    fn dst_before_transition() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-10-25T00:59:59Z")
            .unwrap()
            .to_utc()
    }

    fn dst_transition() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-10-25T01:00:00Z")
            .unwrap()
            .to_utc()
    }

    fn dst_open_start() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-10-25T01:30:00Z")
            .unwrap()
            .to_utc()
    }

    fn dst_minute_cross() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-10-25T01:30:01Z")
            .unwrap()
            .to_utc()
    }

    #[test]
    fn invalid_due_duration_target_is_postponed_until_a_later_refresh() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let block_id = executor.active_block_id().unwrap();
        let now = running_duration_after();
        let mut targets = [crate::app::runtime::state::RunningDurationTarget {
            block_id,
            display: "Duration: > 1m".to_string(),
            duration_prefix: "Duration: ".to_string(),
            warning_display: "Check time entries".to_string(),
            warning: false,
            next_refresh: now,
        }];
        let mut next_due = Some(now);
        assert!(!refresh_duration_targets(&executor, &mut targets, &mut next_due, false, now).0);
        let postponed = now + chrono::Duration::minutes(1);
        assert_eq!(targets[0].next_refresh, postponed);
        assert_eq!(next_due, Some(postponed));
        for _ in 0..32 {
            assert!(
                !refresh_duration_targets(&executor, &mut targets, &mut next_due, false, now).0
            );
            assert_eq!(next_due, Some(postponed));
        }
    }

    #[test]
    fn prepared_source_scroll_registers_and_drops_visible_duration_target() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("Prepared scroll");
        executor
            .document
            .get_or_create_page("Prepared scroll".into());
        for index in 0..6 {
            let filler = executor
                .document
                .create_block_with_text(&format!("TODO filler {index}"));
            executor.document.add_root_block_to_page(&page, filler);
        }
        let running = executor
            .document
            .create_block_with_text("DOING offscreen\ntime:: 2026-11-11T09:59:30+00:00");
        executor.document.add_root_block_to_page(&page, running);
        assert!(
            executor
                .activate_view_target(&crate::core::view_state::ViewTarget::SinglePage(page))
                .success
        );
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 7)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 100, 7),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };

        let initial = draw(&mut terminal, &mut executor, &mut state);
        let row = state.last_page_rows.iter().position(|row| matches!(
            row,
            crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == running
        )).expect("running task row should exist");
        assert!(row >= 7, "fixture must start below the viewport: row={row}");
        assert!(!initial.contains("offscreen"));
        assert!(state.running_duration_targets.is_empty());

        state.scroll_delta = Some(7);
        let scrolled_in = draw(&mut terminal, &mut executor, &mut state);
        assert!(state.prepared_rows_key.is_some());
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == running)
        );
        assert!(scrolled_in.contains("Duration: > 1m"), "{scrolled_in}");

        executor.set_clock_for_tests(
            running_duration_second_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_second_boundary());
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
        assert!(gate.duration_repaint_requested);
        assert!(crate::app::runtime::runner::should_render_after_gate(
            true,
            false,
            false,
            false,
            false,
            false,
            gate.duration_repaint_requested
        ));
        let updated = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            updated.contains("Duration: > 2m"),
            "paint={updated}; targets={:?}",
            state
                .running_duration_targets
                .iter()
                .map(|target| (&target.block_id, &target.display))
                .collect::<Vec<_>>()
        );

        state.scroll_delta = Some(-7);
        let scrolled_out = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            !state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == running)
        );
        assert!(!scrolled_out.contains("offscreen"));
        state.render_clock_override =
            Some(running_duration_second_boundary() + chrono::Duration::minutes(1));
        let later = poll_event_gate_with_event_source(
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
        assert!(!later.duration_repaint_requested);
        assert!(later.should_continue_without_render);
    }

    #[test]
    fn idle_gate_requests_open_cockpit_reprojection_at_local_midnight() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(before_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Midnight task");
        executor.document.get_or_create_page("Midnight task".into());
        let task = executor
            .document
            .create_block_with_text("TODO tomorrow\ndue:: 2027-01-01");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-test-midnight.toml"));
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let yesterday = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

        state.tasks_overview_reference_date = Some(yesterday);
        state.workspace_ready = true;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 80, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 80,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(before.contains(&rust_i18n::t!("tasks_overview.group.upcoming").to_string()));
        assert_eq!(state.tasks_overview_visual_rows_build_count, 4);
        let projection_builds_before = executor.tasks_overview_projection_rebuild_count.get();
        let before_document = executor.document.clone();
        let generation_before = executor.document.workspace_generation();
        let undo_before = executor.undo_stack_len();
        let page_count_before = executor.document.pages().count();
        let selected_before = executor.selected_block();
        executor.set_clock_for_tests(after_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        assert!(tasks_overview_day_rollover(&mut executor, &mut state));
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains(&rust_i18n::t!("tasks_overview.group.today").to_string()));
        assert!(!after.contains(&rust_i18n::t!("tasks_overview.group.upcoming").to_string()));
        assert_eq!(state.tasks_overview_visual_rows_build_count, 8);
        assert_eq!(
            executor.tasks_overview_projection_rebuild_count.get(),
            projection_builds_before + 4
        );
        assert_eq!(executor.selected_block(), selected_before);
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            before_document.get_block(&task).unwrap().text.to_string()
        );
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
        assert_eq!(executor.document.pages().count(), page_count_before);
    }

    #[test]
    fn quiet_gate_refreshes_running_source_duration_without_mutation() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("Source running");
        executor
            .document
            .get_or_create_page("Source running".into());
        let running = executor
            .document
            .create_block_with_text(
                "DOING running\ntime:: 2026-11-11T09:58:30+00:00 / 2026-11-11T09:59:00+00:00\ntime:: 2026-11-11T09:59:30+00:00",
            );
        executor.document.add_root_block_to_page(&page, running);
        let paused = executor.document.create_block_with_text(
            "DOING paused\ntime:: 2026-11-11T09:50:00+00:00 / 2026-11-11T09:51:00+00:00",
        );
        executor.document.add_root_block_to_page(&page, paused);
        let note = executor
            .document
            .create_block_with_text("ordinary note\ntime:: 2026-11-11T09:59:00+00:00");
        executor.document.add_root_block_to_page(&page, note);
        let zero = executor.document.create_block_with_text(
            "TODO zero\ntime:: 2026-11-11T09:59:00+00:00 / 2026-11-11T09:59:00+00:00",
        );
        executor.document.add_root_block_to_page(&page, zero);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .activate_view_target(&crate::core::view_state::ViewTarget::SinglePage(page))
                .success
        );
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(12, 60)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 12, 60),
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
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>()
        };
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(before.contains("Duration:>1m"), "{before}");
        assert!(before.contains("Duration:||1m"), "{before}");
        assert!(before.contains("Duration:0m"), "{before}");
        assert!(
            before.contains("time::2026-11-11"),
            "narrow source should paint its raw time property: {before}"
        );
        assert_eq!(state.running_duration_targets.len(), 1);
        assert_eq!(state.running_duration_targets[0].block_id, running);
        assert_eq!(state.running_duration_targets[0].display, "> 1m");
        assert!(
            state
                .last_page_rows
                .iter()
                .filter(|row| matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == running
                            && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration
                ))
                .count()
                > 1,
            "duration must occupy multiple physical DerivedDuration rows"
        );
        let before_text = executor
            .document
            .get_block(&running)
            .unwrap()
            .text
            .to_string();
        let before_revision = executor.document.get_block(&running).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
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
        assert!(!gate.should_continue_without_render);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains("Duration:>2m"), "{after}");
        assert!(
            after.contains("Duration:||1m"),
            "paused duration ticked: {after}"
        );
        assert!(
            after.contains("Duration:0m"),
            "closed zero-duration value changed: {after}"
        );
        assert!(
            after.contains("time::2026-11-11"),
            "narrow source raw time property disappeared: {after}"
        );
        assert_ne!(before, after);
        assert_eq!(
            executor
                .document
                .get_block(&running)
                .unwrap()
                .text
                .to_string(),
            before_text
        );
        assert_eq!(
            executor.document.get_block(&running).unwrap().revision,
            before_revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));

        executor.set_clock_for_tests(
            running_duration_rollback,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_rollback());
        let rollback = poll_event_gate_with_event_source(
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
        assert!(!rollback.should_continue_without_render);
        let rolled_back = draw(&mut terminal, &mut executor, &mut state);
        assert!(rolled_back.contains("Duration:>1m"), "{rolled_back}");
        assert_ne!(after, rolled_back);

        executor.set_clock_for_tests(
            running_duration_before_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_before_start());
        let moved_before_start = poll_event_gate_with_event_source(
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
        assert!(!moved_before_start.should_continue_without_render);
        let future_warning = draw(&mut terminal, &mut executor, &mut state);
        let compact_warning = future_warning
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>();
        assert!(
            compact_warning.contains("Checktimeentries"),
            "{future_warning}"
        );

        executor.set_clock_for_tests(
            running_duration_at_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_at_start());
        let caught_up = poll_event_gate_with_event_source(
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
        assert!(!caught_up.should_continue_without_render);
        let at_start = draw(&mut terminal, &mut executor, &mut state);
        assert!(at_start.contains("Duration:>1m"), "{at_start}");
        assert_eq!(
            executor
                .document
                .get_block(&running)
                .unwrap()
                .text
                .to_string(),
            before_text
        );
        assert_eq!(
            executor.document.get_block(&running).unwrap().revision,
            before_revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn source_duration_tracks_dst_fallback_with_explicit_offsets() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            dst_before_transition,
            chrono::FixedOffset::east_opt(2 * 3600).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("DST source task");
        executor
            .document
            .get_or_create_page("DST source task".into());
        let task = executor.document.create_block_with_text(
            "DOING DST task\ntime:: 2026-10-25T02:00:00+02:00 / 2026-10-25T02:00:00+01:00\ntime:: 2026-10-25T02:30:00+01:00",
        );
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .activate_view_target(&crate::core::view_state::ViewTarget::SinglePage(page))
                .success
        );
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(dst_before_transition());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 100, 24),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let source_text = executor.document.get_block(&task).unwrap().text.to_string();
        let revision = executor.document.get_block(&task).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(before.contains("Check time entries"), "{before}");
        assert!(
            before.contains("time:: 2026-10-25T02:30:00+01:00"),
            "wide source view must preserve the raw time property: {before}"
        );
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == task)
        );

        executor.set_clock_for_tests(dst_transition, chrono::FixedOffset::east_opt(3600).unwrap());
        state.render_clock_override = Some(dst_transition());
        let offset_only = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(offset_only.should_continue_without_render);

        executor.set_clock_for_tests(dst_open_start, chrono::FixedOffset::east_opt(3600).unwrap());
        state.render_clock_override = Some(dst_open_start());
        let starts = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(!starts.should_continue_without_render);
        let at_start = draw(&mut terminal, &mut executor, &mut state);
        assert!(at_start.contains("Duration: > 1h"), "{at_start}");

        executor.set_clock_for_tests(
            dst_minute_cross,
            chrono::FixedOffset::east_opt(3600).unwrap(),
        );
        state.render_clock_override = Some(dst_minute_cross());
        let rounded = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(!rounded.should_continue_without_render);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains("Duration: > 1h 1m"), "{after}");
        assert!(
            after.contains("time:: 2026-10-25T02:30:00+01:00"),
            "wide source raw time property disappeared: {after}"
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_text
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn quiet_gate_refreshes_running_journal_stream_duration() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 11).unwrap();
        let name = crate::core::journal::format_journal_filename(date);
        let (_, block, _) = executor
            .document
            .ensure_page_with_root_block(&name)
            .unwrap();
        executor.document.get_block_mut(&block).unwrap().text =
            crate::core::text::TextBuffer::from_str(
                "DOING journal task\ntime:: 2026-11-11T09:59:00+00:00",
            );
        executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
            anchor_date: date,
            loaded_range: crate::core::view_mode::DateRange::new(date, date),
        };
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.document.clear_all_dirty_flags();
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 100, 24),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let before_text = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        let before_revision = executor.document.get_block(&block).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            state.last_stream_rows.iter().any(|row| match row {
                crate::ui::renderer::StreamVisualRow::Content(content) => content.block_id == block,
                _ => false,
            }),
            "journal task absent from painted stream rows"
        );
        assert!(before.contains("Duration: > 1m"), "{before}");
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == block)
        );
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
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
        assert!(!gate.should_continue_without_render);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains("Duration: > 2m"), "{after}");
        assert!(
            after.contains("time:: 2026-11-11T09:59:00+00:00"),
            "{after}"
        );
        assert_ne!(before, after);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            before_text
        );
        assert_eq!(
            executor.document.get_block(&block).unwrap().revision,
            before_revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn inactive_source_page_refreshes_with_primary_active() {
        assert_inactive_source_page_refresh(crate::core::view_state::PaneId::Reference);
    }

    #[test]
    fn inactive_source_page_refreshes_with_reference_active() {
        assert_inactive_source_page_refresh(crate::core::view_state::PaneId::Primary);
    }

    fn assert_inactive_source_page_refresh(inactive: crate::core::view_state::PaneId) {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};
        let active = match inactive {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("Inactive source running");
        executor
            .document
            .get_or_create_page("Inactive source running".into());
        let task = executor
            .document
            .create_block_with_text("DOING running\ntime:: 2026-11-11T09:59:00+00:00");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        let select = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        let inactive_view = PaneViewState::new(
            ViewTarget::SinglePage(page),
            ViewState::new(select.clone(), 0, None),
        );
        let active_view =
            PaneViewState::new(ViewTarget::TasksOverview, ViewState::new(select, 0, None));
        match inactive {
            PaneId::Primary => {
                executor.pane_state.set_pane(PaneId::Primary, inactive_view);
            }
            PaneId::Reference => executor.pane_state.set_reference(inactive_view),
        }
        match active {
            PaneId::Primary => {
                executor.pane_state.set_pane(PaneId::Primary, active_view);
            }
            PaneId::Reference => executor.pane_state.set_reference(active_view),
        }
        executor.pane_state.set_active_pane(active);
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.reference_pane_visible = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let pane = executor.pane_state.pane(inactive).unwrap().clone();
                    state.with_pane_render_state(inactive, |state| {
                        executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                            let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                                frame,
                                ratatui::layout::Rect::new(0, 0, 12, 20),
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
            wrapped_duration_tests::painted_lines(terminal)
        };
        let compact = wrapped_duration_tests::compact_lines;
        let assert_painted_once = wrapped_duration_tests::assert_single_wrapped_value;
        let before_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(&before_lines, &["Duration:", "> 1m"], &["Check"]);
        let before = compact(&before_lines);
        assert!(
            before.contains("time::2026-11-11"),
            "inactive narrow source should paint raw time property: {before}"
        );
        let pane_state = match inactive {
            PaneId::Primary => &state.primary_pane_render,
            PaneId::Reference => &state.reference_pane_render,
        };
        assert!(pane_state.prepared_rows_key.is_some());
        assert!(
            pane_state
                .running_duration_targets
                .iter()
                .any(|target| { target.block_id == task && target.display == "> 1m" })
        );
        assert!(
            pane_state
                .last_page_rows
                .iter()
                .filter(|row| matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == task
                            && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration
                ))
                .count()
                > 1,
            "inactive duration must wrap across physical rows"
        );
        let reuse_before = state.prepared_row_reuse_count;
        let unchanged_clock_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(&unchanged_clock_lines, &["Duration:", "> 1m"], &["Check"]);
        assert_eq!(
            unchanged_clock_lines, before_lines,
            "prepared reuse must repaint the same physical rows"
        );
        assert!(
            compact(&unchanged_clock_lines).contains("time::2026-11-11"),
            "prepared reuse hid the raw time property: {unchanged_clock_lines:?}"
        );
        assert!(
            state.prepared_row_reuse_count > reuse_before,
            "unchanged-clock pane draw must reuse prepared rows"
        );
        let reused_pane = match inactive {
            PaneId::Primary => &state.primary_pane_render,
            PaneId::Reference => &state.reference_pane_render,
        };
        assert!(reused_pane.prepared_rows_key.is_some());
        assert!(
            reused_pane
                .running_duration_targets
                .iter()
                .any(|target| { target.block_id == task && target.display == "> 1m" })
        );
        let text = executor.document.get_block(&task).unwrap().text.to_string();
        let revision = executor.document.get_block(&task).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
        let cached_pane = match inactive {
            PaneId::Primary => &state.primary_pane_render,
            PaneId::Reference => &state.reference_pane_render,
        };
        assert!(
            cached_pane
                .running_duration_next_due
                .is_some_and(|due| due <= running_duration_after()),
            "deadline={:?}",
            cached_pane.running_duration_next_due
        );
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
        assert!(!gate.should_continue_without_render);
        assert_eq!(executor.pane_state.active_pane(), active);
        let after_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(&after_lines, &["Duration:", "> 2m"], &["Check", "1m"]);
        let after = compact(&after_lines);
        assert!(
            after.contains("time::2026-11-11"),
            "inactive narrow source raw time property disappeared: {after}"
        );
        assert_ne!(before, after);
        // A wrapped warning and the future start catching up keep the same
        // one-value-per-owner paint, also across prepared reuse.
        let quiet_poll = |config: &mut AppConfig,
                          executor: &mut CommandExecutor,
                          state: &mut AppRuntimeState| {
            let mut pending = None;
            poll_event_gate_with_event_source(
                config,
                Path::new("/tmp"),
                executor,
                state,
                &link_index,
                None,
                &mut pending,
                Duration::from_millis(100),
                true,
                &InlineImageRenderMachine::Disabled,
                |_| Ok(false),
                || unreachable!(),
            )
            .unwrap()
        };
        executor.set_clock_for_tests(
            running_duration_before_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_before_start());
        let moved_before_start = quiet_poll(&mut config, &mut executor, &mut state);
        assert!(!moved_before_start.should_continue_without_render);
        let warning_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(
            &warning_lines,
            &["Check", "time", "entries"],
            &["Duration:", ">", "2m"],
        );
        let reuse_before_warning = state.prepared_row_reuse_count;
        let warning_reused_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_eq!(warning_reused_lines, warning_lines);
        assert!(state.prepared_row_reuse_count > reuse_before_warning);
        assert!(
            compact(&warning_reused_lines).contains("time::2026-11-11"),
            "{warning_reused_lines:?}"
        );

        executor.set_clock_for_tests(
            running_duration_at_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_at_start());
        let caught_up = quiet_poll(&mut config, &mut executor, &mut state);
        assert!(!caught_up.should_continue_without_render);
        let caught_up_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(&caught_up_lines, &["Duration:", "> 1m"], &["Check"]);
        let reuse_before_caught_up = state.prepared_row_reuse_count;
        let caught_up_reused_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_eq!(caught_up_reused_lines, caught_up_lines);
        assert!(state.prepared_row_reuse_count > reuse_before_caught_up);

        // A redraw that sees a later clock before any quiet poll must not
        // reuse the stale fragments nor paint the new value on each of them.
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
        let reuse_before_stale = state.prepared_row_reuse_count;
        let stale_redraw_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_painted_once(
            &stale_redraw_lines,
            &["Duration:", "> 2m"],
            &["Check", "1m"],
        );
        assert_eq!(
            state.prepared_row_reuse_count, reuse_before_stale,
            "stale wrapped fragments must be rebuilt, not reused"
        );
        let rebuilt_pane = match inactive {
            PaneId::Primary => &state.primary_pane_render,
            PaneId::Reference => &state.reference_pane_render,
        };
        assert!(rebuilt_pane.prepared_rows_key.is_some());
        let rebuilt_reused_lines = draw(&mut terminal, &mut executor, &mut state);
        assert_eq!(rebuilt_reused_lines, stale_redraw_lines);
        assert!(state.prepared_row_reuse_count > reuse_before_stale);
        assert_eq!(executor.pane_state.active_pane(), active);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            text
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn cockpit_duration_uses_elapsed_instants_across_dst_fallback() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            dst_before_transition,
            chrono::FixedOffset::east_opt(2 * 3600).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        let date = chrono::NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        assert_eq!(
            simulated_berlin_offset(dst_before_transition()),
            chrono::FixedOffset::east_opt(2 * 3600).unwrap()
        );
        assert_eq!(
            simulated_berlin_offset(dst_transition()),
            chrono::FixedOffset::east_opt(3600).unwrap()
        );
        let page = crate::core::document::PageKey::from_name("DST task");
        executor.document.get_or_create_page("DST task".into());
        let task = executor.document.create_block_with_text(
            "DOING DST task\ntime:: 2026-10-25T02:00:00+02:00 / 2026-10-25T02:00:00+01:00\ntime:: 2026-10-25T02:30:00+01:00",
        );
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        assert_eq!(executor.tasks_overview_options().reference_date, Some(date));
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(dst_before_transition());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 100, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let source_text = executor.document.get_block(&task).unwrap().text.to_string();
        let revision = executor.document.get_block(&task).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            before.contains("!"),
            "future-open warning missing: {before}"
        );
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == task)
        );

        executor.set_clock_for_tests(dst_transition, chrono::FixedOffset::east_opt(3600).unwrap());
        state.render_clock_override = Some(dst_transition());
        assert_eq!(executor.tasks_overview_options().reference_date, Some(date));
        let offset_only = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(offset_only.should_continue_without_render);

        executor.set_clock_for_tests(dst_open_start, chrono::FixedOffset::east_opt(3600).unwrap());
        state.render_clock_override = Some(dst_open_start());
        let starts = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(!starts.should_continue_without_render);
        let at_start = draw(&mut terminal, &mut executor, &mut state);
        assert!(at_start.contains("> 1h"), "{at_start}");

        executor.set_clock_for_tests(
            dst_minute_cross,
            chrono::FixedOffset::east_opt(3600).unwrap(),
        );
        state.render_clock_override = Some(dst_minute_cross());
        let rounded = poll_event_gate_with_event_source(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        assert!(!rounded.should_continue_without_render);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            after.contains("> 1h 1m") && after.contains("DST task"),
            "updated Time value or adjacent task/source content was clipped: {after}; targets={:?}",
            state
                .running_duration_targets
                .iter()
                .map(|target| (&target.display, target.next_refresh))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_text
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(executor.undo_stack_len(), undo);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    #[ignore = "manual responsiveness measurement on a large synthetic workspace"]
    fn large_workspace_quiet_poll_and_warm_paint_budget() {
        const TASKS: usize = 5_000;
        const SAMPLES: usize = 101;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Large task workspace");
        executor
            .document
            .get_or_create_page("Large task workspace".into());
        for index in 0..TASKS {
            let text = format!("DOING task {index}\ntime:: 2026-11-11T09:59:59+00:00");
            let block = executor.document.create_block_with_text(&text);
            executor.document.add_root_block_to_page(&page, block);
        }
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        let accessible = executor
            .collect_tasks_overview_projection()
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    crate::core::view_mode::TasksOverviewProjectionRow::Task { .. }
                )
            })
            .count();
        assert_eq!(
            accessible, TASKS,
            "the cockpit must retain the complete task set"
        );

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 100, 24),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
        };
        draw(&mut terminal, &mut executor, &mut state);
        assert!(!state.running_duration_targets.is_empty());
        assert!(
            state.running_duration_targets.len() < 24,
            "only viewport-visible rows should be tracked"
        );
        assert!(
            state
                .running_duration_next_due
                .is_some_and(|due| due > running_duration_before())
        );
        let projection_rebuilds = executor.tasks_overview_projection_rebuild_count.get();
        let mut pending = None;
        let mut poll_samples = Vec::with_capacity(SAMPLES);
        let mut boundary_paint_samples = Vec::with_capacity(SAMPLES);
        let mut warm_paint_samples = Vec::with_capacity(SAMPLES);
        let mut due_poll_paint_samples = Vec::with_capacity(SAMPLES);
        let mut width_change_samples = 0;
        let mut same_width_samples = 0;
        let mut full_variant_build_samples = 0;
        let mut same_width_projection_rebuilds = 0;
        let mut width_change_projection_rebuilds = 0;
        for _ in 0..SAMPLES {
            let started = Instant::now();
            draw(&mut terminal, &mut executor, &mut state);
            warm_paint_samples.push(started.elapsed().as_nanos());
        }
        let mut now = state
            .running_duration_next_due
            .expect("visible running tasks have a deadline");
        for _ in 0..SAMPLES {
            state.render_clock_override = Some(now);
            let prior_widths = state
                .running_duration_targets
                .iter()
                .map(|target| target.display.width())
                .collect::<Vec<_>>();
            let prior_projection_builds = executor.tasks_overview_projection_rebuild_count.get();
            let combined_started = Instant::now();
            let started = Instant::now();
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
            poll_samples.push(started.elapsed().as_nanos());
            assert!(
                gate.duration_repaint_requested,
                "boundary sample must request repaint"
            );
            let width_changed = prior_widths
                .iter()
                .copied()
                .zip(
                    state
                        .running_duration_targets
                        .iter()
                        .map(|target| target.display.width()),
                )
                .any(|(before, after)| before != after);
            let visual_builds_before = state.tasks_overview_visual_rows_build_count;

            let started = Instant::now();
            draw(&mut terminal, &mut executor, &mut state);
            if width_changed {
                width_change_samples += 1;
                width_change_projection_rebuilds +=
                    executor.tasks_overview_projection_rebuild_count.get()
                        - prior_projection_builds;
            } else {
                same_width_samples += 1;
                same_width_projection_rebuilds +=
                    executor.tasks_overview_projection_rebuild_count.get()
                        - prior_projection_builds;
            }
            if state.tasks_overview_visual_rows_build_count != visual_builds_before {
                full_variant_build_samples += 1;
            }
            boundary_paint_samples.push(started.elapsed().as_nanos());
            due_poll_paint_samples.push(combined_started.elapsed().as_nanos());
            now += chrono::Duration::minutes(1);
        }
        let projection_rebuilds_during_refresh =
            executor.tasks_overview_projection_rebuild_count.get() - projection_rebuilds;
        assert_eq!(same_width_projection_rebuilds, 0);
        assert_eq!(width_change_projection_rebuilds, 0);
        assert_eq!(full_variant_build_samples, 0);
        assert_eq!(
            projection_rebuilds_during_refresh,
            same_width_projection_rebuilds + width_change_projection_rebuilds
        );
        let accessible_after = executor
            .collect_tasks_overview_projection()
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    crate::core::view_mode::TasksOverviewProjectionRow::Task { .. }
                )
            })
            .count();
        assert_eq!(
            accessible_after, TASKS,
            "all tasks remain accessible after clock refreshes"
        );
        poll_samples.sort_unstable();
        boundary_paint_samples.sort_unstable();
        warm_paint_samples.sort_unstable();
        due_poll_paint_samples.sort_unstable();
        assert!(
            due_poll_paint_samples[SAMPLES - 1] < 50_000_000,
            "width-change reflow exceeded the 50ms cockpit repaint limit: max={}us",
            due_poll_paint_samples[SAMPLES - 1] / 1_000
        );
        eprintln!(
            "large_workspace_measurement profile=optimized-test opt_level=3 debug_assertions=true tasks={TASKS} visible_targets={} boundary_samples={SAMPLES} width_change_samples={width_change_samples} same_width_samples={same_width_samples} same_width_projection_rebuilds={same_width_projection_rebuilds} width_change_projection_rebuilds={width_change_projection_rebuilds} full_variant_build_samples={full_variant_build_samples} due_poll_median_us={} due_poll_max_us={} due_paint_median_us={} due_paint_max_us={} due_poll_paint_median_us={} due_poll_paint_max_us={} warm_samples={SAMPLES} warm_paint_median_us={} warm_paint_max_us={} task_cap=none budgets_ms=16/50",
            state.running_duration_targets.len(),
            poll_samples[SAMPLES / 2] / 1_000,
            poll_samples[SAMPLES - 1] / 1_000,
            boundary_paint_samples[SAMPLES / 2] / 1_000,
            boundary_paint_samples[SAMPLES - 1] / 1_000,
            due_poll_paint_samples[SAMPLES / 2] / 1_000,
            due_poll_paint_samples[SAMPLES - 1] / 1_000,
            warm_paint_samples[SAMPLES / 2] / 1_000,
            warm_paint_samples[SAMPLES - 1] / 1_000,
        );
    }

    #[test]
    #[ignore = "manual responsiveness measurement on a large compact synthetic workspace"]
    fn large_compact_workspace_quiet_poll_and_warm_paint_budget() {
        const TASKS: usize = 5_000;
        const SAMPLES: usize = 101;
        const WIDTH: u16 = 38;
        const HEIGHT: u16 = 24;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Large compact workspace");
        executor
            .document
            .get_or_create_page("Large compact workspace".into());
        let mut last_task = None;
        for index in 0..TASKS {
            let text = format!("DOING task {index}\ntime:: 2026-11-11T09:59:59+00:00");
            let block = executor.document.create_block_with_text(&text);
            executor.document.add_root_block_to_page(&page, block);
            if index + 1 == TASKS {
                last_task = Some(block);
            }
        }
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        let accessible = executor
            .collect_tasks_overview_projection()
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    crate::core::view_mode::TasksOverviewProjectionRow::Task { .. }
                )
            })
            .count();
        assert_eq!(
            accessible, TASKS,
            "the compact cockpit must retain all tasks"
        );

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(WIDTH, HEIGHT)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, WIDTH, HEIGHT),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: usize::from(WIDTH),
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
        };
        draw(&mut terminal, &mut executor, &mut state);
        assert!(
            state.last_page_rows.iter().any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::StyledBacklinksHeader {
                    task_owner: Some(_),
                    compact_detail: Some(_),
                    ..
                }
            )),
            "38-column fixture must exercise compact owner details"
        );
        assert!(!state.running_duration_targets.is_empty());
        assert!(state.running_duration_targets.len() < usize::from(HEIGHT));
        let last_task = last_task.expect("fixture includes its final task");
        let last_task_row = state
            .last_page_rows
            .iter()
            .position(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == last_task
                )
            })
            .expect("last task must remain in the visual projection");
        assert!(
            !state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == last_task)
        );
        state.viewport.set_scroll_offset(last_task_row);
        draw(&mut terminal, &mut executor, &mut state);
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == last_task)
        );
        state.viewport.set_scroll_offset(0);
        draw(&mut terminal, &mut executor, &mut state);
        assert!(
            !state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == last_task)
        );
        let projection_rebuilds = executor.tasks_overview_projection_rebuild_count.get();
        let visual_builds = state.tasks_overview_visual_rows_build_count;
        let mut warm_paint_samples = Vec::with_capacity(SAMPLES);
        let mut due_poll_paint_samples = Vec::with_capacity(SAMPLES);
        let mut width_change_samples = 0;
        let mut same_width_samples = 0;
        let mut geometry_change_samples = 0;
        let mut same_width_projection_rebuilds = 0;
        let mut width_change_projection_rebuilds = 0;
        for _ in 0..SAMPLES {
            let started = Instant::now();
            draw(&mut terminal, &mut executor, &mut state);
            warm_paint_samples.push(started.elapsed().as_nanos());
        }
        let mut pending = None;
        let mut now = state
            .running_duration_next_due
            .expect("visible compact tasks have a refresh deadline");
        for _ in 0..SAMPLES {
            state.render_clock_override = Some(now);
            let prior_widths = state
                .running_duration_targets
                .iter()
                .map(|target| target.display.width())
                .collect::<Vec<_>>();
            let prior_row_count = state.last_page_rows.len();
            let prior_projection_builds = executor.tasks_overview_projection_rebuild_count.get();
            let started = Instant::now();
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
            assert!(gate.duration_repaint_requested);
            let width_changed = prior_widths
                .iter()
                .copied()
                .zip(
                    state
                        .running_duration_targets
                        .iter()
                        .map(|target| target.display.width()),
                )
                .any(|(before, after)| before != after);
            draw(&mut terminal, &mut executor, &mut state);
            if width_changed {
                width_change_samples += 1;
                width_change_projection_rebuilds +=
                    executor.tasks_overview_projection_rebuild_count.get()
                        - prior_projection_builds;
            } else {
                same_width_samples += 1;
                same_width_projection_rebuilds +=
                    executor.tasks_overview_projection_rebuild_count.get()
                        - prior_projection_builds;
            }
            if state.last_page_rows.len() != prior_row_count {
                geometry_change_samples += 1;
            }
            due_poll_paint_samples.push(started.elapsed().as_nanos());
            now += chrono::Duration::minutes(1);
        }
        assert_eq!(
            executor.tasks_overview_projection_rebuild_count.get() - projection_rebuilds,
            0,
            "compact duration ticks must not reproject all tasks"
        );
        assert_eq!(same_width_projection_rebuilds, 0);
        assert_eq!(state.tasks_overview_visual_rows_build_count, visual_builds);
        let accessible_after = executor
            .collect_tasks_overview_projection()
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    crate::core::view_mode::TasksOverviewProjectionRow::Task { .. }
                )
            })
            .count();
        assert_eq!(accessible_after, TASKS);
        warm_paint_samples.sort_unstable();
        due_poll_paint_samples.sort_unstable();
        eprintln!(
            "large_compact_workspace_measurement profile=optimized-test opt_level=3 debug_assertions=true width={WIDTH} height={HEIGHT} tasks={TASKS} boundary_samples={SAMPLES} width_change_samples={width_change_samples} same_width_samples={same_width_samples} same_width_projection_rebuilds={same_width_projection_rebuilds} width_change_projection_rebuilds={width_change_projection_rebuilds} geometry_change_samples={geometry_change_samples} warm_paint_median_us={} warm_paint_max_us={} due_poll_paint_median_us={} due_poll_paint_max_us={} projection_rebuilds=0 budgets_ms=16/50",
            warm_paint_samples[SAMPLES / 2] / 1_000,
            warm_paint_samples[SAMPLES - 1] / 1_000,
            due_poll_paint_samples[SAMPLES / 2] / 1_000,
            due_poll_paint_samples[SAMPLES - 1] / 1_000,
        );
    }

    #[test]
    fn wide_table_duration_growth_reflows_cached_rows_without_projection_rebuild() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Width growth");
        executor.document.get_or_create_page("Width growth".into());
        let task = executor
            .document
            .create_block_with_text("DOING boundary task\ntime:: 2026-11-11T09:00:00+00:00");
        executor.document.add_root_block_to_page(&page, task);
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(task),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        // An ASCII bullet keeps byte and cell offsets of painted rows equal.
        config.visual.standard_bullet = "* ".to_string();
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 60, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 60,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(60)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
        };
        let before = draw(&mut terminal, &mut executor, &mut state);
        let before_count = state.last_page_rows.len();
        let before_builds = state.tasks_overview_visual_rows_build_count;
        let before_projections = executor.tasks_overview_projection_rebuild_count.get();
        let before_columns = state
            .last_page_rows
            .iter()
            .find_map(|row| match row {
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.block_id == task =>
                {
                    content.task_table.as_deref()
                }
                _ => None,
            })
            .expect("wide viewport should use the table layout")
            .clone();
        assert!(before.iter().any(|row| row.contains("boundary task")));
        assert!(
            before
                .iter()
                .any(|row| row.contains("Task") && row.contains("Time"))
        );

        executor.set_clock_for_tests(
            running_duration_hour_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_hour_boundary());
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
        assert!(gate.duration_repaint_requested);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.iter().any(|row| row.contains("boundary task")));
        let task_row_index = state
            .last_page_rows
            .iter()
            .position(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == task
                )
            })
            .unwrap();
        let columns = match &state.last_page_rows[task_row_index] {
            crate::ui::renderer::PageVisualRow::Content(content) => {
                content.task_table.as_deref().unwrap()
            }
            _ => unreachable!(),
        };
        let target = state
            .running_duration_targets
            .iter()
            .find(|target| target.block_id == task)
            .unwrap();
        assert!(target.display.ends_with("1h 1m"), "{}", target.display);
        assert_eq!(columns.trailing[1].text, target.display);
        assert!(columns.trailing[1].width >= target.display.width());
        assert_eq!(state.last_page_rows.len(), before_count);
        assert_eq!(state.tasks_overview_visual_rows_build_count, before_builds);
        assert_eq!(
            executor.tasks_overview_projection_rebuild_count.get(),
            before_projections
        );
        let header_row = state
            .last_page_rows
            .iter()
            .find_map(|row| match row {
                crate::ui::renderer::PageVisualRow::BacklinksHeader { text, .. }
                    if text.contains("Task") && text.contains("Time") =>
                {
                    Some(text)
                }
                _ => None,
            })
            .unwrap();
        let task_x = 2 + columns.leading_width();
        let time_x = task_x + columns.task_width + 1 + columns.trailing[0].width + 1;
        assert_eq!(header_row.find("Task"), Some(task_x));
        assert_eq!(header_row.find("Time"), Some(time_x));
        let painted = after
            .iter()
            .find(|row| row.contains("boundary task"))
            .unwrap();
        assert_eq!(painted.find(&target.display), Some(time_x));
        assert_eq!(before_columns.trailing.len(), 3);
        assert_eq!(
            columns.trailing.len(),
            2,
            "Source should be omitted before compact fallback"
        );
        let source_omission_gain = before_columns.trailing[2].width + 1;
        assert_eq!(
            columns.task_width,
            before_columns.task_width
                - (columns.trailing[1].width - before_columns.trailing[1].width)
                + source_omission_gain
        );
    }

    #[test]
    fn idle_gate_refreshes_active_compact_cockpit_detail_only_viewport() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Compact running task");
        executor
            .document
            .get_or_create_page("Compact running task".into());
        let task = executor.document.create_block_with_text(
            "DOING A deliberately long compact task title that wraps well beyond the viewport height\ntime:: 2026-11-11T10:00:00+00:00",
        );
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(task),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before_start());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(18, 1)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 18, 1),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 18,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(18)
                .map(|row| {
                    row.iter()
                        .map(|cell| cell.symbol())
                        .collect::<String>()
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
        };
        let _initial_rows = draw(&mut terminal, &mut executor, &mut state);
        let detail_index = state
            .last_page_rows
            .iter()
            .position(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::StyledBacklinksHeader {
                        task_owner: Some(owner), compact_time_range: Some(_), ..
                    } if *owner == task
                )
            })
            .expect("compact Time detail should be present");
        assert!(
            state.last_page_rows[..detail_index]
                .iter()
                .any(|row| matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
                )),
            "task title must wrap before the detail"
        );
        let non_time_index = state
            .last_page_rows
            .iter()
            .position(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::StyledBacklinksHeader {
                        task_owner: Some(owner), compact_time_range: None, ..
                    } if *owner == task
                )
            })
            .expect("non-Time compact detail row");
        state.wheel_scroll_suppressed_target =
            crate::app::main_loop_helpers::current_scroll_follow_target(&executor);
        state.last_scroll_at = Some(std::time::Instant::now());
        state.viewport.set_scroll_offset(non_time_index);
        let non_time_paint = draw(&mut terminal, &mut executor, &mut state);
        assert!(non_time_paint[0].contains("Priority"), "{non_time_paint:?}");
        assert!(state.running_duration_targets.is_empty());
        assert_eq!(state.running_duration_next_due, None);
        executor.set_clock_for_tests(
            running_duration_second_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_second_boundary());
        let mut pending = None;
        let no_time_repaint = poll_event_gate_with_event_source(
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
        assert!(!no_time_repaint.duration_repaint_requested);
        executor.set_clock_for_tests(
            running_duration_before_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_before_start());
        state.viewport.set_scroll_offset(detail_index);
        let before = draw(&mut terminal, &mut executor, &mut state);
        let visible = &state.last_page_rows[state.viewport.scroll_offset()
            ..state
                .viewport
                .scroll_offset()
                .saturating_add(1)
                .min(state.last_page_rows.len())];
        assert!(
            !visible.iter().any(|row| matches!(row,
                crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
            )),
            "detail-only viewport unexpectedly contains task Content rows"
        );
        assert!(before[0].contains("Check"), "{before:?}");
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == task && target.warning)
        );
        let reuse_before = state.prepared_row_reuse_count;
        let unchanged = draw(&mut terminal, &mut executor, &mut state);
        assert_eq!(unchanged, before);
        assert!(state.prepared_row_reuse_count > reuse_before);
        let source = executor.document.get_block(&task).unwrap().text.to_string();
        let revision = executor.document.get_block(&task).unwrap().revision;
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        executor.set_clock_for_tests(
            running_duration_second_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_second_boundary());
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
        assert!(gate.duration_repaint_requested);
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            after.iter().any(|line| line.contains("1m")),
            "{after:?}; targets={:?}; offset={}; rows={:?}",
            state
                .running_duration_targets
                .iter()
                .map(|target| (&target.display, target.warning))
                .collect::<Vec<_>>(),
            state.viewport.scroll_offset(),
            state.last_page_rows
        );
        let compact_after = after
            .iter()
            .flat_map(|line| line.chars())
            .filter(|character| !character.is_whitespace())
            .collect::<String>();
        assert_eq!(
            compact_after.matches("Checktimeentries").count(),
            0,
            "{after:?}"
        );
        assert_eq!(compact_after.matches("1m").count(), 1, "{after:?}");
        let visible_after = &state.last_page_rows[state.viewport.scroll_offset()
            ..state
                .viewport
                .scroll_offset()
                .saturating_add(1)
                .min(state.last_page_rows.len())];
        assert!(
            !visible_after.iter().any(|row| matches!(row,
                crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
            )),
            "updated viewport must remain detail-only"
        );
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

    #[test]
    fn idle_gate_refreshes_active_cockpit_running_duration() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Running task");
        executor.document.get_or_create_page("Running task".into());
        let task = executor
            .document
            .create_block_with_text(
                "DOING Compare A > B with a boundary-filling task title and continuation text\ntime:: 2026-11-11T09:00:00+00:00 / 2026-11-11T09:59:30+00:00\ntime:: 2026-11-11T09:59:30+00:00",
            );
        executor.document.add_root_block_to_page(&page, task);
        let second_task = executor
            .document
            .create_block_with_text("DOING offset\ntime:: 2026-11-11T09:59:01+00:00");
        executor.document.add_root_block_to_page(&page, second_task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(second_task),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        // An ASCII bullet keeps byte and cell offsets of painted rows equal.
        config.visual.standard_bullet = "* ".to_string();
        config.visual.time_tracking.running_color = ratatui::style::Color::Magenta;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(49, 20)).unwrap();
        let draw_config = config.clone();
        let draw_with_height = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                                executor: &mut CommandExecutor,
                                state: &mut AppRuntimeState,
                                height: u16| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 49, height),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 49,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            draw_with_height(terminal, executor, state, 20)
        };
        let painted_text_has_fg = |terminal: &ratatui::Terminal<ratatui::backend::TestBackend>,
                                   fragment: &str,
                                   color: ratatui::style::Color| {
            terminal.backend().buffer().content().chunks(49).any(|row| {
                let text = row.iter().map(|cell| cell.symbol()).collect::<String>();
                text.find(fragment).is_some_and(|start| {
                    let cell_start = text[..start].chars().count();
                    row[cell_start..cell_start + fragment.len()]
                        .iter()
                        .all(|cell| cell.fg == color)
                })
            })
        };
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            state.last_page_rows.iter().any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.block_id == task
                        && content.task_table.as_ref().is_some_and(|columns| columns.trailing.len() == 2)
            )),
            "width 45 must select the no-Source table layout: {before}"
        );
        let header = state
            .last_page_rows
            .iter()
            .find_map(|row| match row {
                crate::ui::renderer::PageVisualRow::BacklinksHeader { text, .. }
                    if text.contains("Status") && text.contains("Time") =>
                {
                    Some(text)
                }
                _ => None,
            })
            .expect("table header must be present");
        assert!(before.contains(header), "header must be painted: {before}");
        let painted_rows = terminal
            .backend()
            .buffer()
            .content()
            .chunks(49)
            .collect::<Vec<_>>();
        let row_text = |row: &[ratatui::buffer::Cell]| {
            row.iter().map(|cell| cell.symbol()).collect::<String>()
        };
        let header_painted = painted_rows
            .iter()
            .find(|row| row_text(row).contains("Status") && row_text(row).contains("Time"))
            .expect("painted table header");
        let header_task_x = row_text(header_painted).find("Task").unwrap();
        let first_task_row = painted_rows
            .iter()
            .find(|row| row_text(row).contains("DOING") && row_text(row).contains("Compare"))
            .expect("painted first task row");
        let continuation_row = painted_rows
            .iter()
            .find(|row| row_text(row).contains("boundary-filling"))
            .expect("painted task continuation");
        // The task text starts after the bullet of the Task column.
        let bullet_width =
            unicode_width::UnicodeWidthStr::width(config.visual.standard_bullet.as_str());
        assert_eq!(
            row_text(first_task_row).find("Compare"),
            Some(header_task_x + bullet_width)
        );
        assert_eq!(
            row_text(continuation_row).find("boundary-filling"),
            Some(header_task_x + bullet_width)
        );
        assert!(
            state.running_duration_targets.len() >= 2,
            "rows={:?}",
            state
                .last_page_rows
                .iter()
                .filter_map(|row| match row {
                    crate::ui::renderer::PageVisualRow::Content(content) => Some((
                        content.block_id,
                        content.kind,
                        content.text.to_string(),
                        content.task_table.is_some()
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == task)
        );
        assert!(
            state
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == second_task)
        );
        assert!(before.contains("boundary-filling"), "{before}");
        assert!(before.contains("continuation text"), "{before}");
        assert!(before.contains("> 1h"), "{before}");
        assert!(before.contains("1m"), "{before}");
        let source_before = executor.document.get_block(&task).unwrap().text.to_string();
        let source_b_before = executor
            .document
            .get_block(&second_task)
            .unwrap()
            .text
            .to_string();
        let revision_before = executor.document.get_block(&task).unwrap().revision;
        let revision_b_before = executor.document.get_block(&second_task).unwrap().revision;
        let generation_before = executor.document.workspace_generation();
        let undo_before = executor.undo_stack_len();
        let mut pending = None;
        let idle = poll_event_gate_with_event_source(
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
        assert!(idle.should_continue_without_render);
        let visual_builds_before_width_change = state.tasks_overview_visual_rows_build_count;
        let minute_boundary = running_duration_hour_boundary();
        executor.set_clock_for_tests(
            running_duration_hour_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(minute_boundary);
        let boundary = poll_event_gate_with_event_source(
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
        assert!(!boundary.should_continue_without_render);
        assert!(boundary.duration_repaint_requested);
        assert!(
            boundary.polled_event.is_none(),
            "duration refresh must be input-free"
        );
        let should_render = crate::app::runtime::runner::should_render_after_gate(
            true,
            boundary.polled_event.is_some(),
            boundary.file_events_processed,
            boundary.git_status_updated,
            false,
            state.inline_image_followup_render_pending,
            boundary.duration_repaint_requested,
        );
        assert!(
            should_render,
            "runner render decision dropped the duration repaint"
        );
        let after = if should_render {
            draw(&mut terminal, &mut executor, &mut state)
        } else {
            String::new()
        };
        assert!(after.contains("1h 1m"), "{after}");
        assert!(
            state.tasks_overview_visual_rows_build_count > visual_builds_before_width_change,
            "width change must rebuild cached visual layout"
        );
        assert!(
            !state.last_page_rows.iter().any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.task_table.is_some()
            )),
            "increased Time width must fall back to compact before painting: {after}"
        );
        let after_flat = after
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>();
        assert!(
            after_flat.contains("boundary-fillingtasktitleandcontinuationtext"),
            "{after}"
        );
        let title_without_layout_spaces = after
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>();
        assert!(
            title_without_layout_spaces.contains("DOINGCompareA>B"),
            "{after}"
        );
        assert!(
            painted_text_has_fg(&terminal, "1h 1m", ratatui::style::Color::Magenta),
            "{after}; styles={:?}",
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(47)
                .filter(|row| row
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .contains("1h 1m"))
                .map(|row| row
                    .iter()
                    .map(|cell| (cell.symbol(), cell.fg))
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>()
        );
        let task_a_row = state
            .last_page_rows
            .iter()
            .position(|row| {
                matches!(
                    row,
                    crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
                )
            })
            .expect("task A row after geometry rebuild");
        assert_eq!(executor.editor_mode().selected_block(), Some(second_task));
        let task_b_row = state.last_page_rows.iter().position(|row| matches!(
            row,
            crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == second_task
        )).expect("selected task B row after geometry rebuild");
        assert!(task_b_row > task_a_row, "{after}");
        assert!(
            task_b_row >= state.viewport.scroll_offset()
                && task_b_row < state.viewport.scroll_offset() + 20,
            "scroll-follow must keep selected task B visible: offset={} row={task_b_row}; {after}",
            state.viewport.scroll_offset()
        );
        let painted_b = terminal
            .backend()
            .buffer()
            .content()
            .chunks(47)
            .find(|row| {
                row.iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .contains("DOING offset")
            })
            .expect("selected B must be painted");
        let b_text = painted_b
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        let b_start = b_text.find("DOING offset").unwrap();
        assert!(
            painted_b[b_start..b_start + 3]
                .iter()
                .all(|cell| cell.bg == config.visual.selection_bg),
            "selected task B status lost its painted highlight after task A rewrapped: {b_text:?}"
        );
        assert!(
            after_flat.contains("Source:Runningtask"),
            "compact source suffix was clipped or overlapped: {after}"
        );
        assert_eq!(after.matches("> 2m").count(), 1, "{after}");
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_before
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision_before
        );
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
        let visual_builds_before_same_width_refresh = state.tasks_overview_visual_rows_build_count;
        executor.set_clock_for_tests(
            running_duration_same_width_next,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_same_width_next());
        let second_boundary = poll_event_gate_with_event_source(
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
        assert!(!second_boundary.should_continue_without_render);
        let second_after = draw(&mut terminal, &mut executor, &mut state);
        assert!(second_after.contains("> 3m"), "{second_after}");
        assert_eq!(
            state.tasks_overview_visual_rows_build_count, visual_builds_before_same_width_refresh,
            "same-width minute refresh must not rebuild cockpit visual rows"
        );
        let visual_builds_after_refresh = state.tasks_overview_visual_rows_build_count;
        let unchanged = poll_event_gate_with_event_source(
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
        assert!(unchanged.should_continue_without_render);
        assert_eq!(
            state.tasks_overview_visual_rows_build_count,
            visual_builds_after_refresh
        );

        executor.set_clock_for_tests(
            running_duration_before_start,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_before_start());
        let backwards = poll_event_gate_with_event_source(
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
        assert!(!backwards.should_continue_without_render);
        let future_warning = draw(&mut terminal, &mut executor, &mut state);
        assert!(
            future_warning.contains("Check time entries"),
            "full warning text must remain visible: {future_warning}"
        );
        assert!(painted_text_has_fg(
            &terminal,
            "Check time entries",
            ratatui::style::Color::Yellow
        ));

        executor.set_clock_for_tests(
            running_duration_hour_boundary,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_hour_boundary());
        let forwards = poll_event_gate_with_event_source(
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
        assert!(!forwards.should_continue_without_render);
        let forward_paint = draw(&mut terminal, &mut executor, &mut state);
        assert!(painted_text_has_fg(
            &terminal,
            "1h 1m",
            ratatui::style::Color::Magenta
        ));
        assert!(forward_paint.contains("1h 1m"), "{forward_paint}");
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_before
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision_before
        );
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));

        let assert_selected_mapping =
            |terminal: &ratatui::Terminal<ratatui::backend::TestBackend>,
             state: &AppRuntimeState,
             expected_block: crate::core::document::BlockId,
             painted_fragment: &str| {
                let physical_row = state
                    .last_page_rows
                    .iter()
                    .position(|row| {
                        matches!(
                            row,
                            crate::ui::renderer::PageVisualRow::Content(content)
                                if content.block_id == expected_block
                        )
                    })
                    .expect("selected source block must map to an actual painted row");
                let screen_row = physical_row
                    .checked_sub(state.viewport.scroll_offset())
                    .expect("selected row must be at or below the current scroll offset");
                assert!(screen_row < state.last_viewport_area.height as usize);
                let cells = terminal
                    .backend()
                    .buffer()
                    .content()
                    .chunks(47)
                    .nth(screen_row)
                    .expect("selected source row must be in the terminal buffer");
                let text = cells.iter().map(|cell| cell.symbol()).collect::<String>();
                let start = text
                    .find(painted_fragment)
                    .expect("selected source text must be painted on its mapped row");
                let status = text.find("DOING").expect("task status should be painted");
                assert!(
                    cells[status..status + "DOING".len()]
                        .iter()
                        .all(|cell| cell.bg == config.visual.selection_bg),
                    "selected task row lost its highlight: {text:?}"
                );
                assert!(start < text.len());
                screen_row
            };

        let short_paint = draw_with_height(&mut terminal, &mut executor, &mut state, 4);
        assert!(short_paint.contains("DOING offset"), "{short_paint}");
        assert_eq!(state.last_viewport_area.height, 4);
        let mut displayed_task_ids = state
            .last_page_rows
            .iter()
            .filter_map(|row| match row {
                crate::ui::renderer::PageVisualRow::Content(content) => Some(content.block_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        displayed_task_ids.dedup();
        assert_eq!(displayed_task_ids, [task, second_task]);
        let b_screen_row = assert_selected_mapping(&terminal, &state, second_task, "DOING offset");
        assert!(
            state.viewport.scroll_offset() > 0,
            "short viewport should scroll-follow selected B"
        );
        assert!(b_screen_row < 4);

        assert!(
            executor
                .execute(crate::core::commands::Command::SelectPrevBlock)
                .success
        );
        assert_eq!(executor.editor_mode().selected_block(), Some(task));
        let a_paint = draw_with_height(&mut terminal, &mut executor, &mut state, 4);
        assert!(a_paint.contains("Compare"), "{a_paint}");
        assert_selected_mapping(&terminal, &state, task, "Compare");

        assert!(
            executor
                .execute(crate::core::commands::Command::SelectNextBlock)
                .success
        );
        assert_eq!(executor.editor_mode().selected_block(), Some(second_task));
        let b_paint = draw_with_height(&mut terminal, &mut executor, &mut state, 4);
        assert!(b_paint.contains("DOING offset"), "{b_paint}");
        assert_selected_mapping(&terminal, &state, second_task, "DOING offset");
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_before
        );
        assert_eq!(
            executor
                .document
                .get_block(&second_task)
                .unwrap()
                .text
                .to_string(),
            source_b_before
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision_before
        );
        assert_eq!(
            executor.document.get_block(&second_task).unwrap().revision,
            revision_b_before
        );
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn table_duration_refresh_keeps_continuation_time_cells_blank() {
        fn initial_time() -> chrono::DateTime<chrono::Utc> {
            chrono::DateTime::parse_from_rfc3339("2026-11-11T10:01:31Z")
                .unwrap()
                .to_utc()
        }
        fn same_width_time() -> chrono::DateTime<chrono::Utc> {
            chrono::DateTime::parse_from_rfc3339("2026-11-11T10:02:31Z")
                .unwrap()
                .to_utc()
        }
        fn wider_time() -> chrono::DateTime<chrono::Utc> {
            chrono::DateTime::parse_from_rfc3339("2026-11-11T11:01:31Z")
                .unwrap()
                .to_utc()
        }

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(initial_time, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let page = crate::core::document::PageKey::from_name("Long source page");
        executor
            .document
            .get_or_create_page("Long source page".into());
        let title = "DOING This is a deliberately long task title that wraps onto a continuation row and must remain complete across live duration refreshes without sacrificing any text";
        let task = executor
            .document
            .create_block_with_text(&format!("{title}\ntime:: 2026-11-11T01:00:00+00:00"));
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        // An ASCII bullet keeps byte and cell offsets of painted rows equal.
        config.visual.standard_bullet = "* ".to_string();
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.render_clock_override = Some(initial_time());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(121, 20)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 121, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &draw_config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 121,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(121)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
        };
        let assert_table_time = |painted: &[String],
                                 state: &AppRuntimeState,
                                 expected_time: &str| {
            let task_rows = state
                .last_page_rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| match row {
                    crate::ui::renderer::PageVisualRow::Content(content)
                        if content.block_id == task && content.task_table.is_some() =>
                    {
                        Some((index, content))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(
                task_rows.len() >= 2,
                "task must have wrapped continuation rows"
            );
            assert_eq!(task_rows[0].1.line_index, 0);
            assert!(task_rows.iter().skip(1).all(|(_, row)| row.line_index > 0));

            let header = state
                .last_page_rows
                .iter()
                .find_map(|row| match row {
                    crate::ui::renderer::PageVisualRow::BacklinksHeader { text, .. }
                        if text.contains("Task") && text.contains("Time") =>
                    {
                        Some(text)
                    }
                    _ => None,
                })
                .expect("table header");
            let time_x = header.find("Time").expect("Time header position");
            let task_x = header.find("Task").expect("Task header position");
            let source_x = header.find("Source").expect("Source header position");
            let columns = task_rows[0].1.task_table.as_deref().unwrap();
            let time_width = columns.trailing[1].width;
            assert!(columns.trailing[1].text.starts_with("> "));
            assert!(columns.trailing[2].text.contains("Long source page"));

            let first_screen_row = task_rows[0]
                .0
                .checked_sub(state.viewport.scroll_offset())
                .expect("first task row is in viewport");
            let first_text = &painted[first_screen_row];
            // The text follows the two-cell bullet of the Task column.
            assert_eq!(first_text.find("This is a deliberately"), Some(task_x + 2));
            assert_eq!(
                first_text.find(expected_time),
                Some(time_x),
                "first task row paint={first_text:?}, time_x={time_x}, task_rows={:?}",
                task_rows
                    .iter()
                    .map(|(_, row)| (row.line_index, row.text.as_ref()))
                    .collect::<Vec<_>>()
            );
            assert_eq!(first_text.find("Long source page"), Some(source_x));
            assert_eq!(
                first_text[time_x..time_x + time_width].trim_end(),
                expected_time
            );

            for (row_index, row) in task_rows.iter().skip(1) {
                let columns = row.task_table.as_deref().unwrap();
                assert!(columns.trailing[1].text.is_empty());
                let screen_row = row_index
                    .checked_sub(state.viewport.scroll_offset())
                    .expect("continuation row is in viewport");
                assert!(
                    painted[screen_row][time_x..time_x + time_width]
                        .trim()
                        .is_empty()
                );
            }

            let rendered_title = task_rows
                .iter()
                .map(|(_, row)| row.text.as_ref())
                .collect::<String>()
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>();
            let expected_title = title
                .strip_prefix("DOING ")
                .expect("test task has a status prefix")
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>();
            assert!(
                rendered_title.contains(&expected_title),
                "rendered Task text was incomplete: rendered={rendered_title:?}, expected={expected_title:?}"
            );
        };

        let initial_paint = draw(&mut terminal, &mut executor, &mut state);
        assert_table_time(&initial_paint, &state, "> 9h 2m");
        let initial_task_rows = state
            .last_page_rows
            .iter()
            .filter_map(|row| match row {
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.block_id == task && content.task_table.is_some() =>
                {
                    Some(content)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let initial_task_width = initial_task_rows[0]
            .task_table
            .as_deref()
            .unwrap()
            .task_width;
        let widest_task_line = initial_task_rows
            .iter()
            .map(|row| row.text.chars().count())
            .max()
            .unwrap();
        assert!(
            widest_task_line < initial_task_width,
            "width growth must use cached table reflow: line={widest_task_line} task_width={initial_task_width} rows={:?}",
            initial_task_rows
                .iter()
                .map(|row| (row.text.chars().count(), row.text.as_ref()))
                .collect::<Vec<_>>()
        );
        let source_before = executor.document.get_block(&task).unwrap().text.to_string();
        let revision_before = executor.document.get_block(&task).unwrap().revision;
        let generation_before = executor.document.workspace_generation();
        let undo_before = executor.undo_stack_len();
        let mut pending = None;
        let mut refresh_at = |now: fn() -> chrono::DateTime<chrono::Utc>,
                              executor: &mut CommandExecutor,
                              state: &mut AppRuntimeState| {
            executor.set_clock_for_tests(now, chrono::FixedOffset::east_opt(0).unwrap());
            executor.set_tasks_overview_timezone_for_tests(utc_offset);
            state.render_clock_override = Some(now());
            poll_event_gate_with_event_source(
                &mut config,
                Path::new("/tmp"),
                executor,
                state,
                &link_index,
                None,
                &mut pending,
                Duration::from_millis(100),
                true,
                &InlineImageRenderMachine::Disabled,
                |_| Ok(false),
                || unreachable!(),
            )
            .unwrap()
        };

        let same_width = refresh_at(same_width_time, &mut executor, &mut state);
        assert!(same_width.duration_repaint_requested);
        let same_width_paint = draw(&mut terminal, &mut executor, &mut state);
        assert_table_time(&same_width_paint, &state, "> 9h 3m");

        let builds_before_width_growth = state.tasks_overview_visual_rows_build_count;
        let width_change = refresh_at(wider_time, &mut executor, &mut state);
        assert!(width_change.duration_repaint_requested);
        let width_change_paint = draw(&mut terminal, &mut executor, &mut state);
        assert_table_time(&width_change_paint, &state, "> 10h 2m");
        assert_eq!(
            state.tasks_overview_visual_rows_build_count, builds_before_width_growth,
            "Time-column growth should reflow cached rows without rebuilding projections"
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_before
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision_before
        );
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn quiet_gate_refreshes_prepared_inactive_reference_cockpit() {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneViewState, ViewState, ViewTarget};

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("Inactive running");
        executor
            .document
            .get_or_create_page("Inactive running".into());
        let task = executor
            .document
            .create_block_with_text("DOING running\ntime:: 2026-11-11T09:59:00+00:00");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        executor.pane_state.set_reference(PaneViewState::new(
            ViewTarget::TasksOverview,
            ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            ),
        ));
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.reference_pane_visible = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_config = config.clone();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal.draw(|frame| {
                let pane = executor.pane_state.reference().unwrap().clone();
                state.with_pane_render_state(crate::core::view_state::PaneId::Reference, |state| {
                    executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame, ratatui::layout::Rect::new(0, 0, 100, 20),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &draw_config, workspace_dir: Path::new("/tmp"), current_wrap_width: 100,
                                allow_prepared_rows_reuse: true, source_reveal_block: None,
                                inline_image_machine: &InlineImageRenderMachine::Disabled,
                                link_index: &link_index,
                                executor, runtime_state: state,
                            },
                        );
                    });
                });
            }).unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let before = draw(&mut terminal, &mut executor, &mut state);
        assert!(before.contains("> 1m"), "{before}");
        assert!(state.reference_pane_render.prepared_rows_key.is_some());
        assert!(
            state
                .reference_pane_render
                .running_duration_targets
                .iter()
                .any(|target| target.block_id == task)
        );
        let source_before = executor.document.get_block(&task).unwrap().text.to_string();
        let revision_before = executor.document.get_block(&task).unwrap().revision;
        let generation_before = executor.document.workspace_generation();
        let undo_before = executor.undo_stack_len();
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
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
        assert!(!gate.should_continue_without_render);
        assert!(state.reference_pane_render.prepared_rows_key.is_none());
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains("> 2m"), "{after}");
        assert_ne!(before, after);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            source_before
        );
        assert_eq!(
            executor.document.get_block(&task).unwrap().revision,
            revision_before
        );
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn quiet_gate_refreshes_prepared_inactive_primary_cockpit() {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            running_duration_before,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let page = crate::core::document::PageKey::from_name("Inactive primary running");
        executor
            .document
            .get_or_create_page("Inactive primary running".into());
        let task = executor
            .document
            .create_block_with_text("DOING running\ntime:: 2026-11-11T09:59:00+00:00");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        let select = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        executor.pane_state.set_pane(
            PaneId::Primary,
            PaneViewState::new(
                ViewTarget::TasksOverview,
                ViewState::new(select.clone(), 0, None),
            ),
        );
        executor.pane_state.set_reference(PaneViewState::new(
            ViewTarget::SinglePage(page),
            ViewState::new(select, 0, None),
        ));
        executor.pane_state.set_active_pane(PaneId::Reference);
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.reference_pane_visible = true;
        state.render_clock_override = Some(running_duration_before());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_config = config.clone();
        let draw_primary = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                            executor: &mut CommandExecutor,
                            state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let pane = executor.pane_state.primary().clone();
                    state.with_pane_render_state(PaneId::Primary, |state| {
                        executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                            let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                                frame,
                                ratatui::layout::Rect::new(0, 0, 100, 20),
                                crate::app::runtime::render_cycle::TestViewportRenderContext {
                                    config: &draw_config,
                                    workspace_dir: Path::new("/tmp"),
                                    current_wrap_width: 100,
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
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let before = draw_primary(&mut terminal, &mut executor, &mut state);
        assert!(before.contains("> 1m"), "{before}");
        assert!(state.primary_pane_render.prepared_rows_key.is_some());
        executor.set_clock_for_tests(
            running_duration_after,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        state.render_clock_override = Some(running_duration_after());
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
        assert!(!gate.should_continue_without_render);
        assert!(state.primary_pane_render.prepared_rows_key.is_none());
        let after = draw_primary(&mut terminal, &mut executor, &mut state);
        assert!(after.contains("> 2m"), "{after}");
        assert_ne!(before, after);
    }

    #[test]
    fn inactive_split_cockpit_rebuilds_prepared_rows_after_quiet_day_rollover() {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneViewState, ViewState, ViewTarget};

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(
            || {
                chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                    .unwrap()
                    .and_hms_opt(0, 30, 0)
                    .unwrap()
                    .and_utc()
            },
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        let page = crate::core::document::PageKey::from_name("Inactive midnight task");
        executor
            .document
            .get_or_create_page("Inactive midnight task".into());
        let task = executor
            .document
            .create_block_with_text("TODO tomorrow\ndue:: 2026-10-26");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        let active_mode = executor.editor_mode().clone();
        let active_view_mode = executor.view_mode.clone();
        executor.pane_state.set_reference(PaneViewState::new(
            ViewTarget::TasksOverview,
            ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            ),
        ));

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.tasks_overview_reference_date =
            Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 25).expect("current day is valid"));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_inactive = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                             executor: &mut CommandExecutor,
                             state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let pane = executor
                        .pane_state
                        .reference()
                        .expect("reference pane exists")
                        .clone();
                    state.with_pane_render_state(
                        crate::core::view_state::PaneId::Reference,
                        |state| {
                            executor.with_render_pane_state(
                                &pane.target,
                                &pane.state,
                                |executor| {
                                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                                        frame,
                                        ratatui::layout::Rect::new(51, 0, 49, 20),
                                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                                            config: &config,
                                            workspace_dir: Path::new("/tmp"),
                                            current_wrap_width: 49,
                                            allow_prepared_rows_reuse: true,
                                            source_reveal_block: None,
                                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                                            link_index: &link_index,
                                            executor,
                                            runtime_state: state,
                                        },
                                    );
                                },
                            );
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };

        let before = draw_inactive(&mut terminal, &mut executor, &mut state);
        let upcoming = rust_i18n::t!("tasks_overview.group.upcoming").to_string();
        let today = rust_i18n::t!("tasks_overview.group.today").to_string();
        assert!(before.contains(&upcoming));
        assert!(!before.contains(&today));
        assert!(state.reference_pane_render.prepared_rows_key.is_some());
        let old_rows = Rc::clone(&state.reference_pane_render.last_page_rows);
        let document_before = executor.document.clone();
        let generation_before = executor.document.workspace_generation();
        let undo_before = executor.undo_stack_len();
        let page_count_before = executor.document.pages().count();
        let selected_before = executor.selected_block();

        assert!(state.reference_pane_render.prepared_rows_key.is_some());
        let same_day_rows = Rc::clone(&state.reference_pane_render.last_page_rows);
        executor.set_clock_for_tests(
            || {
                chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                    .unwrap()
                    .and_hms_opt(1, 30, 0)
                    .unwrap()
                    .and_utc()
            },
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        assert!(!tasks_overview_day_rollover(&mut executor, &mut state));
        assert!(state.reference_pane_render.prepared_rows_key.is_some());
        let same_day = draw_inactive(&mut terminal, &mut executor, &mut state);
        assert!(same_day.contains(&upcoming));
        assert!(Rc::ptr_eq(
            &same_day_rows,
            &state.reference_pane_render.last_page_rows
        ));

        executor.set_clock_for_tests(
            || {
                chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                    .unwrap()
                    .and_hms_opt(23, 30, 0)
                    .unwrap()
                    .and_utc()
            },
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        // The event-source seam forces the real quiet-poll branch without depending on a TTY.
        let mut pending_alt_escape = None;
        let mut gate_config = config.clone();
        let gate = poll_event_gate_with_event_source(
            &mut gate_config,
            Path::new("/tmp"),
            &mut executor,
            &mut state,
            &link_index,
            None,
            &mut pending_alt_escape,
            Duration::from_millis(1),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!("read_event is not called for a quiet poll"),
        )
        .expect("quiet poll gate should complete");
        assert!(!gate.should_continue_without_render);
        assert!(gate.polled_event.is_none());
        assert!(state.reference_pane_render.prepared_rows_key.is_none());
        let after = draw_inactive(&mut terminal, &mut executor, &mut state);
        assert!(after.contains(&today));
        assert!(!after.contains(&upcoming));
        assert!(state.reference_pane_render.prepared_rows_key.is_some());
        assert!(!Rc::ptr_eq(
            &old_rows,
            &state.reference_pane_render.last_page_rows
        ));
        assert_eq!(executor.view_mode, active_view_mode);
        assert_eq!(executor.editor_mode(), active_mode);
        assert_eq!(executor.selected_block(), selected_before);
        assert_eq!(executor.document.workspace_generation(), generation_before);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            document_before.get_block(&task).unwrap().text.to_string()
        );
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert_eq!(executor.document.pages().count(), page_count_before);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn non_cockpit_inactive_pane_keeps_prepared_rows_on_local_day_change() {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneViewState, ViewState};

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(before_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let target = executor.current_view_target();
        executor.pane_state.set_reference(PaneViewState::new(
            target.clone(),
            ViewState::new(
                EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            ),
        ));
        let config = AppConfig::default();
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.tasks_overview_reference_date =
            Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).expect("previous day is valid"));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        terminal
            .draw(|frame| {
                let pane = executor
                    .pane_state
                    .reference()
                    .expect("reference pane exists")
                    .clone();
                state.with_pane_render_state(crate::core::view_state::PaneId::Reference, |state| {
                    executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame,
                            ratatui::layout::Rect::new(51, 0, 49, 20),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &config,
                                workspace_dir: Path::new("/tmp"),
                                current_wrap_width: 49,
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
        let prepared_key = state.reference_pane_render.prepared_rows_key.clone();
        assert!(prepared_key.is_some());
        let old_rows = Rc::clone(&state.reference_pane_render.last_page_rows);

        executor.set_clock_for_tests(after_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        assert!(!tasks_overview_day_rollover(&mut executor, &mut state));
        assert!(state.reference_pane_render.prepared_rows_key == prepared_key);
        assert!(Rc::ptr_eq(
            &old_rows,
            &state.reference_pane_render.last_page_rows
        ));
    }

    #[test]
    fn inactive_primary_cockpit_refreshes_when_reference_pane_is_active() {
        use crate::core::commands::EditorMode;
        use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(before_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        let task_page = crate::core::document::PageKey::from_name("Primary inactive task");
        executor
            .document
            .get_or_create_page("Primary inactive task".into());
        let task = executor
            .document
            .create_block_with_text("TODO tomorrow\ndue:: 2027-01-01");
        executor.document.add_root_block_to_page(&task_page, task);
        executor.document.clear_all_dirty_flags();

        let reference_target = executor.current_view_target();
        let reference_state = ViewState::new(executor.editor_mode().clone(), 0, None);
        let cockpit_state = ViewState::new(
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        );
        executor.pane_state.set_pane(
            PaneId::Primary,
            PaneViewState::new(ViewTarget::TasksOverview, cockpit_state),
        );
        executor
            .pane_state
            .set_reference(PaneViewState::new(reference_target, reference_state));
        assert!(executor.pane_state.set_active_pane(PaneId::Reference));

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        state.tasks_overview_reference_date =
            Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 31).expect("previous day is valid"));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        let draw_inactive_primary =
            |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
             executor: &mut CommandExecutor,
             state: &mut AppRuntimeState| {
                terminal
                    .draw(|frame| {
                        let pane = executor.pane_state.primary().clone();
                        state.with_pane_render_state(PaneId::Primary, |state| {
                            executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                            let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                                frame,
                                ratatui::layout::Rect::new(0, 0, 49, 20),
                                crate::app::runtime::render_cycle::TestViewportRenderContext {
                                    config: &config,
                                    workspace_dir: Path::new("/tmp"),
                                    current_wrap_width: 49,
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
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
            };

        let before = draw_inactive_primary(&mut terminal, &mut executor, &mut state);
        let upcoming = rust_i18n::t!("tasks_overview.group.upcoming").to_string();
        let today = rust_i18n::t!("tasks_overview.group.today").to_string();
        assert!(before.contains(&upcoming));
        let old_rows = Rc::clone(&state.primary_pane_render.last_page_rows);
        assert!(state.primary_pane_render.prepared_rows_key.is_some());
        let active_view_mode = executor.view_mode.clone();
        let active_mode = executor.editor_mode().clone();
        let document = executor.document.clone();
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        let selected = executor.selected_block();

        executor.set_clock_for_tests(after_midnight, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(utc_offset);
        assert!(tasks_overview_day_rollover(&mut executor, &mut state));
        assert!(state.primary_pane_render.prepared_rows_key.is_none());
        let after = draw_inactive_primary(&mut terminal, &mut executor, &mut state);
        assert!(after.contains(&today));
        assert!(!after.contains(&upcoming));
        assert!(state.primary_pane_render.prepared_rows_key.is_some());
        assert!(!Rc::ptr_eq(
            &old_rows,
            &state.primary_pane_render.last_page_rows
        ));
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(executor.view_mode, active_view_mode);
        assert_eq!(executor.editor_mode(), active_mode);
        assert_eq!(executor.selected_block(), selected);
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            document.get_block(&task).unwrap().text.to_string()
        );
        assert_eq!(executor.undo_stack_len(), undo);
    }

    #[test]
    fn cockpit_timezone_override_can_model_dst_date_boundary() {
        fn at_dst_boundary() -> chrono::DateTime<chrono::Utc> {
            chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(0, 30, 0)
                .unwrap()
                .and_utc()
        }
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(index, 1000);
        assert!(executor.uses_local_tasks_overview_offset_for_tests());
        executor.set_clock_for_tests(at_dst_boundary, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        assert_eq!(
            executor.tasks_overview_options().reference_date,
            Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 25).unwrap())
        );
    }

    #[test]
    fn dst_rollover_renders_actual_berlin_day_without_mutating_document() {
        fn before_transition() -> chrono::DateTime<chrono::Utc> {
            chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(0, 30, 0)
                .unwrap()
                .and_utc()
        }
        fn after_transition() -> chrono::DateTime<chrono::Utc> {
            chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap()
                .and_utc()
        }
        fn stale_offset_wrong_day() -> chrono::DateTime<chrono::Utc> {
            chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(22, 30, 0)
                .unwrap()
                .and_utc()
        }
        fn local_midnight_passed() -> chrono::DateTime<chrono::Utc> {
            chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(23, 30, 0)
                .unwrap()
                .and_utc()
        }

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.set_clock_for_tests(before_transition, chrono::FixedOffset::east_opt(0).unwrap());
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
        let page = crate::core::document::PageKey::from_name("Berlin midnight");
        executor
            .document
            .get_or_create_page("Berlin midnight".into());
        let task = executor
            .document
            .create_block_with_text("TODO next day\ndue:: 2026-10-26");
        executor.document.add_root_block_to_page(&page, task);
        executor.document.clear_all_dirty_flags();
        assert!(
            executor
                .execute(crate::core::commands::Command::OpenTasksOverview)
                .success
        );
        let mut config = AppConfig::load_from_path(Path::new("/tmp/sinota-test-berlin-dst.toml"));
        config.reload.enabled = false;
        let mut state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        state.workspace_ready = true;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
        let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                    executor: &mut CommandExecutor,
                    state: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(0, 0, 80, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config: &config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 80,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: state,
                        },
                    );
                })
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let initial = draw(&mut terminal, &mut executor, &mut state);
        assert!(initial.contains(&rust_i18n::t!("tasks_overview.group.upcoming").to_string()));
        assert_eq!(state.tasks_overview_visual_rows_build_count, 4);
        let builds = executor.tasks_overview_projection_rebuild_count.get();
        let document = executor.document.clone();
        let generation = executor.document.workspace_generation();
        let undo = executor.undo_stack_len();
        let pages = executor.document.pages().count();

        for clock in [
            after_transition as fn() -> chrono::DateTime<chrono::Utc>,
            stale_offset_wrong_day,
        ] {
            executor.set_clock_for_tests(clock, chrono::FixedOffset::east_opt(0).unwrap());
            executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);
            assert!(!tasks_overview_day_rollover(&mut executor, &mut state));
            let _ = draw(&mut terminal, &mut executor, &mut state);
            assert_eq!(state.tasks_overview_visual_rows_build_count, 4);
            assert_eq!(
                executor.tasks_overview_projection_rebuild_count.get(),
                builds
            );
        }

        executor.set_clock_for_tests(
            local_midnight_passed,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        executor.set_tasks_overview_timezone_for_tests(simulated_berlin_offset);

        assert!(tasks_overview_day_rollover(&mut executor, &mut state));
        let after = draw(&mut terminal, &mut executor, &mut state);
        assert!(after.contains(&rust_i18n::t!("tasks_overview.group.today").to_string()));
        assert!(!after.contains(&rust_i18n::t!("tasks_overview.group.upcoming").to_string()));
        assert_eq!(state.tasks_overview_visual_rows_build_count, 8);
        assert_eq!(
            executor.tasks_overview_projection_rebuild_count.get(),
            builds + 4
        );
        assert_eq!(executor.document.workspace_generation(), generation);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            document.get_block(&task).unwrap().text.to_string()
        );
        assert_eq!(executor.undo_stack_len(), undo);
        assert_eq!(executor.document.pages().count(), pages);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }

    #[test]
    fn test_poll_event_gate_emits_synthetic_escape_after_timeout() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-event-loop-nonexistent.toml"));
        config.reload.enabled = false;
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let mut pending_alt_escape = Some(Instant::now() - Duration::from_millis(10));

        let result = poll_event_gate(
            &mut config,
            Path::new("/tmp"),
            &mut executor,
            &mut runtime_state,
            &link_index,
            None,
            &mut pending_alt_escape,
            Duration::from_millis(1),
            true,
            &InlineImageRenderMachine::Disabled,
        )
        .expect("poll_event_gate should succeed");

        assert!(result.synthetic_escape);
        assert!(matches!(result.polled_event, Some(Event::Key(_))));
        assert!(!result.should_continue_without_render);
    }

    #[test]
    fn test_discard_queued_mouse_scroll_events_discards_only_scroll_events() {
        let mut events = VecDeque::from(vec![
            Event::Mouse(crossterm::event::MouseEvent {
                kind: MouseEventKind::ScrollDown,
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            }),
            Event::Mouse(crossterm::event::MouseEvent {
                kind: MouseEventKind::ScrollUp,
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            }),
            Event::FocusGained,
        ]);
        let mut poll_results = VecDeque::from(vec![true, true, true, false]);

        let event = discard_queued_mouse_scroll_events_with(
            |_| Ok(poll_results.pop_front().unwrap_or(false)),
            || Ok(events.pop_front().expect("queued event")),
        )
        .expect("discard_queued_mouse_scroll_events_with should succeed");

        assert!(matches!(event, Some(Event::FocusGained)));
        assert!(events.is_empty());
    }

    #[test]
    fn test_discard_queued_mouse_scroll_events_returns_none_when_only_scrolls_are_queued() {
        let mut events = VecDeque::from(vec![Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        })]);
        let mut poll_results = VecDeque::from(vec![true, false]);

        let event = discard_queued_mouse_scroll_events_with(
            |_| Ok(poll_results.pop_front().unwrap_or(false)),
            || Ok(events.pop_front().expect("queued event")),
        )
        .expect("discard_queued_mouse_scroll_events_with should succeed");

        assert!(event.is_none());
        assert!(events.is_empty());
    }
}
