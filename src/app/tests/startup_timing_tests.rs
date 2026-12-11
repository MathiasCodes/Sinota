//! Tests for the startup timing record (spec/90-application-lifecycle.md §2.1.5)

use std::time::{Duration, Instant};

use crate::app::startup_progress::Stage;
use crate::app::startup_timing::{StartupTimings, append_trimmed, timing_file_path};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn line_lists_stage_durations_total_and_pages() {
    let start = Instant::now();
    let mut timings = StartupTimings::new(start);
    timings.mark_at(Stage::Workspace, start + ms(5));
    timings.mark_at(Stage::Git, start + ms(15));
    timings.mark_at(Stage::Document, start + ms(45));
    timings.mark_at(Stage::Editor, start + ms(145));
    timings.mark_at(Stage::Tui, start + ms(165));
    timings.set_pages(42);

    let line = timings.format_line("2026-11-25T10:00:00Z", "0.9.1", start + ms(200));

    assert_eq!(
        line,
        "2026-11-25T10:00:00Z version=0.9.1 workspace_ms=10 git_ms=30 document_ms=100 \
         editor_ms=20 tui_ms=35 total_ms=200 pages=42"
    );
}

#[test]
fn missing_git_stage_is_dash_and_previous_stage_ends_at_next_occurring_stage() {
    let start = Instant::now();
    let mut timings = StartupTimings::new(start);
    timings.mark_at(Stage::Workspace, start);
    timings.mark_at(Stage::Document, start + ms(12));
    timings.mark_at(Stage::Editor, start + ms(20));
    timings.mark_at(Stage::Tui, start + ms(21));

    let line = timings.format_line("T", "1.0.0", start + ms(30));

    assert_eq!(
        line,
        "T version=1.0.0 workspace_ms=12 git_ms=- document_ms=8 editor_ms=1 tui_ms=9 \
         total_ms=30 pages=0"
    );
}

#[test]
fn append_keeps_only_the_last_200_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = timing_file_path(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let existing: String = (0..200).map(|i| format!("old {i}\n")).collect();
    std::fs::write(&path, existing).unwrap();

    append_trimmed(&path, "new", 200).unwrap();

    let content = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 200);
    assert_eq!(lines[0], "old 1");
    assert_eq!(lines[199], "new");
    assert!(content.ends_with("new\n"));
}

#[test]
fn append_creates_missing_file_and_preserves_existing_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = timing_file_path(dir.path());

    append_trimmed(&path, "first", 200).unwrap();
    append_trimmed(&path, "second", 200).unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "first\nsecond\n");
}

#[test]
fn failing_write_returns_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let path = timing_file_path(dir.path());
    std::fs::create_dir_all(&path).unwrap();

    assert!(append_trimmed(&path, "line", 200).is_err());

    let timings = StartupTimings::new(Instant::now());
    timings.write_after_first_frame(dir.path(), Instant::now());
    assert!(path.is_dir());
}
