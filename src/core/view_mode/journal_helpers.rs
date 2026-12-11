use chrono::NaiveDate;

use crate::core::document::Document;

/// Parse a page name to check if it's a journal page.
/// Returns the date if the name matches the journal format.
///
/// This delegates to the central `parse_journal_filename()` function in the journal module,
/// which is the single source of truth for journal date format parsing.
pub fn parse_journal_date(page_name: &str) -> Option<NaiveDate> {
    crate::core::journal::parse_journal_filename(page_name)
}

/// Check if a page name is a journal page.
/// Convenience wrapper around `parse_journal_date`.
pub fn is_journal_page(page_name: &str) -> bool {
    parse_journal_date(page_name).is_some()
}

/// Find the N most recent journal files before a given date.
pub fn find_recent_journal_files(
    document: &Document,
    before_date: NaiveDate,
    today: NaiveDate,
    count: usize,
) -> Vec<NaiveDate> {
    let mut journal_dates: Vec<NaiveDate> = document
        .pages()
        .filter_map(|page| {
            let date = parse_journal_date(page.key.as_str())?;

            if date >= before_date {
                return None;
            }

            if date > today {
                return None;
            }

            Some(date)
        })
        .collect();

    journal_dates.sort_by(|a, b| b.cmp(a));
    journal_dates.truncate(count);
    journal_dates
}

/// Find the N earliest journal files after a given date, excluding future dates.
pub fn find_next_journal_files(
    document: &Document,
    after_date: NaiveDate,
    today: NaiveDate,
    count: usize,
) -> Vec<NaiveDate> {
    let mut journal_dates: Vec<NaiveDate> = document
        .pages()
        .filter_map(|page| {
            let date = parse_journal_date(page.key.as_str())?;

            if date <= after_date {
                return None;
            }

            if date > today {
                return None;
            }

            Some(date)
        })
        .collect();

    journal_dates.sort();
    journal_dates.truncate(count);
    journal_dates
}
