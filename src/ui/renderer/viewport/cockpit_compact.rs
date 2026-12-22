//! Task cockpit compact layout for narrow viewports
//! (`spec/180-task-cockpit.md` §3.4, narrow viewports).
//!
//! When even the table without its Source column leaves fewer than
//! [`super::cockpit_table::MIN_TASK_COLUMN_WIDTH`] cells for the Task column,
//! each task shows its text including the status keyword behind the ordinary
//! bullet, followed by a wrapped secondary detail line (due date, priority,
//! source) and any warning. Valid, unambiguous task property lines stay
//! hidden as in the table layout.

use crate::core::cache::RenderTextVariant;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::{ParsedTaskMetadata, TaskPriority, TimeTrackingState};
use crate::ui::renderer::helpers::{calculate_indent_and_bullet, terminal_safe_display_width};
use crate::ui::renderer::types::{PageVisualRow, TaskTableColumns, VisualRow, VisualSpan};
use ratatui::style::{Color, Style};
use unicode_segmentation::UnicodeSegmentation;

use super::ViewportRenderer;
use super::cockpit_table::COCKPIT_TASK_DEPTH;

impl<'a> ViewportRenderer<'a> {
    /// Visual rows of one compact cockpit task: the task text rows, the
    /// non-selectable detail and warning rows, and the child subtree rows
    /// that follow them.
    pub(super) fn cockpit_compact_task_rows(
        &mut self,
        source_block_id: &BlockId,
        metadata: &ParsedTaskMetadata,
        source_page_key: &PageKey,
    ) -> (Vec<VisualRow>, Vec<PageVisualRow>, Vec<VisualRow>) {
        let task_prefix_width = self.cockpit_compact_prefix_width(source_block_id);
        let wrap_width = self.wrap_width;
        self.wrap_width = wrap_width.saturating_sub(task_prefix_width).max(1);
        let task_rows =
            self.render_cockpit_task_block(source_block_id, RenderTextVariant::TaskCockpitCompact);
        self.wrap_width = wrap_width;

        // Detail rows sit one indentation level inside the task text, as far
        // as the width allows, and always leave at least one cell for text.
        let detail_prefix_width = (task_prefix_width + self.config.indent_width)
            .min(wrap_width.saturating_sub(3))
            .max(task_prefix_width.saturating_add(1))
            .min(wrap_width.saturating_sub(1));
        let detail_width = wrap_width.saturating_sub(detail_prefix_width);
        let prefix = " ".repeat(detail_prefix_width);
        let time_state = self
            .task_time_state(source_block_id)
            .unwrap_or(TimeTrackingState::Absent);
        let (details, spans, compact_time_range) =
            self.cockpit_compact_details(metadata, source_page_key, time_state);
        let mut detail_rows = Vec::new();
        let mut push_wrapped =
            |text: &str, spans: &[VisualSpan], time_range: Option<(usize, usize)>, style: Style| {
                let prefix_width = prefix.len();
                let mut detail_offset = 0;
                for (line, mut line_spans) in wrap_detail_with_spans(text, spans, detail_width) {
                    let line_start = detail_offset;
                    let line_end = line_start + line.len();
                    let row_time_range =
                        time_range.filter(|(start, end)| *start < line_end && *end > line_start);
                    detail_offset = line_end;
                    if text.as_bytes().get(detail_offset) == Some(&b'\n') {
                        detail_offset += 1;
                    }
                    for span in &mut line_spans {
                        span.start += prefix_width;
                        span.end += prefix_width;
                    }
                    detail_rows.push(PageVisualRow::StyledBacklinksHeader {
                        text: format!("{prefix}{line}"),
                        style,
                        spans: line_spans,
                        is_section_header: false,
                        task_owner: Some(*source_block_id),
                        compact_detail: Some(text.to_string()),
                        compact_time_range: row_time_range,
                    });
                }
            };
        push_wrapped(
            &details,
            &spans,
            compact_time_range,
            Style::default().fg(Color::DarkGray),
        );
        if metadata.due_error.is_some() || metadata.priority_error.is_some() {
            push_wrapped(
                &rust_i18n::t!("tasks_overview.warning"),
                &[],
                None,
                Style::default().fg(Color::Yellow),
            );
        }
        // The subtree sits one level deeper than the task text and uses the
        // table painter with empty cells, confined to the width inside the
        // presentation indentation.
        let blank = TaskTableColumns {
            leading: Vec::new(),
            task_width: wrap_width
                .saturating_sub(COCKPIT_TASK_DEPTH * self.config.indent_width)
                .max(1),
            trailing: Vec::new(),
            prefix: String::new(),
            child_of: None,
        };
        let child_rows = self.cockpit_child_rows(source_block_id, &blank);
        (task_rows, detail_rows, child_rows)
    }

    /// Width of the painted prefix of a compact task row: the presentation
    /// indentation plus the first-row bullet.
    fn cockpit_compact_prefix_width(&self, block_id: &BlockId) -> usize {
        let collapsed = self
            .document
            .get_block(block_id)
            .is_some_and(|block| block.collapsed);
        let bullet = if collapsed {
            self.config.collapsed_bullet.as_str()
        } else {
            self.config.standard_bullet.as_str()
        };
        let (indent, bullet, _) =
            calculate_indent_and_bullet(COCKPIT_TASK_DEPTH, 0, bullet, self.config);
        terminal_safe_display_width(&indent) + terminal_safe_display_width(&bullet)
    }

