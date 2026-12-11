use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::runtime::render_cycle::render_split_chrome;
use crate::core::config::{SplitViewVisualConfig, VisualConfig};
use crate::core::view_state::PaneId;

const VIEWPORT: Rect = Rect::new(0, 0, 11, 4);
const PRIMARY: Rect = Rect::new(0, 0, 5, 4);
const SEPARATOR: Rect = Rect::new(5, 0, 1, 4);
const REFERENCE: Rect = Rect::new(6, 0, 5, 4);

fn render_chrome(active_pane: PaneId, visual: &VisualConfig) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(11, 4)).expect("terminal should initialise");
    terminal
        .draw(|frame| {
            render_split_chrome(
                frame,
                visual,
                VIEWPORT,
                PRIMARY,
                SEPARATOR,
                REFERENCE,
                active_pane,
            );
        })
        .expect("Split View chrome should render");
    terminal
}

#[test]
fn split_view_focus_rail_is_continuous_and_moves_between_panes() {
    let visual = VisualConfig {
        split_view: SplitViewVisualConfig {
            focus_indicator_color: Some(Color::Rgb(12, 34, 56)),
        },
        ..VisualConfig::default()
    };

    for (active_pane, active_x, inactive_x) in [(PaneId::Primary, 0, 6), (PaneId::Reference, 6, 0)]
    {
        let terminal = render_chrome(active_pane, &visual);
        let buffer = terminal.backend().buffer();

        for y in 0..VIEWPORT.height {
            assert_eq!(buffer[(active_x, y)].symbol(), "▏");
            assert_eq!(buffer[(active_x, y)].fg, Color::Rgb(12, 34, 56));
            assert_ne!(buffer[(inactive_x, y)].symbol(), "▏");
            assert_eq!(buffer[(SEPARATOR.x, y)].symbol(), "│");
        }
        assert!(buffer.content().iter().all(|cell| cell.symbol() != "▸"));
    }
}

#[test]
fn split_view_focus_rail_uses_component_text_and_terminal_fallbacks() {
    let cases = [
        (Some(Color::Red), Some(Color::Green), Color::Red),
        (None, Some(Color::Green), Color::Green),
        (None, None, Color::Reset),
    ];

    for (focus_indicator_color, text_color, expected) in cases {
        let visual = VisualConfig {
            text_color,
            split_view: SplitViewVisualConfig {
                focus_indicator_color,
            },
            ..VisualConfig::default()
        };
        let terminal = render_chrome(PaneId::Primary, &visual);
        assert_eq!(terminal.backend().buffer()[(PRIMARY.x, 0)].fg, expected);
    }
}
