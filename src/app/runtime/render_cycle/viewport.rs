use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::prelude::*;
use ratatui::widgets::Clear;

use crate::app::main_loop_helpers::{
    anchored_scroll_offset_after_rebuild, current_scroll_follow_target,
    should_follow_cursor_after_wheel,
};
use crate::app::runtime::state::{
    AppRuntimeState, PreparedRowsInputs, PreparedRowsKey, TasksOverviewVisualRowsInputs,
    TasksOverviewVisualRowsKey, inline_image_dimensions_fingerprint,
};
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::index::LinkIndex;
use crate::core::logging::{log_render_end, log_render_start};
#[cfg(feature = "perf")]
use crate::core::perf::{RenderCollectTimer, RenderDrawTimer};
use crate::core::view_mode::ViewMode;
use crate::ui::inline_images::{
    InlineImageRenderCommand, InlineImageRenderMachine, build_page_render_commands,
    build_stream_render_commands,
};
use crate::ui::renderer::{PageViewportWidget, StreamViewportWidget, ViewportRenderer};

mod prepared_rows;
use prepared_rows::draw_prepared_rows;
#[cfg(test)]
mod scroll_clamp_tests;

fn running_duration_target(
    block_id: crate::core::document::BlockId,
    _display: String,
    document: &crate::core::document::Document,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<crate::app::runtime::state::RunningDurationTarget> {
    let block = document.get_block(&block_id)?;
    let tracking = crate::core::format::TimeTracking::parse(&block.text.to_string());
    let state = tracking.evaluate(now);
    let future_open = matches!(
        state,
        crate::core::format::TimeTrackingState::Invalid(
            crate::core::format::TimeTrackingError::FutureOpenStart
        )
    );
    if !future_open
        && !matches!(
            state,
            crate::core::format::TimeTrackingState::Valid { open: true, .. }
        )
        && !matches!(state, crate::core::format::TimeTrackingState::Invalid(_))
    {
        return None;
    }
    let open = tracking
        .intervals
        .iter()
        .find(|interval| interval.end.is_none())?;
    let warning = matches!(state, crate::core::format::TimeTrackingState::Invalid(_));
    let display = if warning {
        rust_i18n::t!("time_tracking.check_entries").to_string()
    } else {
        let duration = state.rounded_duration()?;
        let amount = if duration.hours == 0 {
            format!("{}m", duration.minutes)
        } else if duration.minutes == 0 {
            format!("{}h", duration.hours)
        } else {
            format!("{}h {}m", duration.hours, duration.minutes)
        };
        format!("> {amount}")
    };
    let next_refresh = if future_open {
        open.start.with_timezone(&chrono::Utc)
    } else if matches!(state, crate::core::format::TimeTrackingState::Invalid(_)) {
        now + chrono::Duration::minutes(1)
    } else {
        now + chrono::Duration::seconds(state.seconds_until_next_rounded_minute_change()?)
    };
    Some(crate::app::runtime::state::RunningDurationTarget {
        block_id,
        display,
        duration_prefix: format!("{}: ", rust_i18n::t!("time_tracking.duration")),
        warning_display: rust_i18n::t!("time_tracking.check_entries").to_string(),
        warning,
        next_refresh,
    })
}

pub(super) fn set_visible_page_duration_targets(
    rows: &[crate::ui::renderer::PageVisualRow],
    offset: usize,
    height: usize,
    document: &crate::core::document::Document,
    now: chrono::DateTime<chrono::Utc>,
    tasks_overview: bool,
    runtime_state: &mut AppRuntimeState,
) {
    runtime_state.running_duration_last_sample = Some(now);
    let mut registered_owners = std::collections::HashSet::new();
    runtime_state.running_duration_targets = rows
        .iter()
        .skip(offset)
        .take(height)
        .filter_map(|row| {
            let (block_id, source_duration_row, task_table, compact_detail) = match row {
                crate::ui::renderer::PageVisualRow::Content(content)
                    if content.is_cockpit_child_row() =>
                {
                    return None;
                }
                crate::ui::renderer::PageVisualRow::Content(content) => (
                    content.block_id,
                    content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration,
                    content.task_table.is_some(),
                    false,
                ),
                crate::ui::renderer::PageVisualRow::StyledBacklinksHeader {
                    task_owner: Some(owner),
                    compact_time_range: Some(_),
                    ..
                } if tasks_overview => (*owner, false, false, true),
                _ => return None,
            };
            if !tasks_overview && !source_duration_row {
                return None;
            }
            let block = document.get_block(&block_id)?;
            if !registered_owners.insert(block_id) {
                return None;
            }
            let tracking = crate::core::format::TimeTracking::parse(&block.text.to_string());
            if !tracking
                .intervals
                .iter()
                .any(|interval| interval.end.is_none())
            {
                return None;
            }
            let state = tracking.evaluate(now);
            let display = match state {
                crate::core::format::TimeTrackingState::Invalid(_) => {
                    rust_i18n::t!("time_tracking.check_entries").to_string()
                }
                _ => {
                    let duration = state.rounded_duration()?;
                    let amount = if duration.hours == 0 {
                        format!("{}m", duration.minutes)
                    } else if duration.minutes == 0 {
                        format!("{}h", duration.hours)
                    } else {
                        format!("{}h {}m", duration.hours, duration.minutes)
                    };
                    format!("> {amount}")
                }
            };
            let mut target = running_duration_target(block_id, display, document, now)?;

            if tasks_overview {
                target.duration_prefix.clear();
            }
            if task_table {
                target.duration_prefix.clear();
                target.warning_display = "!".to_string();
                if matches!(state, crate::core::format::TimeTrackingState::Invalid(_)) {
                    target.display = "!".to_string();
                }
            }
            if compact_detail {
                target.duration_prefix.clear();
            }
            Some(target)
        })
        .collect();
    runtime_state.running_duration_next_due = runtime_state
        .running_duration_targets
        .iter()
        .map(|target| target.next_refresh)
        .min();
}

pub(super) fn set_visible_stream_duration_targets(
    rows: &[crate::ui::renderer::StreamVisualRow],
    offset: usize,
    height: usize,
    document: &crate::core::document::Document,
    now: chrono::DateTime<chrono::Utc>,
    runtime_state: &mut AppRuntimeState,
) {
    runtime_state.running_duration_last_sample = Some(now);
    let mut registered_owners = std::collections::HashSet::new();
    runtime_state.running_duration_targets = rows
        .iter()
        .skip(offset)
        .take(height)
        .filter_map(|row| {
            let crate::ui::renderer::StreamVisualRow::Content(content) = row else {
                return None;
            };
            if content.kind != crate::ui::renderer::VisualRowKind::DerivedDuration {
                return None;
            }
            if !registered_owners.insert(content.block_id) {
                return None;
            }
            running_duration_target(content.block_id, content.text.to_string(), document, now)
        })
        .collect();
    runtime_state.running_duration_next_due = runtime_state
        .running_duration_targets
        .iter()
        .map(|target| target.next_refresh)
        .min();
}

pub(crate) struct ViewportRenderContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) workspace_dir: &'a Path,
    pub(crate) current_wrap_width: usize,
    /// Only the inactive Split View pane may redraw compatible prepared rows.
    pub(crate) allow_prepared_rows_reuse: bool,
    /// Read-only source target for one-time viewport positioning in this pane.
    pub(crate) source_reveal_block: Option<crate::core::document::BlockId>,
    pub(crate) inline_image_machine: &'a InlineImageRenderMachine,
    pub(crate) link_index: &'a Rc<RefCell<LinkIndex>>,
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
}

pub(crate) struct ViewportRenderResult {
    pub(crate) encountered_error: bool,
    pub(crate) cursor_screen_pos: Option<(u16, u16)>,
    pub(crate) inline_image_commands: Vec<InlineImageRenderCommand>,
}

fn reveal_row_offset(
    current_offset: usize,
    row_count: usize,
    viewport_height: usize,
    source_row: Option<usize>,
) -> usize {
    let Some(source_row) = source_row else {
        return current_offset;
    };
    if source_row >= current_offset && source_row < current_offset.saturating_add(viewport_height) {
        return current_offset;
    }
    source_row.min(row_count.saturating_sub(viewport_height))
}

/// Clamp a scroll offset so the viewport never starts past the last row
/// (`spec/40-rendering-pipeline.md` §3.3).
fn clamp_scroll_offset(offset: usize, row_count: usize, viewport_height: usize) -> usize {
    offset.min(row_count.saturating_sub(viewport_height))
}

