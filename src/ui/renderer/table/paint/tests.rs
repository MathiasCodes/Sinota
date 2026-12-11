use super::clipping::{first_wrap_line_end, wrap_cell_fragment_lines};
use super::{CellFragment, RenderedTableRow};
use crate::core::config::{BorderStyle, TableConfig, TableOverflowMode};
use crate::core::format::DisplayMapping;

fn identity_mapping(text: &str) -> DisplayMapping {
    let len = text.len();
    DisplayMapping {
        display_text: text.to_string(),
        display_to_raw: (0..len).collect(),
        raw_to_display: (0..=len).collect(),
        display_spans: Vec::new(),
        display_images: Vec::new(),
    }
}

fn sample_table_config(border_style: BorderStyle) -> TableConfig {
    TableConfig {
        border_style,
        outer_border: true,
        inner_vertical: true,
        inner_horizontal: true,
        overflow_mode: TableOverflowMode::Wrap,
        ..TableConfig::default()
    }
}

#[test]
fn test_first_wrap_line_end_prefers_word_boundary() {
    let text = "hello world";
    let end = first_wrap_line_end(text, 7);
    assert_eq!(&text[..end], "hello");
}

#[test]
fn test_first_wrap_line_end_falls_back_to_graphemes_for_long_token() {
    let text = "superlongtoken";
    let end = first_wrap_line_end(text, 5);
    assert_eq!(&text[..end], "super");
}

#[test]
fn test_wrap_cell_fragment_lines_wraps_multiple_lines_and_trims_whitespace_breaks() {
    let fragment = CellFragment {
        text: "hello world test".to_string(),
        display_to_raw: (0..16).collect(),
        raw_start: 0,
        raw_end: 16,
    };
    let lines = wrap_cell_fragment_lines(&fragment, 5);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["hello", "world", "test"]);
}

#[test]
fn test_wrap_cell_fragment_lines_zero_width_returns_empty_line() {
    let fragment = CellFragment {
        text: "abc".to_string(),
        display_to_raw: (0..3).collect(),
        raw_start: 0,
        raw_end: 3,
    };

    let lines = wrap_cell_fragment_lines(&fragment, 0);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "");
    assert_eq!(lines[0].width, 0);
    assert!(lines[0].display_to_raw.is_empty());
}

#[test]
fn test_wrap_cell_fragment_lines_skips_unicode_whitespace_prefix_next_line() {
    let fragment = CellFragment {
        text: "foo \u{00A0}bar".to_string(),
        display_to_raw: (0..9).collect(),
        raw_start: 0,
        raw_end: 9,
    };

    let lines = wrap_cell_fragment_lines(&fragment, 4);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["foo", "bar"]);
}

#[test]
fn test_table_border_chars_rounding_uses_side_joins_for_delimiter_row() {
    let text = "| Name | Value |\n| --- | --- |\n| Alpha | Beta |\n";
    let mapping = identity_mapping(text);
    let analysis = crate::ui::renderer::table::analyze_table_segments(text);
    assert_eq!(
        analysis.segments.len(),
        1,
        "expected a single table segment"
    );

    let rendered = super::build_rendered_table_rows(
        &mapping,
        &analysis,
        &sample_table_config(BorderStyle::Rounded),
        80,
    );

    let rendered_rows: Vec<&RenderedTableRow> =
        rendered.values().flat_map(|rows| rows.iter()).collect();
    assert!(!rendered_rows.is_empty(), "table should render rows");

    let delimiter_row = rendered_rows
        .iter()
        .find(|row| row.text.starts_with('├'))
        .expect("rounded table delimiter should join the outer frame sides");
    assert!(delimiter_row.text.ends_with('┤'));
    assert!(delimiter_row.text.contains('┼'));
    assert!(!delimiter_row.text.contains('╭'));
    assert!(!delimiter_row.text.contains('╮'));
}

#[test]
fn test_table_border_chars_rounding_matches_border_style_mapping() {
    let border = super::table_border_chars(BorderStyle::Rounded);
    assert_eq!(
        border,
        super::TableBorderChars {
            vertical: '│',
            horizontal: '─',
            intersection: '┼',
            left_intersection: '├',
            right_intersection: '┤',
        }
    );
}
