use super::*;
use ratatui::style::Color;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[test]
fn test_default_config() {
    let config = AppConfig::default();
    assert_eq!(config.visual.indent_width, 2);
    assert_eq!(config.visual.standard_bullet, "• ");
    assert_eq!(config.visual.collapsed_bullet, "▶ ");
    assert_eq!(config.visual.selection_bg, Color::Rgb(40, 40, 40));

    // Verify Git config defaults
    assert!(config.git.enabled);
    assert_eq!(config.git.poll_interval_seconds, 60);
    assert!(config.git.auto_pull_on_load);
    assert_eq!(config.git.commit_message, "Update from Sinota");
    assert!(!config.git.auto_commit_push_on_autosave);
    assert_eq!(config.git.network_timeout_seconds, 30);
    assert_eq!(config.git.colors.clean, Some(Color::Rgb(0, 200, 0)));
    assert_eq!(config.git.colors.dirty, Some(Color::Rgb(255, 165, 0)));
    assert_eq!(config.git.colors.conflict, Some(Color::Rgb(255, 0, 0)));
    assert_eq!(config.git.colors.error, Some(Color::Rgb(128, 128, 128)));
    assert_eq!(config.visual.scrolloff_bottom, 4);
    assert_eq!(config.editor.auto_save_idle_seconds, 5);
    assert_eq!(config.editor.viewport_wrap_margin, 10);
    assert_eq!(config.editor.min_wrap_width, 10);
    assert_eq!(config.editor.coalesce_window_ms, 1000);
    assert_eq!(config.editor.quick_open_max_results, 20);
    assert!(config.editor.auto_indent_after_heading_enter);
    assert!(config.editor.task_status_auto_fold);
    assert_eq!(config.editor.smart_quotes, SmartQuotes::Off);
    assert!(config.visual.table.enabled);
    assert_eq!(config.visual.overlays.border_style, BorderStyle::Rounded);
    assert_eq!(config.visual.overlays.border_color, None);
    assert_eq!(config.visual.overlays.title_color, None);
    assert_eq!(config.visual.overlays.muted_text_color, None);
    assert_eq!(config.visual.overlays.focus_color, None);
    assert_eq!(config.visual.overlays.selection_foreground_color, None);
    assert_eq!(config.visual.overlays.selection_background_color, None);
    assert_eq!(config.visual.overlays.error_color, None);
    assert_eq!(config.visual.text_color, None);
    assert!(config.visual.inline_images.enabled);
    assert!((config.visual.inline_images.max_viewport_height_fraction - 0.75).abs() < f32::EPSILON);
    assert_eq!(
        config.visual.task_status.todo.keyword_color,
        TaskStatusColor::Named(Color::Yellow)
    );
    assert_eq!(
        config.visual.task_status.doing.keyword_color,
        TaskStatusColor::Named(Color::Cyan)
    );
    assert_eq!(
        config.visual.task_status.done.keyword_color,
        TaskStatusColor::Named(Color::Green)
    );
    assert_eq!(
        config.visual.task_status.done.text_color,
        TaskStatusColor::Named(Color::Gray)
    );
    assert_eq!(
        config.visual.parent_focus_connector.color,
        Color::Rgb(90, 90, 90)
    );
    assert_eq!(
        config.visual.info_boxes.alerts.position,
        InfoBoxPosition::TopRight
    );
    assert_eq!(
        config.visual.info_boxes.link_target.position,
        InfoBoxPosition::BottomRight
    );
    assert_eq!(config.visual.info_boxes.link_target.color, Color::Cyan);
    assert_eq!(config.visual.links.page.color, Color::Blue);
    assert!(!config.visual.links.page.bold);
    assert!(!config.visual.links.page.italic);
    assert!(!config.visual.links.page.underlined);
    assert_eq!(config.visual.links.block_ref.color, Color::Magenta);
    assert!(!config.visual.links.block_ref.bold);
    assert!(config.visual.links.block_ref.italic);
    assert!(!config.visual.links.block_ref.underlined);
    assert_eq!(config.visual.links.external.color, Color::Blue);
    assert!(!config.visual.links.external.bold);
    assert!(!config.visual.links.external.italic);
    assert!(config.visual.links.external.underlined);
    assert!(!config.visual.links.markers.page_link);
    assert!(!config.visual.links.markers.block_ref);
    assert!(config.links.schemes.is_empty());
    assert_eq!(config.visual.link_schemes.symbol("http"), "🌐");
    assert_eq!(config.visual.tags.color, Color::LightBlue);
    assert!(config.visual.tags.bold);
    assert!(!config.visual.tags.italic);
    assert!(!config.visual.tags.underlined);
    assert_eq!(config.visual.video_embed_symbol, "▶");
    assert!(config.tasks.enabled);
    assert_eq!(config.tasks.page_title, "Tasks");
}

#[test]
fn test_info_box_config_deserialize() {
    let toml_content = r#"
[visual.info_boxes.alerts]
position = "top_left"

[visual.info_boxes.link_target]
position = "bottom_left"
color = [12, 34, 56]
"#;
    let config: AppConfig = toml::from_str(toml_content).expect("info box config should parse");
    assert_eq!(
        config.visual.info_boxes.alerts.position,
        InfoBoxPosition::TopLeft
    );
    assert_eq!(
        config.visual.info_boxes.link_target.position,
        InfoBoxPosition::BottomLeft
    );
    assert_eq!(
        config.visual.info_boxes.link_target.color,
        Color::Rgb(12, 34, 56)
    );
}

#[test]
fn test_overlay_frame_config_deserialize() {
    let toml_content = r#"
[visual.overlays]
border_style = "Double"
border_color = [12, 34, 56]
title_color = [22, 33, 44]
muted_text_color = [88, 99, 111]
focus_color = [12, 24, 36]
selection_foreground_color = [1, 2, 3]
selection_background_color = [4, 5, 6]
error_color = [200, 10, 20]
"#;
    let config: AppConfig =
        toml::from_str(toml_content).expect("overlay frame config should parse");
    assert_eq!(config.visual.overlays.border_style, BorderStyle::Double);
    assert_eq!(
        config.visual.overlays.border_color,
        Some(Color::Rgb(12, 34, 56))
    );
    assert_eq!(
        config.visual.overlays.title_color,
        Some(Color::Rgb(22, 33, 44))
    );
    assert_eq!(
        config.visual.overlays.muted_text_color,
        Some(Color::Rgb(88, 99, 111))
    );
    assert_eq!(
        config.visual.overlays.focus_color,
        Some(Color::Rgb(12, 24, 36))
    );
    assert_eq!(
        config.visual.overlays.selection_foreground_color,
        Some(Color::Rgb(1, 2, 3))
    );
    assert_eq!(
        config.visual.overlays.selection_background_color,
        Some(Color::Rgb(4, 5, 6))
    );
    assert_eq!(
        config.visual.overlays.error_color,
        Some(Color::Rgb(200, 10, 20))
    );
}

#[test]
fn test_visual_text_color_deserialize() {
    let toml_content = r#"
[visual]
text_color = [55, 66, 77]
"#;

    let config: AppConfig = toml::from_str(toml_content).expect("visual text color should parse");
    assert_eq!(config.visual.text_color, Some(Color::Rgb(55, 66, 77)));
}

#[test]
fn test_split_view_focus_indicator_config_deserialize() {
    let toml_content = r#"
[visual.split_view]
focus_indicator_color = [21, 43, 65]
"#;

    let config: AppConfig =
        toml::from_str(toml_content).expect("Split View focus colour should parse");
    assert_eq!(
        config.visual.split_view.focus_indicator_color,
        Some(Color::Rgb(21, 43, 65))
    );
}

#[test]
fn test_split_view_config_rejects_unknown_fields() {
    let toml_content = r#"
[visual.split_view]
focus_indicator_glyph = "▏"
"#;

    assert!(toml::from_str::<AppConfig>(toml_content).is_err());
}

#[test]
fn test_removed_overlay_text_and_cursor_fields_fail_config_parsing() {
    let toml_content = r#"
[visual.overlays]
text_color = [10, 11, 12]
cursor_color = [20, 21, 22]
"#;

    let result = toml::from_str::<AppConfig>(toml_content);
    assert!(result.is_err());
}

#[test]
fn test_parent_focus_connector_config_deserialize() {
    let toml_content = r#"
[visual.parent_focus_connector]
color = [21, 43, 65]
"#;
    let config: AppConfig =
        toml::from_str(toml_content).expect("parent focus connector config should parse");
    assert_eq!(
        config.visual.parent_focus_connector.color,
        Color::Rgb(21, 43, 65)
    );
}

#[test]
fn test_task_status_config_deserialize() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual.task_status.todo]
keyword_bold = true
keyword_italic = true
keyword_dim = false
keyword_color = [255, 200, 0]
text_color = "Default"

