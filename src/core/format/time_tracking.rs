use chrono::{DateTime, FixedOffset, Utc};

use super::{TaskStatus, detect_task_status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeInterval {
    pub raw: String,
    pub line: usize,
    pub start: DateTime<FixedOffset>,
    pub end: Option<DateTime<FixedOffset>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeTrackingError {
    Malformed,
    InvalidTimestamp,
    EndBeforeStart,
    Overlap,
    MultipleOpenIntervals,
    FutureOpenStart,
    InconsistentStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTracking {
    pub intervals: Vec<TimeInterval>,
    pub error: Option<TimeTrackingError>,
    pub is_task: bool,
    pub status: Option<TaskStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeTrackingState {
    Absent,
    Valid {
        elapsed_seconds: i64,
        completed_intervals: usize,
        open: bool,
        paused: bool,
        done: bool,
    },
    Invalid(TimeTrackingError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundedDuration {
    pub hours: u64,
    pub minutes: u8,
}

impl TimeTrackingState {
    /// Round a valid total up once to whole minutes and split it into hours/minutes.
    pub fn rounded_duration(self) -> Option<RoundedDuration> {
        let Self::Valid {
            elapsed_seconds,
            completed_intervals,
            open,
            ..
        } = self
        else {
            return None;
        };
        let minutes = (elapsed_seconds.max(0) as u64).div_ceil(60);
        if completed_intervals == 0 && !open {
            return None;
        }
        Some(RoundedDuration {
            hours: minutes / 60,
            minutes: (minutes % 60) as u8,
        })
    }

    /// Seconds until the aggregate elapsed duration next changes after rounding
    /// up to whole minutes. Completed and open intervals are included together.
    pub fn seconds_until_next_rounded_minute_change(self) -> Option<i64> {
        let Self::Valid {
            elapsed_seconds,
            open: true,
            ..
        } = self
        else {
            return None;
        };
        let next_change = ((elapsed_seconds - 1).div_euclid(60) + 1) * 60 + 1;
        Some((next_change - elapsed_seconds).max(1))
    }
}

impl TimeTracking {
    /// Interpret time properties in one Markdown source block, without changing its text.
    pub fn parse(text: &str) -> Self {
        let status = detect_task_status(text).map(|info| info.status);
        let mut intervals = Vec::new();
        let mut error = None;
        let mut fenced = text.lines().next().is_some_and(|line| {
            crate::core::markdown::parser::structure::update_fenced_code_state(false, line.trim())
        });
        for (line, raw) in text.lines().enumerate().skip(1) {
            let trimmed = raw.trim();
            if fenced {
                fenced = crate::core::markdown::parser::structure::update_fenced_code_state(
                    true, trimmed,
                );
                continue;
            }
            if trimmed.starts_with("```") {
                fenced = crate::core::markdown::parser::structure::update_fenced_code_state(
                    false, trimmed,
                );
                continue;
            }
            if !looks_like_time_property(trimmed) {
                continue;
            }
            match parse_property(trimmed, line, raw) {
                Ok(interval) => intervals.push(interval),
                Err(problem) => {
                    error.get_or_insert(problem);
                }
            };
        }
        Self {
            intervals,
            error,
            is_task: status.is_some(),
            status,
        }
    }

    /// Evaluate against an explicit instant so callers and tests control the clock.
    pub fn evaluate(&self, now: DateTime<Utc>) -> TimeTrackingState {
        if let Some(error) = self.error {
            return TimeTrackingState::Invalid(error);
        }
        if self.intervals.is_empty() {
            return TimeTrackingState::Absent;
        }
        let mut total = 0i64;
        let mut completed = Vec::new();
        let mut open = None;
        for interval in &self.intervals {
            let start = interval.start.with_timezone(&Utc);
            if let Some(end) = &interval.end {
                let end = end.with_timezone(&Utc);
                if end < start {
                    return TimeTrackingState::Invalid(TimeTrackingError::EndBeforeStart);
                }
                total += (end - start).num_seconds();
                completed.push((start, end));
            } else if self.is_task {
                if open.is_some() {
                    return TimeTrackingState::Invalid(TimeTrackingError::MultipleOpenIntervals);
                }
                if start > now {
                    return TimeTrackingState::Invalid(TimeTrackingError::FutureOpenStart);
                }
                open = Some(start);
                total += (now - start).num_seconds();
            }
        }
        let completed_intervals = completed.len();
        completed.sort_unstable_by_key(|(start, end)| (*start, *end));
        let mut furthest_end: Option<DateTime<Utc>> = None;
        for (start, end) in completed {
            if start < end && furthest_end.is_some_and(|prior| start < prior) {
                return TimeTrackingState::Invalid(TimeTrackingError::Overlap);
            }
            furthest_end = Some(furthest_end.map_or(end, |prior| prior.max(end)));
            if open.is_some_and(|open_start| open_start < end && now > start) {
                return TimeTrackingState::Invalid(TimeTrackingError::Overlap);
            }
        }
        if open.is_some() && self.status != Some(TaskStatus::Doing) {
            return TimeTrackingState::Invalid(TimeTrackingError::InconsistentStatus);
        }
        TimeTrackingState::Valid {
            elapsed_seconds: total,
            completed_intervals,
            open: open.is_some(),
            paused: self.is_task && self.status == Some(TaskStatus::Doing) && open.is_none(),
            done: self.status == Some(TaskStatus::Done),
        }
    }
}

fn looks_like_time_property(line: &str) -> bool {
    let Some(colon) = line.find(':') else {
        return false;
    };
    line[..colon].trim().eq_ignore_ascii_case("time") && line[colon..].starts_with("::")
}

fn parse_property(
    line: &str,
    line_index: usize,
    raw: &str,
) -> Result<TimeInterval, TimeTrackingError> {
    let (key, tail) = line.split_once("::").ok_or(TimeTrackingError::Malformed)?;
    if !key.eq_ignore_ascii_case("time") || !tail.starts_with(' ') {
        return Err(TimeTrackingError::Malformed);
    }
    let value = tail.trim();
    if value.is_empty() {
        return Err(TimeTrackingError::Malformed);
    }
    let (start, end) = match value.split_once('/') {
        Some((start, end)) => (start.trim(), Some(end.trim())),
        None => (value, None),
    };
    if start.is_empty() || end.is_some_and(str::is_empty) {
        return Err(TimeTrackingError::Malformed);
    }
    let start = strict_timestamp(start)?;
    let end = end.map(strict_timestamp).transpose()?;
    Ok(TimeInterval {
        raw: raw.to_owned(),
        line: line_index,
        start,
        end,
    })
}

fn strict_timestamp(value: &str) -> Result<DateTime<FixedOffset>, TimeTrackingError> {
    let parsed = DateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%:z")
        .map_err(|_| TimeTrackingError::InvalidTimestamp)?;
    if parsed.format("%Y-%m-%dT%H:%M:%S%:z").to_string() != value {
        return Err(TimeTrackingError::InvalidTimestamp);
    }
    Ok(parsed)
}
