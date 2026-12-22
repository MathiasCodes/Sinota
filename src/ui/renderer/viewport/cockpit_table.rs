//! Task cockpit table layout (`spec/180-task-cockpit.md` §3.4).
//!
//! Task rows show Priority, Status, Task, Due and Source in fixed columns,
//! separated by one space. Only the first visual row of a task carries the
//! non-Task cells; continuation rows keep them blank so wrapped text stays
//! inside the Task column. Every width is measured with the terminal-safe
//! display width.
//!
//! Narrow viewports first drop the Source column and then fall back to the
//! compact layout of [`super::cockpit_compact`].

use crate::core::cache::RenderTextVariant;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::{ParsedTaskMetadata, TaskPriority, TaskStatus, TimeTrackingState};
use crate::core::view_mode::TasksOverviewProjectionRow;
use crate::ui::renderer::helpers::terminal_safe_display_width;
use crate::ui::renderer::types::{PageVisualRow, TaskTableCell, TaskTableColumns, VisualRow};
use ratatui::style::{Color, Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;

use super::ViewportRenderer;

/// Presentation depth of cockpit task rows: one level inside the group header.
pub(super) const COCKPIT_TASK_DEPTH: usize = 1;
const PRIORITY_WIDTH: usize = 1;
const DUE_WIDTH: usize = 10;
const MAX_SOURCE_WIDTH: usize = 24;
/// The longest status keyword sets the Status column width.
const LONGEST_STATUS_KEYWORD: &str = "DOING";
const CLIP_MARKER: char = '…';
/// Narrowest Task column of the table layout; below it the Source column is
/// dropped, and below it again the compact layout is used.
pub(crate) const MIN_TASK_COLUMN_WIDTH: usize = 20;

/// Row layout of one cockpit rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CockpitLayout {
    /// Fixed table columns with one column header.
    Table(CockpitTableLayout),
    /// Task text with status keyword and a secondary detail line, without
    /// column header.
    Compact,
}

/// Column widths of one cockpit table rendering, in terminal cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CockpitTableLayout {
    pub(crate) status_width: usize,
    pub(crate) task_width: usize,
    pub(crate) due_width: usize,
    pub(crate) time_width: usize,
    /// `None` when the viewport is too narrow for the Source column.
    pub(crate) source_width: Option<usize>,
}

/// Cells of a task's first visual row and of its continuation rows.
struct CockpitTaskCells {
    first: TaskTableColumns,
    continuation: TaskTableColumns,
}

