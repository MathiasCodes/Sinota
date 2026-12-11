// Tests for logfmt value escaping in sinota.log (spec 90 section 2.1.2)

use super::test_support::{init_test_logging, read_log};
use super::*;

#[test]
fn escape_log_value_keeps_plain_value_bare() {
    assert_eq!(escape_log_value("MoveDown"), "MoveDown");
    assert_eq!(escape_log_value("42"), "42");
}

#[test]
fn escape_log_value_quotes_empty_value() {
    assert_eq!(escape_log_value(""), "\"\"");
}

#[test]
fn escape_log_value_quotes_value_with_space() {
    assert_eq!(escape_log_value("Failed to fetch"), "\"Failed to fetch\"");
}

#[test]
fn escape_log_value_quotes_value_with_equals_sign() {
    assert_eq!(escape_log_value("a=b"), "\"a=b\"");
}

#[test]
fn escape_log_value_escapes_double_quote() {
    assert_eq!(escape_log_value("say \"hi\""), "\"say \\\"hi\\\"\"");
    assert_eq!(escape_log_value("\""), "\"\\\"\"");
}

#[test]
fn escape_log_value_escapes_backslash() {
    assert_eq!(escape_log_value("C:\\tmp"), "\"C:\\\\tmp\"");
}

#[test]
fn escape_log_value_escapes_newline() {
    assert_eq!(escape_log_value("a\nb"), "\"a\\nb\"");
}

#[test]
fn escape_log_value_escapes_carriage_return() {
    assert_eq!(escape_log_value("a\rb"), "\"a\\rb\"");
}

#[test]
fn escape_log_value_escapes_tab() {
    assert_eq!(escape_log_value("a\tb"), "\"a\\tb\"");
}

#[test]
fn escape_log_value_escapes_other_control_characters_as_hex() {
    assert_eq!(escape_log_value("a\u{1b}b"), "\"a\\u{1b}b\"");
    assert_eq!(escape_log_value("\u{0}"), "\"\\u{00}\"");
    assert_eq!(escape_log_value("\u{7f}"), "\"\\u{7f}\"");
}

#[test]
fn escape_log_value_leaves_non_ascii_text_unescaped() {
    assert_eq!(escape_log_value("Größenänderung"), "Größenänderung");
    assert_eq!(escape_log_value("Übersicht öffnen"), "\"Übersicht öffnen\"");
}

#[test]
fn log_event_writes_value_with_space_and_newline_as_one_quoted_line() {
    let log_path = init_test_logging();

    log_event!(
        LogLevel::Info,
        "TEST_EVENT_ESCAPED",
        "root" => "kb",
        "message" => "fatal: remote error\nconnection reset"
    );

    let content = read_log(&log_path);
    let lines: Vec<&str> = content
        .lines()
        .filter(|line| line.contains("TEST_EVENT_ESCAPED"))
        .collect();
    assert_eq!(lines.len(), 1, "{content}");
    assert!(
        lines[0].ends_with(
            " TEST_EVENT_ESCAPED root=kb message=\"fatal: remote error\\nconnection reset\""
        ),
        "{content}"
    );
    assert!(!content.contains("\nconnection reset"), "{content}");
}