[visual.task_status.done]
keyword_bold = false
keyword_italic = false
keyword_dim = true
keyword_color = "Green"
text_color = [120, 120, 120]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    assert!(config.visual.task_status.todo.keyword_bold);
    assert!(config.visual.task_status.todo.keyword_italic);
    assert!(!config.visual.task_status.todo.keyword_dim);
    assert_eq!(
        config.visual.task_status.todo.keyword_color,
        TaskStatusColor::Rgb(255, 200, 0)
    );
    assert_eq!(
        config.visual.task_status.todo.text_color,
        TaskStatusColor::Default
    );

    // Doing should keep default when not provided in TOML.
    assert_eq!(
        config.visual.task_status.doing.keyword_color,
        TaskStatusColor::Named(Color::Cyan)
    );

    assert!(config.visual.task_status.done.keyword_dim);
    assert_eq!(
        config.visual.task_status.done.keyword_color,
        TaskStatusColor::Named(Color::Green)
    );
    assert_eq!(
        config.visual.task_status.done.text_color,
        TaskStatusColor::Rgb(120, 120, 120)
    );
}

#[test]
fn test_link_style_config_deserialize() {
    let toml_content = r#"
[visual.links.page]
color = [12, 34, 56]
bold = true

[visual.links.block_ref]
italic = false
underlined = true

[visual.links.external]
color = [0, 255, 255]
underlined = false

[visual.links.markers]
page_link = true
block_ref = true
"#;

    let config: AppConfig = toml::from_str(toml_content).expect("link style config should parse");

    assert_eq!(config.visual.links.page.color, Color::Rgb(12, 34, 56));
    assert!(config.visual.links.page.bold);
    assert!(!config.visual.links.page.italic);
    assert!(!config.visual.links.page.underlined);

    assert_eq!(config.visual.links.block_ref.color, Color::Magenta);
    assert!(!config.visual.links.block_ref.bold);
    assert!(!config.visual.links.block_ref.italic);
    assert!(config.visual.links.block_ref.underlined);

    assert_eq!(config.visual.links.external.color, Color::Rgb(0, 255, 255));
    assert!(!config.visual.links.external.bold);
    assert!(!config.visual.links.external.italic);
    assert!(!config.visual.links.external.underlined);
    assert!(config.visual.links.markers.page_link);
    assert!(config.visual.links.markers.block_ref);
}

#[test]
fn test_tag_style_config_deserialize() {
    let toml_content = r#"
[visual.tags]
color = [120, 140, 220]
bold = false
italic = true
underlined = true
"#;

    let config: AppConfig = toml::from_str(toml_content).expect("tag style config should parse");

    assert_eq!(config.visual.tags.color, Color::Rgb(120, 140, 220));
    assert!(!config.visual.tags.bold);
    assert!(config.visual.tags.italic);
    assert!(config.visual.tags.underlined);
}

#[test]
fn test_link_symbol_deserialize_ignores_removed_http_settings() {
    let toml_content = r#"
[visual]
http_link_symbol = "🔗"
video_embed_symbol = "🎥"

[visual.links.http]
color = [1, 2, 3]
"#;

    let mut config: AppConfig =
        toml::from_str(toml_content).expect("link symbol config should parse");
    let ignored_keys = config.resolve_link_schemes();

    assert!(ignored_keys.is_empty());
    assert_eq!(config.visual.link_schemes.symbol("http"), "🌐");
    assert_eq!(config.visual.link_schemes.symbol("https"), "🌐");
    assert_eq!(config.visual.video_embed_symbol, "🎥");
    assert_eq!(config.visual.links.external.color, Color::Blue);
}

#[test]
fn test_default_heading_config() {
    let config = VisualConfig::default();
    // H1
    assert_eq!(config.heading.h1.above, 1);
    assert_eq!(config.heading.h1.below, 0);
    assert!(config.heading.h1.bold);
    assert!(!config.heading.h1.italic);
    assert_eq!(config.heading.h1.color, HeadingColor::Rgb(100, 150, 255));
    assert!(config.heading.h1.separator_above.enabled);
    assert!(config.heading.h1.separator_below.enabled);
    // H2
    assert_eq!(config.heading.h2.above, 1);
    assert_eq!(config.heading.h2.below, 0);
    assert!(config.heading.h2.bold);
    assert!(!config.heading.h2.italic);
    assert_eq!(config.heading.h2.color, HeadingColor::Rgb(100, 200, 100));
    assert!(!config.heading.h2.separator_above.enabled);
    assert!(config.heading.h2.separator_below.enabled);
    // H3
    assert_eq!(config.heading.h3.above, 0);
    assert_eq!(config.heading.h3.below, 0);
    assert!(config.heading.h3.bold);
    assert!(!config.heading.h3.italic);
    assert_eq!(config.heading.h3.color, HeadingColor::Rgb(100, 200, 100));
    assert!(!config.heading.h3.separator_above.enabled);
    assert!(!config.heading.h3.separator_below.enabled);
    // H4
    assert_eq!(config.heading.h4.above, 0);
    assert_eq!(config.heading.h4.below, 0);
    assert!(config.heading.h4.bold);
    assert!(!config.heading.h4.italic);
    assert_eq!(config.heading.h4.color, HeadingColor::Default);
    assert!(!config.heading.h4.separator_above.enabled);
    assert!(!config.heading.h4.separator_below.enabled);
    assert_eq!(
        config.horizontal_rule.color,
        HorizontalRuleColor::Named(Color::DarkGray)
    );
}

#[test]
fn test_custom_config() {
    let mut config = AppConfig::default();
    config.visual.indent_width = 4;
    config.visual.date_header.ascii_art_style = AsciiArtStyle::Banner;

    assert_eq!(config.visual.indent_width, 4);
    assert_eq!(
        config.visual.date_header.ascii_art_style,
        AsciiArtStyle::Banner
    );
}

#[test]
fn test_date_header_spacing_default() {
    let spacing = DateHeaderSpacing::default();
    assert_eq!(spacing.above, 2);
    assert_eq!(spacing.below, 0);
}

#[test]
fn test_date_header_spacing_custom() {
    let spacing = DateHeaderSpacing { above: 5, below: 3 };
    assert_eq!(spacing.above, 5);
    assert_eq!(spacing.below, 3);
}

#[test]
fn test_date_header_config_default() {
    let config = DateHeaderConfig::default();

    // Verify current defaults
    assert_eq!(config.spacing.above, 2);
    assert_eq!(config.spacing.below, 0);
    assert!(config.separator_above);
    assert!(!config.separator_below);
    assert_eq!(config.separator_char, '─');
    assert!(config.separator_color.is_none());
    assert_eq!(config.ascii_art_style, AsciiArtStyle::Standard);
    assert_eq!(config.foreground_color, DateHeaderColor::Default);
    assert_eq!(config.background_color, None);
    assert_eq!(config.alignment, DateHeaderAlignment::Left);
    assert_eq!(config.padding, 0);
    assert_eq!(config.date_format, "{YYYY}-{MM}-{DD}");
}

#[test]
fn test_date_header_config_custom() {
    let mut config = DateHeaderConfig::default();

    // Customize all fields
    config.spacing.above = 3;
    config.spacing.below = 1;
    config.separator_above = true;
    config.separator_below = true;
    config.separator_char = '═';
    config.separator_color = Some(DateHeaderColor::Named(Color::Gray));
    config.ascii_art_style = AsciiArtStyle::Small;
    config.foreground_color = DateHeaderColor::Named(Color::Cyan);
    config.background_color = Some(DateHeaderColor::Rgb(50, 50, 50));
    config.alignment = DateHeaderAlignment::Left;
    config.padding = 2;
    config.date_format = "{WEEKDAY}, {MMM} {DD}, {YYYY}".to_string();

    // Verify custom values
    assert_eq!(config.spacing.above, 3);
    assert_eq!(config.spacing.below, 1);
    assert!(config.separator_above);
    assert!(config.separator_below);
    assert_eq!(config.separator_char, '═');
    assert_eq!(
        config.separator_color,
        Some(DateHeaderColor::Named(Color::Gray))
    );
    assert_eq!(config.ascii_art_style, AsciiArtStyle::Small);
    assert_eq!(config.foreground_color, DateHeaderColor::Named(Color::Cyan));
    assert_eq!(
        config.background_color,
        Some(DateHeaderColor::Rgb(50, 50, 50))
    );
    assert_eq!(config.alignment, DateHeaderAlignment::Left);
    assert_eq!(config.padding, 2);
    assert_eq!(config.date_format, "{WEEKDAY}, {MMM} {DD}, {YYYY}");
}

#[test]
fn test_ascii_art_styles() {
    // Verify all ASCII art styles are distinct
    assert_ne!(AsciiArtStyle::None, AsciiArtStyle::Standard);
    assert_ne!(AsciiArtStyle::None, AsciiArtStyle::Small);
    assert_ne!(AsciiArtStyle::None, AsciiArtStyle::Banner);
    assert_ne!(AsciiArtStyle::Standard, AsciiArtStyle::Small);
    assert_ne!(AsciiArtStyle::Standard, AsciiArtStyle::Banner);
    assert_ne!(AsciiArtStyle::Small, AsciiArtStyle::Banner);
}

