use super::*;

/// Physical viewport lines of the test terminal, trimmed of padding.
pub(super) fn painted_lines(
    terminal: &ratatui::Terminal<ratatui::backend::TestBackend>,
) -> Vec<String> {
    let buffer = terminal.backend().buffer();
    buffer
        .content()
        .chunks(usize::from(buffer.area.width))
        .map(|cells| {
            cells
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
                .trim()
                .to_string()
        })
        .collect()
}

pub(super) fn compact_lines(lines: &[String]) -> String {
    lines
        .concat()
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

/// Asserts that the wrapped derived value occupies exactly the given physical
/// lines, in order, and that none of its fragments is painted a second time.
pub(super) fn assert_single_wrapped_value(lines: &[String], fragments: &[&str], absent: &[&str]) {
    let start = lines
        .iter()
        .position(|line| line == fragments[0])
        .unwrap_or_else(|| panic!("missing {:?} in {lines:?}", fragments[0]));
    let painted = &lines[start..(start + fragments.len()).min(lines.len())];
    assert_eq!(painted, fragments, "wrapped value out of order: {lines:?}");
    let compact = compact_lines(lines);
    for fragment in fragments {
        assert_eq!(
            lines.iter().filter(|line| line == fragment).count(),
            1,
            "{fragment:?} must occupy one physical line: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.as_str() == *fragment)
                .count(),
            1,
            "{fragment:?} must occupy one physical line: {lines:?}"
        );
    }
    assert_eq!(
        compact.matches('>').count(),
        fragments.concat().matches('>').count(),
        "running marker duplicated: {lines:?}"
    );
    for token in absent {
        assert!(!compact.contains(token), "unexpected {token:?}: {lines:?}");
    }
}

#[test]
fn narrow_journal_wrapped_duration_refreshes_on_quiet_poll() {
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = crate::core::commands::CommandExecutor::new(Rc::clone(&link_index), 1000);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 11).unwrap();
    let name = crate::core::journal::format_journal_filename(date);
    let (_, task, _) = executor
        .document
        .ensure_page_with_root_block(&name)
        .unwrap();
    executor.document.get_block_mut(&task).unwrap().text = crate::core::text::TextBuffer::from_str(
        "DOING journal task\ntime:: 2026-11-11T09:59:00+00:00",
    );
    executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: crate::core::view_mode::DateRange::new(date, date),
    };
    let before_time = running_duration_before();
    executor.set_clock_for_tests(
        running_duration_before,
        chrono::FixedOffset::east_opt(0).unwrap(),
    );
    executor.document.clear_all_dirty_flags();
    let mut config = crate::core::config::AppConfig::default();
    config.reload.enabled = false;
    let mut state = crate::app::runtime::state::AppRuntimeState::new(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
    );
    state.workspace_ready = true;
    state.render_clock_override = Some(before_time);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(12, 30)).unwrap();
    let draw_config = config.clone();
    let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                executor: &mut crate::core::commands::CommandExecutor,
                state: &mut crate::app::runtime::state::AppRuntimeState| {
        terminal
            .draw(|frame| {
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
    let source = executor.document.get_block(&task).unwrap().text.to_string();
    let revision = executor.document.get_block(&task).unwrap().revision;
    let generation = executor.document.workspace_generation();
    let undo = executor.undo_stack_len();
    let before = draw(&mut terminal, &mut executor, &mut state);
    assert!(before.contains("Duration:>1m"), "{before}");
    assert_single_wrapped_value(
        &painted_lines(&terminal),
        &["Duration:", "> 1m"],
        &["Check"],
    );
    assert!(
        state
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
        "journal duration must occupy multiple physical rows"
    );
    assert_eq!(state.running_duration_targets.len(), 1);
    assert_eq!(state.running_duration_targets[0].block_id, task);
    assert_eq!(state.running_duration_targets[0].display, "> 1m");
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
    let after = draw(&mut terminal, &mut executor, &mut state);
    assert!(after.contains("Duration:>2m"), "{after}");
    assert_single_wrapped_value(
        &painted_lines(&terminal),
        &["Duration:", "> 2m"],
        &["Check", "1m"],
    );
    assert_ne!(before, after);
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
fn narrow_prepared_inactive_journal_refreshes_wrapped_duration_on_quiet_poll() {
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

    let source = executor.document.get_block(&task).unwrap().text.to_string();
    let revision = executor.document.get_block(&task).unwrap().revision;
    let generation = executor.document.workspace_generation();
    let undo = executor.undo_stack_len();
    let before = draw(&mut terminal, &mut executor, &mut state);
    assert!(before.contains("Duration:>1m"), "{before}");
    let before_lines = painted_lines(&terminal);
    assert_single_wrapped_value(&before_lines, &["Duration:", "> 1m"], &["Check"]);
    assert!(
        before.contains("time::2026-11-11"),
        "raw journal property missing: {before}"
    );
    assert!(state.reference_pane_render.prepared_rows_key.is_some());
    assert!(
        state
            .reference_pane_render
            .last_stream_rows
            .iter()
            .any(|row| matches!(
                row,
                crate::ui::renderer::StreamVisualRow::Content(content) if content.block_id == task
            )),
        "journal task is not in the inactive pane's prepared stream rows"
    );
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
    assert!(
        state
            .reference_pane_render
            .running_duration_targets
            .iter()
            .any(|target| { target.block_id == task && target.display == "> 1m" })
    );

    let reuse_before = state.prepared_row_reuse_count;
    let unchanged_clock = draw(&mut terminal, &mut executor, &mut state);
    assert!(
        unchanged_clock.contains("1m"),
        "unchanged prepared paint lost duration: {unchanged_clock}"
    );
    assert_eq!(painted_lines(&terminal), before_lines);
    assert!(
        state.prepared_row_reuse_count > reuse_before,
        "unchanged-clock draw did not reuse prepared rows"
    );
    assert!(
        state
            .reference_pane_render
            .running_duration_targets
            .iter()
            .any(|target| { target.block_id == task && target.display == "> 1m" })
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
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert!(state.reference_pane_render.prepared_rows_key.is_none());
    let after = draw(&mut terminal, &mut executor, &mut state);
    assert!(after.contains("Duration:>2m"), "{after}");
    assert_single_wrapped_value(
        &painted_lines(&terminal),
        &["Duration:", "> 2m"],
        &["Check", "1m"],
    );
    assert!(
        after.contains("time::2026-11-11"),
        "raw journal property disappeared: {after}"
    );
    assert_ne!(before, after);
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
fn inactive_compact_cockpit_detail_only_refreshes_after_boundary() {
    use crate::core::commands::EditorMode;
    use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};

    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = crate::core::commands::CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.set_clock_for_tests(
        running_duration_before,
        chrono::FixedOffset::east_opt(0).unwrap(),
    );
    executor.set_tasks_overview_timezone_for_tests(utc_offset);
    let page = crate::core::document::PageKey::from_name("Inactive cockpit task");
    executor
        .document
        .get_or_create_page("Inactive cockpit task".into());
    let task = executor.document.create_block_with_text(
        "DOING A long inactive cockpit task title wrapping over several lines\ntime:: 2026-11-11T09:59:30+00:00",
    );
    executor.document.add_root_block_to_page(&page, task);
    // Rows after the Time detail keep a detail-at-top offset within the
    // clamped scroll range (spec/40-rendering-pipeline.md §3.3).
    for index in 0..6 {
        let filler = executor
            .document
            .create_block_with_text(&format!("TODO Filler {index}"));
        executor.document.add_root_block_to_page(&page, filler);
    }
    executor.document.clear_all_dirty_flags();
    let select = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let primary = PaneViewState::new(
        ViewTarget::SinglePage(page),
        ViewState::new(select.clone(), 0, None),
    );
    let reference = PaneViewState::new(ViewTarget::TasksOverview, ViewState::new(select, 0, None));
    executor.pane_state =
        crate::core::view_state::PaneState::with_reference(primary, reference, PaneId::Primary);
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
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(18, 6)).unwrap();
    let draw_config = config.clone();
    let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                executor: &mut crate::core::commands::CommandExecutor,
                state: &mut crate::app::runtime::state::AppRuntimeState| {
        terminal
            .draw(|frame| {
                let pane = executor.pane_state.reference().unwrap().clone();
                state.with_pane_render_state(PaneId::Reference, |pane_state| {
                    pane_state.viewport.set_scroll_offset(pane.state.scroll_top);
                    executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame,
                            ratatui::layout::Rect::new(0, 0, 18, 6),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &draw_config,
                                workspace_dir: Path::new("/tmp"),
                                current_wrap_width: 18,
                                allow_prepared_rows_reuse: true,
                                source_reveal_block: None,
                                inline_image_machine: &InlineImageRenderMachine::Disabled,
                                link_index: &link_index,
                                executor,
                                runtime_state: pane_state,
                            },
                        );
                    });
                });
            })
            .unwrap();
        painted_lines(terminal)
    };
    let _ = draw(&mut terminal, &mut executor, &mut state);
    let detail = state
        .reference_pane_render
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
        .expect("inactive compact Time detail");
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = detail;
    executor.pane_state.set_reference(reference);
    let before = draw(&mut terminal, &mut executor, &mut state);
    let rows = &state.reference_pane_render.last_page_rows;
    let offset = state.reference_pane_render.viewport.scroll_offset();
    assert!(
        !rows[offset..offset.saturating_add(6).min(rows.len())]
            .iter()
            .any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
            ))
    );
    assert!(compact_lines(&before).contains("1m"), "{before:?}");
    assert!(
        state
            .reference_pane_render
            .running_duration_targets
            .iter()
            .any(|target| target.block_id == task)
    );
    let reuse = state.prepared_row_reuse_count;
    assert_eq!(draw(&mut terminal, &mut executor, &mut state), before);
    assert!(state.prepared_row_reuse_count > reuse);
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
    assert!(compact_lines(&after).contains("2m"), "{after:?}");
    let rows = &state.reference_pane_render.last_page_rows;
    let offset = state.reference_pane_render.viewport.scroll_offset();
    assert!(
        !rows[offset..offset.saturating_add(6).min(rows.len())]
            .iter()
            .any(|row| matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == task
            ))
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
fn narrow_active_source_paints_wrapped_duration_once_across_quiet_poll() {
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = crate::core::commands::CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.set_clock_for_tests(
        running_duration_before,
        chrono::FixedOffset::east_opt(0).unwrap(),
    );
    let page = crate::core::document::PageKey::from_name("Active source running");
    executor
        .document
        .get_or_create_page("Active source running".into());
    let task = executor
        .document
        .create_block_with_text("DOING running\ntime:: 2026-11-11T09:59:00+00:00");
    executor.document.add_root_block_to_page(&page, task);
    executor.document.clear_all_dirty_flags();
    executor.view_mode = crate::core::view_mode::ViewMode::SinglePage(page);
    let mut config = crate::core::config::AppConfig::default();
    config.reload.enabled = false;
    let mut state = crate::app::runtime::state::AppRuntimeState::new(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
    );
    state.workspace_ready = true;
    state.render_clock_override = Some(running_duration_before());
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(12, 20)).unwrap();
    let draw_config = config.clone();
    let draw = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                executor: &mut crate::core::commands::CommandExecutor,
                state: &mut crate::app::runtime::state::AppRuntimeState| {
        terminal
            .draw(|frame| {
                let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                    frame,
                    ratatui::layout::Rect::new(0, 0, 12, 20),
                    crate::app::runtime::render_cycle::TestViewportRenderContext {
                        config: &draw_config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: 12,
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
        painted_lines(terminal)
    };
    let source = executor.document.get_block(&task).unwrap().text.to_string();
    let revision = executor.document.get_block(&task).unwrap().revision;
    let generation = executor.document.workspace_generation();
    let undo = executor.undo_stack_len();

    let before = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(&before, &["Duration:", "> 1m"], &["Check"]);
    assert!(
        compact_lines(&before).contains("time::2026-11-11"),
        "{before:?}"
    );
    let unchanged_clock = draw(&mut terminal, &mut executor, &mut state);
    assert_eq!(unchanged_clock, before);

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
    assert!(gate.duration_repaint_requested);
    let after = draw(&mut terminal, &mut executor, &mut state);
    assert_single_wrapped_value(&after, &["Duration:", "> 2m"], &["Check", "1m"]);
    assert!(
        compact_lines(&after).contains("time::2026-11-11"),
        "{after:?}"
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

/// Spec 180 §3.5: a running nested task appears as a child row of its ancestor
/// before its own task row; only the task row takes the block-wide Time value.
#[test]
fn running_duration_override_skips_the_child_row_of_a_nested_task() {
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = crate::core::commands::CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.set_clock_for_tests(
        running_duration_before,
        chrono::FixedOffset::east_opt(0).unwrap(),
    );
    executor.set_tasks_overview_timezone_for_tests(utc_offset);
    let page = crate::core::document::PageKey::from_name("Nested running");
    executor
        .document
        .get_or_create_page("Nested running".into());
    let parent = executor.document.create_block_with_text("TODO ancestor");
    let nested = executor
        .document
        .create_block_with_text("DOING nested\ntime:: 2026-11-11T09:59:00+00:00");
    executor.document.add_root_block_to_page(&page, parent);
    executor.document.set_parent(&nested, Some(parent));
    executor.document.clear_all_dirty_flags();
    assert!(
        executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    let mut config = crate::core::config::AppConfig::default();
    config.reload.enabled = false;
    config.visual.standard_bullet = "* ".to_string();
    let mut state = crate::app::runtime::state::AppRuntimeState::new(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
    );
    state.workspace_ready = true;
    state.render_clock_override = Some(running_duration_before());
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 12)).unwrap();
    let draw_config = config.clone();
    terminal
        .draw(|frame| {
            let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                frame,
                ratatui::layout::Rect::new(0, 0, 100, 12),
                crate::app::runtime::render_cycle::TestViewportRenderContext {
                    config: &draw_config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: 100,
                    allow_prepared_rows_reuse: false,
                    source_reveal_block: None,
                    inline_image_machine: &InlineImageRenderMachine::Disabled,
                    link_index: &link_index,
                    executor: &mut executor,
                    runtime_state: &mut state,
                },
            );
        })
        .unwrap();

    let rows = &state.last_page_rows;
    let child = rows
        .iter()
        .position(|row| {
            matches!(row, crate::ui::renderer::PageVisualRow::Content(content)
                if content.block_id == nested && content.is_cockpit_child_row())
        })
        .expect("child row of the nested task");
    let own = rows
        .iter()
        .position(|row| {
            matches!(row, crate::ui::renderer::PageVisualRow::Content(content)
                if content.block_id == nested && !content.is_cockpit_child_row())
        })
        .expect("task row of the nested task");
    assert!(child < own, "the child row comes first");

    // The Time cell value belongs to the task row alone.
    let target = state
        .running_duration_targets
        .iter()
        .find(|target| target.block_id == nested)
        .expect("running target of the nested task");
    assert_eq!(
        state
            .running_duration_targets
            .iter()
            .filter(|target| target.block_id == nested)
            .count(),
        1
    );
    let lines = painted_lines(&terminal);
    let value_lines: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(&target.display))
        .map(|(index, _)| index)
        .collect();
    let own_line = own.saturating_sub(state.viewport.scroll_offset());
    assert_eq!(value_lines, vec![own_line], "{lines:?}");
    assert!(lines[child].contains("DOING nested"), "{lines:?}");
}
