use super::*;

#[test]
fn test_stream_visual_row_date_header() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let config = crate::core::config::DateHeaderConfig::test_default();
    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have just date text
    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_date_header());
    assert_eq!(rows[0].block_id(), None);
    assert_eq!(rows[0].text(), "── 2025-12-21 ──");
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::DateText));
}

#[test]
fn test_stream_visual_row_date_header_custom_template() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.date_format = "{WEEKDAY}, {MMM} {DD}, {YYYY}".to_string();

    let rows = StreamVisualRow::date_header(date, &config, 80);

    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_date_header());
    assert_eq!(rows[0].text(), "Sunday, Dec 21, 2025");
}

#[test]
fn test_stream_visual_row_date_header_with_spacing() {
    use crate::core::config::DateHeaderSpacing;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.spacing = DateHeaderSpacing { above: 2, below: 1 };

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // 2 above + 1 date + 1 below = 4 rows
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::Spacing));
    assert_eq!(rows[0].text(), "");
    assert_eq!(rows[1].row_type(), Some(&DateHeaderRow::Spacing));
    assert_eq!(rows[1].text(), "");
    assert_eq!(rows[2].row_type(), Some(&DateHeaderRow::DateText));
    assert_eq!(rows[2].text(), "── 2025-12-21 ──");
    assert_eq!(rows[3].row_type(), Some(&DateHeaderRow::Spacing));
    assert_eq!(rows[3].text(), "");
}

#[test]
fn test_stream_visual_row_date_header_with_padding() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.padding = 2;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_date_header());
    assert_eq!(rows[0].text(), "  ── 2025-12-21 ──  ");
}

#[test]
fn test_stream_visual_row_date_header_with_separators() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.separator_above = true;
    config.separator_below = true;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // separator + date + separator = 3 rows
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::Separator));
    assert_eq!(rows[0].text(), "─".repeat(80));
    assert_eq!(rows[1].row_type(), Some(&DateHeaderRow::DateText));
    assert_eq!(rows[1].text(), "── 2025-12-21 ──");
    assert_eq!(rows[2].row_type(), Some(&DateHeaderRow::Separator));
    assert_eq!(rows[2].text(), "─".repeat(80));
}

#[test]
fn test_stream_visual_row_date_header_with_ascii_art() {
    use crate::core::config::AsciiArtStyle;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.ascii_art_style = AsciiArtStyle::Standard;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Standard style has 6 lines (no separate date text)
    assert_eq!(rows.len(), 6);
    // All rows should be ASCII art
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.row_type(), Some(&DateHeaderRow::AsciiArtLine(i)));
    }
    // First line should not be empty
    assert!(!rows[0].text().is_empty());
}

#[test]
fn test_stream_visual_row_date_header_with_ascii_art_and_separators() {
    use crate::core::config::AsciiArtStyle;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.ascii_art_style = AsciiArtStyle::Standard;
    config.separator_above = true;
    config.separator_below = true;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // separator + 6 ASCII art + separator = 8 rows
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::Separator));
    assert_eq!(rows[7].row_type(), Some(&DateHeaderRow::Separator));
    // Middle rows should be ASCII art
    for row in rows.iter().skip(1).take(6) {
        assert!(matches!(
            row.row_type(),
            Some(&DateHeaderRow::AsciiArtLine(_))
        ));
    }
}

#[test]
fn test_stream_visual_row_date_header_ascii_art_small_style() {
    use crate::core::config::AsciiArtStyle;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.ascii_art_style = AsciiArtStyle::Small;

    let rows_small = StreamVisualRow::date_header(date, &config, 80);

    // Small font should produce multiple lines (typically 3-4)
    assert!(
        rows_small.len() >= 3,
        "Expected at least 3 rows for small ASCII art"
    );

    let mut standard_config = crate::core::config::DateHeaderConfig::test_default();
    standard_config.ascii_art_style = AsciiArtStyle::Standard;
    let rows_standard = StreamVisualRow::date_header(date, &standard_config, 80);

    let small_text: Vec<String> = rows_small
        .iter()
        .map(|row| row.text().to_string())
        .collect();
    let standard_text: Vec<String> = rows_standard
        .iter()
        .map(|row| row.text().to_string())
        .collect();
    assert_ne!(
        small_text, standard_text,
        "Small style output should differ from Standard style output"
    );

    // All rows should be AsciiArtLine type
    for (i, row) in rows_small.iter().enumerate() {
        assert_eq!(row.row_type(), Some(&DateHeaderRow::AsciiArtLine(i)));
    }
}