pub(crate) fn render_viewport_content(
    frame: &mut Frame<'_>,
    viewport_area: Rect,
    ctx: ViewportRenderContext<'_>,
) -> ViewportRenderResult {
    let ViewportRenderContext {
        config,
        workspace_dir,
        current_wrap_width,
        allow_prepared_rows_reuse,
        source_reveal_block,
        inline_image_machine,
        link_index,
        executor,
        runtime_state,
    } = ctx;
    let wrap_width = current_wrap_width;

    if !runtime_state.workspace_ready {
        runtime_state.last_page_rows = Rc::from(Vec::new());
        runtime_state.last_stream_rows = Rc::from(Vec::new());
        runtime_state.last_viewport_area = viewport_area;
        runtime_state.prepared_rows_key = None;
        runtime_state.pending_stream_scroll_anchor = None;
        frame.render_widget(Clear, viewport_area);
        return ViewportRenderResult {
            encountered_error: false,
            cursor_screen_pos: None,
            inline_image_commands: Vec::new(),
        };
    }

    // Update runtime_state.viewport focus to match active block and invalidate focus change
    let prev_focus = runtime_state.last_focus;
    if let Some(active_block) = executor.active_block_id().or(source_reveal_block) {
        runtime_state.viewport.set_focus(active_block);
    }
    let new_focus = runtime_state.viewport.focused_block();
    if new_focus != prev_focus {
        runtime_state
            .wrap_cache
            .invalidate_focus_change(prev_focus, new_focus);
        runtime_state.last_focus = new_focus;
    }

    let mut encountered_error = false;
    let mut inline_image_commands = Vec::new();

    let editor_mode = executor.editor_mode();
    // Log render start
    let mode_str = match &executor.view_mode {
        ViewMode::SinglePage(_) => "SinglePage",
        ViewMode::JournalStream { .. } => "JournalStream",
        ViewMode::TasksOverview { .. } => "TasksOverview",
        ViewMode::NamespaceTarget { .. } => "NamespaceTarget",
        ViewMode::TagTarget { .. } => "TagTarget",
        ViewMode::PropertyKeyTarget { .. } => "PropertyKeyTarget",
        ViewMode::PropertyValueTarget { .. } => "PropertyValueTarget",
        ViewMode::BlockExcerpt { .. } => "BlockExcerpt",
    };
    let focus_str = new_focus
        .map(|id| format!("{:?}", id))
        .unwrap_or_else(|| "None".to_string());
    log_render_start(mode_str, &focus_str);

    let prepared_rows_key = PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode: editor_mode.clone(),
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: executor.property_browse_row_position(),
        namespace_tag_row_position: executor.namespace_tag_row_position(),
        page_search: &runtime_state.page_search,
        viewport_area,
        source_reveal_block,
        source_reveal_applied: runtime_state.source_reveal_applied,
        inline_image_machine: inline_image_machine.kind(),
        inline_image_cell_size: inline_image_machine.cell_size(),
        inline_image_dimensions: &runtime_state.inline_image_dimension_cache,
    });
    if allow_prepared_rows_reuse
        && runtime_state.prepared_rows_key.as_ref() == Some(&prepared_rows_key)
    {
        // Stale wrapped source durations decline reuse and fall through to
        // the full build below, which wraps the current value afresh.
        if let Some(result) = draw_prepared_rows(
            frame,
            viewport_area,
            config,
            workspace_dir,
            inline_image_machine,
            executor,
            runtime_state,
        ) {
            #[cfg(test)]
            {
                runtime_state.prepared_row_reuse_count += 1;
            }
            return result;
        }
    }

    #[cfg(test)]
    {
        runtime_state.prepared_row_collection_count += 1;
    }

    // Build visual rows based on view mode.
    let inline_image_dimensions_signature =
        inline_image_dimensions_fingerprint(&runtime_state.inline_image_dimension_cache);
    let link_index_ref = link_index.borrow();
    let mut renderer = ViewportRenderer::with_syntax_highlighter(
        &executor.document,
        &editor_mode,
        &mut runtime_state.wrap_cache,
        &mut runtime_state.format_cache,
        &mut runtime_state.highlight_cache,
        &mut runtime_state.viewport,
        wrap_width,
        &config.visual,
        &link_index_ref,
        &runtime_state.syntax_highlighter,
    );
    #[cfg(test)]
    if let Some(now) = runtime_state.render_clock_override {
        renderer.set_clock_for_tests(now);
    }
    renderer.set_stream_cursor_context(executor.stream_cursor_context());
    renderer.set_single_page_cursor_context(executor.single_page_cursor_context());
    renderer.set_page_search(&runtime_state.page_search);
    let cockpit_text_only_images = matches!(&executor.view_mode, ViewMode::TasksOverview { .. });
    renderer.set_inline_images_active(
        inline_image_machine.reserves_layout() && !cockpit_text_only_images,
    );
    renderer.set_inline_image_workspace_dir(workspace_dir);
    renderer.set_inline_image_viewport_size((viewport_area.width, viewport_area.height));
    renderer.set_inline_image_dimension_cache(&mut runtime_state.inline_image_dimension_cache);
    renderer.set_mermaid_cache(&mut runtime_state.mermaid_cache);
    if let Some(cell_size) = inline_image_machine.cell_size() {
        renderer.set_inline_image_cell_size(cell_size);
    }

    let mut cursor_screen_pos: Option<(u16, u16)> = None;
    let row_count = match &executor.view_mode {
        ViewMode::SinglePage(page_key) => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (page_rows, cursor_pos, had_error) =
                renderer.build_page_visual_rows(Some(page_key));
            if had_error {
                encountered_error = true;
            }
            let show_cursor = editor_mode.is_edit_mode();
            let count = page_rows.len();
            let mut initial_offset = runtime_state.viewport.scroll_offset();
            if let Some(source_block) = runtime_state.pending_source_reveal(source_reveal_block) {
                let source_row = page_rows.iter().position(|row| {
                    matches!(row, crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == source_block)
                });
                initial_offset = reveal_row_offset(
                    initial_offset,
                    count,
                    viewport_area.height as usize,
                    source_row,
                );
                runtime_state.mark_source_reveal_applied();
            }
            let initial_offset =
                clamp_scroll_offset(initial_offset, count, viewport_area.height as usize);
            runtime_state.viewport.set_scroll_offset(initial_offset);
            runtime_state.pending_stream_scroll_anchor = None;

            // Store rows for mouse coordinate mapping (MOUSE-5)
            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            // SCROLL-1: Apply mouse wheel scroll delta if present
            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }
            if let Some((cursor_row, cursor_col)) = widget.cursor_pos {
                let row_on_screen = cursor_row.saturating_sub(widget.scroll_offset());
                if row_on_screen < height {
                    let max_col = viewport_area.width.saturating_sub(1) as usize;
                    let col = cursor_col.min(max_col);
                    cursor_screen_pos = Some((
                        viewport_area.x + col as u16,
                        viewport_area.y + row_on_screen as u16,
                    ));
                }
            }
            if inline_image_machine.is_active() {
                inline_image_commands = build_page_render_commands(
                    &runtime_state.last_page_rows,
                    widget.scroll_offset(),
                    viewport_area,
                    &config.visual,
                    &executor.document,
                    workspace_dir,
                    &mut runtime_state.resolved_path_cache,
                );
            }
            if matches!(executor.view_mode, ViewMode::SinglePage(_)) {
                #[cfg(test)]
                let now = runtime_state
                    .render_clock_override
                    .unwrap_or_else(chrono::Utc::now);
                #[cfg(not(test))]
                let now = chrono::Utc::now();
                runtime_state.running_duration_last_sample = Some(now);
                let mut registered_owners = std::collections::HashSet::new();
                runtime_state.running_duration_targets = runtime_state
                    .last_page_rows
                    .iter()
                    .skip(widget.scroll_offset())
                    .take(viewport_area.height as usize)
                    .filter_map(|row| {
                        let crate::ui::renderer::PageVisualRow::Content(content) = row else {
                            return None;
                        };
                        if content.kind != crate::ui::renderer::VisualRowKind::DerivedDuration {
                            return None;
                        }
                        if !registered_owners.insert(content.block_id) {
                            return None;
                        }
                        running_duration_target(
                            content.block_id,
                            content.text.to_string(),
                            &executor.document,
                            now,
                        )
                    })
                    .collect();
                runtime_state.running_duration_next_due = runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| target.next_refresh)
                    .min();
            }
            // Clear runtime_state.viewport area before rendering to prevent artifacts from previous frames
            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::JournalStream { loaded_range, .. } => {
            let today = executor.today_date();

            // Try to get stream blocks from cache, or collect them
            let stream_blocks =
                if let Some(cached) = runtime_state.stream_cache.get(loaded_range, true) {
                    cached.clone()
                } else {
                    #[cfg(feature = "perf")]
                    let _collect_timer = RenderCollectTimer::new();
                    let blocks = renderer.collect_journal_stream_blocks(loaded_range, true, today);
                    runtime_state
                        .stream_cache
                        .insert(loaded_range.clone(), true, blocks.clone());
                    blocks
                };

            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (stream_rows, cursor_pos, had_error) =
                renderer.build_stream_visual_rows(&stream_blocks);
            if had_error {
                encountered_error = true;
            }
            let show_cursor = editor_mode.is_edit_mode();
            let count = stream_rows.len();
            let mut initial_offset = runtime_state.viewport.scroll_offset();
            if let Some(source_block) = runtime_state.pending_source_reveal(source_reveal_block) {
                let source_row = stream_rows.iter().position(|row| {
                    matches!(row, crate::ui::renderer::StreamVisualRow::Content(content) if content.block_id == source_block)
                });
                initial_offset = reveal_row_offset(
                    initial_offset,
                    count,
                    viewport_area.height as usize,
                    source_row,
                );
                runtime_state.mark_source_reveal_applied();
                runtime_state.viewport.set_scroll_offset(initial_offset);
            }
            if runtime_state.scroll_delta.is_some() {
                if let Some(anchor) = runtime_state.pending_stream_scroll_anchor.take()
                    && let Some(anchored_offset) =
                        anchored_scroll_offset_after_rebuild(&stream_rows, &anchor)
                {
                    initial_offset = anchored_offset;
                }
            } else {
                runtime_state.pending_stream_scroll_anchor = None;
            }
            let initial_offset =
                clamp_scroll_offset(initial_offset, count, viewport_area.height as usize);
            runtime_state.viewport.set_scroll_offset(initial_offset);

            // Store rows for mouse coordinate mapping (MOUSE-5)
            let shared_stream_rows: Rc<[crate::ui::renderer::StreamVisualRow]> = stream_rows.into();
            runtime_state.last_stream_rows = Rc::clone(&shared_stream_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = StreamViewportWidget::new(
                Rc::clone(&shared_stream_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            // SCROLL-1: Apply mouse wheel scroll delta if present
            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }
            if let Some((cursor_row, cursor_col)) = widget.cursor_pos {
                let row_on_screen = cursor_row.saturating_sub(widget.scroll_offset());
                if row_on_screen < height {
                    let max_col = viewport_area.width.saturating_sub(1) as usize;
                    let col = cursor_col.min(max_col);
                    cursor_screen_pos = Some((
                        viewport_area.x + col as u16,
                        viewport_area.y + row_on_screen as u16,
                    ));
                }
            }
            if inline_image_machine.is_active() {
                inline_image_commands = build_stream_render_commands(
                    &runtime_state.last_stream_rows,
                    widget.scroll_offset(),
                    viewport_area,
                    &config.visual,
                    &executor.document,
                    workspace_dir,
                    &mut runtime_state.resolved_path_cache,
                );
            }
            if matches!(executor.view_mode, ViewMode::JournalStream { .. }) {
                #[cfg(test)]
                let now = runtime_state
                    .render_clock_override
                    .unwrap_or_else(chrono::Utc::now);
                #[cfg(not(test))]
                let now = chrono::Utc::now();
                runtime_state.running_duration_last_sample = Some(now);
                let mut registered_owners = std::collections::HashSet::new();
                runtime_state.running_duration_targets = runtime_state
                    .last_stream_rows
                    .iter()
                    .skip(widget.scroll_offset())
                    .take(viewport_area.height as usize)
                    .filter_map(|row| {
                        let crate::ui::renderer::StreamVisualRow::Content(content) = row else {
                            return None;
                        };
                        if content.kind != crate::ui::renderer::VisualRowKind::DerivedDuration {
                            return None;
                        }
                        if !registered_owners.insert(content.block_id) {
                            return None;
                        }
                        running_duration_target(
                            content.block_id,
                            content.text.to_string(),
                            &executor.document,
                            now,
                        )
                    })
                    .collect();
                runtime_state.running_duration_next_due = runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| target.next_refresh)
                    .min();
            }
            // Clear runtime_state.viewport area before rendering to prevent artifacts from previous frames
            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::TasksOverview { page_title } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let key = TasksOverviewVisualRowsKey::new(TasksOverviewVisualRowsInputs {
                document: &executor.document,
                options: executor.tasks_overview_options(),
                page_title,
                wrap_width,
                viewport_size: (viewport_area.width, viewport_area.height),
                visual_config: &config.visual,
                inline_image_kind: inline_image_machine.kind(),
                inline_image_cell_size: inline_image_machine.cell_size(),
                inline_image_dimensions: inline_image_dimensions_signature,
            });
            if let Some(key) = key.as_ref() {
                runtime_state
                    .tasks_overview_visual_rows_variants
                    .retain(|(cached_key, _, _, _)| cached_key.same_cache_context(key));
            }
            let cached_rows = key.as_ref().and_then(|key| {
                runtime_state
                    .tasks_overview_visual_rows_cache
                    .as_ref()
                    .filter(|(cached_key, _, _, _)| cached_key == key)
                    .or_else(|| {
                        runtime_state
                            .tasks_overview_visual_rows_variants
                            .iter()
                            .find(|(cached_key, _, _, _)| cached_key == key)
                    })
                    .map(|(_, rows, block_rows, had_error)| {
                        (Rc::clone(rows), Rc::clone(block_rows), *had_error)
                    })
            });
            let (mut shared_page_rows, mut block_rows, mut had_error) = if let Some(cached_rows) =
                cached_rows
            {
                cached_rows
            } else {
                let options = executor.tasks_overview_options();
                let projection = executor.collect_tasks_overview_projection_for_options(options);
                let (mut page_rows, _, had_error) =
                    renderer.build_tasks_overview_visual_rows(page_title, &projection);
                let mut block_rows = std::collections::HashMap::new();
                for (row_index, row) in page_rows.iter_mut().enumerate() {
                    if let crate::ui::renderer::PageVisualRow::Content(visual_row) = row {
                        visual_row.selected = false;
                        // Only task rows map a block to its row; a child row can
                        // carry the same block id before the task's own row.
                        if !visual_row.is_cockpit_child_row() {
                            block_rows.entry(visual_row.block_id).or_insert(row_index);
                        }
                    }
                }
                let block_rows = Rc::new(block_rows);
                let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
                if let Some(mut active_key) = key.clone() {
                    active_key.options = options;
                    let active_cache = (
                        active_key.clone(),
                        Rc::clone(&shared_page_rows),
                        Rc::clone(&block_rows),
                        had_error,
                    );
                    runtime_state.tasks_overview_visual_rows_cache = Some(active_cache.clone());
                    runtime_state.tasks_overview_visual_rows_variants.clear();
                    runtime_state
                        .tasks_overview_visual_rows_variants
                        .push(active_cache);

                    let variants_primed_for_context = runtime_state
                        .tasks_overview_visual_variants_primed_for
                        .as_ref()
                        .is_some_and(|primed_key| primed_key.same_cache_context(&active_key));
                    if !variants_primed_for_context {
                        for grouping in [
                            crate::core::view_mode::TasksOverviewGrouping::Date,
                            crate::core::view_mode::TasksOverviewGrouping::SourcePage,
                        ] {
                            for show_completed in [false, true] {
                                let variant_options =
                                    crate::core::view_mode::TasksOverviewOptions {
                                        grouping,
                                        show_completed,
                                        reference_date: options.reference_date,
                                    };
                                if variant_options == options {
                                    continue;
                                }
                                let projection = executor
                                    .collect_tasks_overview_projection_for_options(variant_options);
                                #[cfg(test)]
                                {
                                    runtime_state.tasks_overview_visual_rows_build_count += 1;
                                }
                                let (mut rows, _, variant_had_error) = renderer
                                    .build_tasks_overview_visual_rows(page_title, &projection);
                                let mut variant_block_rows = std::collections::HashMap::new();
                                for (row_index, row) in rows.iter_mut().enumerate() {
                                    if let crate::ui::renderer::PageVisualRow::Content(visual_row) =
                                        row
                                    {
                                        visual_row.selected = false;
                                        if !visual_row.is_cockpit_child_row() {
                                            variant_block_rows
                                                .entry(visual_row.block_id)
                                                .or_insert(row_index);
                                        }
                                    }
                                }
                                let variant_key =
                                    crate::app::runtime::state::TasksOverviewVisualRowsKey {
                                        options: variant_options,
                                        ..active_key.clone()
                                    };
                                runtime_state.tasks_overview_visual_rows_variants.push((
                                    variant_key,
                                    rows.into(),
                                    Rc::new(variant_block_rows),
                                    variant_had_error,
                                ));
                            }
                        }
                    }
                    runtime_state.tasks_overview_visual_variants_primed_for =
                        Some(active_key.clone());
                }
                #[cfg(test)]
                {
                    runtime_state.tasks_overview_visual_rows_build_count += 1;
                }
                (shared_page_rows, block_rows, had_error)
            };
            if runtime_state.tasks_overview_table_geometry_dirty
                && shared_page_rows.iter().any(|row| {
                    matches!(
                        row,
                        crate::ui::renderer::PageVisualRow::Content(content)
                            if content.task_table.as_deref().is_some_and(|columns| !columns.is_child())
                    )
                })
            {
                let overrides = runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| {
                        (
                            target.block_id,
                            crate::ui::renderer::page::DurationOverride {
                                display: target.display.clone(),
                                warning: target.warning,
                            },
                        )
                    })
                    .collect::<std::collections::HashMap<_, _>>();
                let updated = renderer.reflow_cached_task_table_rows(&shared_page_rows, &overrides);
                let fast_reflow = updated.is_some();
                let (rows, rebuilt_block_rows, rebuilt_error) = if let Some(rows) = updated {
                    (rows, Rc::clone(&block_rows), had_error)
                } else {
                    let projection = executor.collect_tasks_overview_projection_for_options(
                        executor.tasks_overview_options(),
                    );
                    let (rows, _, had_error) =
                        renderer.build_tasks_overview_visual_rows(page_title, &projection);
                    let mut rebuilt_block_rows = std::collections::HashMap::new();
                    for (row_index, row) in rows.iter().enumerate() {
                        if let crate::ui::renderer::PageVisualRow::Content(content) = row
                            && !content.is_cockpit_child_row()
                        {
                            rebuilt_block_rows
                                .entry(content.block_id)
                                .or_insert(row_index);
                        }
                    }
                    #[cfg(test)]
                    {
                        runtime_state.tasks_overview_visual_rows_build_count += 1;
                    }
                    (rows, Rc::new(rebuilt_block_rows), had_error)
                };
                shared_page_rows = rows.into();
                block_rows = rebuilt_block_rows;
                had_error = rebuilt_error;
                runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
                runtime_state.tasks_overview_visual_rows_cache = key.as_ref().map(|key| {
                    (
                        key.clone(),
                        Rc::clone(&shared_page_rows),
                        Rc::clone(&block_rows),
                        had_error,
                    )
                });
                if let Some(key) = key.as_ref() {
                    if fast_reflow {
                        runtime_state
                            .tasks_overview_visual_rows_variants
                            .retain_mut(|(variant_key, variant_rows, _, _)| {
                                if !variant_key.same_cache_context(key) {
                                    return false;
                                }
                                if variant_key.options == key.options {
                                    *variant_rows = Rc::clone(&shared_page_rows);
                                    return true;
                                }
                                let Some(updated) = renderer
                                    .reflow_cached_task_table_rows(variant_rows, &overrides)
                                else {
                                    return false;
                                };
                                *variant_rows = updated.into();
                                true
                            });
                    } else {
                        runtime_state.tasks_overview_visual_rows_variants.clear();
                        runtime_state.tasks_overview_visual_rows_variants.push((
                            key.clone(),
                            Rc::clone(&shared_page_rows),
                            Rc::clone(&block_rows),
                            had_error,
                        ));
                    }
                }
                runtime_state.tasks_overview_table_geometry_dirty = false;
            }
            let selected_block = editor_mode.selected_block();
            let cursor_pos = selected_block
                .and_then(|block_id| block_rows.get(&block_id).copied())
                .map(|row_index| (row_index, 0));
            if had_error {
                encountered_error = true;
            }
            let show_cursor = false;
            let mut count = shared_page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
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
            runtime_state.running_duration_last_sample = Some(now);
            let mut duration_target_owners = std::collections::HashSet::new();
            runtime_state.running_duration_targets = shared_page_rows
                .iter()
                .skip(initial_offset)
                .take(viewport_area.height as usize)
                .filter_map(|row| {
                    let crate::ui::renderer::PageVisualRow::Content(content) = row else {
                        return None;
                    };
                    // A nested task's child row must not take its Time value.
                    if content.is_cockpit_child_row() {
                        return None;
                    }
                    if !duration_target_owners.insert(content.block_id) {
                        return None;
                    }
                    let block = executor.document.get_block(&content.block_id)?;
                    let tracking =
                        crate::core::format::TimeTracking::parse(&block.text.to_string());
                    let open = tracking
                        .intervals
                        .iter()
                        .find(|interval| interval.end.is_none())?;
                    let state = tracking.evaluate(now);
                    let future_open = matches!(
                        state,
                        crate::core::format::TimeTrackingState::Invalid(
                            crate::core::format::TimeTrackingError::FutureOpenStart
                        )
                    );
                    if !future_open
                        && !matches!(
                            state,
                            crate::core::format::TimeTrackingState::Valid { open: true, .. }
                        )
                    {
                        return None;
                    }
                    let warning_display = if content.task_table.is_some() {
                        "!".to_string()
                    } else {
                        rust_i18n::t!("time_tracking.check_entries").to_string()
                    };
                    let time = if future_open {
                        warning_display.clone()
                    } else {
                        let duration = state.rounded_duration()?;
                        let amount = if duration.hours == 0 {
                            format!("{}m", duration.minutes)
                        } else if duration.minutes == 0 {
                            format!("{}h", duration.hours)
                        } else {
                            format!("{}h {}m", duration.hours, duration.minutes)
                        };
                        format!("> {amount}")
                    };
                    let next_refresh = if future_open {
                        open.start.with_timezone(&chrono::Utc)
                    } else {
                        now + chrono::Duration::seconds(
                            state.seconds_until_next_rounded_minute_change()?,
                        )
                    };
                    Some(crate::app::runtime::state::RunningDurationTarget {
                        block_id: content.block_id,
                        display: time,
                        duration_prefix: String::new(),
                        warning_display,
                        warning: future_open,
                        next_refresh,
                    })
                })
                .collect();
            runtime_state.running_duration_next_due = runtime_state
                .running_duration_targets
                .iter()
                .map(|target| target.next_refresh)
                .min();
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            widget.set_selected_block(selected_block);
            widget.set_duration_overrides(
                runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| (target.block_id, target.display.clone(), target.warning)),
            );
            let height = viewport_area.height as usize;

            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }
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
            set_visible_page_duration_targets(
                &shared_page_rows,
                widget.scroll_offset(),
                height,
                &executor.document,
                now,
                true,
                runtime_state,
            );
            widget.set_duration_overrides(
                runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| (target.block_id, target.display.clone(), target.warning)),
            );
            let duration_overrides = runtime_state
                .running_duration_targets
                .iter()
                .map(|target| {
                    (
                        target.block_id,
                        crate::ui::renderer::page::DurationOverride {
                            display: target.display.clone(),
                            warning: target.warning,
                        },
                    )
                })
                .collect::<std::collections::HashMap<_, _>>();
            if let Some(rewrap) = crate::ui::renderer::page::rewrap_compact_detail_groups(
                &shared_page_rows,
                &duration_overrides,
                viewport_area.width as usize,
                widget.scroll_offset(),
                height,
                &config.visual,
            ) && rewrap.rows.len() != rewrap.range_end.saturating_sub(rewrap.start)
            {
                let crate::ui::renderer::page::CompactDetailRewrap {
                    rows: window_rows,
                    adjusted_offset: mapped_offset,
                    start: window_start,
                    range_end: window_end,
                    ..
                } = rewrap;
                let replaced_count = window_end.saturating_sub(window_start);
                let mut rows = Vec::with_capacity(
                    shared_page_rows
                        .len()
                        .saturating_sub(replaced_count)
                        .saturating_add(window_rows.len()),
                );
                rows.extend(shared_page_rows[..window_start].iter().cloned());
                rows.extend(window_rows);
                rows.extend(shared_page_rows[window_end..].iter().cloned());
                shared_page_rows = rows.into();
                block_rows = Rc::new(
                    shared_page_rows
                        .iter()
                        .enumerate()
                        .filter_map(|(row_index, row)| match row {
                            crate::ui::renderer::PageVisualRow::Content(content) => {
                                Some((content.block_id, row_index))
                            }
                            _ => None,
                        })
                        .collect(),
                );
                let selected_block = editor_mode.selected_block();
                let mapped_offset = window_start.saturating_add(mapped_offset);
                widget.rows = Rc::clone(&shared_page_rows);
                widget.cursor_pos = selected_block
                    .and_then(|block_id| block_rows.get(&block_id).copied())
                    .map(|row_index| (row_index, 0));
                widget.scroll_offset = mapped_offset;
                runtime_state.viewport.set_scroll_offset(mapped_offset);
                count = shared_page_rows.len();
                if let Some(cache_key) = key.as_ref() {
                    if let Some(cache) = runtime_state
                        .tasks_overview_visual_rows_cache
                        .as_mut()
                        .filter(|cache| cache.0 == *cache_key)
                    {
                        cache.1 = Rc::clone(&shared_page_rows);
                        cache.2 = Rc::clone(&block_rows);
                    }
                    for cache in &mut runtime_state.tasks_overview_visual_rows_variants {
                        if cache.0 == *cache_key {
                            cache.1 = Rc::clone(&shared_page_rows);
                            cache.2 = Rc::clone(&block_rows);
                        }
                    }
                }
            }
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);

            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::NamespaceTarget { namespace_key } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (page_rows, cursor_pos, had_error) = renderer
                .build_namespace_overview_visual_rows_with_selection(
                    namespace_key,
                    executor.namespace_tag_row_position(),
                );
            if had_error {
                encountered_error = true;
            }
            let show_cursor = false;
            let count = page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }

            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::TagTarget { tag_key } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (page_rows, cursor_pos, had_error) = renderer
                .build_tag_overview_visual_rows_with_selection(
                    tag_key,
                    executor.namespace_tag_row_position(),
                );
            if had_error {
                encountered_error = true;
            }
            let show_cursor = false;
            let count = page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }

            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::PropertyKeyTarget { property_key } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (page_rows, cursor_pos, had_error) = renderer
                .build_property_key_overview_visual_rows(
                    property_key,
                    executor.property_browse_row_position(),
                );
            if had_error {
                encountered_error = true;
            }
            let show_cursor = false;
            let count = page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }

            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::PropertyValueTarget {
            property_key,
            property_value,
        } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();
            let (page_rows, cursor_pos, had_error) = renderer
                .build_property_value_overview_visual_rows(
                    property_key,
                    property_value,
                    executor.property_browse_row_position(),
                );
            if had_error {
                encountered_error = true;
            }
            let show_cursor = false;
            let count = page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }

            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
        ViewMode::BlockExcerpt {
            source_page,
            root_block_id,
        } => {
            #[cfg(feature = "perf")]
            let _collect_timer = RenderCollectTimer::new();

            // Build the page header title: "<Page Name> — Excerpt" (spec §6).
            let page_header_title = executor
                .document
                .get_page(source_page)
                .map(|page| format!("{} — Excerpt", page.display_name))
                .unwrap_or_else(|| "Excerpt".to_string());

            let (page_rows, cursor_pos, had_error) = renderer.build_block_excerpt_visual_rows(
                source_page,
                *root_block_id,
                &page_header_title,
            );
            if had_error {
                encountered_error = true;
            }
            let show_cursor = editor_mode.is_edit_mode();
            let count = page_rows.len();
            let initial_offset = clamp_scroll_offset(
                runtime_state.viewport.scroll_offset(),
                count,
                viewport_area.height as usize,
            );
            runtime_state.pending_stream_scroll_anchor = None;

            // Store rows for mouse coordinate mapping.
            let shared_page_rows: Rc<[crate::ui::renderer::PageVisualRow]> = page_rows.into();
            runtime_state.last_page_rows = Rc::clone(&shared_page_rows);
            runtime_state.last_viewport_area = viewport_area;

            let mut widget = PageViewportWidget::new(
                Rc::clone(&shared_page_rows),
                cursor_pos,
                show_cursor,
                &config.visual,
                initial_offset,
            );
            let height = viewport_area.height as usize;

            // Apply mouse wheel scroll delta or cursor-follow logic.
            if let Some(delta) = runtime_state.scroll_delta.take() {
                widget.scroll_by(delta, height);
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            } else {
                let current_target = current_scroll_follow_target(executor);
                if should_follow_cursor_after_wheel(
                    runtime_state.wheel_scroll_suppressed_target.as_ref(),
                    current_target.as_ref(),
                ) {
                    runtime_state.wheel_scroll_suppressed_target = None;
                    widget.scroll_to_cursor(height);
                }
                runtime_state
                    .viewport
                    .set_scroll_offset(widget.scroll_offset());
            }
            if let Some((cursor_row, cursor_col)) = widget.cursor_pos {
                let row_on_screen = cursor_row.saturating_sub(widget.scroll_offset());
                if row_on_screen < height {
                    let max_col = viewport_area.width.saturating_sub(1) as usize;
                    let col = cursor_col.min(max_col);
                    cursor_screen_pos = Some((
                        viewport_area.x + col as u16,
                        viewport_area.y + row_on_screen as u16,
                    ));
                }
            }
            if inline_image_machine.is_active() {
                inline_image_commands = build_page_render_commands(
                    &runtime_state.last_page_rows,
                    widget.scroll_offset(),
                    viewport_area,
                    &config.visual,
                    &executor.document,
                    workspace_dir,
                    &mut runtime_state.resolved_path_cache,
                );
            }
            #[cfg(feature = "perf")]
            let _draw_timer = RenderDrawTimer::new();
            frame.render_widget(Clear, viewport_area);
            frame.render_widget(widget, viewport_area);
            count
        }
    };

    // Log render end
    log_render_end(row_count);

    runtime_state.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode,
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: executor.property_browse_row_position(),
        namespace_tag_row_position: executor.namespace_tag_row_position(),
        page_search: &runtime_state.page_search,
        viewport_area,
        source_reveal_block,
        source_reveal_applied: runtime_state.source_reveal_applied,
        inline_image_machine: inline_image_machine.kind(),
        inline_image_cell_size: inline_image_machine.cell_size(),
        inline_image_dimensions: &runtime_state.inline_image_dimension_cache,
    }));

    ViewportRenderResult {
        encountered_error,
        cursor_screen_pos,
        inline_image_commands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::core::commands::{Command, EditorMode};
    use crate::core::config::AppConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::core::view_mode::ViewMode;
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use crate::ui::renderer::{PageVisualRow, SyntaxHighlightCache};

    #[test]
    fn cockpit_source_edit_invalidates_prepared_time_rows_and_undo_restores_source() {
        let workspace = tempfile::tempdir().expect("workspace should be created");
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.visual.page_header.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page = PageKey::from_name("Work");
        executor.document.get_or_create_page("Work".to_string());
        let task = executor.document.create_block_with_text(
            "TODO Cache task\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T10:00:00+00:00",
        );
        assert!(executor.document.add_root_block_to_page(&page, task));
        let original_source = executor.document.get_block(&task).unwrap().text.to_string();
        assert!(executor.execute(Command::OpenTasksOverview).success);
        let mut runtime = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            workspace.path(),
            &executor,
            false,
        );
        runtime.workspace_ready = true;
        let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
        let draw = |terminal: &mut Terminal<TestBackend>,
                    executor: &mut CommandExecutor,
                    runtime: &mut AppRuntimeState| {
            terminal
                .draw(|frame| {
                    let _ = render_viewport_content(
                        frame,
                        Rect::new(0, 0, 100, 12),
                        ViewportRenderContext {
                            config: &config,
                            workspace_dir: workspace.path(),
                            current_wrap_width: 100,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index: &link_index,
                            executor,
                            runtime_state: runtime,
                        },
                    );
                })
                .expect("viewport should render");
        };
        let painted = |terminal: &Terminal<TestBackend>| {
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };

        draw(&mut terminal, &mut executor, &mut runtime);
        let initial_builds = runtime.tasks_overview_visual_rows_build_count;
        assert!(painted(&terminal).contains("1h"));
        assert!(!painted(&terminal).contains("time::"));
        assert!(
            executor
                .execute(Command::OpenTaskSourceFromSelection)
                .success
        );
        assert!(matches!(
            executor.editor_mode(),
            EditorMode::Edit { cursor, .. } if cursor.block_id == task
        ));
        assert!(
            executor
                .execute(Command::InsertText {
                    text: "broken".to_string(),
                })
                .success
        );
        let edited_source = executor.document.get_block(&task).unwrap().text.to_string();
        assert_ne!(edited_source, original_source);
        assert!(edited_source.contains("time::") && edited_source.ends_with("broken"));
        draw(&mut terminal, &mut executor, &mut runtime);
        assert!(
            painted(&terminal).contains("time::"),
            "source view retains raw time text"
        );

        assert!(executor.execute(Command::NavigateBack).success);
        draw(&mut terminal, &mut executor, &mut runtime);
        assert!(runtime.tasks_overview_visual_rows_build_count > initial_builds);
        let edited_cockpit = painted(&terminal);
        assert!(
            edited_cockpit.contains("!"),
            "invalid time state must replace duration"
        );
        assert!(
            edited_cockpit.contains("time::"),
            "invalid raw source remains findable"
        );

        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            original_source
        );
        draw(&mut terminal, &mut executor, &mut runtime);
        let restored_cockpit = painted(&terminal);
        assert!(restored_cockpit.contains("1h"));
        assert!(!restored_cockpit.contains("time::"));
        assert_eq!(
            executor.document.get_block(&task).unwrap().text.to_string(),
            original_source
        );
    }

    #[test]
    fn tasks_overview_viewport_cache_reuses_and_invalidates_across_image_modes() {
        use ratatui_image::picker::{Picker, ProtocolType};

        let workspace = tempfile::tempdir().expect("image test workspace should be created");
        let image_path = workspace.path().join("cache-regression.png");
        image::DynamicImage::new_rgba8(32, 16)
            .save(&image_path)
            .expect("test image should be written");
        let mut config = AppConfig::default();
        config.visual.page_header.enabled = false;
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page = PageKey::from_name("Cockpit cache regression");
        executor
            .document
            .get_or_create_page(page.as_str().to_string());
        let first = executor
            .document
            .create_block_with_text("TODO first ![diagram](cache-regression.png)");
        let second = executor.document.create_block_with_text("TODO second task");
        let completed = executor
            .document
            .create_block_with_text("DONE completed task");
        assert!(executor.document.add_root_block_to_page(&page, first));
        assert!(executor.document.add_root_block_to_page(&page, second));
        assert!(executor.document.add_root_block_to_page(&page, completed));
        for index in 0..24 {
            let filler = executor
                .document
                .create_block_with_text(&format!("TODO filler task {index}"));
            assert!(executor.document.add_root_block_to_page(&page, filler));
        }
        executor.view_mode = ViewMode::TasksOverview {
            page_title: "Tasks Overview".to_string(),
        };
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(first),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            workspace.path(),
            &executor,
            false,
        );
        runtime_state.workspace_ready = true;
        let mut terminal =
            Terminal::new(TestBackend::new(120, 40)).expect("test terminal should initialise");
        let mut picker = Picker::from_fontsize((10, 20));
        picker.set_protocol_type(ProtocolType::Kitty);
        let machines = [
            InlineImageRenderMachine::Disabled,
            InlineImageRenderMachine::Unsupported,
            InlineImageRenderMachine::KittyRatatui { picker },
        ];
        let mut builds = 0;
        let image_command_count = std::cell::Cell::new(0usize);
        let draw = |terminal: &mut Terminal<TestBackend>,
                    executor: &mut CommandExecutor,
                    runtime: &mut AppRuntimeState,
                    machine: &InlineImageRenderMachine,
                    width: u16| {
            terminal
                .draw(|frame| {
                    let result = render_viewport_content(
                        frame,
                        Rect::new(0, 0, width, 40),
                        ViewportRenderContext {
                            config: &config,
                            workspace_dir: workspace.path(),
                            current_wrap_width: width as usize,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: machine,
                            link_index: &link_index,
                            executor,
                            runtime_state: runtime,
                        },
                    );
                    if matches!(&executor.view_mode, ViewMode::TasksOverview { .. }) {
                        assert!(result.inline_image_commands.is_empty());
                        assert!(!runtime.last_page_rows.iter().any(|row| matches!(
                            row,
                            PageVisualRow::Content(content)
                                if content.kind == crate::ui::renderer::VisualRowKind::ImagePlaceholder
                        )));
                    }
                    image_command_count.set(result.inline_image_commands.len());
                })
                .expect("viewport render should succeed");
        };
        for (index, machine) in machines.iter().enumerate() {
            draw(
                &mut terminal,
                &mut executor,
                &mut runtime_state,
                machine,
                120,
            );
            builds += 4;
            assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
            assert_eq!(image_command_count.get(), 0);
            let first_frame = terminal.backend().buffer().clone();
            let first_paint = first_frame
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(first_paint.contains("diagram"));
            draw(
                &mut terminal,
                &mut executor,
                &mut runtime_state,
                machine,
                120,
            );
            assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
            assert_eq!(&first_frame, terminal.backend().buffer());

            assert!(executor.execute(Command::SelectNextBlock).success);
            draw(
                &mut terminal,
                &mut executor,
                &mut runtime_state,
                machine,
                120,
            );
            assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
            assert_ne!(&first_frame, terminal.backend().buffer());

            if index == 1 {
                runtime_state
                    .inline_image_dimension_cache
                    .insert(image_path.clone(), (640, 480));
                draw(
                    &mut terminal,
                    &mut executor,
                    &mut runtime_state,
                    machine,
                    120,
                );
                builds += 4;
                assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
            }
        }

        let machine = &machines[2];
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        builds += 4;
        assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
        executor.set_tasks_overview_show_completed(true);
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
        assert!(runtime_state.last_page_rows.iter().any(|row| matches!(
            row,
            PageVisualRow::Content(content) if content.text.contains("completed task")
        )));

        let expected_painted_ids = |executor: &CommandExecutor, runtime: &AppRuntimeState| {
            let mut expected: Vec<_> = executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect();
            expected.dedup();
            let mut painted: Vec<_> = runtime
                .last_page_rows
                .iter()
                .filter_map(|row| match row {
                    PageVisualRow::Content(row) => Some(row.block_id),
                    _ => None,
                })
                .collect();
            painted.dedup();
            assert_eq!(painted, expected);
        };
        for (command, repeats) in [
            (Command::ToggleTasksOverviewGrouping, 4),
            (Command::ToggleTasksOverviewCompleted, 4),
            (Command::ToggleTasksOverviewGrouping, 4),
            (Command::ToggleTasksOverviewCompleted, 4),
        ] {
            for _ in 0..repeats {
                assert!(executor.execute(command.clone()).success);
                draw(
                    &mut terminal,
                    &mut executor,
                    &mut runtime_state,
                    machine,
                    100,
                );
                assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
                expected_painted_ids(&executor, &runtime_state);
                let before_selection = terminal.backend().buffer().clone();
                assert!(executor.execute(Command::SelectNextBlock).success);
                draw(
                    &mut terminal,
                    &mut executor,
                    &mut runtime_state,
                    machine,
                    100,
                );
                assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
                assert_ne!(&before_selection, terminal.backend().buffer());
                expected_painted_ids(&executor, &runtime_state);
                assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 1);
            }
        }

        runtime_state.scroll_delta = Some(5);
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        assert_eq!(image_command_count.get(), 0);
        assert!(!runtime_state.last_page_rows.iter().any(|row| matches!(
            row,
            PageVisualRow::Content(content)
                if content.kind == crate::ui::renderer::VisualRowKind::ImagePlaceholder
        )));

        let added = executor
            .document
            .create_block_with_text("TODO source changed");
        assert!(executor.document.add_root_block_to_page(&page, added));
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        builds += 4;
        assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
        assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 2);
        expected_painted_ids(&executor, &runtime_state);
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert!(executor.execute(Command::CycleTaskStatus).success);
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        builds += 4;
        assert_eq!(runtime_state.tasks_overview_visual_rows_build_count, builds);
        assert!(executor.tasks_overview_metadata_collection_count.get() >= 3);
        expected_painted_ids(&executor, &runtime_state);
        assert!(runtime_state.last_page_rows.iter().any(|row| {
            matches!(row, PageVisualRow::Content(content) if content.block_id == added)
        }));

        runtime_state.viewport.set_scroll_offset(0);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(first),
            multi_block_selection: None,
            table_row_selection: None,
        });
        assert!(
            executor
                .execute(Command::OpenTaskSourceFromSelection)
                .success
        );
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(first),
            multi_block_selection: None,
            table_row_selection: None,
        });
        draw(
            &mut terminal,
            &mut executor,
            &mut runtime_state,
            machine,
            100,
        );
        assert!(runtime_state.last_page_rows.iter().any(|row| matches!(
            row,
            PageVisualRow::Content(content)
                if content.kind == crate::ui::renderer::VisualRowKind::ImagePlaceholder
        )));
        assert!(image_command_count.get() > 0);
    }

    #[test]
    #[ignore = "manual large-workspace performance measurement"]
    fn measure_tasks_overview_large_workspace_latency() {
        use std::time::Instant;

        let mut config = AppConfig::default();
        config.visual.page_header.enabled = false;
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let workspace = tempfile::tempdir().expect("benchmark workspace should be created");
        let assets = workspace.path().join("assets");
        std::fs::create_dir_all(&assets).expect("benchmark assets directory should be created");
        image::DynamicImage::new_rgba8(32, 16)
            .save(assets.join("cockpit-benchmark.png"))
            .expect("benchmark image should be written");
        let mut task_count = 0;
        for page_index in 0..200 {
            let page_name = format!("Performance Page {page_index:03}");
            let page = PageKey::from_name(&page_name);
            executor.document.get_or_create_page(page_name);
            for task_index in 0..50 {
                let status = if task_index == 49 { "DONE" } else { "TODO" };
                let task = executor.document.create_block_with_text(&format!(
                    "{status} task {page_index:03}-{task_index:03} ![diagram](assets/cockpit-benchmark.png)\ndue:: 2026-10-29\npriority:: normal"
                ));
                assert!(executor.document.add_root_block_to_page(&page, task));
                task_count += 1;
            }
        }
        link_index
            .borrow_mut()
            .rebuild_from_document(&executor.document);
        executor.view_mode = ViewMode::TasksOverview {
            page_title: "Tasks Overview".to_string(),
        };

        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            workspace.path(),
            &executor,
            false,
        );
        runtime_state.workspace_ready = true;
        let options = executor.tasks_overview_options();
        let image_dimensions =
            inline_image_dimensions_fingerprint(&runtime_state.inline_image_dimension_cache);
        let make_key = |options, wrap_width, viewport_size| {
            TasksOverviewVisualRowsKey::new(TasksOverviewVisualRowsInputs {
                document: &executor.document,
                options,
                page_title: "Tasks Overview",
                wrap_width,
                viewport_size,
                visual_config: &config.visual,
                inline_image_kind: InlineImageRenderMachine::Disabled.kind(),
                inline_image_cell_size: None,
                inline_image_dimensions: image_dimensions,
            })
            .expect("disabled inline images should allow row caching")
        };
        let base_key = make_key(options, 120, (120, 40));
        let next_date_options = crate::core::view_mode::TasksOverviewOptions {
            reference_date: options.reference_date.and_then(|date| date.succ_opt()),
            ..options
        };
        assert_ne!(base_key, make_key(next_date_options, 120, (120, 40)));
        assert_ne!(base_key, make_key(options, 119, (119, 40)));
        fn median_and_max(
            samples: &mut [std::time::Duration],
        ) -> (std::time::Duration, std::time::Duration) {
            samples.sort_unstable();
            (samples[samples.len() / 2], *samples.last().unwrap())
        }

        let mut terminal =
            Terminal::new(TestBackend::new(120, 40)).expect("test terminal should initialize");
        let image_command_count = std::cell::Cell::new(0usize);
        let mut picker = ratatui_image::picker::Picker::from_fontsize((10, 20));
        picker.set_protocol_type(ratatui_image::picker::ProtocolType::Kitty);
        let machines = [
            ("disabled", InlineImageRenderMachine::Disabled),
            ("unsupported", InlineImageRenderMachine::Unsupported),
            ("kitty", InlineImageRenderMachine::KittyRatatui { picker }),
        ];
        let draw = |terminal: &mut Terminal<TestBackend>,
                    executor: &mut CommandExecutor,
                    runtime: &mut AppRuntimeState,
                    machine: &InlineImageRenderMachine| {
            terminal
                .draw(|frame| {
                    let result = render_viewport_content(
                        frame,
                        Rect::new(0, 0, 120, 40),
                        ViewportRenderContext {
                            config: &config,
                            workspace_dir: workspace.path(),
                            current_wrap_width: 120,
                            allow_prepared_rows_reuse: false,
                            source_reveal_block: None,
                            inline_image_machine: machine,
                            link_index: &link_index,
                            executor,
                            runtime_state: runtime,
                        },
                    );
                    assert!(result.inline_image_commands.is_empty());
                    assert!(!runtime.last_page_rows.iter().any(|row| matches!(
                        row,
                        PageVisualRow::Content(content)
                            if content.kind == crate::ui::renderer::VisualRowKind::ImagePlaceholder
                    )));
                    image_command_count.set(result.inline_image_commands.len());
                })
                .expect("render should succeed");
        };
        let requested_test_opt_level = std::env::var("CARGO_PROFILE_TEST_OPT_LEVEL")
            .unwrap_or_else(|_| "unset (Cargo profile default)".to_string());
        let assert_painted_projection = |executor: &CommandExecutor, runtime: &AppRuntimeState| {
            let mut expected: Vec<_> = executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect();
            expected.dedup();
            let mut painted: Vec<_> = runtime
                .last_page_rows
                .iter()
                .filter_map(|row| match row {
                    PageVisualRow::Content(content) => Some(content.block_id),
                    _ => None,
                })
                .collect();
            painted.dedup();
            assert_eq!(painted, expected);
        };
        for (backend_name, machine) in &machines {
            executor.set_tasks_overview_show_completed(false);
            executor
                .set_tasks_overview_grouping(crate::core::view_mode::TasksOverviewGrouping::Date);
            let cold_started = Instant::now();
            draw(&mut terminal, &mut executor, &mut runtime_state, machine);
            let cold_render = cold_started.elapsed();
            assert_eq!(image_command_count.get(), 0);

            let mut warm_samples = Vec::with_capacity(25);
            for _ in 0..25 {
                let started = Instant::now();
                draw(&mut terminal, &mut executor, &mut runtime_state, machine);
                warm_samples.push(started.elapsed());
            }

            let mut selection_samples = Vec::with_capacity(101);
            for _ in 0..101 {
                let started = Instant::now();
                assert!(executor.execute(Command::SelectNextBlock).success);
                draw(&mut terminal, &mut executor, &mut runtime_state, machine);
                selection_samples.push(started.elapsed());
            }

            let mut grouping_samples = Vec::with_capacity(31);
            let mut grouping_command_samples = Vec::with_capacity(31);
            let mut grouping_paint_samples = Vec::with_capacity(31);
            for _ in 0..31 {
                let started = Instant::now();
                assert!(
                    executor
                        .execute(Command::ToggleTasksOverviewGrouping)
                        .success
                );
                let command_elapsed = started.elapsed();
                let paint_started = Instant::now();
                draw(&mut terminal, &mut executor, &mut runtime_state, machine);
                assert_painted_projection(&executor, &runtime_state);
                grouping_command_samples.push(command_elapsed);
                grouping_paint_samples.push(paint_started.elapsed());
                grouping_samples.push(started.elapsed());
                assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 1);
            }
            let mut completed_samples = Vec::with_capacity(31);
            let mut completed_command_samples = Vec::with_capacity(31);
            let mut completed_paint_samples = Vec::with_capacity(31);
            for _ in 0..31 {
                let started = Instant::now();
                assert!(
                    executor
                        .execute(Command::ToggleTasksOverviewCompleted)
                        .success
                );
                let command_elapsed = started.elapsed();
                let paint_started = Instant::now();
                draw(&mut terminal, &mut executor, &mut runtime_state, machine);
                assert_painted_projection(&executor, &runtime_state);
                completed_command_samples.push(command_elapsed);
                completed_paint_samples.push(paint_started.elapsed());
                completed_samples.push(started.elapsed());
                assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 1);
            }
            let (warm_median, warm_max) = median_and_max(&mut warm_samples);
            let (selection_median, selection_max) = median_and_max(&mut selection_samples);
            let (grouping_median, grouping_max) = median_and_max(&mut grouping_samples);
            let (grouping_command_median, grouping_command_max) =
                median_and_max(&mut grouping_command_samples);
            let (grouping_paint_median, grouping_paint_max) =
                median_and_max(&mut grouping_paint_samples);
            let (completed_median, completed_max) = median_and_max(&mut completed_samples);
            let (completed_command_median, completed_command_max) =
                median_and_max(&mut completed_command_samples);
            let (completed_paint_median, completed_paint_max) =
                median_and_max(&mut completed_paint_samples);
            eprintln!(
                "tasks_overview_perf image_mode={backend_name} source_images=file_backed_per_task cockpit_image_policy=text_only protocol_commands=0 pages=200 tasks={task_count} cargo_profile=test opt_level_env={requested_test_opt_level} debug_assertions={} backend=ratatui_test_backend terminal_e2e=false cold_ms={:.3} warm_paint_median_ms={:.3} warm_paint_max_ms={:.3} selection_paint_median_ms={:.3} selection_paint_max_ms={:.3} toggle_grouping_paint_median_ms={:.3} toggle_grouping_paint_max_ms={:.3} toggle_completed_paint_median_ms={:.3} toggle_completed_paint_max_ms={:.3} grouping_command_median_ms={:.3} grouping_command_max_ms={:.3} grouping_paint_median_ms={:.3} grouping_paint_max_ms={:.3} completed_command_median_ms={:.3} completed_command_max_ms={:.3} completed_paint_median_ms={:.3} completed_paint_max_ms={:.3}",
                cfg!(debug_assertions),
                cold_render.as_secs_f64() * 1_000.0,
                warm_median.as_secs_f64() * 1_000.0,
                warm_max.as_secs_f64() * 1_000.0,
                selection_median.as_secs_f64() * 1_000.0,
                selection_max.as_secs_f64() * 1_000.0,
                grouping_median.as_secs_f64() * 1_000.0,
                grouping_max.as_secs_f64() * 1_000.0,
                completed_median.as_secs_f64() * 1_000.0,
                completed_max.as_secs_f64() * 1_000.0,
                grouping_command_median.as_secs_f64() * 1_000.0,
                grouping_command_max.as_secs_f64() * 1_000.0,
                grouping_paint_median.as_secs_f64() * 1_000.0,
                grouping_paint_max.as_secs_f64() * 1_000.0,
                completed_command_median.as_secs_f64() * 1_000.0,
                completed_command_max.as_secs_f64() * 1_000.0,
                completed_paint_median.as_secs_f64() * 1_000.0,
                completed_paint_max.as_secs_f64() * 1_000.0,
            );
        }
    }

    #[test]
    fn unresolved_workspace_clears_viewport_and_skips_default_page_rendering() {
        let config = AppConfig::default();
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );

        let backend = TestBackend::new(40, 10);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");

        terminal
            .draw(|frame| {
                let _ = render_viewport_content(
                    frame,
                    Rect::new(0, 0, 40, 10),
                    ViewportRenderContext {
                        config: &config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: 40,
                        allow_prepared_rows_reuse: false,
                        source_reveal_block: None,
                        inline_image_machine: &InlineImageRenderMachine::Disabled,
                        link_index: &link_index,
                        executor: &mut executor,
                        runtime_state: &mut runtime_state,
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

        assert!(!rendered.contains("default"));
        assert!(runtime_state.last_page_rows.is_empty());
        assert!(runtime_state.last_stream_rows.is_empty());
    }

    #[test]
    fn unchanged_inactive_pane_reuses_rows_without_changing_the_final_buffer() {
        let mut config = AppConfig::default();
        config.visual.page_header.enabled = false;
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page_key = match &executor.view_mode {
            ViewMode::SinglePage(page_key) => page_key.clone(),
            mode => panic!("expected single-page test mode, got {mode:?}"),
        };
        let first_block = executor
            .document
            .get_page(&page_key)
            .and_then(|page| page.root_blocks.first())
            .copied()
            .expect("default page should have a root block");
        executor
            .document
            .get_block_mut(&first_block)
            .expect("default block should exist")
            .insert_text(0, "inactive pane text");
        executor.set_editor_mode(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            true,
        );
        let mut terminal =
            Terminal::new(TestBackend::new(40, 6)).expect("terminal should initialise");

        fn draw_inactive(
            terminal: &mut Terminal<TestBackend>,
            config: &AppConfig,
            link_index: &Rc<RefCell<LinkIndex>>,
            runtime_state: &mut AppRuntimeState,
            executor: &mut CommandExecutor,
        ) {
            terminal
                .draw(|frame| {
                    let _ = render_viewport_content(
                        frame,
                        Rect::new(0, 0, 40, 6),
                        ViewportRenderContext {
                            config,
                            workspace_dir: Path::new("/tmp"),
                            current_wrap_width: 40,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index,
                            executor,
                            runtime_state,
                        },
                    );
                })
                .expect("inactive pane should render");
        }

        draw_inactive(
            &mut terminal,
            &config,
            &link_index,
            &mut runtime_state,
            &mut executor,
        );
        let collected_buffer = terminal.backend().buffer().clone();
        draw_inactive(
            &mut terminal,
            &config,
            &link_index,
            &mut runtime_state,
            &mut executor,
        );

        assert_eq!(terminal.backend().buffer(), &collected_buffer);
        assert_eq!(runtime_state.prepared_row_collection_count, 1);
        assert_eq!(runtime_state.prepared_row_reuse_count, 1);

        runtime_state.invalidate_pane_viewports_after_document_mutation();
        draw_inactive(
            &mut terminal,
            &config,
            &link_index,
            &mut runtime_state,
            &mut executor,
        );
        assert_eq!(runtime_state.prepared_row_collection_count, 2);
        assert_eq!(runtime_state.prepared_row_reuse_count, 1);
    }

    #[test]
    fn source_reveal_positions_below_fold_page_block_without_creating_cursor_or_selection() {
        let mut config = AppConfig::default();
        config.visual.page_header.enabled = false;
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page = PageKey::from_name("source");
        executor.document.get_or_create_page("source".to_string());
        for index in 0..8 {
            let block = executor
                .document
                .create_block_with_text(&format!("before {index}"));
            executor.document.add_root_block_to_page(&page, block);
        }
        let source = executor
            .document
            .create_block_with_text("revealed page source");
        executor.document.add_root_block_to_page(&page, source);
        executor.view_mode = ViewMode::single_page(page);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let mut terminal =
            Terminal::new(TestBackend::new(40, 4)).expect("terminal should initialize");
        let mut result = None;
        terminal
            .draw(|frame| {
                result = Some(render_viewport_content(
                    frame,
                    Rect::new(0, 0, 40, 4),
                    ViewportRenderContext {
                        config: &config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: 40,
                        allow_prepared_rows_reuse: false,
                        source_reveal_block: Some(source),
                        inline_image_machine: &InlineImageRenderMachine::Disabled,
                        link_index: &link_index,
                        executor: &mut executor,
                        runtime_state: &mut runtime_state,
                    },
                ));
            })
            .expect("page reveal should render");

        assert!(runtime_state.viewport.scroll_offset() > 0);
        assert!(runtime_state.last_page_rows.iter().skip(runtime_state.viewport.scroll_offset()).take(4)
            .any(|row| matches!(row, crate::ui::renderer::PageVisualRow::Content(content) if content.block_id == source)));
        assert!(executor.editor_mode().selected_block().is_none());
        assert_eq!(result.expect("render result").cursor_screen_pos, None);
    }

    #[test]
    fn source_reveal_positions_below_fold_journal_block_without_creating_cursor_or_selection() {
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let date = chrono::NaiveDate::from_ymd_opt(2026, 7, 17).expect("valid date");
        let page = PageKey::from_name("2026_07_17");
        executor
            .document
            .get_or_create_page_with_key(page.clone(), "2026-07-17".to_string());
        for index in 0..8 {
            let block = executor
                .document
                .create_block_with_text(&format!("before {index}"));
            executor.document.add_root_block_to_page(&page, block);
        }
        let source = executor
            .document
            .create_block_with_text("revealed journal source");
        executor.document.add_root_block_to_page(&page, source);
        executor.view_mode = ViewMode::journal_stream(date);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let mut terminal =
            Terminal::new(TestBackend::new(40, 4)).expect("terminal should initialize");
        let mut result = None;
        terminal
            .draw(|frame| {
                result = Some(render_viewport_content(
                    frame,
                    Rect::new(0, 0, 40, 4),
                    ViewportRenderContext {
                        config: &config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: 40,
                        allow_prepared_rows_reuse: false,
                        source_reveal_block: Some(source),
                        inline_image_machine: &InlineImageRenderMachine::Disabled,
                        link_index: &link_index,
                        executor: &mut executor,
                        runtime_state: &mut runtime_state,
                    },
                ));
            })
            .expect("journal reveal should render");

        assert!(runtime_state.viewport.scroll_offset() > 0);
        assert!(runtime_state.last_stream_rows.iter().skip(runtime_state.viewport.scroll_offset()).take(4)
            .any(|row| matches!(row, crate::ui::renderer::StreamVisualRow::Content(content) if content.block_id == source)));
        assert!(executor.editor_mode().selected_block().is_none());
        assert_eq!(result.expect("render result").cursor_screen_pos, None);
    }

    #[test]
    fn pck11a_single_page_prepared_rows_key_includes_occurrence_context() {
        use crate::core::view_mode::SinglePageCursorContext;
        use crate::core::view_state::ViewTarget;

        let page = PageKey::from_name("Self");
        let mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        let search = crate::ui::page_search::PageSearchState::default();
        let dimensions = crate::ui::inline_images::InlineImageDimensionCache::default();
        let make_key = |single_page_cursor_context| {
            PreparedRowsKey::from_inputs(PreparedRowsInputs {
                view_target: ViewTarget::SinglePage(page.clone()),
                view_mode: ViewMode::single_page(page.clone()),
                editor_mode: mode.clone(),
                stream_cursor_context: crate::core::view_mode::StreamCursorContext::MainContent,
                single_page_cursor_context,
                property_browse_row_position: None,
                namespace_tag_row_position: None,
                page_search: &search,
                viewport_area: Rect::new(0, 0, 80, 20),
                source_reveal_block: None,
                source_reveal_applied: false,
                inline_image_machine: InlineImageRenderMachine::Disabled.kind(),
                inline_image_cell_size: None,
                inline_image_dimensions: &dimensions,
            })
        };

        assert!(
            make_key(SinglePageCursorContext::MainContent)
                != make_key(SinglePageCursorContext::Backlinks)
        );
    }

    #[test]
    fn pck11e_namespace_navigation_and_render_share_row_position() {
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut document = Document::new();
        for name in ["Area/Alpha", "Area/Beta", "Seed"] {
            document.get_or_create_page(name.to_string());
        }
        let seed = PageKey::from_name("Seed");
        let seed_block = document.create_block_with_text("seed");
        document.add_root_block_to_page(&seed, seed_block);
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(seed_block, 0),
            Rc::clone(&index),
            1000,
        );
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Area".into()
                })
                .success
        );
        assert!(executor.execute(Command::SelectNextBlock).success);

        let mode = executor.editor_mode();
        let mut wrap = WrapCache::new();
        let mut format = FormatCache::new();
        let mut highlight = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let config = AppConfig::default();
        let index_ref = index.borrow();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            80,
            &config.visual,
            &index_ref,
        );
        let (rows, cursor, _) = renderer.build_namespace_overview_visual_rows_with_selection(
            &PageKey::from_name("Area"),
            executor.namespace_tag_row_position(),
        );
        let (row, _) = cursor.expect("selected namespace row");
        assert!(
            matches!(&rows[row], PageVisualRow::BacklinksHeader { text, .. }
            if text == "[[Area/Beta]]")
        );

        let search = crate::ui::page_search::PageSearchState::default();
        let dimensions = crate::ui::inline_images::InlineImageDimensionCache::default();
        let make_key = |position| {
            PreparedRowsKey::from_inputs(PreparedRowsInputs {
                view_target: executor.current_view_target(),
                view_mode: executor.view_mode.clone(),
                editor_mode: mode.clone(),
                stream_cursor_context: executor.stream_cursor_context().clone(),
                single_page_cursor_context: executor.single_page_cursor_context(),
                property_browse_row_position: None,
                namespace_tag_row_position: position,
                page_search: &search,
                viewport_area: Rect::new(0, 0, 80, 20),
                source_reveal_block: None,
                source_reveal_applied: false,
                inline_image_machine: InlineImageRenderMachine::Disabled.kind(),
                inline_image_cell_size: None,
                inline_image_dimensions: &dimensions,
            })
        };
        assert!(make_key(Some(0)) != make_key(Some(1)));
    }

    #[test]
    fn pck11e_tag_navigation_and_render_skip_headers() {
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut document = Document::new();
        for name in ["Alpha", "Beta"] {
            document.get_or_create_page(name.to_string());
        }
        let alpha = PageKey::from_name("Alpha");
        let beta = PageKey::from_name("Beta");
        let first = document.create_block_with_text("first #focus");
        let second = document.create_block_with_text("second tagged block wraps #focus");
        document.add_root_block_to_page(&alpha, first);
        document.add_root_block_to_page(&beta, second);
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(first, 0),
            Rc::clone(&index),
            1000,
        );
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "tag:focus".into()
                })
                .success
        );
        assert!(executor.execute(Command::SelectNextBlock).success);

        let mode = executor.editor_mode();
        let mut wrap = WrapCache::new();
        let mut format = FormatCache::new();
        let mut highlight = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let config = AppConfig::default();
        let index_ref = index.borrow();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            12,
            &config.visual,
            &index_ref,
        );
        let (rows, cursor, _) = renderer.build_tag_overview_visual_rows_with_selection(
            "focus",
            executor.namespace_tag_row_position(),
        );
        let (row, _) = cursor.expect("selected tag row");
        assert!(matches!(&rows[row], PageVisualRow::Content(content)
            if content.block_id == second && content.line_index == 0 && content.selected));
        assert!(
            rows.iter()
                .filter_map(|row| match row {
                    PageVisualRow::Content(content) if content.selected => Some(content.block_id),
                    _ => None,
                })
                .all(|block_id| block_id == second)
        );
    }
}