#[test]
fn test_date_header_alignment() {
    // Verify all alignment options are distinct
    assert_ne!(DateHeaderAlignment::Left, DateHeaderAlignment::Center);
    assert_ne!(DateHeaderAlignment::Left, DateHeaderAlignment::Right);
    assert_ne!(DateHeaderAlignment::Center, DateHeaderAlignment::Right);
}

#[test]
fn test_date_header_color_variants() {
    let default_color = DateHeaderColor::Default;
    let named_color = DateHeaderColor::Named(Color::Red);
    let rgb_color = DateHeaderColor::Rgb(255, 128, 0);

    // Verify variants are distinct
    assert_ne!(default_color, named_color);
    assert_ne!(default_color, rgb_color);
    assert_ne!(named_color, rgb_color);

    // Verify RGB values
    if let DateHeaderColor::Rgb(r, g, b) = rgb_color {
        assert_eq!(r, 255);
        assert_eq!(g, 128);
        assert_eq!(b, 0);
    } else {
        panic!("Expected RGB color");
    }
}

#[test]
fn test_date_header_color_to_ratatui_default() {
    let color = DateHeaderColor::Default;
    assert_eq!(color.to_ratatui_color(), None);
}

#[test]
fn test_date_header_color_to_ratatui_named() {
    let color = DateHeaderColor::Named(Color::Cyan);
    assert_eq!(color.to_ratatui_color(), Some(Color::Cyan));

    let color2 = DateHeaderColor::Named(Color::Red);
    assert_eq!(color2.to_ratatui_color(), Some(Color::Red));
}

#[test]
fn test_date_header_color_to_ratatui_rgb() {
    let color = DateHeaderColor::Rgb(255, 128, 64);
    assert_eq!(color.to_ratatui_color(), Some(Color::Rgb(255, 128, 64)));

    let color2 = DateHeaderColor::Rgb(0, 0, 0);
    assert_eq!(color2.to_ratatui_color(), Some(Color::Rgb(0, 0, 0)));

    let color3 = DateHeaderColor::Rgb(255, 255, 255);
    assert_eq!(color3.to_ratatui_color(), Some(Color::Rgb(255, 255, 255)));
}

#[test]
fn test_date_header_color_deserialize_named_and_default() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual]

[visual.date_header]
foreground_color = "Cyan"
separator_color = "default"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    assert_eq!(
        config.visual.date_header.foreground_color,
        DateHeaderColor::Named(Color::Cyan)
    );
    assert_eq!(
        config.visual.date_header.separator_color,
        Some(DateHeaderColor::Default)
    );
}

// DateHeaderFormatter tests

#[test]
fn test_formatter_yyyy_placeholder() {
    let formatter = DateHeaderFormatter::new("{YYYY}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    assert_eq!(formatter.format(date), "2025");
}

#[test]
fn test_formatter_mm_placeholder() {
    let formatter = DateHeaderFormatter::new("{MM}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();
    assert_eq!(formatter.format(date), "01");

    let date2 = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    assert_eq!(formatter.format(date2), "12");
}

#[test]
fn test_formatter_dd_placeholder() {
    let formatter = DateHeaderFormatter::new("{DD}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 5).unwrap();
    assert_eq!(formatter.format(date), "05");

    let date2 = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    assert_eq!(formatter.format(date2), "26");
}

#[test]
fn test_formatter_mmm_placeholder() {
    let formatter = DateHeaderFormatter::new("{MMM}".to_string());

    let jan = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    assert_eq!(formatter.format(jan), "Jan");

    let dec = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    assert_eq!(formatter.format(dec), "Dec");

    let jun = chrono::NaiveDate::from_ymd_opt(2025, 6, 1).unwrap();
    assert_eq!(formatter.format(jun), "Jun");
}

#[test]
fn test_formatter_weekday_placeholder() {
    let formatter = DateHeaderFormatter::new("{WEEKDAY}".to_string());

    // 2025-12-26 is a Friday
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    assert_eq!(formatter.format(date), "Friday");

    // 2025-12-21 is a Sunday
    let date2 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date2), "Sunday");
}

#[test]
fn test_formatter_weekday_short_placeholder() {
    let formatter = DateHeaderFormatter::new("{WEEKDAY_SHORT}".to_string());

    // 2025-12-26 is a Friday
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    assert_eq!(formatter.format(date), "Fri");

    // 2025-12-21 is a Sunday
    let date2 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date2), "Sun");
}

// AsciiArtRenderer tests

#[test]
fn test_ascii_art_renderer_standard() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Standard);
    let lines = renderer.render("Hi");

    // Standard font should produce multiple lines (typically 5-6)
    assert!(
        lines.len() >= 3,
        "Expected at least 3 lines, got {}",
        lines.len()
    );

    // Each line should be non-empty (or at least the first line)
    assert!(!lines[0].is_empty(), "First line should not be empty");
}

#[test]
fn test_ascii_art_renderer_small() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Small);
    let lines = renderer.render("Hi");

    // Small font should produce multiple lines (typically 3-4)
    assert!(
        lines.len() >= 3,
        "Expected at least 3 lines, got {}",
        lines.len()
    );

    // Each line should be non-empty (or at least the first line)
    assert!(!lines[0].is_empty(), "First line should not be empty");
}

#[test]
fn test_ascii_art_renderer_banner() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Banner);
    let lines = renderer.render("Hi");

    // Banner font should produce multiple lines (typically 7-8)
    assert!(
        lines.len() >= 3,
        "Expected at least 3 lines, got {}",
        lines.len()
    );

    // Each line should be non-empty (or at least the first line)
    assert!(!lines[0].is_empty(), "First line should not be empty");
}

#[test]
fn test_ascii_art_renderer_empty_string() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Standard);
    let lines = renderer.render("");

    // Empty string should still produce output (fallback or empty art)
    assert!(
        !lines.is_empty(),
        "Should produce at least one line for empty input"
    );
}

#[test]
fn test_ascii_art_renderer_single_char() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Standard);
    let lines = renderer.render("A");

    // Single character should produce multiple lines
    assert!(
        lines.len() >= 3,
        "Expected at least 3 lines for single char"
    );
}

#[test]
fn test_ascii_art_renderer_date_format() {
    let renderer = AsciiArtRenderer::new(AsciiArtStyle::Standard);
    let lines = renderer.render("2025-12-26");

    // Date string should produce multiple lines
    assert!(
        lines.len() >= 3,
        "Expected at least 3 lines for date string"
    );

    // Verify output is not just the input (i.e., ASCII art was generated)
    assert!(
        lines.len() > 1 || lines[0].len() > "2025-12-26".len(),
        "Expected ASCII art to be larger than input"
    );
}

#[test]
fn test_ascii_art_renderer_styles_produce_distinct_output() {
    let text = "2025-12-21";
    let standard = AsciiArtRenderer::new(AsciiArtStyle::Standard).render(text);
    let small = AsciiArtRenderer::new(AsciiArtStyle::Small).render(text);
    let banner = AsciiArtRenderer::new(AsciiArtStyle::Banner).render(text);

    assert_ne!(
        standard, small,
        "Standard and Small styles should render differently"
    );
    assert_ne!(
        standard, banner,
        "Standard and Banner styles should render differently"
    );
    assert_ne!(
        small, banner,
        "Small and Banner styles should render differently"
    );
}

#[test]
fn test_ascii_art_renderer_falls_back_for_unsupported_chars() {
    let input = "🙂";
    let lines = AsciiArtRenderer::new(AsciiArtStyle::Small).render(input);
    assert_eq!(lines, vec![input.to_string()]);
}

#[test]
fn test_formatter_default_template() {
    let formatter = DateHeaderFormatter::new("── {YYYY}_{MM}_{DD} ──".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "── 2025_12_21 ──");
}