impl<'a> ViewportRenderer<'a> {
    /// Row layout for `projection_rows` at the renderer's width.
    ///
    /// Status, Due and Source are at least as wide as their header labels so
    /// the column header stays readable; Source fits the longest visible source
    /// label, at most 24 cells; Task takes the remaining width. When Task would
    /// be narrower than [`MIN_TASK_COLUMN_WIDTH`], Source is omitted; when it
    /// is still narrower, the compact layout is used.
    pub(crate) fn cockpit_layout(
        &mut self,
        projection_rows: &[TasksOverviewProjectionRow],
    ) -> CockpitLayout {
        let status_width = terminal_safe_display_width(LONGEST_STATUS_KEYWORD).max(
            terminal_safe_display_width(&self.cockpit_column_label("status")),
        );
        let due_width = DUE_WIDTH.max(terminal_safe_display_width(
            &self.cockpit_column_label("due"),
        ));
        let time_width = projection_rows
            .iter()
            .filter_map(|row| match row {
                TasksOverviewProjectionRow::Task {
                    source_block_id, ..
                } => self
                    .task_time_state(source_block_id)
                    .and_then(time_cell_text)
                    .map(|text| terminal_safe_display_width(&text)),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            .max(terminal_safe_display_width(
                &self.cockpit_column_label("time"),
            ));
        let longest_source = projection_rows
            .iter()
            .filter_map(|row| match row {
                TasksOverviewProjectionRow::Task {
                    source_page_key, ..
                } => Some(terminal_safe_display_width(
                    &self.cockpit_source_label(source_page_key),
                )),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let source_width = longest_source
            .max(terminal_safe_display_width(
                &self.cockpit_column_label("source"),
            ))
            .min(MAX_SOURCE_WIDTH);
        let fixed = COCKPIT_TASK_DEPTH * self.config.indent_width
            + (PRIORITY_WIDTH + 1)
            + (status_width + 1)
            + (1 + due_width)
            + (1 + time_width);
        let with_source = self.wrap_width.saturating_sub(fixed + 1 + source_width);
        if with_source >= MIN_TASK_COLUMN_WIDTH {
            return CockpitLayout::Table(CockpitTableLayout {
                status_width,
                task_width: with_source,
                due_width,
                source_width: Some(source_width),
                time_width,
            });
        }
        let without_source = self.wrap_width.saturating_sub(fixed);
        if without_source >= MIN_TASK_COLUMN_WIDTH {
            return CockpitLayout::Table(CockpitTableLayout {
                status_width,
                task_width: without_source,
                due_width,
                source_width: None,
                time_width,
            });
        }
        CockpitLayout::Compact
    }

    /// Display name of a task's source page or journal day.
    pub(super) fn cockpit_source_label(&self, source_page_key: &PageKey) -> String {
        self.document
            .get_page(source_page_key)
            .map(|page| page.display_name.clone())
            .unwrap_or_else(|| source_page_key.as_str().to_string())
    }

    /// The non-selectable column header line: empty Priority header, then
    /// Status, Task, Due and, when shown, Source labels aligned with their
    /// columns.
    pub(crate) fn cockpit_column_header_row(&self, layout: &CockpitTableLayout) -> PageVisualRow {
        let mut text = " ".repeat(COCKPIT_TASK_DEPTH * self.config.indent_width);
        text.push_str(&" ".repeat(PRIORITY_WIDTH + 1));
        let columns = [
            ("status", layout.status_width),
            ("task", layout.task_width),
            ("due", layout.due_width),
            ("time", layout.time_width),
        ]
        .into_iter()
        .chain(layout.source_width.map(|width| ("source", width)));
        for (key, width) in columns {
            text.push_str(&pad_to_width(
                &clip_to_width(&self.cockpit_column_label(key), width),
                width,
            ));
            text.push(' ');
        }
        PageVisualRow::BacklinksHeader {
            text: text.trim_end().to_string(),
            style: Style::default().add_modifier(Modifier::DIM),
            is_section_header: false,
        }
    }

    /// Reflow a cached table by widening its Time column without reparsing or
    /// rerendering task source blocks. Return `None` when task text would need
    /// a new visual row or the table would cross its compact-layout threshold.
    pub(crate) fn reflow_cached_task_table_rows(
        &self,
        rows: &[PageVisualRow],
        duration_overrides: &std::collections::HashMap<
            BlockId,
            crate::ui::renderer::page::DurationOverride,
        >,
    ) -> Option<Vec<PageVisualRow>> {
        let columns = rows.iter().find_map(|row| match row {
            PageVisualRow::Content(content) => content
                .task_table
                .as_deref()
                .filter(|columns| !columns.is_child()),
            _ => None,
        })?;
        let layout = CockpitTableLayout {
            status_width: columns.leading.get(1)?.width,
            task_width: columns.task_width,
            due_width: columns.trailing.first()?.width,
            time_width: columns.trailing.get(1)?.width,
            source_width: columns.trailing.get(2).map(|cell| cell.width),
        };
        let required_time_width = duration_overrides
            .values()
            .map(|value| terminal_safe_display_width(&value.display))
            .max()
            .unwrap_or(layout.time_width)
            .max(layout.time_width);
        let delta = required_time_width.saturating_sub(layout.time_width);
        if delta == 0 {
            return Some(rows.to_vec());
        }
        let mut source_width = layout.source_width;
        let mut task_width = layout.task_width.saturating_sub(delta);
        if task_width < MIN_TASK_COLUMN_WIDTH {
            let source_width = source_width.take()?;
            task_width = task_width.saturating_add(source_width + 1);
        }
        let updated_layout = CockpitTableLayout {
            task_width,
            time_width: required_time_width,
            source_width,
            ..layout
        };
        for row in rows {
            if let PageVisualRow::Content(content) = row
                && let Some(columns) = content.task_table.as_deref()
                && terminal_safe_display_width(&content.text) + columns.prefix_width() > task_width
            {
                return None;
            }
        }
        let old_header_text = match self.cockpit_column_header_row(&layout) {
            PageVisualRow::BacklinksHeader { text, .. } => text,
            _ => unreachable!(),
        };
        let new_header = self.cockpit_column_header_row(&updated_layout);
        let mut updated_rows = Vec::with_capacity(rows.len());
        for row in rows {
            match row {
                PageVisualRow::Content(content) => {
                    let mut content = content.clone();
                    if let Some(columns) = content.task_table.as_deref() {
                        let mut columns = columns.clone();
                        let is_child = columns.is_child();
                        columns.task_width = task_width;
                        if source_width.is_none() && columns.trailing.len() > 2 {
                            columns.trailing.pop();
                        }
                        if let Some(time) = columns.trailing.get_mut(1) {
                            time.width = required_time_width;
                            if content.line_index == 0
                                && !is_child
                                && let Some(value) = duration_overrides.get(&content.block_id)
                            {
                                time.text = value.display.clone();
                                time.style = if value.warning {
                                    Style::default().fg(Color::Yellow)
                                } else {
                                    Style::default().fg(self.config.time_tracking.running_color)
                                };
                            }
                        }
                        content.task_table = Some(Box::new(columns));
                    }
                    updated_rows.push(PageVisualRow::Content(content));
                }
                PageVisualRow::BacklinksHeader { text, .. } if *text == old_header_text => {
                    updated_rows.push(new_header.clone());
                }
                other => updated_rows.push(other.clone()),
            }
        }
        Some(updated_rows)
    }

    /// Visual rows of one table task: its Task column text, with the table
    /// cells on the first row and blank cells on continuation rows.
    pub(super) fn cockpit_table_task_rows(
        &mut self,
        layout: &CockpitTableLayout,
        status: TaskStatus,
        metadata: &ParsedTaskMetadata,
        source_page_key: &PageKey,
        source_block_id: &BlockId,
    ) -> Vec<VisualRow> {
        let cells =
            self.cockpit_task_cells(layout, status, metadata, source_page_key, source_block_id);
        // Tasks of different lists are collected here, so they keep bullets.
        let prefix = self.cockpit_column_prefix(self.bullet_prefix_of(source_block_id), 0);
        let wrap_width = self.wrap_width;
        self.wrap_width = layout.task_width.saturating_sub(prefix.width).max(1);
        let mut rows =
            self.render_cockpit_task_block(source_block_id, RenderTextVariant::TaskCockpit);
        self.wrap_width = wrap_width;
        for (index, row) in rows.iter_mut().enumerate() {
            let mut columns = if index == 0 {
                cells.first.clone()
            } else {
                cells.continuation.clone()
            };
            columns.prefix = if index == 0 {
                prefix.first.clone()
            } else {
                prefix.continuation.clone()
            };
            row.task_table = Some(Box::new(columns));
        }
        // The child subtree follows the task text with blank cells.
        rows.extend(self.cockpit_child_rows(source_block_id, &cells.continuation));
        rows
    }

    /// Table cells of one task row.
    fn cockpit_task_cells(
        &mut self,
        layout: &CockpitTableLayout,
        status: TaskStatus,
        metadata: &ParsedTaskMetadata,
        source_page_key: &PageKey,
        source_block_id: &BlockId,
    ) -> CockpitTaskCells {
        let warning = Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD);
        let (priority, priority_style) = if metadata.priority_error.is_some() {
            ("?", warning)
        } else {
            match metadata.priority {
                Some(TaskPriority::High) => ("↑", Style::default().add_modifier(Modifier::BOLD)),
                Some(TaskPriority::Low) => ("↓", Style::default().add_modifier(Modifier::DIM)),
                Some(TaskPriority::Normal) | None => ("", Style::default()),
            }
        };
        let (due, due_style) = if metadata.due_error.is_some() {
            ("!".to_string(), warning)
        } else {
            (
                metadata
                    .due_date
                    .map(|date| date.format("%Y-%m-%d").to_string())
                    .unwrap_or_default(),
                Style::default(),
            )
        };
        let time_state = self
            .task_time_state(source_block_id)
            .unwrap_or(TimeTrackingState::Absent);
        let time = time_cell_text(time_state).unwrap_or_default();
        let time_style = match time_state {
            TimeTrackingState::Invalid(_) => warning,
            TimeTrackingState::Valid { open: true, .. } => {
                Style::default().fg(self.config.time_tracking.running_color)
            }
            TimeTrackingState::Valid { paused: true, .. } => {
                Style::default().fg(self.config.time_tracking.paused_color)
            }
            _ => Style::default(),
        };
        let first = TaskTableColumns {
            leading: vec![
                cell(priority.to_string(), PRIORITY_WIDTH, priority_style),
                cell(
                    status_keyword(status).to_string(),
                    layout.status_width,
                    self.task_status_keyword_span_style(status),
                ),
            ],
            task_width: layout.task_width,
            trailing: [
                cell(due, layout.due_width, due_style),
                cell(time, layout.time_width, time_style),
            ]
            .into_iter()
            .chain(layout.source_width.map(|width| {
                cell(
                    clip_to_width(&self.cockpit_source_label(source_page_key), width),
                    width,
                    Style::default().add_modifier(Modifier::DIM),
                )
            }))
            .collect(),
            prefix: String::new(),
            child_of: None,
        };
        let continuation = TaskTableColumns {
            leading: first
                .leading
                .iter()
                .map(|cell| TaskTableCell::blank(cell.width))
                .collect(),
            task_width: layout.task_width,
            trailing: first
                .trailing
                .iter()
                .map(|cell| TaskTableCell::blank(cell.width))
                .collect(),
            prefix: String::new(),
            child_of: None,
        };
        CockpitTaskCells {
            first,
            continuation,
        }
    }

    pub(super) fn task_time_state(
        &mut self,
        source_block_id: &BlockId,
    ) -> Option<TimeTrackingState> {
        let block = self.document.get_block(source_block_id)?;
        let tracking =
            self.format_cache
                .get_or_parse_time_tracking(block.id, block.revision, || block.text.to_string());
        Some(tracking.evaluate(self.now))
    }

    fn cockpit_column_label(&self, key: &str) -> String {
        #[cfg(test)]
        if let Some(locale) = self.test_locale {
            return column_label_for_locale(key, locale);
        }
        column_label(key)
    }
}

fn cell(text: String, width: usize, style: Style) -> TaskTableCell {
    debug_assert!(terminal_safe_display_width(&text) <= width);
    TaskTableCell { text, width, style }
}

fn column_label(key: &str) -> String {
    column_label_for_locale(key, &rust_i18n::locale())
}

fn column_label_for_locale(key: &str, locale: &str) -> String {
    match key {
        "status" => rust_i18n::t!("tasks_overview.column.status", locale = locale),
        "task" => rust_i18n::t!("tasks_overview.column.task", locale = locale),
        "due" => rust_i18n::t!("tasks_overview.column.due", locale = locale),
        "time" => rust_i18n::t!("time_tracking.column", locale = locale),
        _ => rust_i18n::t!("tasks_overview.column.source", locale = locale),
    }
    .to_string()
}

pub(super) fn time_cell_text(state: TimeTrackingState) -> Option<String> {
    match state {
        TimeTrackingState::Absent => None,
        TimeTrackingState::Invalid(_) => Some("!".to_string()),
        valid @ TimeTrackingState::Valid { .. } => {
            let duration = valid.rounded_duration()?;
            let amount = if duration.hours == 0 {
                format!("{}m", duration.minutes)
            } else if duration.minutes == 0 {
                format!("{}h", duration.hours)
            } else {
                format!("{}h {}m", duration.hours, duration.minutes)
            };
            let marker = match valid {
                TimeTrackingState::Valid { open: true, .. } => ">",
                TimeTrackingState::Valid { paused: true, .. } => "||",
                _ => "",
            };
            Some(if marker.is_empty() {
                amount
            } else {
                format!("{marker} {amount}")
            })
        }
    }
}

fn status_keyword(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "TODO",
        TaskStatus::Doing => "DOING",
        TaskStatus::Done => "DONE",
    }
}

/// `text` clipped to `max_width` cells; a clipped text ends with `…`.
pub(super) fn clip_to_width(text: &str, max_width: usize) -> String {
    if terminal_safe_display_width(text) <= max_width {
        return text.to_string();
    }
    let marker_width = terminal_safe_display_width(&CLIP_MARKER.to_string());
    if max_width < marker_width {
        return String::new();
    }
    let mut clipped = String::new();
    let mut width = 0;
    for grapheme in text.graphemes(true) {
        let grapheme_width = terminal_safe_display_width(grapheme);
        if width + grapheme_width + marker_width > max_width {
            break;
        }
        clipped.push_str(grapheme);
        width += grapheme_width;
    }
    clipped.push(CLIP_MARKER);
    clipped
}

fn pad_to_width(text: &str, width: usize) -> String {
    let padding = width.saturating_sub(terminal_safe_display_width(text));
    format!("{text}{}", " ".repeat(padding))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_measures_grapheme_clusters() {
        let hearts = "\u{2764}\u{FE0F}".repeat(3);
        let clipped = clip_to_width(&hearts, 4);
        assert!(terminal_safe_display_width(&clipped) <= 4);
        assert_eq!(clipped, "\u{2764}\u{FE0F}\u{2026}");

        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let clipped = clip_to_width(&format!("{family}{family}"), 3);
        assert!(terminal_safe_display_width(&clipped) <= 3);
        assert!(!clipped.contains('\u{200D}') || clipped.contains(family));
    }

    #[test]
    fn clipping_keeps_fitting_text_and_marks_clipped_text() {
        assert_eq!(clip_to_width("Alpha", 5), "Alpha");
        assert_eq!(clip_to_width("Alphabet", 5), "Alph…");
        // A wide character that does not fit next to the marker is dropped.
        assert_eq!(clip_to_width("ab界c", 4), "ab…");
        assert_eq!(clip_to_width("ab", 0), "");
    }

    #[test]
    fn padding_uses_display_width() {
        assert_eq!(pad_to_width("界", 4), "界  ");
        assert_eq!(pad_to_width("long", 2), "long");
    }
}