#[test]
fn test_stream_visual_row_date_header_ascii_art_banner_style() {
    use crate::core::config::AsciiArtStyle;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.ascii_art_style = AsciiArtStyle::Banner;

    let rows_banner = StreamVisualRow::date_header(date, &config, 80);

    // Banner font should produce multiple lines (typically 7-8)
    assert!(
        rows_banner.len() >= 3,
        "Expected at least 3 rows for banner ASCII art"
    );

    let mut standard_config = crate::core::config::DateHeaderConfig::test_default();
    standard_config.ascii_art_style = AsciiArtStyle::Standard;
    let rows_standard = StreamVisualRow::date_header(date, &standard_config, 80);

    let banner_text: Vec<String> = rows_banner
        .iter()
        .map(|row| row.text().to_string())
        .collect();
    let standard_text: Vec<String> = rows_standard
        .iter()
        .map(|row| row.text().to_string())
        .collect();
    assert_ne!(
        banner_text, standard_text,
        "Banner style output should differ from Standard style output"
    );

    // All rows should be AsciiArtLine type
    for (i, row) in rows_banner.iter().enumerate() {
        assert_eq!(row.row_type(), Some(&DateHeaderRow::AsciiArtLine(i)));
    }
}

#[test]
fn test_stream_visual_row_date_header_left_alignment() {
    use crate::core::config::DateHeaderAlignment;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.alignment = DateHeaderAlignment::Left;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have one row (date text)
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::DateText));

    // Check alignment is stored
    assert_eq!(rows[0].alignment(), Some(&DateHeaderAlignment::Left));
}

#[test]
fn test_stream_visual_row_date_header_center_alignment() {
    use crate::core::config::DateHeaderAlignment;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.alignment = DateHeaderAlignment::Center;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have one row (date text)
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::DateText));

    // Check alignment is stored
    assert_eq!(rows[0].alignment(), Some(&DateHeaderAlignment::Center));
}

#[test]
fn test_stream_visual_row_date_header_right_alignment() {
    use crate::core::config::DateHeaderAlignment;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.alignment = DateHeaderAlignment::Right;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have one row (date text)
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].row_type(), Some(&DateHeaderRow::DateText));

    // Check alignment is stored
    assert_eq!(rows[0].alignment(), Some(&DateHeaderAlignment::Right));
}

#[test]
fn test_stream_visual_row_date_header_separator_ignores_alignment() {
    use crate::core::config::DateHeaderAlignment;

    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut config = crate::core::config::DateHeaderConfig::test_default();
    config.separator_above = true;
    config.separator_below = true;
    config.alignment = DateHeaderAlignment::Left;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have 3 rows: separator, date text, separator
    assert_eq!(rows.len(), 3);

    // All rows should have the same alignment stored
    assert_eq!(rows[0].alignment(), Some(&DateHeaderAlignment::Left));
    assert_eq!(rows[1].alignment(), Some(&DateHeaderAlignment::Left));
    assert_eq!(rows[2].alignment(), Some(&DateHeaderAlignment::Left));

    // Separators should be full width
    assert_eq!(rows[0].text().chars().count(), 80);
    assert_eq!(rows[2].text().chars().count(), 80);
}

#[test]
fn test_stream_visual_row_content() {
    let block_id = crate::core::document::BlockId::new();
    let visual_row = VisualRow {
        block_id,
        line_index: 0,
        text: "Hello world".into(),
        depth: 1,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let stream_row = StreamVisualRow::content(visual_row.clone());

    assert!(!stream_row.is_date_header());
    assert_eq!(stream_row.block_id(), Some(block_id));
    assert_eq!(stream_row.text(), "Hello world");
}
