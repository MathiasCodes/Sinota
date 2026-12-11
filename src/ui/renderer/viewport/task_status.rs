use super::{ViewportRenderer, VisualSpan};
use crate::core::format::{TaskStatus, TaskStatusInfo};
use crate::render::wrap::{RenderMode, WrappedBlock};
use ratatui::style::Modifier;
use ratatui::style::Style;

impl<'a> ViewportRenderer<'a> {
    fn task_status_keyword_style(
        &self,
        status: TaskStatus,
    ) -> &crate::core::config::TaskStatusStyleConfig {
        match status {
            TaskStatus::Todo => &self.config.task_status.todo,
            TaskStatus::Doing => &self.config.task_status.doing,
            TaskStatus::Done => &self.config.task_status.done,
        }
    }

    /// Configured style of a status keyword (`TODO`, `DOING`, `DONE`).
    pub(super) fn task_status_keyword_span_style(&self, status: TaskStatus) -> Style {
        let keyword_style_cfg = self.task_status_keyword_style(status);
        let mut keyword_style = Style::default();
        if keyword_style_cfg.keyword_bold {
            keyword_style = keyword_style.add_modifier(Modifier::BOLD);
        }
        if keyword_style_cfg.keyword_italic {
            keyword_style = keyword_style.add_modifier(Modifier::ITALIC);
        }
        if keyword_style_cfg.keyword_dim {
            keyword_style = keyword_style.add_modifier(Modifier::DIM);
        }
        if let Some(fg) = keyword_style_cfg.keyword_color.to_ratatui_color() {
            keyword_style = keyword_style.fg(fg);
        }
        keyword_style
    }

    pub(super) fn task_status_spans_for_row(
        &self,
        wrapped: &WrappedBlock,
        row_start: usize,
        row_end: usize,
        task_status: TaskStatusInfo,
        raw_text_len: usize,
    ) -> Vec<VisualSpan> {
        if row_start >= row_end || task_status.content_start == 0 {
            return Vec::new();
        }

        let keyword_style_cfg = self.task_status_keyword_style(task_status.status);
        let keyword_style = self.task_status_keyword_span_style(task_status.status);

        let mut text_style = Style::default();
        if let Some(fg) = keyword_style_cfg.text_color.to_ratatui_color() {
            text_style = text_style.fg(fg);
        }

        let keyword_end_raw = task_status.content_start.saturating_sub(1);
        if keyword_end_raw == 0 {
            return Vec::new();
        }

        let (keyword_start, keyword_end, task_start, task_end) = match wrapped.render_mode {
            RenderMode::FocusedRaw => (
                0usize,
                keyword_end_raw,
                task_status.content_start,
                raw_text_len,
            ),
            RenderMode::NonFocusedDisplay => {
                let Some(mapping) = &wrapped.display_mapping else {
                    return Vec::new();
                };
                let k_start = *mapping.raw_to_display.first().unwrap_or(&0);
                let k_end = *mapping
                    .raw_to_display
                    .get(keyword_end_raw)
                    .unwrap_or(&k_start);
                let t_start = *mapping
                    .raw_to_display
                    .get(task_status.content_start)
                    .unwrap_or(&k_end);
                let t_end = *mapping
                    .raw_to_display
                    .get(raw_text_len)
                    .unwrap_or(&mapping.display_text.len());
                (k_start, k_end, t_start, t_end)
            }
        };

        let mut spans = Vec::new();

        if keyword_start < keyword_end {
            let start = keyword_start.max(row_start);
            let end = keyword_end.min(row_end);
            if start < end {
                spans.push(VisualSpan {
                    start: start - row_start,
                    end: end - row_start,
                    style: keyword_style,
                });
            }
        }

        if task_start < task_end {
            let start = task_start.max(row_start);
            let end = task_end.min(row_end);
            if start < end {
                spans.push(VisualSpan {
                    start: start - row_start,
                    end: end - row_start,
                    style: text_style,
                });
            }
        }

        spans
    }
}
