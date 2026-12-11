use super::super::*;
use chrono::{DateTime, Utc};

fn now(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value).unwrap().to_utc()
}

#[test]
fn parses_preserves_raw_lines_and_skips_fenced_examples() {
    let parsed = TimeTracking::parse(
        "DOING task\n  TiMe:: 2026-11-11T09:30:00+01:00 / 2026-11-11T10:15:00+01:00  \n```\ntime:: malformed\n```\ntime::2026-11-11T10:45:00+01:00",
    );
    assert_eq!(parsed.intervals.len(), 1);
    assert_eq!(parsed.intervals[0].line, 1);
    assert_eq!(
        parsed.intervals[0].raw,
        "  TiMe:: 2026-11-11T09:30:00+01:00 / 2026-11-11T10:15:00+01:00  "
    );
    assert_eq!(parsed.error, Some(TimeTrackingError::Malformed));
}

#[test]
fn strict_dates_reject_bad_calendar_and_offsetless_values() {
    for value in [
        "2026-02-30T09:00:00+01:00",
        "2026-11-11T09:00:00",
        "2026-11-11T09:00:00.1+01:00",
    ] {
        let parsed = TimeTracking::parse(&format!("TODO task\ntime:: {value}"));
        assert_eq!(
            parsed.error,
            Some(TimeTrackingError::InvalidTimestamp),
            "{value}"
        );
    }
}

#[test]
fn sums_seconds_once_across_dst_offsets_and_rounds_up_to_one_minute() {
    let parsed = TimeTracking::parse(
        "DONE task\ntime:: 2026-10-25T02:50:00+02:00 / 2026-10-25T02:00:10+01:00\ntime:: 2026-11-11T09:00:00+01:00 / 2026-11-11T09:00:10+01:00",
    );
    let TimeTrackingState::Valid {
        elapsed_seconds, ..
    } = parsed.evaluate(now("2026-11-11T12:00:00Z"))
    else {
        panic!("expected valid durations")
    };
    assert_eq!(elapsed_seconds, 620);
    assert_eq!(
        parsed
            .evaluate(now("2026-11-11T12:00:00Z"))
            .rounded_duration(),
        Some(RoundedDuration {
            hours: 0,
            minutes: 11
        })
    );
    let ten_seconds = TimeTracking::parse(
        "DONE task\ntime:: 2026-11-11T09:00:00+01:00 / 2026-11-11T09:00:10+01:00\ntime:: 2026-11-11T09:01:00+01:00 / 2026-11-11T09:01:10+01:00",
    );
    assert_eq!(
        ten_seconds
            .evaluate(now("2026-11-11T12:00:00Z"))
            .rounded_duration(),
        Some(RoundedDuration {
            hours: 0,
            minutes: 1
        })
    );
}

#[test]
fn closed_intervals_are_validated_by_instant_not_source_order() {
    let now = now("2026-11-11T12:00:00Z");
    let reversed = TimeTracking::parse(
        "DONE x\ntime:: 2026-11-11T10:00:00+00:00 / 2026-11-11T11:00:00+00:00\ntime:: 2026-11-11T08:00:00+00:00 / 2026-11-11T09:00:00+00:00",
    );
    assert_eq!(reversed.intervals[0].line, 1);
    assert_eq!(reversed.intervals[1].line, 2);
    assert!(matches!(
        reversed.evaluate(now),
        TimeTrackingState::Valid {
            elapsed_seconds: 7200,
            ..
        }
    ));

    let non_adjacent_overlap = TimeTracking::parse(
        "DONE x\ntime:: 2026-11-11T10:00:00+00:00 / 2026-11-11T11:00:00+00:00\ntime:: 2026-11-11T08:00:00+00:00 / 2026-11-11T10:30:00+00:00\ntime:: 2026-11-11T07:00:00+00:00 / 2026-11-11T07:30:00+00:00",
    );
    assert_eq!(
        non_adjacent_overlap.evaluate(now),
        TimeTrackingState::Invalid(TimeTrackingError::Overlap)
    );
}

#[test]
fn prose_time_colon_is_ignored_but_whitespace_in_property_key_is_invalid() {
    let prose = TimeTracking::parse("ordinary note\ntime: 12:00");
    assert_eq!(prose.error, None);
    assert_eq!(
        prose.evaluate(now("2026-11-11T12:00:00Z")),
        TimeTrackingState::Absent
    );

    let suspect = TimeTracking::parse("TODO x\ntime :: 2026-11-11T09:00:00+00:00");
    assert_eq!(suspect.error, Some(TimeTrackingError::Malformed));
    assert_eq!(suspect.intervals.len(), 0);
}