    /// Secondary detail text: due date, priority, time and source, as far as known.
    fn cockpit_compact_details(
        &self,
        metadata: &ParsedTaskMetadata,
        source_page_key: &PageKey,
        time_state: TimeTrackingState,
    ) -> (String, Vec<VisualSpan>, Option<(usize, usize)>) {
        let mut text = String::new();
        let mut spans = Vec::new();
        let mut compact_time_range = None;
        if let Some(date) = metadata.due_date {
            append_compact_detail(
                &mut text,
                &mut spans,
                rust_i18n::t!(
                    "tasks_overview.due",
                    date = date.format("%Y-%m-%d").to_string()
                )
                .as_ref(),
                None,
            );
        }
        if let Some(priority) = metadata.priority {
            let key = match priority {
                TaskPriority::High => "tasks_overview.priority_high",
                TaskPriority::Normal => "tasks_overview.priority_normal",
                TaskPriority::Low => "tasks_overview.priority_low",
            };
            append_compact_detail(
                &mut text,
                &mut spans,
                rust_i18n::t!("tasks_overview.priority", priority = rust_i18n::t!(key)).as_ref(),
                None,
            );
        }
        match time_state {
            TimeTrackingState::Invalid(_) => {
                #[cfg(test)]
                let warning = self.test_locale.map_or_else(
                    || rust_i18n::t!("time_tracking.check_entries").to_string(),
                    |locale| {
                        rust_i18n::t!("time_tracking.check_entries", locale = locale).to_string()
                    },
                );
                #[cfg(not(test))]
                let warning = rust_i18n::t!("time_tracking.check_entries").to_string();
                let start = text.len() + usize::from(!text.is_empty()) * " · ".len();
                append_compact_detail(
                    &mut text,
                    &mut spans,
                    &warning,
                    Some((0..warning.len(), Style::default().fg(Color::Yellow))),
                );
                compact_time_range = Some((start, start + warning.len()));
            }
            valid @ TimeTrackingState::Valid { .. } => {
                if let Some(value) = super::cockpit_table::time_cell_text(valid) {
                    let start = text.len() + usize::from(!text.is_empty()) * " · ".len();
                    let marker_width = if value.starts_with("|| ") {
                        3
                    } else if value.starts_with("> ") {
                        2
                    } else {
                        0
                    };
                    let color = match valid {
                        TimeTrackingState::Valid { open: true, .. } => {
                            Some(self.config.time_tracking.running_color)
                        }
                        TimeTrackingState::Valid { paused: true, .. } => {
                            Some(self.config.time_tracking.paused_color)
                        }
                        _ => None,
                    };
                    append_compact_detail(
                        &mut text,
                        &mut spans,
                        &value,
                        color.map(|color| (marker_width..value.len(), Style::default().fg(color))),
                    );
                    compact_time_range = Some((start, start + value.len()));
                }
            }
            TimeTrackingState::Absent => {}
        }
        append_compact_detail(
            &mut text,
            &mut spans,
            rust_i18n::t!(
                "tasks_overview.source",
                page = self.cockpit_source_label(source_page_key)
            )
            .as_ref(),
            None,
        );
        (text, spans, compact_time_range)
    }
}

fn append_compact_detail(
    text: &mut String,
    spans: &mut Vec<VisualSpan>,
    value: &str,
    style_range: Option<(std::ops::Range<usize>, Style)>,
) {
    if !text.is_empty() {
        text.push_str(" · ");
    }
    let start = text.len();
    text.push_str(value);
    if let Some((range, style)) = style_range {
        spans.push(VisualSpan {
            start: start + range.start,
            end: start + range.end,
            style,
        });
    }
}

/// Wrap text and rebase inline spans onto each resulting line.
pub(crate) fn wrap_detail_with_spans(
    text: &str,
    spans: &[VisualSpan],
    max_width: usize,
) -> Vec<(String, Vec<VisualSpan>)> {
    let mut offset = 0;
    wrap_detail(text, max_width)
        .into_iter()
        .map(|line| {
            let end = offset + line.len();
            let line_spans = spans
                .iter()
                .filter_map(|span| {
                    let start = span.start.max(offset);
                    let span_end = span.end.min(end);
                    if start < span_end {
                        Some(VisualSpan {
                            start: start - offset,
                            end: span_end - offset,
                            style: span.style,
                        })
                    } else {
                        None
                    }
                })
                .collect();
            offset = end;
            if text.as_bytes().get(offset) == Some(&b'\n') {
                offset += 1;
            }
            (line, line_spans)
        })
        .collect()
}

/// `text` wrapped into lines of at most `max_width` terminal cells, breaking
/// between graphemes. A single grapheme wider than `max_width` gets a line of
/// its own.
fn wrap_detail(text: &str, max_width: usize) -> Vec<String> {
    let max_width = max_width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut width = 0usize;
        for grapheme in paragraph.graphemes(true) {
            let grapheme_width = terminal_safe_display_width(grapheme);
            if width + grapheme_width > max_width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                width = 0;
            }
            line.push_str(grapheme);
            width += grapheme_width;
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::wrap_detail;

    #[test]
    fn detail_wrapping_breaks_by_display_width() {
        assert_eq!(wrap_detail("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(wrap_detail("a界b", 2), ["a", "界", "b"]);
        assert_eq!(wrap_detail("", 4), [""]);
        // Combining marks stay with their base character.
        assert_eq!(wrap_detail("e\u{301}x", 1), ["e\u{301}", "x"]);
    }
}
