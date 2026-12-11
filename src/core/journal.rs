// Public API for future features
#![allow(dead_code)]

// Journal utilities
//
// Responsibilities:
// - Provide timezone-aware journal date naming utilities.
//
// Primary spec:
// - spec/80-journal-model.md (Section 3.1 Journal page naming)

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};

// Re-export traits used internally so callers don't need to import chrono::Datelike
use chrono::Datelike;

// ============================================================================
// CENTRAL JOURNAL DATE FORMAT CONFIGURATION
// ============================================================================
// All journal date formatting is controlled by these constants.
// To change the journal filename format (e.g., from YYYY_MM_DD to YYYY-MM-DD),
// modify only these constants and the associated functions below.

/// The separator character used in journal filenames (e.g., '_' for YYYY_MM_DD)
const JOURNAL_DATE_SEPARATOR: char = '_';

/// The expected length of a journal date string (e.g., 10 for YYYY_MM_DD)
const JOURNAL_DATE_LENGTH: usize = 10;

/// The byte positions of the separator characters in the journal date format
const SEPARATOR_POSITIONS: [usize; 2] = [4, 7];

// ============================================================================

/// Format a NaiveDate into the canonical journal filename format.
///
/// This is the single source of truth for journal filename formatting.
/// The format is controlled by `JOURNAL_DATE_SEPARATOR`.
///
/// Examples:
/// - With separator '_': `2025_12_28`
/// - With separator '-': `2025-12-28`
pub fn format_journal_filename(date: NaiveDate) -> String {
    format!(
        "{:04}{}{:02}{}{:02}",
        date.year(),
        JOURNAL_DATE_SEPARATOR,
        date.month(),
        JOURNAL_DATE_SEPARATOR,
        date.day()
    )
}

/// Parse a journal filename (without .md extension) into a NaiveDate.
///
/// This is the single source of truth for journal filename parsing.
/// The format is controlled by `JOURNAL_DATE_SEPARATOR`, `JOURNAL_DATE_LENGTH`,
/// and `SEPARATOR_POSITIONS`.
///
/// Returns None if the string doesn't match the expected format.
pub fn parse_journal_filename(filename: &str) -> Option<NaiveDate> {
    // Check length
    if filename.len() != JOURNAL_DATE_LENGTH {
        return None;
    }

    // Check separator positions
    let bytes = filename.as_bytes();
    let separator_byte = JOURNAL_DATE_SEPARATOR as u8;
    for &pos in &SEPARATOR_POSITIONS {
        if bytes[pos] != separator_byte {
            return None;
        }
    }

    // Parse year, month, day (positions depend on separator locations)
    let year: i32 = filename[0..SEPARATOR_POSITIONS[0]].parse().ok()?;
    let month: u32 = filename[(SEPARATOR_POSITIONS[0] + 1)..SEPARATOR_POSITIONS[1]]
        .parse()
        .ok()?;
    let day: u32 = filename[(SEPARATOR_POSITIONS[1] + 1)..JOURNAL_DATE_LENGTH]
        .parse()
        .ok()?;

    NaiveDate::from_ymd_opt(year, month, day)
}

/// Parse a journal link target into a date.
///
/// Accepted input formats:
/// - `YYYY_MM_DD` (canonical internal key format)
/// - `YYYY-MM-DD` (user-friendly link input format)
///
/// This helper is for link normalization only. Journal page identity and filename
/// generation continue to use `format_journal_filename()` with underscore separators.
pub fn parse_journal_link_target(target: &str) -> Option<NaiveDate> {
    // Fast path: canonical format
    if let Some(date) = parse_journal_filename(target) {
        return Some(date);
    }

    // Compatibility path: hyphen-separated link input
    let normalized = target.replace('-', "_");
    parse_journal_filename(&normalized)
}