#[test]
fn rejects_overlap_future_open_multiple_open_and_inconsistent_status() {
    let now = now("2026-11-11T12:00:00Z");
    for (source, expected) in [
        (
            "DONE x\ntime:: 2026-11-11T09:00:00+00:00 / 2026-11-11T10:00:00+00:00\ntime:: 2026-11-11T09:30:00+00:00 / 2026-11-11T11:00:00+00:00",
            TimeTrackingError::Overlap,
        ),
        (
            "DOING x\ntime:: 2026-11-11T13:00:00+00:00",
            TimeTrackingError::FutureOpenStart,
        ),
        (
            "DOING x\ntime:: 2026-11-11T09:00:00+00:00\ntime:: 2026-11-11T10:00:00+00:00",
            TimeTrackingError::MultipleOpenIntervals,
        ),
        (
            "TODO x\ntime:: 2026-11-11T09:00:00+00:00",
            TimeTrackingError::InconsistentStatus,
        ),
    ] {
        assert_eq!(
            TimeTracking::parse(source).evaluate(now),
            TimeTrackingState::Invalid(expected)
        );
    }
}

#[test]
fn ordinary_open_notes_are_valid_and_have_no_elapsed_duration() {
    let parsed = TimeTracking::parse(
        "ordinary note\ntime:: 2026-11-11T09:00:00+00:00\ntime:: 2026-11-11T10:00:00+00:00",
    );
    assert_eq!(
        parsed.evaluate(now("2026-11-11T12:00:00Z")),
        TimeTrackingState::Valid {
            elapsed_seconds: 0,
            completed_intervals: 0,
            open: false,
            paused: false,
            done: false
        }
    );
    assert_eq!(
        parsed
            .evaluate(now("2026-11-11T12:00:00Z"))
            .rounded_duration(),
        None
    );

    let zero_length = TimeTracking::parse(
        "DONE task\ntime:: 2026-11-11T09:00:00+00:00 / 2026-11-11T09:00:00+00:00",
    );
    assert_eq!(
        zero_length
            .evaluate(now("2026-11-11T12:00:00Z"))
            .rounded_duration(),
        Some(RoundedDuration {
            hours: 0,
            minutes: 0
        })
    );
}

#[test]
fn first_line_opening_fence_suppresses_time_examples_directly_and_from_file() {
    let markdown = "- ```text\n  time:: malformed\n  ```\n";
    let direct = TimeTracking::parse("```text\ntime:: malformed\n```");
    assert_eq!(direct.error, None);
    assert_eq!(direct.intervals.len(), 0);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fenced.md");
    std::fs::write(&path, markdown).unwrap();
    let loaded = crate::core::persistence::PageFile::load_from_file(&path).unwrap();
    let text = &loaded.blocks.values().next().unwrap().text;
    assert!(text.starts_with("```text"), "loaded block: {text:?}");
    assert!(
        text.contains("\ntime:: malformed\n"),
        "loaded block: {text:?}"
    );
    assert!(text.ends_with("\n```"), "loaded block: {text:?}");
    let parsed = TimeTracking::parse(text);
    assert_eq!(parsed.error, None);
    assert_eq!(parsed.intervals.len(), 0);
}

#[test]
fn file_backed_markdown_round_trip_preserves_repeated_mixed_case_fenced_lines_and_order() {
    let source = "- DOING Example\n  NoTe:: retain\n  TiMe:: 2026-11-11T09:00:00+01:00 / 2026-11-11T09:00:10+01:00\n  ```text\n  time:: invalid example\n  ```\n  time:: 2026-11-11T10:00:00+01:00 / 2026-11-11T10:00:10+01:00\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("times.md");
    std::fs::write(&path, source).unwrap();
    let loaded = crate::core::persistence::PageFile::load_from_file(&path).unwrap();
    let text = &loaded.blocks.values().next().unwrap().text;
    let parsed = TimeTracking::parse(text);
    assert_eq!(parsed.intervals.len(), 2);
    assert!(parsed.error.is_none());
    loaded.save_to_file(&path).unwrap();
    let reloaded = crate::core::persistence::PageFile::load_from_file(&path).unwrap();
    let text = &reloaded.blocks.values().next().unwrap().text;
    assert_eq!(TimeTracking::parse(text).intervals.len(), 2);
    let saved = std::fs::read_to_string(path).unwrap();
    let first = saved.find("TiMe::").unwrap();
    let fence = saved.find("time:: invalid example").unwrap();
    let second = saved.find("time:: 2026-11-11T10:00:00").unwrap();
    assert!(first < fence && fence < second);
    assert!(saved.contains("NoTe:: retain"));
}