#[test]
fn test_formatter_combined_template() {
    let formatter = DateHeaderFormatter::new("{WEEKDAY}, {MMM} {DD}, {YYYY}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "Sunday, Dec 21, 2025");
}

#[test]
fn test_formatter_compact_template() {
    let formatter = DateHeaderFormatter::new("{YYYY}/{MM}/{DD}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "2025/12/21");
}

#[test]
fn test_formatter_custom_template() {
    let formatter =
        DateHeaderFormatter::new("═══ {WEEKDAY_SHORT} {DD}.{MM}.{YYYY} ═══".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "═══ Sun 21.12.2025 ═══");
}

#[test]
fn test_formatter_empty_template_uses_default() {
    let formatter = DateHeaderFormatter::new("".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "2025-12-21");
}

#[test]
fn test_formatter_unknown_placeholders_left_as_is() {
    let formatter = DateHeaderFormatter::new("{YYYY} {UNKNOWN} {MM}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "2025 {UNKNOWN} 12");
}

#[test]
fn test_formatter_no_placeholders() {
    let formatter = DateHeaderFormatter::new("Just plain text".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "Just plain text");
}

#[test]
fn test_formatter_multiple_same_placeholder() {
    let formatter = DateHeaderFormatter::new("{YYYY}-{YYYY}".to_string());
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    assert_eq!(formatter.format(date), "2025-2025");
}

// PageHeaderConfig tests

#[test]
fn test_page_header_spacing_default() {
    let spacing = PageHeaderSpacing::default();
    assert_eq!(spacing.above, 1);
    assert_eq!(spacing.below, 0);
}

#[test]
fn test_page_header_spacing_custom() {
    let spacing = PageHeaderSpacing { above: 3, below: 2 };
    assert_eq!(spacing.above, 3);
    assert_eq!(spacing.below, 2);
}

#[test]
fn test_page_header_config_default() {
    let config = PageHeaderConfig::default();

    // Verify default values
    assert!(config.enabled);
    assert_eq!(config.spacing.above, 1);
    assert_eq!(config.spacing.below, 0);
    assert!(!config.separator_above);
    assert!(config.separator_below);
    assert_eq!(config.separator_char, '─');
    assert!(config.separator_color.is_none());
    assert_eq!(config.ascii_art_style, AsciiArtStyle::None);
    assert_eq!(config.foreground_color, PageHeaderColor::Default);
    assert_eq!(config.background_color, None);
    assert_eq!(config.alignment, PageHeaderAlignment::Left);
    assert_eq!(config.padding, 0);
}

#[test]
fn test_page_header_config_custom() {
    let config = PageHeaderConfig {
        enabled: false,
        spacing: PageHeaderSpacing { above: 2, below: 1 },
        separator_above: true,
        separator_below: false,
        separator_char: '═',
        separator_color: Some(PageHeaderColor::Named(Color::Gray)),
        ascii_art_style: AsciiArtStyle::Banner,
        foreground_color: PageHeaderColor::Named(Color::Blue),
        background_color: Some(PageHeaderColor::Rgb(30, 30, 30)),
        alignment: PageHeaderAlignment::Center,
        padding: 4,
    };

    // Verify custom values
    assert!(!config.enabled);
    assert_eq!(config.spacing.above, 2);
    assert_eq!(config.spacing.below, 1);
    assert!(config.separator_above);
    assert!(!config.separator_below);
    assert_eq!(config.separator_char, '═');
    assert_eq!(
        config.separator_color,
        Some(PageHeaderColor::Named(Color::Gray))
    );
    assert_eq!(config.ascii_art_style, AsciiArtStyle::Banner);
    assert_eq!(config.foreground_color, PageHeaderColor::Named(Color::Blue));
    assert_eq!(
        config.background_color,
        Some(PageHeaderColor::Rgb(30, 30, 30))
    );
    assert_eq!(config.alignment, PageHeaderAlignment::Center);
    assert_eq!(config.padding, 4);
}

#[test]
fn test_page_header_config_test_default() {
    let config = PageHeaderConfig::test_default();

    // Verify test defaults (minimal, predictable)
    assert!(config.enabled);
    assert_eq!(config.spacing.above, 0);
    assert_eq!(config.spacing.below, 0);
    assert!(!config.separator_above);
    assert!(!config.separator_below);
    assert_eq!(config.separator_char, '─');
    assert!(config.separator_color.is_none());
    assert_eq!(config.ascii_art_style, AsciiArtStyle::None);
    assert_eq!(config.foreground_color, PageHeaderColor::Default);
    assert_eq!(config.background_color, None);
    assert_eq!(config.alignment, PageHeaderAlignment::Left);
    assert_eq!(config.padding, 0);
}

#[test]
fn test_visual_config_includes_page_header() {
    let config = VisualConfig::default();

    // Verify page_header field exists and has correct default
    assert!(config.page_header.enabled);
    assert!(config.page_header.separator_below);
}

#[test]
fn test_visual_config_test_default_includes_page_header() {
    let config = VisualConfig::test_default();

    // Verify page_header field exists in test_default
    assert!(config.page_header.enabled);
    assert_eq!(config.page_header.spacing.above, 0);
    assert_eq!(config.page_header.spacing.below, 0);
}

#[test]
fn test_code_block_config_default() {
    let config = CodeBlockConfig::default();

    // Verify default values match spec
    assert_eq!(config.background_color, None);
    assert_eq!(config.border_style, BorderStyle::Rounded);
    assert_eq!(config.border_color, None);
    assert!(config.show_line_numbers);
    assert!(config.show_language_label);
    assert_eq!(config.syntax_theme, "Solarized (dark)");
}

#[test]
fn test_border_style_variants() {
    // Verify all BorderStyle variants exist
    let none = BorderStyle::None;
    let single = BorderStyle::Single;
    let double = BorderStyle::Double;
    let rounded = BorderStyle::Rounded;

    // Verify equality works
    assert_eq!(none, BorderStyle::None);
    assert_eq!(single, BorderStyle::Single);
    assert_eq!(double, BorderStyle::Double);
    assert_eq!(rounded, BorderStyle::Rounded);
}

#[test]
fn test_visual_config_includes_code_block() {
    let config = VisualConfig::default();

    // Verify code_block field exists and has correct default
    assert_eq!(config.code_block.background_color, None);
    assert_eq!(config.code_block.border_style, BorderStyle::Rounded);
    assert!(config.code_block.show_language_label);
    assert!(config.code_block.show_line_numbers);
}

#[test]
fn test_overlay_frame_config_default() {
    let config = OverlayFrameConfig::default();
    assert_eq!(config.border_style, BorderStyle::Rounded);
    assert_eq!(config.border_color, None);
    assert_eq!(config.title_color, None);
    assert_eq!(config.muted_text_color, None);
    assert_eq!(config.focus_color, None);
    assert_eq!(config.selection_foreground_color, None);
    assert_eq!(config.selection_background_color, None);
    assert_eq!(config.error_color, None);
}

#[test]
fn test_visual_config_effective_text_and_cursor_color_fallbacks() {
    let config = VisualConfig {
        text_color: Some(Color::LightGreen),
        ..VisualConfig::default()
    };

    assert_eq!(config.effective_text_color(), Some(Color::LightGreen));
    assert_eq!(config.effective_cursor_color(), Color::LightGreen);
    assert_eq!(
        config.effective_split_view_focus_indicator_color(),
        Some(Color::LightGreen)
    );

    let configured = VisualConfig {
        split_view: SplitViewVisualConfig {
            focus_indicator_color: Some(Color::Magenta),
        },
        ..config
    };
    assert_eq!(
        configured.effective_split_view_focus_indicator_color(),
        Some(Color::Magenta)
    );
    assert_eq!(
        VisualConfig::default().effective_split_view_focus_indicator_color(),
        None
    );
}

#[test]
fn test_overlay_frame_config_effective_color_fallbacks() {
    let config = OverlayFrameConfig {
        border_color: Some(Color::Blue),
        ..OverlayFrameConfig::default()
    };

    assert_eq!(config.effective_title_color(), Some(Color::Blue));
    assert_eq!(config.effective_focus_color(), Some(Color::Blue));
    assert_eq!(config.effective_muted_text_color(), Color::DarkGray);
    assert_eq!(config.effective_selection_foreground_color(), Color::Black);
    assert_eq!(config.effective_selection_background_color(), Color::Cyan);
    assert_eq!(config.effective_error_color(), Color::Red);
}

#[test]
fn test_overlay_frame_config_effective_color_explicit_overrides() {
    let config = OverlayFrameConfig {
        border_color: Some(Color::Blue),
        title_color: Some(Color::Green),
        muted_text_color: Some(Color::Gray),
        focus_color: Some(Color::Magenta),
        selection_foreground_color: Some(Color::Yellow),
        selection_background_color: Some(Color::DarkGray),
        error_color: Some(Color::LightRed),
        ..OverlayFrameConfig::default()
    };

    assert_eq!(config.effective_title_color(), Some(Color::Green));
    assert_eq!(config.effective_focus_color(), Some(Color::Magenta));
    assert_eq!(config.effective_muted_text_color(), Color::Gray);
    assert_eq!(config.effective_selection_foreground_color(), Color::Yellow);
    assert_eq!(
        config.effective_selection_background_color(),
        Color::DarkGray
    );
    assert_eq!(config.effective_error_color(), Color::LightRed);
}

#[test]
fn test_table_config_default() {
    let table = TableConfig::default();
    assert!(table.enabled);
    assert_eq!(table.border_style, BorderStyle::Rounded);
    assert!(table.outer_border);
    assert!(table.inner_vertical);
    assert!(table.inner_horizontal);
    assert!(table.header_bold);
    assert!(!table.header_italic);
    assert!(!table.zebra_striping);
    assert_eq!(table.cell_padding_left, 1);
    assert_eq!(table.cell_padding_right, 1);
    assert_eq!(table.min_column_width, 3);
    assert_eq!(table.overflow_mode, TableOverflowMode::Wrap);
}

#[test]
fn test_table_config_overflow_mode_parsing() {
    let toml_content = r#"
[visual.table]
overflow_mode = "Ellipsis"
"#;
    let config: AppConfig = toml::from_str(toml_content).expect("table overflow mode should parse");
    assert_eq!(
        config.visual.table.overflow_mode,
        TableOverflowMode::Ellipsis
    );
}

// PersistenceConfig tests

#[test]
fn test_persistence_config_default() {
    let config = PersistenceConfig::default();

    // Verify default values match spec
    assert_eq!(config.journal_directory, "journals");
    assert!(!config.journal_year_subdir);
    assert_eq!(config.journal_title_template, "%Y-%m-%d");
    assert_eq!(config.pages_directory, "pages");
    assert_eq!(config.assets_directory, "assets");
    assert_eq!(config.delete.strategy, DeleteStrategy::SystemTrashAuto);
    assert_eq!(config.move_to_workspace.retained_page_message, "");
}

#[test]
fn test_persistence_config_custom() {
    let config = PersistenceConfig {
        journal_directory: "daily".to_string(),
        journal_year_subdir: true,
        journal_title_template: "%A, %Y-%m-%d".to_string(),
        pages_directory: "notes".to_string(),
        assets_directory: "images".to_string(),
        delete: DeleteConfig {
            strategy: DeleteStrategy::HardDelete,
        },
        move_to_workspace: MoveToWorkspaceConfig {
            retained_page_message: "Moved to somewhere else".to_string(),
        },
        respect_gitignore: false,
    };

    // Verify custom values
    assert_eq!(config.journal_directory, "daily");
    assert!(config.journal_year_subdir);
    assert_eq!(config.journal_title_template, "%A, %Y-%m-%d");
    assert_eq!(config.pages_directory, "notes");
    assert_eq!(config.assets_directory, "images");
    assert_eq!(config.delete.strategy, DeleteStrategy::HardDelete);
    assert_eq!(
        config.move_to_workspace.retained_page_message,
        "Moved to somewhere else"
    );
}

#[test]
fn test_app_config_includes_persistence() {
    let config = AppConfig::default();

    // Verify persistence field exists and has correct default
    assert_eq!(config.persistence.journal_directory, "journals");
    assert!(!config.persistence.journal_year_subdir);
    assert_eq!(config.persistence.journal_title_template, "%Y-%m-%d");
    assert_eq!(config.persistence.pages_directory, "pages");
    assert_eq!(config.persistence.assets_directory, "assets");
    assert_eq!(
        config.persistence.move_to_workspace.retained_page_message,
        ""
    );
    assert_eq!(
        config.persistence.delete.strategy,
        DeleteStrategy::SystemTrashAuto
    );
}

// Path Resolution tests

#[test]
fn test_get_global_config_path() {
    let path = get_global_config_path();

    // Path should end with config.toml
    assert!(path.to_string_lossy().ends_with("config.toml"));

    // Path should contain "sinota" directory
    assert!(path.to_string_lossy().contains("sinota"));
}

#[test]
fn test_get_workspace_config_path() {
    let workspace = PathBuf::from("/home/user/sinota");
    let config_path = get_workspace_config_path(&workspace);

    assert_eq!(
        config_path,
        PathBuf::from("/home/user/sinota/.sinota/config.toml")
    );
}

#[test]
fn test_get_theme_config_path() {
    let config = AppConfig::default();
    let path = get_theme_config_path(&config);

    assert!(path.to_string_lossy().ends_with("theme.toml"));
    assert!(path.to_string_lossy().contains("sinota"));
}

#[test]
fn test_get_theme_config_path_uses_configured_file_name() {
    let mut config = AppConfig::default();
    config.theme.file = "theme.orange-yellow.toml".to_string();

    let path = get_theme_config_path(&config);

    assert!(path.to_string_lossy().ends_with("theme.orange-yellow.toml"));
}

#[test]
fn test_load_missing_theme_file() {
    let (theme, report) =
        ThemeConfig::load_from_path_with_report(Path::new("/nonexistent/theme.toml"));

    assert_eq!(report.status, ThemeLoadStatus::Missing);

    let mut visual = VisualConfig::default();
    let original = visual.selection_bg;
    theme.apply_to(&mut visual);
    assert_eq!(visual.selection_bg, original);
}

#[test]
fn test_load_valid_theme_file_applies_only_color_fields() {
    let toml_content = r#"
[visual]
selection_bg = "Default"
text_color = [210, 211, 212]

[visual.split_view]
focus_indicator_color = [31, 32, 33]

[visual.info_boxes.link_target]
color = [12, 34, 56]

[visual.links.page]
color = [98, 76, 54]

[visual.links.external]
color = "LightBlue"

[visual.tags]
color = [66, 88, 110]

[visual.date_header]
foreground_color = "Cyan"
background_color = [30, 30, 30]

[visual.page_header]
foreground_color = [210, 210, 100]

[visual.heading.h1]
color = [1, 2, 3]

[visual.heading.h1.separator_below]
color = "Red"

[visual.code_block]
background_color = [9, 9, 9]

[visual.overlays]
border_color = [4, 5, 6]
title_color = [7, 8, 9]
muted_text_color = [13, 14, 15]
focus_color = [16, 17, 18]
selection_foreground_color = [19, 20, 21]
selection_background_color = [22, 23, 24]
error_color = [25, 26, 27]

[visual.inline_code]
foreground_color = "White"

[visual.time_tracking]
running_color = "LightGreen"
paused_color = [12, 34, 56]

[visual.task_status.done]
text_color = "Default"

[visual.horizontal_rule]
color = [7, 8, 9]

[visual.parent_focus_connector]
color = [11, 12, 13]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::Loaded);

    let mut visual = VisualConfig::default();
    let original_indent = visual.indent_width;
    let original_page_header_enabled = visual.page_header.enabled;
    let original_date_separator_color = visual.date_header.separator_color.clone();
    let original_code_block_border_color = visual.code_block.border_color;

    theme.apply_to(&mut visual);

    assert_eq!(visual.selection_bg, Color::Reset);
    assert_eq!(visual.time_tracking.running_color, Color::LightGreen);
    assert_eq!(visual.time_tracking.paused_color, Color::Rgb(12, 34, 56));
    assert_eq!(visual.info_boxes.link_target.color, Color::Rgb(12, 34, 56));
    assert_eq!(visual.links.page.color, Color::Rgb(98, 76, 54));
    assert_eq!(visual.links.external.color, Color::LightBlue);
    assert_eq!(visual.tags.color, Color::Rgb(66, 88, 110));
    assert!(!visual.links.page.bold);
    assert!(visual.links.external.underlined);
    assert!(visual.tags.bold);
    assert_eq!(
        visual.date_header.foreground_color,
        DateHeaderColor::Named(Color::Cyan)
    );
    assert_eq!(
        visual.date_header.background_color,
        Some(DateHeaderColor::Rgb(30, 30, 30))
    );
    assert_eq!(visual.text_color, Some(Color::Rgb(210, 211, 212)));
    assert_eq!(
        visual.split_view.focus_indicator_color,
        Some(Color::Rgb(31, 32, 33))
    );
    assert_eq!(
        visual.date_header.separator_color,
        original_date_separator_color
    );
    assert_eq!(
        visual.page_header.foreground_color,
        PageHeaderColor::Rgb(210, 210, 100)
    );
    assert_eq!(visual.heading.h1.color, HeadingColor::Rgb(1, 2, 3));
    assert_eq!(
        visual.heading.h1.separator_below.color,
        Some(HeadingColor::Named(Color::Red))
    );
    assert_eq!(
        visual.code_block.background_color,
        Some(Color::Rgb(9, 9, 9))
    );
    assert_eq!(
        visual.code_block.border_color,
        original_code_block_border_color
    );
    assert_eq!(visual.overlays.border_color, Some(Color::Rgb(4, 5, 6)));
    assert_eq!(visual.overlays.title_color, Some(Color::Rgb(7, 8, 9)));
    assert_eq!(
        visual.overlays.muted_text_color,
        Some(Color::Rgb(13, 14, 15))
    );
    assert_eq!(visual.overlays.focus_color, Some(Color::Rgb(16, 17, 18)));
    assert_eq!(
        visual.overlays.selection_foreground_color,
        Some(Color::Rgb(19, 20, 21))
    );
    assert_eq!(
        visual.overlays.selection_background_color,
        Some(Color::Rgb(22, 23, 24))
    );
    assert_eq!(visual.overlays.error_color, Some(Color::Rgb(25, 26, 27)));
    assert_eq!(visual.inline_code.foreground_color, Some(Color::White));
    assert_eq!(visual.task_status.done.text_color, TaskStatusColor::Default);
    assert_eq!(
        visual.horizontal_rule.color,
        HorizontalRuleColor::Rgb(7, 8, 9)
    );
    assert_eq!(visual.parent_focus_connector.color, Color::Rgb(11, 12, 13));
    assert_eq!(visual.indent_width, original_indent);
    assert_eq!(visual.page_header.enabled, original_page_header_enabled);
}

#[test]
fn test_all_bundled_themes_define_a_split_view_focus_indicator_color() {
    let themes_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
    let mut theme_paths: Vec<_> = std::fs::read_dir(themes_dir)
        .expect("bundled themes directory should exist")
        .map(|entry| {
            entry
                .expect("bundled theme entry should be readable")
                .path()
        })
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("toml"))
        .collect();
    theme_paths.sort();
    assert!(!theme_paths.is_empty());

    for path in theme_paths {
        let (theme, report) = ThemeConfig::load_from_path_with_report(&path);
        assert_eq!(report.status, ThemeLoadStatus::Loaded, "{}", path.display());
        let mut visual = VisualConfig::default();
        theme.apply_to(&mut visual);
        assert!(
            visual.split_view.focus_indicator_color.is_some(),
            "{} must define visual.split_view.focus_indicator_color",
            path.display()
        );
    }
}

#[test]
fn test_theme_overlay_color_fields_can_reset_existing_values_to_terminal_default() {
    let toml_content = r#"
[visual]
text_color = "Default"

[visual.split_view]
focus_indicator_color = "Default"

[visual.overlays]
title_color = "Default"
muted_text_color = "Default"
focus_color = "Default"
selection_foreground_color = "Default"
selection_background_color = "Default"
error_color = "Default"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::Loaded);

    let mut visual = VisualConfig {
        text_color: Some(Color::Green),
        split_view: SplitViewVisualConfig {
            focus_indicator_color: Some(Color::Yellow),
        },
        overlays: OverlayFrameConfig {
            title_color: Some(Color::Blue),
            muted_text_color: Some(Color::Gray),
            focus_color: Some(Color::Yellow),
            selection_foreground_color: Some(Color::White),
            selection_background_color: Some(Color::Black),
            error_color: Some(Color::Red),
            ..OverlayFrameConfig::default()
        },
        ..VisualConfig::default()
    };

    theme.apply_to(&mut visual);

    assert_eq!(visual.text_color, Some(Color::Reset));
    assert_eq!(visual.split_view.focus_indicator_color, Some(Color::Reset));
    assert_eq!(visual.overlays.title_color, Some(Color::Reset));
    assert_eq!(visual.overlays.muted_text_color, Some(Color::Reset));
    assert_eq!(visual.overlays.focus_color, Some(Color::Reset));
    assert_eq!(
        visual.overlays.selection_foreground_color,
        Some(Color::Reset)
    );
    assert_eq!(
        visual.overlays.selection_background_color,
        Some(Color::Reset)
    );
    assert_eq!(visual.overlays.error_color, Some(Color::Reset));
}

