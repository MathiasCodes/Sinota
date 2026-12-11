use std::path::Path;
use std::rc::Rc;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Clear;

use crate::app::runtime::state::{AppRuntimeState, RunningDurationTarget};
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::BlockId;
use crate::core::view_mode::ViewMode;
use crate::ui::inline_images::{
    InlineImageRenderMachine, build_page_render_commands, build_stream_render_commands,
};
use crate::ui::renderer::{
    PageViewportWidget, PageVisualRow, StreamViewportWidget, StreamVisualRow, VisualRow,
    VisualRowKind,
};

use super::{ViewportRenderResult, log_render_end};

pub(super) fn draw_prepared_rows(
    frame: &mut Frame<'_>,
    viewport_area: Rect,
    config: &AppConfig,
    workspace_dir: &Path,
    inline_image_machine: &InlineImageRenderMachine,
    executor: &CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> Option<ViewportRenderResult> {
    let height = viewport_area.height as usize;
    let inline_image_commands = if matches!(executor.view_mode, ViewMode::JournalStream { .. }) {
        let offset = super::clamp_scroll_offset(
            runtime_state.viewport.scroll_offset(),
            runtime_state.last_stream_rows.len(),
            height,
        );
        runtime_state.viewport.set_scroll_offset(offset);
        let mut widget = StreamViewportWidget::new(
            Rc::clone(&runtime_state.last_stream_rows),
            None,
            false,
            &config.visual,
            offset,
        );
        // As for pages, keep a pending scroll delta until reuse is certain.
        let pending_scroll_delta = runtime_state.scroll_delta;
        if let Some(delta) = pending_scroll_delta {
            widget.scroll_by(delta, height);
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
        let visible_rows = Rc::clone(&runtime_state.last_stream_rows);
        super::set_visible_stream_duration_targets(
            &visible_rows,
            widget.scroll_offset(),
            height,
            &executor.document,
            now,
            runtime_state,
        );
        // A redraw after a minute boundary must not repaint the previous
        // value; the full build wraps the current one afresh.
        if stream_duration_rows_are_stale(
            &visible_rows,
            widget.scroll_offset(),
            height,
            &runtime_state.running_duration_targets,
        ) {
            return None;
        }
        if pending_scroll_delta.is_some() {
            runtime_state.scroll_delta = None;
            runtime_state
                .viewport
                .set_scroll_offset(widget.scroll_offset());
        }
        let commands = if inline_image_machine.is_active() {
            build_stream_render_commands(
                &runtime_state.last_stream_rows,
                widget.scroll_offset(),
                viewport_area,
                &config.visual,
                &executor.document,
                workspace_dir,
                &mut runtime_state.resolved_path_cache,
            )
        } else {
            Vec::new()
        };
        frame.render_widget(Clear, viewport_area);
        frame.render_widget(widget, viewport_area);
        log_render_end(runtime_state.last_stream_rows.len());
        commands
    } else {
        let tasks_overview = matches!(executor.view_mode, ViewMode::TasksOverview { .. });
        let offset = super::clamp_scroll_offset(
            runtime_state.viewport.scroll_offset(),
            runtime_state.last_page_rows.len(),
            height,
        );
        runtime_state.viewport.set_scroll_offset(offset);
        let mut widget = PageViewportWidget::new(
            Rc::clone(&runtime_state.last_page_rows),
            None,
            false,
            &config.visual,
            offset,
        );
        // Keep a pending scroll delta until reuse is certain; a stale-row
        // fallback hands it to the full build untouched.
        let pending_scroll_delta = runtime_state.scroll_delta;
        if let Some(delta) = pending_scroll_delta {
            widget.scroll_by(delta, height);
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
        let visible_rows = Rc::clone(&runtime_state.last_page_rows);
        super::set_visible_page_duration_targets(
            &visible_rows,
            widget.scroll_offset(),
            height,
            &executor.document,
            now,
            tasks_overview,
            runtime_state,
        );
        if !tasks_overview
            && source_duration_rows_are_stale(
                &visible_rows,
                widget.scroll_offset(),
                height,
                &runtime_state.running_duration_targets,
            )
        {
            return None;
        }
        if pending_scroll_delta.is_some() {
            runtime_state.scroll_delta = None;
            runtime_state
                .viewport
                .set_scroll_offset(widget.scroll_offset());
        }
        if tasks_overview {
            // Only cockpit cells take a block-wide value. Source rows keep
            // their prepared wrapped fragments.
            widget.set_duration_overrides(
                runtime_state
                    .running_duration_targets
                    .iter()
                    .map(|target| (target.block_id, target.display.clone(), target.warning)),
            );
        }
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
        if let Some(rewrap) = crate::ui::renderer::page::rewrap_compact_detail_groups(
            &runtime_state.last_page_rows,
            &overrides,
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
            let old_rows = Rc::clone(&runtime_state.last_page_rows);
            let replaced_count = window_end.saturating_sub(window_start);
            let mut rows = Vec::with_capacity(
                old_rows
                    .len()
                    .saturating_sub(replaced_count)
                    .saturating_add(window_rows.len()),
            );
            rows.extend(old_rows[..window_start].iter().cloned());
            rows.extend(window_rows);
            rows.extend(old_rows[window_end..].iter().cloned());
            let rows: Rc<[crate::ui::renderer::PageVisualRow]> = rows.into();
            runtime_state.last_page_rows = Rc::clone(&rows);
            runtime_state.tasks_overview_visual_rows_cache = None;
            runtime_state.tasks_overview_visual_rows_variants.clear();
            runtime_state.invalidate_all_prepared_rows();
            let mapped_offset = window_start.saturating_add(mapped_offset);
            runtime_state.viewport.set_scroll_offset(mapped_offset);
            widget.rows = rows;
            widget.scroll_offset = mapped_offset;
        }
        let commands = if inline_image_machine.is_active() {
            build_page_render_commands(
                &runtime_state.last_page_rows,
                widget.scroll_offset(),
                viewport_area,
                &config.visual,
                &executor.document,
                workspace_dir,
                &mut runtime_state.resolved_path_cache,
            )
        } else {
            Vec::new()
        };
        frame.render_widget(Clear, viewport_area);
        frame.render_widget(widget, viewport_area);
        log_render_end(runtime_state.last_page_rows.len());
        commands
    };
    runtime_state.last_viewport_area = viewport_area;
    runtime_state.pending_stream_scroll_anchor = None;

    Some(ViewportRenderResult {
        encountered_error: false,
        cursor_screen_pos: None,
        inline_image_commands,
    })
}

/// Whether a visible derived duration no longer matches the wrapped fragments
/// held by the prepared source rows.
///
/// The fragments of one owner are compared as a whole, ignoring the whitespace
/// consumed by wrapping, so reuse never needs to repaint a value per row.
fn source_duration_rows_are_stale(
    rows: &[PageVisualRow],
    offset: usize,
    height: usize,
    targets: &[RunningDurationTarget],
) -> bool {
    duration_rows_are_stale(rows, offset, height, targets, |row, owner| match row {
        PageVisualRow::Content(content) => derived_duration_fragment(content, owner),
        _ => None,
    })
}

/// Journal stream counterpart of [`source_duration_rows_are_stale`].
fn stream_duration_rows_are_stale(
    rows: &[StreamVisualRow],
    offset: usize,
    height: usize,
    targets: &[RunningDurationTarget],
) -> bool {
    duration_rows_are_stale(rows, offset, height, targets, |row, owner| match row {
        StreamVisualRow::Content(content) => derived_duration_fragment(content, owner),
        _ => None,
    })
}

fn duration_rows_are_stale<R>(
    rows: &[R],
    offset: usize,
    height: usize,
    targets: &[RunningDurationTarget],
    fragment_of: impl Fn(&R, BlockId) -> Option<&str>,
) -> bool {
    let end = offset.saturating_add(height).min(rows.len());
    targets.iter().any(|target| {
        let fragment = |row| fragment_of(row, target.block_id);
        let Some(visible) = (offset.min(end)..end).find(|index| fragment(&rows[*index]).is_some())
        else {
            return false;
        };
        let mut start = visible;
        while start > 0 && fragment(&rows[start - 1]).is_some() {
            start -= 1;
        }
        let painted = rows[start..]
            .iter()
            .map_while(fragment)
            .flat_map(str::chars)
            .filter(|character| !character.is_whitespace());
        let prefix = if target.warning {
            ""
        } else {
            target.duration_prefix.as_str()
        };
        let expected = prefix
            .chars()
            .chain(target.display.chars())
            .filter(|character| !character.is_whitespace());
        !painted.eq(expected)
    })
}

fn derived_duration_fragment(content: &VisualRow, owner: BlockId) -> Option<&str> {
    (content.block_id == owner && content.kind == VisualRowKind::DerivedDuration)
        .then_some(content.text.as_ref())
}