/// Format a timezone-aware date into the canonical journal page name.
///
/// The input MUST carry the intended timezone; callers control timezone selection
/// (no hardcoded defaults inside this module).
///
/// This uses the same format as `format_journal_filename()`.
pub fn format_journal_page_name(date: DateTime<FixedOffset>) -> String {
    let naive_date = date.date_naive();
    format_journal_filename(naive_date)
}

/// Convenience helper: take a UTC instant and a desired timezone, convert, and format.
pub fn format_journal_page_name_with_tz(utc: DateTime<Utc>, tz: FixedOffset) -> String {
    let local = utc.with_timezone(&tz);
    format_journal_page_name(local)
}

/// Format a journal display name from a date using a strftime template.
pub fn format_journal_display_name(date: NaiveDate, template: &str) -> String {
    date.format(template).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn formats_journal_filename() {
        let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
        assert_eq!(format_journal_filename(date), "2025_12_19");
    }

    #[test]
    fn parses_journal_filename_valid() {
        assert_eq!(
            parse_journal_filename("2025_12_19"),
            Some(NaiveDate::from_ymd_opt(2025, 12, 19).unwrap())
        );
        assert_eq!(
            parse_journal_filename("2024_01_01"),
            Some(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap())
        );
    }

    #[test]
    fn parses_journal_filename_invalid() {
        assert_eq!(parse_journal_filename("2025-12-19"), None); // Wrong separator
        assert_eq!(parse_journal_filename("2025/12/19"), None); // Wrong separator
        assert_eq!(parse_journal_filename("2025_12_19_extra"), None); // Too long
        assert_eq!(parse_journal_filename("25_12_19"), None); // Too short
        assert_eq!(parse_journal_filename(""), None); // Empty
        assert_eq!(parse_journal_filename("2025_13_01"), None); // Invalid month
        assert_eq!(parse_journal_filename("2025_12_32"), None); // Invalid day
    }

    #[test]
    fn parses_journal_link_target_both_formats() {
        assert_eq!(
            parse_journal_link_target("2025_12_19"),
            Some(NaiveDate::from_ymd_opt(2025, 12, 19).unwrap())
        );
        assert_eq!(
            parse_journal_link_target("2025-12-19"),
            Some(NaiveDate::from_ymd_opt(2025, 12, 19).unwrap())
        );
    }

    #[test]
    fn parses_journal_link_target_invalid_values() {
        assert_eq!(parse_journal_link_target("2025/12/19"), None);
        assert_eq!(parse_journal_link_target("2025-13-01"), None);
        assert_eq!(parse_journal_link_target("not-a-date"), None);
    }

    #[test]
    fn formats_iso_like_name() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let dt = tz.with_ymd_and_hms(2025, 12, 19, 10, 15, 0).unwrap();
        assert_eq!(format_journal_page_name(dt), "2025_12_19");
    }

    #[test]
    fn respects_timezone_offset() {
        // 23:30 UTC on 2025-12-19 is already 2025-12-20 in UTC+02
        let utc = Utc.with_ymd_and_hms(2025, 12, 19, 23, 30, 0).unwrap();
        let tz = FixedOffset::east_opt(2 * 3600).unwrap();

        let name = format_journal_page_name_with_tz(utc, tz);
        assert_eq!(name, "2025_12_20");
    }

    #[test]
    fn formats_display_name_with_template() {
        let date = NaiveDate::from_ymd_opt(2025, 12, 28).unwrap();
        let name = format_journal_display_name(date, "%A, %Y-%m-%d");
        assert_eq!(name, "Sunday, 2025-12-28");
    }

    #[test]
    fn handles_negative_offset() {
        // 01:15 UTC on 2025-12-19 is still 2025-12-18 in UTC-03
        let utc = Utc.with_ymd_and_hms(2025, 12, 19, 1, 15, 0).unwrap();
        let tz = FixedOffset::west_opt(3 * 3600).unwrap();

        let name = format_journal_page_name_with_tz(utc, tz);
        assert_eq!(name, "2025_12_18");
    }
}