#[test]
fn test_theme_rejects_non_color_split_view_fields() {
    let toml_content = r#"
[visual.split_view]
focus_indicator_glyph = "▏"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
    assert!(
        report
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("unknown field")
    );
}

#[test]
fn test_load_invalid_theme_file_rejects_non_color_fields() {
    let toml_content = r#"
[visual]
indent_width = 4
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
    assert!(
        report
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("unknown field")
    );
}

#[test]
fn test_removed_overlay_text_and_cursor_fields_fail_theme_parsing() {
    let toml_content = r#"
[visual.overlays]
text_color = [10, 11, 12]
cursor_color = [20, 21, 22]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
    assert!(
        report
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("unknown field")
    );
}

#[test]
fn test_load_invalid_theme_file_rejects_non_color_nested_fields() {
    let toml_content = r#"
[visual.page_header]
enabled = false
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
}

#[test]
fn test_load_invalid_theme_file_rejects_link_style_flags() {
    let toml_content = r#"
[visual.links.external]
underlined = false
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
    assert!(
        report
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("unknown field")
    );
}

#[test]
fn test_load_invalid_theme_file_rejects_tag_style_flags() {
    let toml_content = r#"
[visual.tags]
bold = false
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
    assert!(
        report
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("unknown field")
    );
}

