// Public API for future features
#![allow(dead_code)]

//! Status bar widget for displaying keyboard actions and page information.
//!
//! The status bar is a two-line footer at the bottom of the terminal:
//! - Line 1: context-sensitive keyboard actions or a pending multi-key prefix
//! - Line 2: page/view title, optional metadata and version, and Git status

mod layout;
mod text_utils;

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::Line,
    widgets::Widget,
};

use crate::core::commands::types::EditorMode;
use crate::ui::text_width::truncate_to_width_with_ellipsis;

pub const VERSION: &str = concat!("Sinota v", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInfo {
    pub lines: Vec<String>,
    pub link_count: usize,
    pub keyboard_slots: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingKeyInfo {
    pub key: String,
    pub available_keys: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBarHint {
    pub label: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatusDisplay {
    pub text: String,
    pub color: Option<Color>,
}

#[derive(Debug, Clone)]
pub struct StatusBarData {
    pub page_name: String,
    pub git_status: Option<GitStatusDisplay>,
    pub char_count: Option<String>,
    pub backlink_count: Option<String>,
    pub last_modified: Option<String>,
    pub editor_mode: EditorMode,
    pub app_version: String,
    pub pending_key: Option<PendingKeyInfo>,
    pub hints: Vec<StatusBarHint>,
}

impl StatusBarData {
    pub fn empty() -> Self {
        Self {
            page_name: String::new(),
            git_status: None,
            char_count: None,
            backlink_count: None,
            last_modified: None,
            editor_mode: EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            app_version: VERSION.to_string(),
            pending_key: None,
            hints: Vec::new(),
        }
    }
}

pub struct StatusBar<'a> {
    data: &'a StatusBarData,
}

impl<'a> StatusBar<'a> {
    pub fn new(data: &'a StatusBarData) -> Self {
        Self { data }
    }

    fn truncate_with_ellipsis(text: &str, max_width: usize) -> String {
        truncate_to_width_with_ellipsis(text, max_width)
    }

    fn terminal_safe_text(text: &str) -> String {
        text_utils::terminal_safe_text(text)
    }

    fn terminal_safe_width(text: &str) -> usize {
        text_utils::terminal_safe_width(text)
    }

    fn build_line1(&self, width: usize) -> Line<'a> {
        layout::build_line1(self.data, width)
    }

    fn build_line2(&self, width: usize) -> Line<'a> {
        layout::build_line2(self.data, width)
    }
}

impl<'a> Widget for StatusBar<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.height < 2 {
            return;
        }

        let style = Style::default();
        let line1 = self.build_line1(area.width as usize);
        render_line(buf, area.x, area.y, &line1, style);

        let line2 = self.build_line2(area.width as usize);
        render_line(buf, area.x, area.y + 1, &line2, style);
    }
}

