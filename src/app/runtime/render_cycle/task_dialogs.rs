use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::app::runtime::render_cycle::overlay_primitives::{
    overlay_border_set, overlay_border_style, overlay_help_text_style, overlay_meta_text_style,
    overlay_selection_style, overlay_text_style, overlay_title_line, responsive_overlay_rect,
};
use crate::core::config::AppConfig;
use crate::core::format::TaskPriority;
use crate::ui::task_priority_dialog::TaskPriorityDialogState;

pub(super) fn task_priority_dialog_overlay_rect(area: Rect, min_height: u16) -> Rect {
    responsive_overlay_rect(area, 76, 55, 30, min_height)
}

pub(crate) fn render_task_priority_dialog(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    dialog: &TaskPriorityDialogState,
) {
    let measure = task_priority_dialog_overlay_rect(area, 1);
    let inner_width = measure.width.saturating_sub(2).max(1) as usize;
    let help = rust_i18n::t!("dialogs.task_priority.help").to_string();
    let heights = [
        super::overlays::wrapped_line_count(&dialog.task_label, inner_width),
        3,
        super::overlays::wrapped_line_count(&help, inner_width),
    ];
    let min_height = heights
        .iter()
        .sum::<usize>()
        .saturating_add(2)
        .min(u16::MAX as usize) as u16;
    let overlay = task_priority_dialog_overlay_rect(area, min_height.max(7));
    frame.render_widget(Clear, overlay);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(overlay_border_style(config))
        .title(overlay_title_line(
            config,
            rust_i18n::t!("dialogs.task_priority.title").to_string(),
        ));
    let inner = block.inner(overlay);
    frame.render_widget(block, overlay);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(heights.map(|height| Constraint::Length(height.min(u16::MAX as usize) as u16)))
        .split(inner);
    frame.render_widget(
        Paragraph::new(dialog.task_label.as_str())
            .wrap(Wrap { trim: true })
            .style(overlay_meta_text_style(config)),
        rows[0],
    );
    let choices = [
        (
            TaskPriority::High,
            rust_i18n::t!("tasks_overview.priority_high").to_string(),
        ),
        (
            TaskPriority::Normal,
            rust_i18n::t!("tasks_overview.priority_normal").to_string(),
        ),
        (
            TaskPriority::Low,
            rust_i18n::t!("tasks_overview.priority_low").to_string(),
        ),
    ];
    let lines = choices
        .iter()
        .enumerate()
        .map(|(index, (_, label))| {
            let marker = if index == dialog.selected_index {
                "> "
            } else {
                "  "
            };
            let style = if index == dialog.selected_index {
                overlay_selection_style(config)
            } else {
                overlay_text_style(config)
            };
            Line::from(Span::styled(format!("{marker}{label}"), style))
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines), rows[1]);
    frame.render_widget(
        Paragraph::new(help)
            .wrap(Wrap { trim: true })
            .style(overlay_help_text_style(config, false)),
        rows[2],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::document::{BlockId, PageKey};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn priority_dialog_paints_compact_selection_on_narrow_terminal() {
        let config = AppConfig::default();
        let dialog = TaskPriorityDialogState {
            source_page: PageKey::from_name("Priority test"),
            source_block: BlockId::new(),
            original_text: "TODO paint priority".to_string(),
            task_label: "TODO paint task".to_string(),
            original_priority: TaskPriority::Normal,
            selected_index: 2,
        };
        let mut terminal = Terminal::new(TestBackend::new(48, 16)).unwrap();
        terminal
            .draw(|frame| render_task_priority_dialog(frame, frame.area(), &config, &dialog))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains("TODO paint task"));
        assert!(rendered.contains("High"));
        assert!(rendered.contains("Normal"));
        assert!(rendered.contains("> Low"));
        assert!(rendered.contains("↑/↓ choose"));
        assert!(rendered.contains("Enter save"));
        assert!(rendered.contains("Esc"));
        assert!(rendered.contains("cancel"));
        assert_eq!(
            rust_i18n::t!("dialogs.task_priority.help", locale = "en").to_string(),
            "↑/↓ choose · Enter save · Esc cancel"
        );
        assert_eq!(
            rust_i18n::t!("dialogs.task_priority.help", locale = "de").to_string(),
            "↑/↓ wählen · Enter OK · Esc zurück"
        );
        let area = Rect::new(0, 0, 48, 16);
        let due = super::super::overlays::task_due_dialog_overlay_rect(area, 12);
        let priority = task_priority_dialog_overlay_rect(area, 8);
        assert!(due.width > priority.width);
        assert!(due.height > priority.height);
    }
}