// Config Loading tests

#[test]
fn test_load_full_config() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual]
selection_bg = [50, 50, 50]
indent_width = 4
standard_bullet = "- "
collapsed_bullet = "> "

[editor]
auto_save_idle_seconds = 10
viewport_wrap_margin = 20
auto_indent_after_heading_enter = false
task_status_auto_fold = false

[reload]
enabled = false

[persistence]
journal_directory = "daily"
journal_year_subdir = true
pages_directory = "notes"

[persistence.move_to_workspace]
retained_page_message = "Moved to archive"

[persistence.delete]
strategy = "hard_delete"

[tasks]
enabled = false
page_title = "My Tasks"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    // Verify visual config
    assert_eq!(config.visual.selection_bg, Color::Rgb(50, 50, 50));
    assert_eq!(config.visual.indent_width, 4);
    assert_eq!(config.visual.standard_bullet, "- ");
    assert_eq!(config.visual.collapsed_bullet, "> ");

    // Verify editor config
    assert_eq!(config.editor.auto_save_idle_seconds, 10);
    assert_eq!(config.editor.viewport_wrap_margin, 20);
    assert!(!config.editor.auto_indent_after_heading_enter);
    assert!(!config.editor.task_status_auto_fold);

    // Verify reload config
    assert!(!config.reload.enabled);

    // Verify persistence config
    assert_eq!(config.persistence.journal_directory, "daily");
    assert!(config.persistence.journal_year_subdir);
    assert_eq!(config.persistence.pages_directory, "notes");
    assert_eq!(
        config.persistence.move_to_workspace.retained_page_message,
        "Moved to archive"
    );
    assert_eq!(
        config.persistence.delete.strategy,
        DeleteStrategy::HardDelete
    );
    assert!(!config.tasks.enabled);
    assert_eq!(config.tasks.page_title, "My Tasks");
}

#[test]
fn test_load_partial_config() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual]
indent_width = 8

[persistence]
journal_directory = "logs"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    // Verify specified values
    assert_eq!(config.visual.indent_width, 8);
    assert_eq!(config.persistence.journal_directory, "logs");

    // Verify defaults for unspecified values
    assert_eq!(config.visual.selection_bg, Color::Rgb(40, 40, 40));
    assert_eq!(config.editor.auto_save_idle_seconds, 5);
    assert!(config.reload.enabled);
    assert!(!config.persistence.journal_year_subdir);
    assert_eq!(config.persistence.assets_directory, "assets");
    assert_eq!(
        config.persistence.move_to_workspace.retained_page_message,
        ""
    );
    assert_eq!(
        config.persistence.delete.strategy,
        DeleteStrategy::SystemTrashAuto
    );
    assert!(config.tasks.enabled);
    assert_eq!(config.tasks.page_title, "Tasks");
}

#[test]
fn test_smart_quotes_accepts_supported_values() {
    for (value, expected) in [
        ("off", SmartQuotes::Off),
        ("de", SmartQuotes::De),
        ("en", SmartQuotes::En),
    ] {
        let toml_content = format!("[editor]\nsmart_quotes = \"{value}\"\n");
        let config: AppConfig = toml::from_str(&toml_content).unwrap();
        assert_eq!(config.editor.smart_quotes, expected);
    }

    let config: AppConfig = toml::from_str("[editor]\n").unwrap();
    assert_eq!(config.editor.smart_quotes, SmartQuotes::Off);
}

#[test]
fn test_smart_quotes_pairs_match_styles() {
    assert_eq!(SmartQuotes::Off.pair(), None);
    assert_eq!(SmartQuotes::De.pair(), Some(('„', '“')));
    assert_eq!(SmartQuotes::En.pair(), Some(('“', '”')));
    assert_eq!(SmartQuotes::Off.single_pair(), None);
    assert_eq!(SmartQuotes::De.single_pair(), Some(('‚', '‘')));
    assert_eq!(SmartQuotes::En.single_pair(), Some(('‘', '’')));
    assert_eq!(SmartQuotes::Off.apostrophe(), None);
    assert_eq!(SmartQuotes::De.apostrophe(), Some('’'));
    assert_eq!(SmartQuotes::En.apostrophe(), Some('’'));
}

#[test]
fn test_smart_quotes_unsupported_value_is_parse_error() {
    let toml_content = "[editor]\nsmart_quotes = \"fr\"\n";
    assert!(toml::from_str::<AppConfig>(toml_content).is_err());

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());
    assert_eq!(config.editor.smart_quotes, SmartQuotes::Off);
}

#[test]
fn test_load_invalid_delete_strategy_falls_back_to_defaults() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[persistence]
journal_directory = "daily"

[persistence.delete]
strategy = "unknown"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());
    assert_eq!(config.persistence.journal_directory, "journals");
    assert_eq!(
        config.persistence.delete.strategy,
        DeleteStrategy::SystemTrashAuto
    );
}

#[test]
fn test_load_assets_directory_from_config() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[persistence]
assets_directory = "images"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());
    assert_eq!(config.persistence.assets_directory, "images");
    // Verify other persistence defaults are still applied
    assert_eq!(config.persistence.journal_directory, "journals");
    assert_eq!(config.persistence.pages_directory, "pages");
    assert_eq!(
        config.persistence.move_to_workspace.retained_page_message,
        ""
    );
}