fn render_line(buf: &mut Buffer, mut x: u16, y: u16, line: &Line<'_>, style: Style) {
    for span in &line.spans {
        let span_style = style.patch(span.style);
        let safe_content = StatusBar::terminal_safe_text(span.content.as_ref());
        buf.set_string(x, y, &safe_content, span_style);
        x = x.saturating_add(StatusBar::terminal_safe_width(&safe_content) as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> StatusBarData {
        StatusBarData {
            page_name: "Project Plan".to_string(),
            git_status: None,
            char_count: Some("100 chars".to_string()),
            backlink_count: Some("3 backlinks".to_string()),
            last_modified: Some("2m ago".to_string()),
            editor_mode: EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            app_version: "Sinota v0.171.0-initiative.1".to_string(),
            pending_key: None,
            hints: vec![
                StatusBarHint {
                    label: "Commands".to_string(),
                    key: "?".to_string(),
                },
                StatusBarHint {
                    label: "Search".to_string(),
                    key: "Ctrl+K".to_string(),
                },
            ],
        }
    }

    fn line_text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    fn rendered_lines(data: &StatusBarData, width: u16) -> (Buffer, String, String) {
        let area = Rect::new(0, 0, width, 2);
        let mut buffer = Buffer::empty(area);
        StatusBar::new(data).render(area, &mut buffer);
        let line = |y| {
            (0..width)
                .map(|x| buffer.cell((x, y)).unwrap().symbol())
                .collect::<String>()
        };
        let line1 = line(0);
        let line2 = line(1);
        (buffer, line1, line2)
    }

    fn buffer_slice(buffer: &Buffer, y: u16, start: u16, end: u16) -> String {
        (start..end)
            .map(|x| buffer.cell((x, y)).unwrap().symbol())
            .collect()
    }

    #[test]
    fn action_line_uses_full_width_without_information_segments() {
        let data = data();
        let line = StatusBar::new(&data).build_line1(50);
        let text = line_text(&line);

        assert_eq!(StatusBar::terminal_safe_width(&text), 50);
        assert!(text.contains("Commands: ? | Search: C+K"));
        assert!(!text.contains("Project Plan"));
        assert!(!text.contains("100 chars"));
        assert!(!text.contains("Sinota v"));
    }

    #[test]
    fn information_line_places_wide_title_metadata_git_before_rightmost_version() {
        let mut data = data();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: Clean".to_string(),
            color: Some(Color::Green),
        });
        let line = StatusBar::new(&data).build_line2(97);
        let text = line_text(&line);

        assert_eq!(
            text,
            "Project Plan    100 chars · 3 backlinks · 2m ago | Git: Clean      | Sinota v0.171.0-initiative.1"
        );
        assert_eq!(
            line.spans
                .iter()
                .filter(|span| span.content == " · ")
                .count(),
            2
        );
        let separators_are_dark_gray = line
            .spans
            .iter()
            .filter(|span| span.content == " · " || span.content == " | ")
            .all(|span| span.style.fg == Some(Color::DarkGray));
        assert!(separators_are_dark_gray);
        assert_eq!(
            line.spans
                .iter()
                .find(|span| span.content == "Git: Clean     ")
                .unwrap()
                .style
                .fg,
            Some(Color::Green)
        );
        assert_eq!(
            line.spans.last().unwrap().content,
            "Sinota v0.171.0-initiative.1"
        );
    }

    #[test]
    fn information_line_drops_version_then_metadata_from_right_without_title_truncation() {
        let data = data();
        let version_dropped = StatusBar::new(&data).build_line2(56);
        let version_dropped_text = line_text(&version_dropped);
        assert!(version_dropped_text.starts_with("Project Plan"));
        assert!(version_dropped_text.contains("100 chars · 3 backlinks · 2m ago"));
        assert!(!version_dropped_text.contains("Sinota v"));

        let metadata_dropped = StatusBar::new(&data).build_line2(46);
        let metadata_dropped_text = line_text(&metadata_dropped);
        assert!(metadata_dropped_text.starts_with("Project Plan"));
        assert!(metadata_dropped_text.contains("100 chars · 3 backlinks"));
        assert!(!metadata_dropped_text.contains("2m ago"));
        assert!(!metadata_dropped_text.contains("Sinota v"));
    }

    #[test]
    fn active_git_reservation_ellipsizes_title_after_omitting_low_priority_information() {
        let mut data = data();
        data.page_name = "Überblick über die Projektplanung".to_string();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: *2".to_string(),
            color: Some(Color::Yellow),
        });

        let line = StatusBar::new(&data).build_line2(30);
        let text = line_text(&line);
        assert!(text.contains("Überblick ü…"));
        assert!(text.ends_with("Git: *2        "));
        assert!(!text.contains("100 chars"));
        assert!(!text.contains("Sinota v"));
    }

    #[test]
    fn final_buffer_double_width_title_preserves_complete_rightmost_git_segment() {
        let mut data = data();
        data.page_name = "漢字漢字漢字".to_string();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: *2".to_string(),
            color: Some(Color::Yellow),
        });

        let constructed_line2 = StatusBar::new(&data).build_line2(24);
        assert_eq!(
            StatusBar::terminal_safe_width(&line_text(&constructed_line2)),
            24
        );

        let (buffer, _, line2) = rendered_lines(&data, 24);
        assert_eq!(line2.chars().count(), 24);
        assert!(!line2.contains("100 chars"));
        assert!(!line2.contains("3 backlinks"));
        assert!(!line2.contains("2m ago"));
        assert!(!line2.contains("Sinota v"));
        assert_eq!(buffer.cell((0, 1)).unwrap().symbol(), "漢");
        assert_eq!(buffer.cell((2, 1)).unwrap().symbol(), "字");
        assert_eq!(buffer.cell((4, 1)).unwrap().symbol(), "…");
        assert_eq!(buffer.cell((7, 1)).unwrap().symbol(), "|");
        assert_eq!(buffer_slice(&buffer, 1, 9, 24), "Git: *2        ");
        assert_eq!(buffer.cell((9, 1)).unwrap().fg, Color::Yellow);
    }

    #[test]
    fn git_display_trims_trailing_space_and_left_aligns_minimum_width_padding() {
        let mut data = data();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: *2  ".to_string(),
            color: None,
        });

        let line = StatusBar::new(&data).build_line2(120);
        let git_span = line
            .spans
            .iter()
            .find(|span| span.content == "Git: *2        ")
            .unwrap();
        assert_eq!(git_span.style.fg, None);
    }

    #[test]
    fn version_is_derived_from_the_compiled_package_version() {
        assert_eq!(VERSION, format!("Sinota v{}", env!("CARGO_PKG_VERSION")));
        assert_eq!(StatusBarData::empty().app_version, VERSION);
    }

    #[test]
    fn no_git_information_line_has_no_dangling_separator() {
        let mut data = data();
        data.char_count = None;
        data.backlink_count = None;
        data.last_modified = None;
        let text = line_text(&StatusBar::new(&data).build_line2(80));

        assert!(
            text.contains("Sinota v0.171.0-initiative.1"),
            "line: {text:?}"
        );
        assert!(!text.trim_end().ends_with('|'));
        assert!(!text.contains("Git:"));
    }

    #[test]
    fn final_buffer_no_git_dropped_segments_leave_no_dangling_separator() {
        let mut data = data();
        data.page_name = "A title that requires truncation".to_string();
        data.char_count = None;
        data.backlink_count = None;
        data.last_modified = None;

        let (_, _, line2) = rendered_lines(&data, 10);
        assert!(!line2.contains("Sinota v"));
        assert!(!line2.contains('|'));
        assert!(line2.contains('…'));
    }

    #[test]
    fn empty_title_version_only_final_buffer_has_no_leading_separator_and_right_aligns() {
        let data = StatusBarData::empty();
        let version_width = StatusBar::terminal_safe_width(VERSION) as u16;

        let (exact_buffer, _, exact_line2) = rendered_lines(&data, version_width);
        assert_eq!(exact_line2, VERSION);
        assert!(!exact_line2.contains('|'));
        assert_eq!(exact_buffer.cell((0, 1)).unwrap().symbol(), "S");

        let wide_width = version_width + 5;
        let (wide_buffer, _, wide_line2) = rendered_lines(&data, wide_width);
        assert!(!wide_line2.contains('|'));
        assert_eq!(buffer_slice(&wide_buffer, 1, 0, 5), "     ");
        assert_eq!(buffer_slice(&wide_buffer, 1, 5, wide_width), VERSION);
        let expected_final_symbol = VERSION
            .chars()
            .next_back()
            .expect("VERSION is non-empty")
            .to_string();
        assert_eq!(
            wide_buffer.cell((wide_width - 1, 1)).unwrap().symbol(),
            expected_final_symbol
        );
    }

    #[test]
    fn pending_presentation_stays_on_action_line_with_yellow_final_buffer_cells() {
        let mut data = data();
        data.pending_key = Some(PendingKeyInfo {
            key: "Ctrl+g".to_string(),
            available_keys: vec![("j".to_string(), "Journal".to_string())],
        });
        let (buffer, line1, line2) = rendered_lines(&data, 100);

        assert!(line1.starts_with("C+g →"));
        assert!(!line1.contains("Project Plan"));
        assert!(line2.contains("Project Plan"));
        assert!(line2.contains("100 chars"));
        assert_eq!(buffer.cell((0, 0)).unwrap().fg, Color::Yellow);
    }

    #[test]
    fn final_buffer_evidence_preserves_rows_and_line2_separator_styles() {
        let mut data = data();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: Clean".to_string(),
            color: Some(Color::Green),
        });
        let (buffer, line1, line2) = rendered_lines(&data, 97);

        assert!(line1.contains("Commands: ?"));
        assert!(!line1.contains("Project Plan"));
        assert!(line2.contains("Project Plan"));
        assert!(line2.contains("Git: Clean"));
        for x in 0..97 {
            let cell = buffer.cell((x, 1)).unwrap();
            if matches!(cell.symbol(), "·" | "|") {
                assert_eq!(cell.fg, Color::DarkGray);
            }
        }
        assert_eq!(buffer_slice(&buffer, 1, 51, 66), "Git: Clean     ");
        assert_eq!(buffer.cell((51, 1)).unwrap().fg, Color::Green);
        assert_eq!(buffer.cell((66, 1)).unwrap().fg, Color::DarkGray);
        assert_eq!(buffer.cell((96, 1)).unwrap().symbol(), "1");
    }

    #[test]
    fn long_git_display_expands_beyond_minimum_width_without_clipping() {
        let mut data = data();
        data.char_count = None;
        data.backlink_count = None;
        data.last_modified = None;
        data.git_status = Some(GitStatusDisplay {
            text: "Git: *123 ↑456 ↓789".to_string(),
            color: Some(Color::Yellow),
        });

        let line = StatusBar::new(&data).build_line2(120);
        let text = line_text(&line);
        assert!(text.contains("Git: *123 ↑456 ↓789 | Sinota v0.171.0-initiative.1"));
        let git_span_is_complete = line
            .spans
            .iter()
            .any(|span| span.content == "Git: *123 ↑456 ↓789");
        assert!(git_span_is_complete);
    }

    #[test]
    fn narrow_active_git_omits_version_and_its_separator_before_title_or_git() {
        let mut data = data();
        data.page_name = "Title".to_string();
        data.char_count = None;
        data.backlink_count = None;
        data.last_modified = None;
        data.app_version = "Version".to_string();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: Clean".to_string(),
            color: Some(Color::Green),
        });

        let (buffer, _, line2) = rendered_lines(&data, 23);
        assert_eq!(line2, "Title | Git: Clean     ");
        assert!(!line2.contains("Version"));
        assert_eq!(buffer.cell((6, 1)).unwrap().symbol(), "|");
        assert_eq!(buffer.cell((8, 1)).unwrap().symbol(), "G");
        assert_eq!(buffer.cell((22, 1)).unwrap().symbol(), " ");
        assert_eq!(buffer.cell((8, 1)).unwrap().fg, Color::Green);
    }

    #[test]
    fn no_git_final_buffer_keeps_admitted_version_at_right_edge_without_reserved_slot() {
        let mut data = data();
        data.page_name = "Title".to_string();
        data.char_count = None;
        data.backlink_count = None;
        data.last_modified = None;
        data.app_version = "Version".to_string();

        let (buffer, _, line2) = rendered_lines(&data, 17);
        assert_eq!(line2, "Title   | Version");
        assert!(!line2.contains("Git:"));
        assert_eq!(buffer.cell((8, 1)).unwrap().symbol(), "|");
        assert_eq!(buffer.cell((16, 1)).unwrap().symbol(), "n");
    }

    #[test]
    fn unicode_git_exact_fit_and_one_column_under_reflow_version_omission() {
        let mut data = data();
        data.page_name = "Title".to_string();
        data.char_count = Some("M".to_string());
        data.backlink_count = None;
        data.last_modified = None;
        data.app_version = "V".to_string();
        data.git_status = Some(GitStatusDisplay {
            text: "Git: *3 ↑2 ↓1".to_string(),
            color: Some(Color::Cyan),
        });

        let (exact_buffer, _, exact_line2) = rendered_lines(&data, 31);
        assert_eq!(exact_line2, "Title   M | Git: *3 ↑2 ↓1   | V");
        assert_eq!(exact_buffer.cell((8, 1)).unwrap().symbol(), "M");
        assert_eq!(exact_buffer.cell((10, 1)).unwrap().symbol(), "|");
        assert_eq!(exact_buffer.cell((12, 1)).unwrap().symbol(), "G");
        assert_eq!(exact_buffer.cell((24, 1)).unwrap().symbol(), "1");
        assert_eq!(exact_buffer.cell((25, 1)).unwrap().symbol(), " ");
        assert_eq!(exact_buffer.cell((28, 1)).unwrap().symbol(), "|");
        assert_eq!(exact_buffer.cell((30, 1)).unwrap().symbol(), "V");
        assert_eq!(exact_buffer.cell((10, 1)).unwrap().fg, Color::DarkGray);
        assert_eq!(exact_buffer.cell((12, 1)).unwrap().fg, Color::Cyan);
        assert_eq!(exact_buffer.cell((25, 1)).unwrap().fg, Color::Cyan);

        let (under_buffer, _, under_line2) = rendered_lines(&data, 30);
        assert_eq!(under_line2, "Title      M | Git: *3 ↑2 ↓1  ");
        assert!(!under_line2.contains('V'));
        assert_eq!(under_buffer.cell((11, 1)).unwrap().symbol(), "M");
        assert_eq!(under_buffer.cell((13, 1)).unwrap().symbol(), "|");
        assert_eq!(under_buffer.cell((15, 1)).unwrap().symbol(), "G");
        assert_eq!(under_buffer.cell((27, 1)).unwrap().symbol(), "1");
        assert_eq!(under_buffer.cell((28, 1)).unwrap().symbol(), " ");
        assert_eq!(under_buffer.cell((29, 1)).unwrap().symbol(), " ");
        assert_eq!(under_buffer.cell((13, 1)).unwrap().fg, Color::DarkGray);
        assert_eq!(under_buffer.cell((15, 1)).unwrap().fg, Color::Cyan);
        assert_eq!(under_buffer.cell((28, 1)).unwrap().fg, Color::Cyan);
    }

    #[test]
    fn ellipsis_handles_display_width_exact_fit_zero_and_one_column_cases() {
        assert_eq!(StatusBar::truncate_with_ellipsis("exact", 5), "exact");
        assert_eq!(
            StatusBar::truncate_with_ellipsis("very-long-page-name", 10),
            "very-long…"
        );
        assert_eq!(StatusBar::truncate_with_ellipsis("text", 0), "");
        assert_eq!(StatusBar::truncate_with_ellipsis("text", 1), "…");
        assert_eq!(StatusBar::truncate_with_ellipsis("漢字", 3), "漢…");
        assert_eq!(StatusBar::truncate_with_ellipsis("漢字", 4), "漢字");
    }

    #[test]
    fn terminal_safe_text_is_preserved() {
        assert_eq!(StatusBar::terminal_safe_text("A\tB"), "A B");
        assert_eq!(StatusBar::terminal_safe_text("X\u{001b}Y"), "X Y");
        assert_eq!(StatusBar::terminal_safe_width("A\tB"), 3);
        assert_eq!(StatusBar::terminal_safe_width("X\u{001b}Y"), 3);
    }

    #[test]
    fn final_buffer_sanitizes_control_characters_on_the_action_line() {
        let mut data = data();
        data.hints = vec![StatusBarHint {
            label: "A\tB".to_string(),
            key: "k".to_string(),
        }];

        let (buffer, line1, line2) = rendered_lines(&data, 80);
        assert!(!line1.contains('\t'));
        assert!(!line2.contains('\t'));
        assert_eq!(buffer.cell((0, 0)).unwrap().symbol(), "A");
        assert_eq!(buffer.cell((1, 0)).unwrap().symbol(), " ");
        assert_eq!(buffer.cell((2, 0)).unwrap().symbol(), "B");
    }

    const CLUSTERS: [(&str, usize); 4] = [("e\u{0301}", 1), ("❤\u{fe0f}", 2), ("👍🏽", 2), ("👨‍👩‍👧", 2)];

    #[test]
    fn terminal_safe_width_measures_clusters_as_one_unit() {
        for (cluster, width) in CLUSTERS {
            assert_eq!(
                StatusBar::terminal_safe_width(cluster),
                width,
                "{cluster:?}"
            );
        }
    }

    #[test]
    fn render_line_advances_by_cluster_width() {
        for (cluster, _) in CLUSTERS {
            let width = StatusBar::terminal_safe_width(cluster) as u16;
            let line = Line::from(vec![
                ratatui::text::Span::raw(cluster.to_string()),
                ratatui::text::Span::raw("Z".to_string()),
            ]);
            let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
            render_line(&mut buf, 0, 0, &line, Style::default());
            assert_eq!(buf.cell((0, 0)).unwrap().symbol(), cluster);
            assert_eq!(buf.cell((width, 0)).unwrap().symbol(), "Z", "{cluster:?}");
        }
    }

    #[test]
    fn truncate_with_ellipsis_keeps_whole_clusters() {
        for (cluster, _) in CLUSTERS {
            let title = format!("a{cluster}{cluster}b");
            for max_width in 0..=StatusBar::terminal_safe_width(&title) + 1 {
                let out = StatusBar::truncate_with_ellipsis(&title, max_width);
                assert!(
                    StatusBar::terminal_safe_width(&out) <= max_width,
                    "{out:?} exceeds {max_width}"
                );
                let body = out.strip_suffix('…').unwrap_or(&out);
                assert!(title.starts_with(body));
                assert_eq!(body.replace(cluster, "").replace(['a', 'b'], ""), "");
            }
        }
    }
}
