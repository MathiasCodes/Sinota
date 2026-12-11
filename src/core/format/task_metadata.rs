use chrono::NaiveDate;

use super::{TaskStatus, detect_task_status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPriority {
    High,
    Normal,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueDateSyntax {
    Plain,
    Linked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskMetadataError {
    Duplicate,
    Malformed,
    Empty,
    InvalidDate,
    InvalidPriority,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTaskMetadata {
    pub status: TaskStatus,
    pub due_date: Option<NaiveDate>,
    pub due_syntax: Option<DueDateSyntax>,
    pub due_error: Option<TaskMetadataError>,
    pub priority: Option<TaskPriority>,
    pub priority_error: Option<TaskMetadataError>,
    /// Zero-based logical line index (as counted by `str::lines`) of the
    /// `due::` line that supplies the effective due date. `None` when the
    /// property is absent, invalid, malformed, duplicate or only fenced.
    pub due_line: Option<usize>,
    /// Zero-based logical line index of the `priority::` line that supplies
    /// the effective priority, including an explicit `priority:: normal`.
    /// `None` when the property is absent, invalid, malformed, duplicate or
    /// only fenced.
    pub priority_line: Option<usize>,
}

impl ParsedTaskMetadata {
    /// Logical line indices of the effective, valid and unambiguous task
    /// property lines, in ascending order.
    pub fn effective_property_lines(&self) -> impl Iterator<Item = usize> {
        let (first, second) = match (self.due_line, self.priority_line) {
            (Some(due), Some(priority)) if priority < due => (Some(priority), Some(due)),
            (due, priority) => (due, priority),
        };
        first.into_iter().chain(second)
    }
}

/// Interpret task-only due and priority continuation lines without modifying source text.
pub fn parse_task_metadata(text: &str) -> Option<ParsedTaskMetadata> {
    let status = detect_task_status(text)?.status;
    let mut due_lines: Vec<(usize, TaskPropertyValue<'_>)> = Vec::new();
    let mut priority_lines: Vec<(usize, TaskPropertyValue<'_>)> = Vec::new();
    let mut fenced = false;

    for (line_index, line) in text.lines().enumerate().skip(1) {
        let trimmed = line.trim();
        if fenced {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(true, trimmed);
            continue;
        }
        if trimmed.starts_with("```") {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(false, trimmed);
            continue;
        }
        if let Some(value) = task_property_value(trimmed, "due") {
            due_lines.push((line_index, value));
        } else if let Some(value) = task_property_value(trimmed, "priority") {
            priority_lines.push((line_index, value));
        }
    }

    let due_values: Vec<_> = due_lines.iter().map(|(_, value)| *value).collect();
    let priority_values: Vec<_> = priority_lines.iter().map(|(_, value)| *value).collect();
    let (due_date, due_syntax, due_error) = parse_due(&due_values);
    let (priority, priority_error) = parse_priority(&priority_values);
    // A single line that yields a value is the effective line of its field.
    let due_line = due_date.and(due_lines.first().map(|(index, _)| *index));
    let priority_line = priority.and(priority_lines.first().map(|(index, _)| *index));
    Some(ParsedTaskMetadata {
        status,
        due_date,
        due_syntax,
        due_error,
        priority,
        priority_error,
        due_line,
        priority_line,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskPropertyValue<'a> {
    Value(&'a str),
    MalformedSeparator,
}

fn task_property_value<'a>(line: &'a str, key: &str) -> Option<TaskPropertyValue<'a>> {
    let (actual_key, tail) = line.split_once("::")?;
    if !actual_key.eq_ignore_ascii_case(key) {
        return None;
    }
    if !tail.is_empty() && !tail.starts_with(' ') {
        return Some(TaskPropertyValue::MalformedSeparator);
    }
    Some(TaskPropertyValue::Value(tail.trim()))
}

fn parse_due(
    lines: &[TaskPropertyValue<'_>],
) -> (
    Option<NaiveDate>,
    Option<DueDateSyntax>,
    Option<TaskMetadataError>,
) {
    if lines.is_empty() {
        return (None, None, None);
    }
    if lines.len() > 1 {
        return (None, None, Some(TaskMetadataError::Duplicate));
    }
    let TaskPropertyValue::Value(value) = lines[0] else {
        return (None, None, Some(TaskMetadataError::Malformed));
    };
    if value.is_empty() {
        return (None, None, Some(TaskMetadataError::Empty));
    }
    let (raw_date, syntax) = if value.starts_with("[[") && value.ends_with("]]") {
        (&value[2..value.len() - 2], DueDateSyntax::Linked)
    } else {
        (value, DueDateSyntax::Plain)
    };
    match NaiveDate::parse_from_str(raw_date, "%Y-%m-%d") {
        Ok(date) if date.format("%Y-%m-%d").to_string() == raw_date => {
            (Some(date), Some(syntax), None)
        }
        _ => (None, None, Some(TaskMetadataError::InvalidDate)),
    }
}

fn parse_priority(
    lines: &[TaskPropertyValue<'_>],
) -> (Option<TaskPriority>, Option<TaskMetadataError>) {
    if lines.is_empty() {
        return (Some(TaskPriority::Normal), None);
    }
    if lines.len() > 1 {
        return (None, Some(TaskMetadataError::Duplicate));
    }
    let TaskPropertyValue::Value(value) = lines[0] else {
        return (None, Some(TaskMetadataError::Malformed));
    };
    if value.is_empty() {
        return (None, Some(TaskMetadataError::Empty));
    }
    match value {
        "high" => (Some(TaskPriority::High), None),
        "normal" => (Some(TaskPriority::Normal), None),
        "low" => (Some(TaskPriority::Low), None),
        _ => (None, Some(TaskMetadataError::InvalidPriority)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strict_due_dates_and_priority_table() {
        for (text, date, syntax, priority, due_error, priority_error) in [
            (
                "TODO x\ndue:: 2024-02-29\npriority:: high",
                Some("2024-02-29"),
                Some(DueDateSyntax::Plain),
                Some(TaskPriority::High),
                None,
                None,
            ),
            (
                "DOING x\nDUE:: [[2024-02-29]]\nPriority:: low",
                Some("2024-02-29"),
                Some(DueDateSyntax::Linked),
                Some(TaskPriority::Low),
                None,
                None,
            ),
            (
                "TODO x\n  Due::   2024-02-29  \n  PRIORITY::  normal  ",
                Some("2024-02-29"),
                Some(DueDateSyntax::Plain),
                Some(TaskPriority::Normal),
                None,
                None,
            ),
            (
                "TODO x\ndue:: [[0001-01-01]]\npriority:: low",
                Some("0001-01-01"),
                Some(DueDateSyntax::Linked),
                Some(TaskPriority::Low),
                None,
                None,
            ),
            (
                "TODO x\ndue:: [[2026-02-29]]",
                None,
                None,
                Some(TaskPriority::Normal),
                Some(TaskMetadataError::InvalidDate),
                None,
            ),
            (
                "TODO x\ndue:: 9999-12-31",
                Some("9999-12-31"),
                Some(DueDateSyntax::Plain),
                Some(TaskPriority::Normal),
                None,
                None,
            ),
            (
                "DONE x\ndue:: 2023-02-29",
                None,
                None,
                Some(TaskPriority::Normal),
                Some(TaskMetadataError::InvalidDate),
                None,
            ),
            (
                "TODO x\npriority:: HIGH",
                None,
                None,
                None,
                None,
                Some(TaskMetadataError::InvalidPriority),
            ),
            (
                "TODO x\ndue::",
                None,
                None,
                Some(TaskPriority::Normal),
                Some(TaskMetadataError::Empty),
                None,
            ),
            (
                "TODO x\ndue::2026-10-27",
                None,
                None,
                Some(TaskPriority::Normal),
                Some(TaskMetadataError::Malformed),
                None,
            ),
        ] {
            let parsed = parse_task_metadata(text).unwrap();
            assert_eq!(
                parsed
                    .due_date
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .as_deref(),
                date
            );
            assert_eq!(parsed.due_syntax, syntax);
            assert_eq!(parsed.priority, priority);
            assert_eq!(parsed.due_error, due_error);
            assert_eq!(parsed.priority_error, priority_error);
        }
    }

    #[test]
    fn duplicates_and_fenced_candidates_are_handled_without_mutating_source() {
        let text = "TODO x\ndue:: 2026-10-27\nDUE:: [[2026-10-27]]\npriority:: high\n```\ndue:: bad\npriority:: nonsense\n```";
        let original = text.to_owned();
        let parsed = parse_task_metadata(text).unwrap();
        assert_eq!(parsed.due_error, Some(TaskMetadataError::Duplicate));
        assert_eq!(parsed.due_date, None);
        assert_eq!(parsed.priority, Some(TaskPriority::High));
        assert_eq!(parsed.priority_error, None);
        assert_eq!(text, original);
    }

    #[test]
    fn priority_duplicates_and_malformed_separator_are_field_specific() {
        for text in [
            "TODO x\npriority:: high\npriority:: high",
            "TODO x\npriority:: high\nPRIORITY:: high",
        ] {
            let parsed = parse_task_metadata(text).unwrap();
            assert_eq!(parsed.priority, None);
            assert_eq!(parsed.priority_error, Some(TaskMetadataError::Duplicate));
            assert_eq!(parsed.due_date, None);
            assert_eq!(parsed.due_error, None);
        }

        let parsed = parse_task_metadata("TODO x\npriority::high\ndue:: 2026-10-27").unwrap();
        assert_eq!(parsed.priority, None);
        assert_eq!(parsed.priority_error, Some(TaskMetadataError::Malformed));
        assert_eq!(parsed.due_date.unwrap().to_string(), "2026-10-27");
        assert_eq!(parsed.due_error, None);
    }

    #[test]
    fn fenced_candidates_do_not_duplicate_a_later_valid_property() {
        let parsed = parse_task_metadata(
            "TODO x\n```text\ndue:: invalid\npriority:: invalid\n```\ndue:: 2026-10-27\npriority:: high",
        )
        .unwrap();
        assert_eq!(parsed.due_date.unwrap().to_string(), "2026-10-27");
        assert_eq!(parsed.due_error, None);
        assert_eq!(parsed.priority, Some(TaskPriority::High));
        assert_eq!(parsed.priority_error, None);
    }

    #[test]
    fn actual_nul_values_are_invalid_values_not_malformed_separators() {
        let parsed = parse_task_metadata("TODO x\ndue:: \0\npriority:: \0").unwrap();
        assert_eq!(parsed.due_error, Some(TaskMetadataError::InvalidDate));
        assert_eq!(
            parsed.priority_error,
            Some(TaskMetadataError::InvalidPriority)
        );
    }

    fn effective_lines(text: &str) -> (Option<usize>, Option<usize>) {
        let parsed = parse_task_metadata(text).unwrap();
        (parsed.due_line, parsed.priority_line)
    }

    #[test]
    fn effective_property_lines_point_at_valid_unambiguous_properties() {
        for (text, expected) in [
            (
                "TODO x\nnote:: keep\ndue:: 2026-10-27\npriority:: high",
                (Some(2), Some(3)),
            ),
            ("TODO x\n  priority::  normal  ", (None, Some(1))),
            (
                "TODO x\nDue:: [[2026-10-27]]\nPRIORITY:: low",
                (Some(1), Some(2)),
            ),
            ("TODO x\nplain text", (None, None)),
            ("TODO x", (None, None)),
        ] {
            assert_eq!(effective_lines(text), expected, "{text:?}");
        }
    }

    #[test]
    fn effective_property_lines_are_absent_for_problematic_properties() {
        for text in [
            "TODO x\ndue:: 2026-02-30\npriority:: HIGH",
            "TODO x\ndue::\npriority::",
            "TODO x\ndue::2026-10-27\npriority::high",
            "TODO x\ndue:: 2026-10-27\nDUE:: 2026-10-27\npriority:: high\nPriority:: high",
            "TODO x\n```\ndue:: 2026-10-27\npriority:: high\n```",
        ] {
            assert_eq!(effective_lines(text), (None, None), "{text:?}");
        }
    }

    #[test]
    fn effective_property_lines_are_field_specific_and_skip_fenced_candidates() {
        let text =
            "TODO x\n```\ndue:: 2026-01-01\n```\npriority:: low\npriority:: high\ndue:: 2026-10-27";
        let parsed = parse_task_metadata(text).unwrap();
        assert_eq!(parsed.due_line, Some(6));
        assert_eq!(parsed.priority_line, None);
        assert_eq!(
            parsed.effective_property_lines().collect::<Vec<_>>(),
            vec![6]
        );

        let parsed = parse_task_metadata("TODO x\npriority:: high\ndue:: 2026-10-27").unwrap();
        assert_eq!(
            parsed.effective_property_lines().collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    #[test]
    fn only_exact_task_prefixes_are_eligible_and_legacy_prose_is_ignored() {
        assert!(parse_task_metadata("todo x\ndue:: 2026-01-01").is_none());
        assert!(parse_task_metadata("TODO\ndue:: 2026-01-01").is_none());
        let parsed = parse_task_metadata("TODO x\nDue: [[2026-10-27]]").unwrap();
        assert_eq!(parsed.due_error, None);
        assert_eq!(parsed.due_date, None);
    }
}