#[test]
fn test_load_missing_file() {
    let config = AppConfig::load_from_path(Path::new("/nonexistent/config.toml"));

    // Should return default config without error
    assert_eq!(config.visual.indent_width, 2);
    assert_eq!(config.editor.auto_save_idle_seconds, 5);
}

#[test]
fn test_load_invalid_toml() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let invalid_toml = r#"
[visual
indent_width = "not a number"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(invalid_toml.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    // Should return default config with warning (printed to stderr)
    assert_eq!(config.visual.indent_width, 2);
}

#[test]
fn test_expand_env_vars_dollar_styles() {
    // PATH is set on Linux and Windows
    let path = std::env::var("PATH").expect("PATH should be set");

    // Test $VAR format
    let result = expand_env_vars("$PATH/sinota");
    assert_eq!(result, format!("{}/sinota", path));

    // Test ${VAR} format
    let result = expand_env_vars("${PATH}/sinota");
    assert_eq!(result, format!("{}/sinota", path));
}

#[test]
fn test_expand_env_vars_undefined() {
    // Undefined variable should be left as-is
    let result = expand_env_vars("$UNDEFINED_VAR_THAT_DOES_NOT_EXIST/sinota");
    assert_eq!(result, "$UNDEFINED_VAR_THAT_DOES_NOT_EXIST/sinota");

    let result = expand_env_vars("${UNDEFINED_VAR_THAT_DOES_NOT_EXIST}/sinota");
    assert_eq!(result, "${UNDEFINED_VAR_THAT_DOES_NOT_EXIST}/sinota");

    let result = expand_env_vars("%UNDEFINED_VAR_THAT_DOES_NOT_EXIST%\\sinota");
    assert_eq!(result, "%UNDEFINED_VAR_THAT_DOES_NOT_EXIST%\\sinota");
}

#[test]
fn test_git_config_from_toml() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[git]
enabled = false
poll_interval_seconds = 120
auto_pull_on_load = false
commit_message = "Custom commit message"
auto_commit_push_on_autosave = true
network_timeout_seconds = 45

[git.colors]
clean = [0, 255, 0]
dirty = [255, 200, 0]
conflict = [200, 0, 0]
error = [100, 100, 100]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    assert!(!config.git.enabled);
    assert_eq!(config.git.poll_interval_seconds, 120);
    assert!(!config.git.auto_pull_on_load);
    assert_eq!(config.git.commit_message, "Custom commit message");
    assert!(config.git.auto_commit_push_on_autosave);
    assert_eq!(config.git.network_timeout_seconds, 45);
    assert_eq!(config.git.colors.clean, Some(Color::Rgb(0, 255, 0)));
    assert_eq!(config.git.colors.dirty, Some(Color::Rgb(255, 200, 0)));
    assert_eq!(config.git.colors.conflict, Some(Color::Rgb(200, 0, 0)));
    assert_eq!(config.git.colors.error, Some(Color::Rgb(100, 100, 100)));
}

#[test]
fn test_git_config_partial() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[git]
poll_interval_seconds = 30

[git.colors]
clean = [50, 255, 50]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    assert_eq!(config.git.poll_interval_seconds, 30);
    assert_eq!(config.git.colors.clean, Some(Color::Rgb(50, 255, 50)));
    assert!(config.git.enabled);
    assert!(config.git.auto_pull_on_load);
    assert_eq!(config.git.commit_message, "Update from Sinota");
    assert!(!config.git.auto_commit_push_on_autosave);
    assert_eq!(config.git.network_timeout_seconds, 30);
    assert_eq!(config.git.colors.dirty, Some(Color::Rgb(255, 165, 0)));
    assert_eq!(config.git.colors.conflict, Some(Color::Rgb(255, 0, 0)));
    assert_eq!(config.git.colors.error, Some(Color::Rgb(128, 128, 128)));
}

#[test]
fn test_separator_width_serialize() {
    // Test serialization in context of SeparatorConfig
    let config_full = SeparatorConfig {
        enabled: true,
        char: '-',
        color: None,
        width: SeparatorWidth::Full,
    };
    let config_text = SeparatorConfig {
        enabled: true,
        char: '-',
        color: None,
        width: SeparatorWidth::Text,
    };

    let full_toml = toml::to_string(&config_full).unwrap();
    let text_toml = toml::to_string(&config_text).unwrap();

    assert!(full_toml.contains("width = \"full\""));
    assert!(text_toml.contains("width = \"text\""));
}

#[test]
fn test_separator_width_deserialize() {
    // Test deserialization in context of SeparatorConfig
    let toml_full = r#"
enabled = true
char = "-"
width = "full"
"#;
    let toml_text = r#"
enabled = true
char = "-"
width = "text"
"#;

    let config_full: SeparatorConfig = toml::from_str(toml_full).unwrap();
    let config_text: SeparatorConfig = toml::from_str(toml_text).unwrap();

    assert_eq!(config_full.width, SeparatorWidth::Full);
    assert_eq!(config_text.width, SeparatorWidth::Text);

    // Test case-insensitive
    let toml_full_upper = r#"
enabled = true
char = "-"
width = "FULL"
"#;
    let toml_text_mixed = r#"
enabled = true
char = "-"
width = "Text"
"#;

    let config_full_upper: SeparatorConfig = toml::from_str(toml_full_upper).unwrap();
    let config_text_mixed: SeparatorConfig = toml::from_str(toml_text_mixed).unwrap();

    assert_eq!(config_full_upper.width, SeparatorWidth::Full);
    assert_eq!(config_text_mixed.width, SeparatorWidth::Text);
}

#[test]
fn test_heading_config_deserialize_full() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual.heading.h1]
above = 2
below = 1
bold = true
italic = true
color = [255, 100, 50]

[visual.heading.h1.separator_above]
enabled = true
char = "="
color = [200, 200, 200]
width = "full"

[visual.heading.h1.separator_below]
enabled = true
char = "-"
color = [100, 100, 255]
width = "text"
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    // Verify H1 config
    assert_eq!(config.visual.heading.h1.above, 2);
    assert_eq!(config.visual.heading.h1.below, 1);
    assert!(config.visual.heading.h1.bold);
    assert!(config.visual.heading.h1.italic);
    assert_eq!(
        config.visual.heading.h1.color,
        HeadingColor::Rgb(255, 100, 50)
    );

    // Verify separator_above
    assert!(config.visual.heading.h1.separator_above.enabled);
    assert_eq!(config.visual.heading.h1.separator_above.char, '=');
    assert_eq!(
        config.visual.heading.h1.separator_above.color,
        Some(HeadingColor::Rgb(200, 200, 200))
    );
    assert_eq!(
        config.visual.heading.h1.separator_above.width,
        SeparatorWidth::Full
    );

    // Verify separator_below
    assert!(config.visual.heading.h1.separator_below.enabled);
    assert_eq!(config.visual.heading.h1.separator_below.char, '-');
    assert_eq!(
        config.visual.heading.h1.separator_below.color,
        Some(HeadingColor::Rgb(100, 100, 255))
    );
    assert_eq!(
        config.visual.heading.h1.separator_below.width,
        SeparatorWidth::Text
    );

    // Verify H2-H4 use defaults (not specified in TOML)
    assert_eq!(config.visual.heading.h2.above, 1);
    assert_eq!(config.visual.heading.h3.above, 0);
    assert_eq!(config.visual.heading.h4.above, 0);
}

#[test]
fn test_heading_config_deserialize_partial() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual.heading.h1]
above = 3
color = [150, 200, 255]

[visual.heading.h2]
bold = false
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());

    // H1: Partial override (above and color specified, rest uses HeadingConfig::default())
    assert_eq!(config.visual.heading.h1.above, 3);
    assert_eq!(config.visual.heading.h1.below, 0); // HeadingConfig::default()
    assert!(config.visual.heading.h1.bold); // HeadingConfig::default()
    assert!(!config.visual.heading.h1.italic); // HeadingConfig::default()
    assert_eq!(
        config.visual.heading.h1.color,
        HeadingColor::Rgb(150, 200, 255)
    );
    // Separators use HeadingConfig::default() (disabled)
    assert!(!config.visual.heading.h1.separator_above.enabled);
    assert!(!config.visual.heading.h1.separator_below.enabled);

    // H2: Partial override (bold specified, rest uses HeadingConfig::default())
    assert_eq!(config.visual.heading.h2.above, 0); // HeadingConfig::default()
    assert_eq!(config.visual.heading.h2.below, 0); // HeadingConfig::default()
    assert!(!config.visual.heading.h2.bold); // Overridden
    assert!(!config.visual.heading.h2.italic); // HeadingConfig::default()
    assert_eq!(config.visual.heading.h2.color, HeadingColor::Default); // HeadingConfig::default()

    // H3, H4: Not specified, use HeadingLevelsConfig::default()
    assert_eq!(config.visual.heading.h3.above, 0);
    assert!(config.visual.heading.h3.bold);
    assert_eq!(config.visual.heading.h4.above, 0);
    assert!(config.visual.heading.h4.bold);
}

#[test]
fn test_heading_color_to_ratatui_default() {
    let color = HeadingColor::Default;
    assert_eq!(color.to_ratatui_color(), None);
}

