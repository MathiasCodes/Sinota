use super::*;
use ratatui::style::Color;
use std::io::Write;
use tempfile::NamedTempFile;

fn load_config(toml_content: &str) -> (AppConfig, Vec<String>) {
    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();

    let (mut config, report) = AppConfig::load_from_path_with_report(temp_file.path());
    assert_eq!(report.status, ConfigLoadStatus::Loaded);
    let ignored_keys = config.resolve_link_schemes();
    (config, ignored_keys)
}

fn load_theme(toml_content: &str) -> (ThemeConfig, ThemeLoadReport) {
    let mut temp_file = NamedTempFile::new().unwrap();
    temp_file.write_all(toml_content.as_bytes()).unwrap();
    temp_file.flush().unwrap();
    ThemeConfig::load_from_path_with_report(temp_file.path())
}

#[test]
fn link_schemes_default_to_built_in_entries() {
    let (config, ignored_keys) = load_config("");
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert_eq!(
        table.symbols().collect::<Vec<_>>(),
        vec![
            ("http", "🌐"),
            ("https", "🌐"),
            ("mailto", "✉"),
            ("tel", "☎")
        ]
    );
    assert_eq!(
        table.scheme_rule_schemes().collect::<Vec<_>>(),
        vec!["mailto", "tel"]
    );
    assert!(table.is_recognised_by_scheme_rule("MailTo"));
    assert!(!table.is_recognised_by_scheme_rule("http"));
    assert!(!table.is_recognised_by_scheme_rule("onenote"));
    assert_eq!(table.symbol("ftp"), "");
    assert_eq!(table, &LinkSchemeTable::default());
}

#[test]
fn link_schemes_override_built_in_symbol() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
MAILTO = "@"
"#,
    );
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert_eq!(table.symbol("mailto"), "@");
    assert!(table.is_recognised_by_scheme_rule("mailto"));
    assert_eq!(table.symbol("http"), "🌐");
}

#[test]
fn link_schemes_empty_string_removes_only_symbol() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
tel = ""
https = ""
"#,
    );
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert_eq!(table.symbol("tel"), "");
    assert!(table.is_recognised_by_scheme_rule("tel"));
    assert_eq!(table.symbol("https"), "");
    assert_eq!(table.symbol("http"), "🌐");
}

#[test]
fn link_schemes_configured_http_keys_change_only_symbol() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
HTTP = "🔗"
https = ""
"#,
    );
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert_eq!(table.symbol("http"), "🔗");
    assert_eq!(table.symbol("https"), "");
    assert!(!table.is_recognised_by_scheme_rule("http"));
    assert!(!table.is_recognised_by_scheme_rule("https"));
    assert_eq!(
        table.scheme_rule_schemes().collect::<Vec<_>>(),
        vec!["mailto", "tel"]
    );
}

#[test]
fn link_schemes_configured_ftp_is_recognised_by_scheme_rule() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
ftp = "📁"
"#,
    );
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert!(table.is_recognised_by_scheme_rule("ftp"));
    assert_eq!(table.symbol("ftp"), "📁");
}

#[test]
fn link_schemes_add_configured_scheme() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
OneNote = "📓"
msteams = ""
"#,
    );
    let table = &config.visual.link_schemes;

    assert!(ignored_keys.is_empty());
    assert_eq!(table.symbol("onenote"), "📓");
    assert_eq!(table.symbol("ONENOTE"), "📓");
    assert!(table.is_recognised_by_scheme_rule("onenote"));
    assert!(table.is_recognised_by_scheme_rule("msteams"));
    assert_eq!(table.symbol("msteams"), "");
    assert!(table.symbols().all(|(scheme, _)| scheme != "OneNote"));
}

#[test]
fn link_schemes_ignore_invalid_keys_and_keep_other_entries() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
"1note" = "x"
"one note" = "x"
"" = "x"
"ü" = "x"
"web+app.v-1" = "🧩"
"#,
    );
    let table = &config.visual.link_schemes;

    assert_eq!(ignored_keys, vec!["", "1note", "one note", "ü"]);
    assert!(!table.is_recognised_by_scheme_rule("1note"));
    assert!(table.is_recognised_by_scheme_rule("web+app.v-1"));
    assert_eq!(table.symbol("web+app.v-1"), "🧩");
}

#[test]
fn link_schemes_ignore_all_keys_colliding_after_lower_casing() {
    let (config, ignored_keys) = load_config(
        r#"
[links.schemes]
OneNote = "📓"
onenote = "📒"
Mailto = "@"
mailto = "M"
tel = "T"
"#,
    );
    let table = &config.visual.link_schemes;

    assert_eq!(ignored_keys, vec!["Mailto", "OneNote", "mailto", "onenote"]);
    assert!(!table.is_recognised_by_scheme_rule("onenote"));
    assert_eq!(table.symbol("onenote"), "");
    assert_eq!(table.symbol("mailto"), "✉");
    assert!(table.is_recognised_by_scheme_rule("mailto"));
    assert_eq!(table.symbol("tel"), "T");
}

#[test]
fn theme_file_cannot_set_link_schemes() {
    let (theme, report) = load_theme(
        r#"
[links.schemes]
onenote = "📓"
"#,
    );
    assert_eq!(report.status, ThemeLoadStatus::ParseError);

    let mut visual = VisualConfig::default();
    theme.apply_to(&mut visual);
    assert_eq!(visual.link_schemes, LinkSchemeTable::default());
}

#[test]
fn external_link_style_loads_and_theme_overrides_colour_only() {
    let (mut config, _) = load_config(
        r#"
[visual.links.external]
color = [1, 2, 3]
bold = true
italic = true
underlined = false
"#,
    );
    let external = &config.visual.links.external;
    assert_eq!(external.color, Color::Rgb(1, 2, 3));
    assert!(external.bold);
    assert!(external.italic);
    assert!(!external.underlined);

    let (theme, report) = load_theme(
        r#"
[visual.links.external]
color = [4, 5, 6]
"#,
    );
    assert_eq!(report.status, ThemeLoadStatus::Loaded);
    theme.apply_to(&mut config.visual);

    let external = &config.visual.links.external;
    assert_eq!(external.color, Color::Rgb(4, 5, 6));
    assert!(external.bold);
    assert!(external.italic);
    assert!(!external.underlined);
}

#[test]
fn theme_file_rejects_removed_http_link_style() {
    let (_theme, report) = load_theme(
        r#"
[visual.links.http]
color = [4, 5, 6]
"#,
    );
    assert_eq!(report.status, ThemeLoadStatus::ParseError);
}
