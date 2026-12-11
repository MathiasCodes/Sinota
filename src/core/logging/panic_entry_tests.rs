// Tests for the PANIC log entry (spec 41 Requirement 5, spec 90 section 2.1.2)

use super::super::LogTarget;
use super::super::test_support::read_log;
use super::*;
use std::any::Any;
use std::panic::Location;
use tempfile::TempDir;

const BACKTRACE: &str =
    "   0: sinota::main\n             at ./src/main.rs:10:5\n\n   1: std::rt::lang_start\n";

fn payload<T: Any + Send>(value: T) -> Box<dyn Any + Send> {
    Box::new(value)
}

#[test]
fn format_panic_entry_writes_message_location_and_indented_backtrace() {
    let location = Location::caller();
    let entry = format_panic_entry(&*payload("index out of bounds"), Some(location), BACKTRACE);

    let lines: Vec<&str> = entry.lines().collect();
    let expected_location = escape_log_value(&format!(
        "{}:{}:{}",
        location.file(),
        location.line(),
        location.column()
    ));
    assert_eq!(
        lines[0],
        format!("PANIC message=\"index out of bounds\" location={expected_location}")
    );
    assert_eq!(
        &lines[1..],
        &[
            "     0: sinota::main",
            "               at ./src/main.rs:10:5",
            "     1: std::rt::lang_start",
        ]
    );
    assert!(!entry.ends_with('\n'));
}

#[test]
fn format_panic_entry_escapes_message() {
    let entry = format_panic_entry(&*payload("bad \"value\"\nnext"), None, "");

    assert_eq!(entry, "PANIC message=\"bad \\\"value\\\"\\nnext\"");
}

#[test]
fn format_panic_entry_omits_location_when_unknown() {
    let entry = format_panic_entry(&*payload("boom"), None, "");

    assert_eq!(entry, "PANIC message=boom");
}

#[test]
fn format_panic_entry_indents_every_backtrace_line() {
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    let entry = format_panic_entry(&*payload("boom"), Some(Location::caller()), &backtrace);

    let mut lines = entry.lines();
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("PANIC message=boom location=")
    );
    for line in lines {
        assert!(line.starts_with(char::is_whitespace), "line: {line:?}");
    }
}

#[test]
fn panic_entry_for_str_payload_produces_panic_line() {
    let entry = format_panic_entry(&*payload("str payload"), None, "");

    assert_eq!(entry, "PANIC message=\"str payload\"");
}

#[test]
fn panic_entry_for_string_payload_produces_panic_line() {
    let entry = format_panic_entry(&*payload(String::from("string payload")), None, "");

    assert_eq!(entry, "PANIC message=\"string payload\"");
}

#[test]
fn panic_entry_for_other_payload_produces_panic_line() {
    let entry = format_panic_entry(&*payload(42_u32), None, "");

    assert_eq!(entry, "PANIC message=\"unknown panic payload\"");
}

#[test]
fn panic_entry_is_appended_as_one_entry_with_continuation_lines() {
    // A separate target keeps the multi-line entry out of the shared test log,
    // whose other tests expect one timestamped line per entry.
    let temp_dir = TempDir::new().unwrap();
    let log_path = temp_dir.path().join("sinota.log");
    let target = LogTarget::new();
    target.set_path(log_path.clone());
    let entry = format_panic_entry(
        &*payload("PANIC_ENTRY_APPEND_TEST"),
        Some(Location::caller()),
        BACKTRACE,
    );

    target.append(&entry);

    let content = read_log(&log_path);
    let mut lines = content.lines();
    let first = lines.next().expect("PANIC line written");
    assert!(first.contains("Z PANIC message=PANIC_ENTRY_APPEND_TEST location="));
    assert_eq!(lines.next(), Some("     0: sinota::main"));
    assert_eq!(lines.next(), Some("               at ./src/main.rs:10:5"));
    assert_eq!(lines.next(), Some("     1: std::rt::lang_start"));
    assert_eq!(lines.next(), None);
}