#[test]
fn test_heading_color_to_ratatui_named() {
    let color = HeadingColor::Named(Color::Cyan);
    assert_eq!(color.to_ratatui_color(), Some(Color::Cyan));
}

#[test]
fn test_heading_color_to_ratatui_rgb() {
    let color = HeadingColor::Rgb(100, 150, 255);
    assert_eq!(color.to_ratatui_color(), Some(Color::Rgb(100, 150, 255)));
}

#[test]
fn test_horizontal_rule_config_deserialize() {
    use std::io::Write;
    use tempfile::NamedTempFile;

    let toml_content = r#"
[visual.horizontal_rule]
color = [210, 140, 70]
"#;

    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let config = AppConfig::load_from_path(temp_file.path());
    assert_eq!(
        config.visual.horizontal_rule.color,
        HorizontalRuleColor::Rgb(210, 140, 70)
    );
}

#[test]
fn test_config_facade_deserializes_schema_fields_after_split() {
    let raw = r#"
[editor]
auto_save_idle_seconds = 9

[visual.table]
enabled = false

[tasks]
enabled = true
page_title = "Inbox"
"#;

    let config: AppConfig = toml::from_str(raw).expect("config should deserialize");
    assert_eq!(config.editor.auto_save_idle_seconds, 9);
    assert!(!config.visual.table.enabled);
    assert_eq!(config.tasks.page_title, "Inbox");
}

#[test]
fn test_callout_text_inset_is_frame_or_bar_width() {
    let mut callouts = AppConfig::default().visual.callouts;
    assert_eq!(callouts.text_inset("WARNING: Text", 2), 2);
    callouts.warning.border_style = BorderStyle::Rounded;
    assert_eq!(callouts.text_inset("WARNING: Text", 2), CALLOUT_FRAME_INSET);
    assert_eq!(callouts.text_inset("NOTE: Text", 3), 3);
    assert_eq!(callouts.text_inset("Warning: Text", 2), 0);
    assert_eq!(callouts.text_inset("plain", 2), 0);
}

#[test]
fn test_callout_bar_width_follows_the_bullet_gap() {
    assert_eq!(callout_bar_width("• "), 2);
    assert_eq!(callout_bar_width("-   "), 4);
    assert_eq!(callout_bar_width("*"), 1);
}

#[test]
fn test_callout_defaults() {
    let callouts = AppConfig::default().visual.callouts;
    let expected = [
        (&callouts.note, "📝", Color::Rgb(100, 150, 255)),
        (&callouts.tip, "💡", Color::Rgb(100, 200, 100)),
        (&callouts.important, "❗", Color::Rgb(170, 120, 255)),
        (&callouts.warning, "⚡", Color::Rgb(230, 180, 60)),
        (&callouts.caution, "⛔", Color::Rgb(240, 90, 90)),
    ];
    for (config, symbol, color) in expected {
        assert_eq!(config.label, None);
        assert_eq!(config.symbol, symbol);
        // All default symbols are double width, so labels align.
        assert_eq!(
            unicode_width::UnicodeWidthStr::width(config.symbol.as_str()),
            2,
            "{symbol}"
        );
        assert_eq!(config.color, color);
        assert_eq!(config.text_color, None);
        assert_eq!(config.border_style, BorderStyle::None);
    }
}

#[test]
fn test_callout_partial_section_keeps_kind_defaults() {
    let toml_content = r#"
[visual.callouts.warning]
label = "Achtung"
border_style = "Rounded"
text_color = [1, 2, 3]
"#;
    let config: AppConfig = toml::from_str(toml_content).expect("callout config should parse");
    let defaults = CalloutsConfig::default();

    let warning = &config.visual.callouts.warning;
    assert_eq!(warning.label.as_deref(), Some("Achtung"));
    assert_eq!(warning.border_style, BorderStyle::Rounded);
    assert_eq!(warning.text_color, Some(Color::Rgb(1, 2, 3)));
    assert_eq!(warning.symbol, defaults.warning.symbol);
    assert_eq!(warning.color, defaults.warning.color);
    assert_eq!(config.visual.callouts.tip, defaults.tip);
    assert_eq!(config.visual.callouts.caution, defaults.caution);
}

#[test]
fn test_callout_text_color_default_and_empty_symbol() {
    let toml_content = r#"
[visual.callouts.note]
symbol = ""
text_color = "Default"
color = [9, 8, 7]
"#;
    let config: AppConfig = toml::from_str(toml_content).expect("callout config should parse");
    let note = &config.visual.callouts.note;
    assert_eq!(note.symbol, "");
    assert_eq!(note.text_color, None);
    assert_eq!(note.color, Color::Rgb(9, 8, 7));
}

#[test]
fn test_callout_config_toml_round_trip() {
    let mut callouts = CalloutsConfig::default();
    callouts.tip.label = Some("Idee".to_string());
    callouts.tip.text_color = Some(Color::Rgb(4, 5, 6));
    callouts.caution.border_style = BorderStyle::Double;

    let text = toml::to_string(&callouts).expect("callouts should serialise");
    let parsed: CalloutsConfig = toml::from_str(&text).expect("serialised callouts should parse");

    assert_eq!(parsed, callouts);
}

#[test]
fn test_theme_overrides_callout_colours_only() {
    let toml_content = r#"
[visual.callouts.warning]
color = [1, 2, 3]
text_color = "Cyan"

[visual.callouts.tip]
color = "Default"
"#;
    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::Loaded);

    let mut visual = VisualConfig::default();
    theme.apply_to(&mut visual);

    assert_eq!(visual.callouts.warning.color, Color::Rgb(1, 2, 3));
    assert_eq!(visual.callouts.warning.text_color, Some(Color::Cyan));
    assert_eq!(visual.callouts.warning.symbol, "⚡");
    assert_eq!(visual.callouts.tip.color, Color::Reset);
    assert_eq!(visual.callouts.note, CalloutsConfig::default().note);
}

#[test]
fn test_theme_callout_text_color_default_means_none() {
    let toml_content = "[visual.callouts.warning]\ntext_color = \"Default\"\n";
    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ThemeLoadStatus::Loaded);

    let mut visual = VisualConfig::default();
    visual.callouts.warning.text_color = Some(Color::Red);
    theme.apply_to(&mut visual);

    assert_eq!(visual.callouts.warning.text_color, None);
}

#[test]
fn test_callout_config_accepts_named_colours() {
    let toml_content = r#"
[visual.callouts.tip]
color = "Cyan"
text_color = "LightGreen"

[visual.callouts.caution]
color = "Default"
"#;
    let config: AppConfig = toml::from_str(toml_content).expect("callout config should parse");
    let callouts = &config.visual.callouts;
    assert_eq!(callouts.tip.color, Color::Cyan);
    assert_eq!(callouts.tip.text_color, Some(Color::LightGreen));
    assert_eq!(callouts.caution.color, Color::Reset);
    assert_eq!(callouts.caution.text_color, None);

    let text = toml::to_string(callouts).expect("callouts should serialise");
    let parsed: CalloutsConfig = toml::from_str(&text).expect("serialised callouts should parse");
    assert_eq!(&parsed, callouts);
}

#[test]
fn state_directory_is_absolute_or_unknown() {
    type Case = (
        &'static [(&'static str, &'static str)],
        Option<&'static str>,
    );
    #[cfg(not(target_os = "windows"))]
    let cases: [Case; 5] = [
        (
            &[("XDG_STATE_HOME", "/state"), ("HOME", "/home/me")],
            Some("/state/sinota"),
        ),
        (
            &[("XDG_STATE_HOME", "state"), ("HOME", "/home/me")],
            Some("/home/me/.local/state/sinota"),
        ),
        (
            &[("HOME", "/home/me")],
            Some("/home/me/.local/state/sinota"),
        ),
        (&[("HOME", "")], None),
        (&[], None),
    ];
    #[cfg(target_os = "windows")]
    let cases: [Case; 3] = [
        (
            &[("LOCALAPPDATA", r"C:\Users\me\AppData\Local")],
            Some(r"C:\Users\me\AppData\Local\sinota"),
        ),
        (&[("LOCALAPPDATA", "Local")], None),
        (&[], None),
    ];
    for (variables, expected) in cases {
        let found = io::state_dir_from(|name| {
            let (_, value) = variables.iter().find(|(known, _)| *known == name)?;
            Some(value.into())
        });
        assert_eq!(found, expected.map(PathBuf::from), "{variables:?}");
    }
}

#[test]
fn test_theme_rejects_non_colour_callout_fields() {
    for field in [
        "label = \"x\"",
        "symbol = \"x\"",
        "border_style = \"Single\"",
    ] {
        let toml_content = format!("[visual.callouts.warning]\n{field}\n");
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(toml_content.as_bytes()).unwrap();
        temp_file.flush().unwrap();

        let (_theme, report) = ThemeConfig::load_from_path_with_report(temp_file.path());
        assert_eq!(report.status, ThemeLoadStatus::ParseError, "{field}");
    }
}
