use super::*;
use crate::core::config::BacklinksSortOrder;
use crate::core::document::Document;
use crate::core::index::LinkIndex;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

// DateRange tests

#[test]
fn date_range_single_contains_itself() {
    let range = DateRange::single(date(2025, 12, 21));
    assert!(range.contains(date(2025, 12, 21)));
    assert!(!range.contains(date(2025, 12, 20)));
    assert!(!range.contains(date(2025, 12, 22)));
}

#[test]
fn date_range_new_contains_boundaries() {
    let range = DateRange::new(date(2025, 12, 15), date(2025, 12, 21));
    assert!(range.contains(date(2025, 12, 15)));
    assert!(range.contains(date(2025, 12, 18)));
    assert!(range.contains(date(2025, 12, 21)));
    assert!(!range.contains(date(2025, 12, 14)));
    assert!(!range.contains(date(2025, 12, 22)));
}

#[test]
fn date_range_len() {
    let single = DateRange::single(date(2025, 12, 21));
    assert_eq!(single.len(), 1);

    let week = DateRange::new(date(2025, 12, 15), date(2025, 12, 21));
    assert_eq!(week.len(), 7);
}

#[test]
fn date_range_extend_start() {
    let mut range = DateRange::single(date(2025, 12, 21));
    range.extend_start(date(2025, 12, 15));
    assert_eq!(range.start, date(2025, 12, 15));
    assert_eq!(range.end, date(2025, 12, 21));

    // Extending with a later date should not change start
    range.extend_start(date(2025, 12, 18));
    assert_eq!(range.start, date(2025, 12, 15));
}

#[test]
fn date_range_extend_end() {
    let mut range = DateRange::single(date(2025, 12, 15));
    range.extend_end(date(2025, 12, 21));
    assert_eq!(range.start, date(2025, 12, 15));
    assert_eq!(range.end, date(2025, 12, 21));

    // Extending with an earlier date should not change end
    range.extend_end(date(2025, 12, 18));
    assert_eq!(range.end, date(2025, 12, 21));
}

#[test]
fn date_range_iter_newest_first() {
    let range = DateRange::new(date(2025, 12, 19), date(2025, 12, 21));
    let dates: Vec<_> = range.iter_newest_first().collect();
    assert_eq!(
        dates,
        vec![date(2025, 12, 21), date(2025, 12, 20), date(2025, 12, 19)]
    );
}

#[test]
fn date_range_iter_oldest_first() {
    let range = DateRange::new(date(2025, 12, 19), date(2025, 12, 21));
    let dates: Vec<_> = range.iter_oldest_first().collect();
    assert_eq!(
        dates,
        vec![date(2025, 12, 19), date(2025, 12, 20), date(2025, 12, 21)]
    );
}

#[test]
#[should_panic(expected = "start must be <= end")]
fn date_range_panics_on_invalid_range() {
    DateRange::new(date(2025, 12, 21), date(2025, 12, 15));
}

// ViewMode tests

#[test]
fn view_mode_single_page() {
    let page_key = PageKey::from_name("test-page");
    let mode = ViewMode::single_page(page_key.clone());

    assert!(mode.is_single_page());
    assert!(!mode.is_journal_stream());

    if let ViewMode::SinglePage(key) = mode {
        assert_eq!(key, page_key);
    } else {
        panic!("Expected SinglePage variant");
    }
}

#[test]
fn view_mode_journal_stream() {
    let anchor = date(2025, 12, 21);
    let mode = ViewMode::journal_stream(anchor);

    assert!(!mode.is_single_page());
    assert!(mode.is_journal_stream());

    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = mode
    {
        assert_eq!(anchor_date, anchor);
        assert_eq!(loaded_range.len(), 1);
        assert!(loaded_range.contains(anchor));
    } else {
        panic!("Expected JournalStream variant");
    }
}

// parse_journal_date tests

#[test]
fn parse_journal_date_valid() {
    assert_eq!(
        super::parse_journal_date("2025_12_21"),
        Some(date(2025, 12, 21))
    );
    assert_eq!(
        super::parse_journal_date("2024_01_01"),
        Some(date(2024, 1, 1))
    );
    assert_eq!(
        super::parse_journal_date("1999_06_15"),
        Some(date(1999, 6, 15))
    );
}

#[test]
fn parse_journal_date_invalid_format() {
    assert_eq!(super::parse_journal_date("My Notes"), None);
    assert_eq!(super::parse_journal_date("2025/12/21"), None);
    assert_eq!(super::parse_journal_date("21-12-2025"), None);
    assert_eq!(super::parse_journal_date("2025_12_21_extra"), None);
    assert_eq!(super::parse_journal_date("25_12_21"), None);
    assert_eq!(super::parse_journal_date(""), None);
    assert_eq!(super::parse_journal_date("2025-12-21"), None); // Old format
}

#[test]
fn parse_journal_date_invalid_date() {
    // Invalid month
    assert_eq!(super::parse_journal_date("2025_13_21"), None);
    // Invalid day
    assert_eq!(super::parse_journal_date("2025_12_32"), None);
    // February 30
    assert_eq!(super::parse_journal_date("2025_02_30"), None);
}

#[test]
fn is_journal_page_works() {
    assert!(super::is_journal_page("2025_12_21"));
    assert!(!super::is_journal_page("My Notes"));
    assert!(!super::is_journal_page("Projects"));
}

// JournalStreamState tests

#[test]
fn journal_stream_state_new() {
    let state = super::JournalStreamState::new(date(2025, 12, 21));
    assert_eq!(state.anchor_date, date(2025, 12, 21));
    assert_eq!(state.days_loaded(), 1);
    assert!(state.contains_date(date(2025, 12, 21)));
    assert!(!state.contains_date(date(2025, 12, 20)));
}

#[test]
fn journal_stream_state_add_day_extends_range() {
    let mut state = super::JournalStreamState::new(date(2025, 12, 21));

    // Add an earlier day
    state.add_day(date(2025, 12, 15));
    assert_eq!(state.oldest_date(), date(2025, 12, 15));
    assert_eq!(state.newest_date(), date(2025, 12, 21));
    assert_eq!(state.days_loaded(), 7);

    // Add a later day
    state.add_day(date(2025, 12, 25));
    assert_eq!(state.oldest_date(), date(2025, 12, 15));
    assert_eq!(state.newest_date(), date(2025, 12, 25));
    assert_eq!(state.days_loaded(), 11);

    // Add a day already in range (no change)
    state.add_day(date(2025, 12, 18));
    assert_eq!(state.days_loaded(), 11);
}

#[test]
fn journal_stream_state_contains_date() {
    let state = super::JournalStreamState::with_range(
        date(2025, 12, 21),
        DateRange::new(date(2025, 12, 15), date(2025, 12, 21)),
    );

    assert!(state.contains_date(date(2025, 12, 15)));
    assert!(state.contains_date(date(2025, 12, 18)));
    assert!(state.contains_date(date(2025, 12, 21)));
    assert!(!state.contains_date(date(2025, 12, 14)));
    assert!(!state.contains_date(date(2025, 12, 22)));
}

#[test]
fn journal_stream_state_remove_oldest_days() {
    let mut state = super::JournalStreamState::with_range(
        date(2025, 12, 21),
        DateRange::new(date(2025, 12, 15), date(2025, 12, 21)),
    );

    // Remove 3 oldest days
    let new_start = state.remove_oldest_days(3);
    assert_eq!(new_start, date(2025, 12, 18));
    assert_eq!(state.oldest_date(), date(2025, 12, 18));
    assert_eq!(state.newest_date(), date(2025, 12, 21));
    assert_eq!(state.days_loaded(), 4);
}

#[test]
fn journal_stream_state_remove_newest_days() {
    let mut state = super::JournalStreamState::with_range(
        date(2025, 12, 18),
        DateRange::new(date(2025, 12, 15), date(2025, 12, 21)),
    );

    // Remove 3 newest days
    let new_end = state.remove_newest_days(3);
    assert_eq!(new_end, date(2025, 12, 18));
    assert_eq!(state.oldest_date(), date(2025, 12, 15));
    assert_eq!(state.newest_date(), date(2025, 12, 18));
    assert_eq!(state.days_loaded(), 4);
}

#[test]
fn journal_stream_state_remove_all_keeps_anchor() {
    let mut state = super::JournalStreamState::with_range(
        date(2025, 12, 18),
        DateRange::new(date(2025, 12, 15), date(2025, 12, 21)),
    );

    // Remove more days than loaded
    state.remove_oldest_days(100);
    assert_eq!(state.days_loaded(), 1);
    assert!(state.contains_date(date(2025, 12, 18))); // Anchor preserved
}

#[test]
fn journal_stream_state_set_anchor() {
    let mut state = super::JournalStreamState::new(date(2025, 12, 21));

    // Set anchor to a new date (extends range)
    state.set_anchor(date(2025, 12, 25));
    assert_eq!(state.anchor_date, date(2025, 12, 25));
    assert!(state.contains_date(date(2025, 12, 25)));
    assert!(state.contains_date(date(2025, 12, 21))); // Original still in range
}

#[test]
fn journal_stream_state_iteration() {
    let state = super::JournalStreamState::with_range(
        date(2025, 12, 20),
        DateRange::new(date(2025, 12, 18), date(2025, 12, 20)),
    );

    let newest_first: Vec<_> = state.iter_newest_first().collect();
    assert_eq!(
        newest_first,
        vec![date(2025, 12, 20), date(2025, 12, 19), date(2025, 12, 18)]
    );

    let oldest_first: Vec<_> = state.iter_oldest_first().collect();
    assert_eq!(
        oldest_first,
        vec![date(2025, 12, 18), date(2025, 12, 19), date(2025, 12, 20)]
    );
}

// StreamBlock tests

#[test]
fn stream_block_date_header() {
    let header = StreamBlock::date_header(date(2025, 12, 21));
    assert!(header.is_date_header());
    assert!(!header.is_content_block());
    assert_eq!(header.block_id(), None);
    assert_eq!(header.date(), date(2025, 12, 21));
}

#[test]
fn stream_block_content_block() {
    let block_id = BlockId::new();
    let page_key = PageKey::from_name("2025-12-21");
    let content = StreamBlock::content_block(block_id, page_key.clone(), date(2025, 12, 21));

    assert!(!content.is_date_header());
    assert!(content.is_content_block());
    assert_eq!(content.block_id(), Some(block_id));
    assert_eq!(content.date(), date(2025, 12, 21));
}

#[test]
fn stream_block_format_date_header() {
    use crate::core::config::DateHeaderConfig;

    // Test with test default config
    let config = DateHeaderConfig::test_default();
    let formatted = StreamBlock::format_date_header(date(2025, 12, 21), &config);
    assert_eq!(formatted, "── 2025-12-21 ──");
}

#[test]
fn stream_block_format_date_header_custom_template() {
    use crate::core::config::DateHeaderConfig;

    // Test with custom template
    let mut config = DateHeaderConfig::test_default();
    config.date_format = "{WEEKDAY}, {MMM} {DD}, {YYYY}".to_string();

    let formatted = StreamBlock::format_date_header(date(2025, 12, 21), &config);
    assert_eq!(formatted, "Sunday, Dec 21, 2025");
}

#[test]
fn stream_block_format_date_header_with_padding() {
    use crate::core::config::DateHeaderConfig;

    // Test with explicit padding
    let mut config = DateHeaderConfig::test_default();
    config.padding = 2;

    let formatted = StreamBlock::format_date_header(date(2025, 12, 21), &config);
    assert_eq!(formatted, "  ── 2025-12-21 ──  ");
}

// find_recent_journal_files tests

#[test]
fn find_recent_journal_files_returns_sorted_dates() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 29)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 28)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 19)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 18)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 16)));

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 31);
    let recent = super::find_recent_journal_files(&doc, before, today, 6);

    assert_eq!(recent.len(), 5);
    assert_eq!(recent[0], date(2025, 12, 29));
    assert_eq!(recent[1], date(2025, 12, 28));
    assert_eq!(recent[2], date(2025, 12, 19));
    assert_eq!(recent[3], date(2025, 12, 18));
    assert_eq!(recent[4], date(2025, 12, 16));
}

#[test]
fn find_recent_journal_files_respects_count_limit() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 29)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 28)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 19)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 18)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 16)));

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 31);
    let recent = super::find_recent_journal_files(&doc, before, today, 3);

    assert_eq!(recent.len(), 3);
    assert_eq!(recent[0], date(2025, 12, 29));
    assert_eq!(recent[1], date(2025, 12, 28));
    assert_eq!(recent[2], date(2025, 12, 19));
}

#[test]
fn find_recent_journal_files_filters_future_dates() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 31)));
    doc.get_or_create_page(format_journal_filename(date(2026, 1, 1))); // Future
    doc.get_or_create_page(format_journal_filename(date(2026, 1, 2))); // Future

    let today = date(2025, 12, 31);
    let before = date(2026, 1, 5);
    let recent = super::find_recent_journal_files(&doc, before, today, 10);

    // Should only return 2025-12-31, not the future dates
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0], date(2025, 12, 31));
}

#[test]
fn find_recent_journal_files_filters_before_date() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 29)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 28)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 19)));

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 28); // Only get dates before 2025-12-28
    let recent = super::find_recent_journal_files(&doc, before, today, 10);

    // Should only return 2025-12-19 (before 2025-12-28)
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0], date(2025, 12, 19));
}

#[test]
fn find_recent_journal_files_ignores_non_journal_pages() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 29)));
    doc.get_or_create_page("My Notes".to_string()); // Not a journal page
    doc.get_or_create_page("Projects".to_string()); // Not a journal page
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 28)));

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 31);
    let recent = super::find_recent_journal_files(&doc, before, today, 10);

    // Should only return journal pages
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0], date(2025, 12, 29));
    assert_eq!(recent[1], date(2025, 12, 28));
}

#[test]
fn find_recent_journal_files_returns_empty_when_no_files() {
    use crate::core::document::Document;

    let doc = Document::new();

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 31);
    let recent = super::find_recent_journal_files(&doc, before, today, 10);

    assert_eq!(recent.len(), 0);
}

#[test]
fn find_recent_journal_files_sparse_dates() {
    use crate::core::document::Document;
    use crate::core::journal::format_journal_filename;

    let mut doc = Document::new();
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 29)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 28)));
    // Gap: no files for 2025-12-27 to 2025-12-20
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 19)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 18)));
    doc.get_or_create_page(format_journal_filename(date(2025, 12, 16)));

    let today = date(2025, 12, 31);
    let before = date(2025, 12, 31);
    let recent = super::find_recent_journal_files(&doc, before, today, 6);

    // Should return all 5 files, sorted by date descending
    assert_eq!(recent.len(), 5);
    assert_eq!(recent[0], date(2025, 12, 29));
    assert_eq!(recent[1], date(2025, 12, 28));
    assert_eq!(recent[2], date(2025, 12, 19));
    assert_eq!(recent[3], date(2025, 12, 18));
    assert_eq!(recent[4], date(2025, 12, 16));
}

#[test]
fn tasks_overview_row_task_exposes_source_fields() {
    let page_key = PageKey::from_name("project");
    let block_id = BlockId::new();
    let row = TasksOverviewRow::TaskRow {
        source_page_key: page_key.clone(),
        source_block_id: block_id,
        status: TaskStatus::Todo,
    };

    assert_eq!(row.source_page_key(), &page_key);
    assert_eq!(row.source_block_id(), Some(block_id));
    assert_eq!(row.status(), Some(TaskStatus::Todo));
    assert!(row.is_selectable());
}

#[test]
fn tasks_overview_row_header_is_not_selectable() {
    let page_key = PageKey::from_name("project");
    let row = TasksOverviewRow::SourcePageHeader {
        source_page_key: page_key.clone(),
    };

    assert_eq!(row.source_page_key(), &page_key);
    assert_eq!(row.source_block_id(), None);
    assert_eq!(row.status(), None);
    assert!(!row.is_selectable());
}

#[test]
fn view_mode_tasks_overview_constructor_and_predicate() {
    let view_mode = ViewMode::tasks_overview("Tasks".to_string());
    assert!(view_mode.is_tasks_overview());
    assert!(!view_mode.is_single_page());
    assert!(!view_mode.is_journal_stream());
}

#[test]
fn collect_tasks_overview_rows_groups_and_filters_tasks() {
    use crate::core::document::Document;

    let mut document = Document::new();
    let alpha = PageKey::from_name("alpha");
    let beta = PageKey::from_name("beta");
    document.get_or_create_page("beta".to_string());
    document.get_or_create_page("alpha".to_string());

    let a1 = document.create_block_with_text("TODO alpha-root-1");
    let a2 = document.create_block_with_text("DONE alpha-root-2");
    let a3 = document.create_block_with_text("parent");
    let a3_child = document.create_block_with_text("DOING alpha-child");
    document.add_root_block_to_page(&alpha, a1);
    document.add_root_block_to_page(&alpha, a2);
    document.add_root_block_to_page(&alpha, a3);
    document.set_parent(&a3_child, Some(a3));

    let b1 = document.create_block_with_text("DOING beta-root-1");
    let b2 = document.create_block_with_text("TODO beta-root-2");
    document.add_root_block_to_page(&beta, b1);
    document.add_root_block_to_page(&beta, b2);

    let rows = collect_tasks_overview_rows(&document);
    let rendered: Vec<(String, Option<BlockId>, Option<TaskStatus>)> = rows
        .iter()
        .map(|row| {
            (
                row.source_page_key().as_str().to_string(),
                row.source_block_id(),
                row.status(),
            )
        })
        .collect();

    assert_eq!(rendered.len(), 6);

    assert_eq!(rendered[0], ("alpha".to_string(), None, None));
    assert_eq!(
        rendered[1],
        ("alpha".to_string(), Some(a1), Some(TaskStatus::Todo))
    );
    assert_eq!(
        rendered[2],
        ("alpha".to_string(), Some(a3_child), Some(TaskStatus::Doing))
    );

    assert_eq!(rendered[3], ("beta".to_string(), None, None));
    assert_eq!(
        rendered[4],
        ("beta".to_string(), Some(b1), Some(TaskStatus::Doing))
    );
    assert_eq!(
        rendered[5],
        ("beta".to_string(), Some(b2), Some(TaskStatus::Todo))
    );
}

#[test]
fn collect_tasks_overview_rows_ignores_pages_without_open_tasks() {
    use crate::core::document::Document;

    let mut document = Document::new();
    let empty = PageKey::from_name("empty");
    document.get_or_create_page("empty".to_string());

    let done = document.create_block_with_text("DONE finished");
    document.add_root_block_to_page(&empty, done);

    let rows = collect_tasks_overview_rows(&document);
    assert!(rows.is_empty());
}

#[test]
fn tasks_overview_excludes_template_subtrees_including_nested_templates() {
    use crate::core::document::Document;

    let mut document = Document::new();
    let page_key = PageKey::from_name("tasks");
    document.get_or_create_page("tasks".to_string());
    let template = document.create_block_with_text("template:: Examples");
    let task = document.create_block_with_text("TODO hidden task");
    let nested = document.create_block_with_text("template:: Nested");
    let nested_task = document.create_block_with_text("DOING also hidden");
    let normal_task = document.create_block_with_text("TODO visible task");
    document.add_root_block_to_page(&page_key, template);
    document.set_parent(&task, Some(template));
    document.set_parent(&nested, Some(template));
    document.set_parent(&nested_task, Some(nested));
    document.add_root_block_to_page(&page_key, normal_task);

    let task_ids: Vec<_> = collect_tasks_overview_rows(&document)
        .iter()
        .filter_map(TasksOverviewRow::source_block_id)
        .collect();
    assert_eq!(task_ids, vec![normal_task]);
}

#[test]
fn task_projection_sorts_date_groups_and_keeps_completed_separate() {
    use crate::core::document::Document;
    use crate::core::view_mode::{
        TasksOverviewDateGroup as Group, TasksOverviewGrouping, TasksOverviewOptions,
        TasksOverviewProjectionRow as ProjectionRow, collect_tasks_overview_projection,
    };
    let mut document = Document::new();
    let page = PageKey::from_name("work");
    document.get_or_create_page("work".to_string());
    let overdue = document.create_block_with_text("TODO overdue\ndue:: 2026-10-25\npriority:: low");
    let high = document.create_block_with_text("TODO high\ndue:: 2026-10-26\npriority:: high");
    let invalid =
        document.create_block_with_text("TODO invalid\ndue:: 2026-02-30\npriority:: unknown");
    let done = document.create_block_with_text("DONE complete\ndue:: 2026-10-26");
    for id in [overdue, high, invalid, done] {
        document.add_root_block_to_page(&page, id);
    }
    let rows = collect_tasks_overview_projection(
        &document,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::Date,
            show_completed: true,
            reference_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap()),
        },
    );
    let headers: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            ProjectionRow::GroupHeader(group) => Some(*group),
            _ => None,
        })
        .collect();
    assert_eq!(
        headers,
        vec![
            Group::Overdue,
            Group::Today,
            Group::NoDate,
            Group::Completed
        ]
    );
    let ids: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            ProjectionRow::Task {
                source_block_id, ..
            } => Some(*source_block_id),
            _ => None,
        })
        .collect();
    assert_eq!(ids, vec![overdue, high, invalid, done]);
}

#[test]
fn task_projection_source_grouping_preserves_source_order_and_done_is_global() {
    use crate::core::document::Document;
    use crate::core::view_mode::{
        TasksOverviewDateGroup as Group, TasksOverviewGrouping, TasksOverviewOptions,
        TasksOverviewProjectionRow as ProjectionRow, collect_tasks_overview_projection,
    };
    let mut document = Document::new();
    let alpha = PageKey::from_name("alpha");
    let beta = PageKey::from_name("beta");
    document.get_or_create_page("beta".to_string());
    document.get_or_create_page("alpha".to_string());
    let a = document.create_block_with_text("TODO a");
    let d = document.create_block_with_text("DONE d");
    let b = document.create_block_with_text("DOING b");
    document.add_root_block_to_page(&alpha, a);
    document.add_root_block_to_page(&alpha, d);
    document.add_root_block_to_page(&beta, b);
    let rows = collect_tasks_overview_projection(
        &document,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::SourcePage,
            show_completed: true,
            reference_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap()),
        },
    );
    assert!(
        matches!(rows[0], ProjectionRow::SourcePageHeader { ref source_page_key } if source_page_key==&alpha)
    );
    assert!(
        matches!(rows[2], ProjectionRow::SourcePageHeader { ref source_page_key } if source_page_key==&beta)
    );
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(row, ProjectionRow::GroupHeader(Group::Completed)))
            .count(),
        1
    );
    assert!(
        matches!(rows.last(),Some(ProjectionRow::Task { source_block_id, .. }) if *source_block_id==d)
    );
}

#[test]
fn task_projection_orders_no_date_by_priority_then_newest_journal_then_pages() {
    use crate::core::document::Document;
    use crate::core::view_mode::{
        TasksOverviewDateGroup as Group, TasksOverviewGrouping, TasksOverviewOptions,
        TasksOverviewProjectionRow as ProjectionRow, collect_tasks_overview_projection,
    };
    let mut document = Document::new();
    let mut add = |page_name: &str, text: &str| {
        let page = PageKey::from_name(page_name);
        document.get_or_create_page(page_name.to_string());
        let id = document.create_block_with_text(text);
        document.add_root_block_to_page(&page, id);
        id
    };
    let beta_normal = add("beta", "TODO beta");
    let beta_ambiguous = add("beta", "TODO ambiguous\npriority:: high\npriority:: low");
    let overdue = add("beta", "TODO overdue\ndue:: 2026-10-01");
    let today = add("beta", "TODO today\ndue:: 2026-10-30");
    let day_20_high = add("2026_10_20", "TODO old high\npriority:: high");
    let day_20_upcoming = add("2026_10_20", "TODO upcoming old\ndue:: 2026-11-02");
    let day_29_low = add("2026_10_29", "TODO newest low\npriority:: low");
    let day_29_normal = add("2026_10_29", "TODO newest");
    let day_29_upcoming = add("2026_10_29", "TODO upcoming new\ndue:: 2026-11-02");
    let day_28_first = add("2026_10_28", "TODO first");
    let day_28_second = add("2026_10_28", "TODO second\npriority:: normal");
    let day_28_invalid = add("2026_10_28", "TODO invalid\npriority:: urgent");
    let alpha_high = add("alpha", "TODO alpha high\npriority:: high");
    let alpha_normal = add("alpha", "TODO alpha");
    let alpha_upcoming_low = add("alpha", "TODO later\ndue:: 2026-11-02\npriority:: low");
    let alpha_upcoming_early = add("alpha", "TODO early\ndue:: 2026-11-01");

    let rows = collect_tasks_overview_projection(
        &document,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::Date,
            show_completed: false,
            reference_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 30).unwrap()),
        },
    );
    let mut groups: Vec<(Group, Vec<BlockId>)> = Vec::new();
    for row in &rows {
        match row {
            ProjectionRow::GroupHeader(group) => groups.push((*group, Vec::new())),
            ProjectionRow::Task {
                source_block_id, ..
            } => groups.last_mut().unwrap().1.push(*source_block_id),
            _ => panic!("unexpected row in date grouping"),
        }
    }
    assert_eq!(
        groups,
        vec![
            (Group::Overdue, vec![overdue]),
            (Group::Today, vec![today]),
            (
                Group::Upcoming,
                vec![
                    alpha_upcoming_early,
                    day_20_upcoming,
                    day_29_upcoming,
                    alpha_upcoming_low,
                ],
            ),
            (
                Group::NoDate,
                vec![
                    day_20_high,
                    alpha_high,
                    day_29_normal,
                    day_28_first,
                    day_28_second,
                    alpha_normal,
                    beta_normal,
                    day_29_low,
                    day_28_invalid,
                    beta_ambiguous,
                ],
            ),
        ]
    );
}

#[test]
fn count_tasks_overview_statuses_counts_only_open_task_rows() {
    let page = PageKey::from_name("page");
    let rows = vec![
        TasksOverviewRow::SourcePageHeader {
            source_page_key: page.clone(),
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: BlockId::new(),
            status: TaskStatus::Todo,
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: BlockId::new(),
            status: TaskStatus::Doing,
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page,
            source_block_id: BlockId::new(),
            status: TaskStatus::Todo,
        },
    ];

    assert_eq!(count_tasks_overview_statuses(&rows), (2, 1));
}

#[test]
fn remap_tasks_overview_selection_prefers_nearest_remaining_row() {
    let page = PageKey::from_name("page");
    let a = BlockId::new();
    let b = BlockId::new();
    let c = BlockId::new();

    let previous_rows = vec![
        TasksOverviewRow::SourcePageHeader {
            source_page_key: page.clone(),
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: a,
            status: TaskStatus::Todo,
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: b,
            status: TaskStatus::Doing,
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: c,
            status: TaskStatus::Todo,
        },
    ];

    let next_rows = vec![
        TasksOverviewRow::SourcePageHeader {
            source_page_key: page.clone(),
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page.clone(),
            source_block_id: a,
            status: TaskStatus::Todo,
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page,
            source_block_id: c,
            status: TaskStatus::Todo,
        },
    ];

    assert_eq!(
        remap_tasks_overview_selection(Some(b), &previous_rows, &next_rows),
        Some(c)
    );
}

#[test]
fn remap_tasks_overview_selection_returns_none_when_no_tasks_left() {
    let page = PageKey::from_name("page");
    let selected = BlockId::new();
    let previous_rows = vec![
        TasksOverviewRow::SourcePageHeader {
            source_page_key: page.clone(),
        },
        TasksOverviewRow::TaskRow {
            source_page_key: page,
            source_block_id: selected,
            status: TaskStatus::Todo,
        },
    ];

    let next_rows = vec![];
    assert_eq!(
        remap_tasks_overview_selection(Some(selected), &previous_rows, &next_rows),
        None
    );
}

#[test]
fn parse_property_target_query_normalizes_key_and_value_targets() {
    assert_eq!(
        parse_property_target_query(" property:Status / In Progress "),
        Some(PropertyBrowseTarget::Value {
            property_key: "status".to_string(),
            property_value: "in progress".to_string(),
        })
    );
    assert_eq!(
        parse_property_target_query("PROPERTY:Tags"),
        Some(PropertyBrowseTarget::Key {
            property_key: "tags".to_string(),
        })
    );
    assert_eq!(parse_property_target_query("property:"), None);
}

#[test]
fn collect_property_key_rows_are_stable_and_sorted() {
    let mut document = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    let beta_key = PageKey::from_name("Beta");
    document.get_or_create_page("Alpha".to_string());
    document.get_or_create_page("Beta".to_string());
    document.add_property_block(&alpha_key, "status:: Closed");
    document.add_property_block(&beta_key, "status:: Open");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);

    assert_eq!(
        collect_property_key_rows(&index, "status"),
        vec![
            PropertyBrowseRow::ValueGroup {
                property_key: "status".to_string(),
                canonical_value: "closed".to_string(),
                display_value: "Closed".to_string(),
                page_count: 1,
            },
            PropertyBrowseRow::ValueGroup {
                property_key: "status".to_string(),
                canonical_value: "open".to_string(),
                display_value: "Open".to_string(),
                page_count: 1,
            },
        ]
    );
}

#[test]
fn collect_property_value_rows_return_sorted_source_pages() {
    let mut document = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    let beta_key = PageKey::from_name("Beta");
    document.get_or_create_page("Beta".to_string());
    document.get_or_create_page("Alpha".to_string());
    document.add_property_block(&beta_key, "status:: Open");
    document.add_property_block(&alpha_key, "status:: open");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);

    assert_eq!(
        collect_property_value_rows(&document, &index, "STATUS", " open "),
        vec![
            PropertyBrowseRow::SourcePage {
                page_key: alpha_key,
                display_name: "Alpha".to_string(),
            },
            PropertyBrowseRow::SourcePage {
                page_key: beta_key,
                display_name: "Beta".to_string(),
            },
        ]
    );
}

#[test]
fn remap_property_browse_row_position_clamps_to_last_row() {
    assert_eq!(remap_property_browse_row_position(0, Some(3)), None);
    assert_eq!(remap_property_browse_row_position(2, None), Some(0));
    assert_eq!(remap_property_browse_row_position(2, Some(5)), Some(1));
}

#[test]
fn pck11d_property_value_group_resolves_exact_virtual_target_read_only() {
    let mut document = Document::new();
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    document.add_property_block(&source, "Status:: In Progress");
    document.clear_all_dirty_flags();
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);
    let page_count = document.pages().count();
    let block_count = document.blocks().count();
    let view_mode = ViewMode::PropertyKeyTarget {
        property_key: "status".to_string(),
    };

    let identity = view_mode
        .selected_property_browse_row_identity(Some(0), &document, &index)
        .expect("selected value group");

    assert_eq!(
        identity.property_value_target(),
        Some(("status", "in progress"))
    );
    assert_eq!(identity.source_page_key(), None);
    assert_eq!(document.pages().count(), page_count);
    assert_eq!(document.blocks().count(), block_count);
    assert!(document.pages().all(|page| !page.dirty));
}

#[test]
fn namespace_target_rows_collect_order_validate_and_remap() {
    let mut document = Document::new();
    let namespace = PageKey::from_name("Area");
    for name in ["Area/Beta", "Area/Alpha"] {
        document.get_or_create_page(name.to_string());
    }
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);

    let rows = collect_namespace_rows(&document, &index, &namespace);
    assert!(
        matches!(&rows[0], NamespaceTagRow::NamespacePage { page_key, .. }
        if page_key == &PageKey::from_name("Area/Alpha"))
    );
    assert_eq!(
        remap_namespace_tag_row_position(rows.len(), Some(99)),
        Some(1)
    );
    assert_eq!(remap_namespace_tag_row_position(0, Some(0)), None);
    assert!(
        ViewMode::namespace_target(namespace)
            .selected_namespace_tag_row_identity(
                Some(99),
                &document,
                &index,
                BacklinksSortOrder::Alphabetical
            )
            .is_none()
    );
}

#[test]
fn tag_target_rows_collect_exact_sources_in_render_order() {
    let mut document = Document::new();
    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    for name in ["Beta", "Alpha"] {
        document.get_or_create_page(name.to_string());
    }
    let alpha_block = document.create_block_with_text("alpha #tagged");
    let beta_block = document.create_block_with_text("beta #tagged");
    document.add_root_block_to_page(&alpha, alpha_block);
    document.add_root_block_to_page(&beta, beta_block);
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);

    assert_eq!(
        collect_tag_rows(
            &document,
            &index,
            "tagged",
            BacklinksSortOrder::Alphabetical
        ),
        vec![
            NamespaceTagRow::TagSource {
                source_page_key: alpha,
                source_block_id: alpha_block
            },
            NamespaceTagRow::TagSource {
                source_page_key: beta,
                source_block_id: beta_block
            },
        ]
    );
}

#[test]
fn pck11d_property_source_page_resolves_exact_existing_page_read_only() {
    let mut document = Document::new();
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    document.add_property_block(&source, "Status:: Open");
    document.clear_all_dirty_flags();
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&document);
    let page_count = document.pages().count();
    let block_count = document.blocks().count();
    let view_mode = ViewMode::PropertyValueTarget {
        property_key: "status".to_string(),
        property_value: "open".to_string(),
    };

    let identity = view_mode
        .selected_property_browse_row_identity(Some(0), &document, &index)
        .expect("selected source page");

    assert_eq!(identity.property_value_target(), None);
    assert_eq!(identity.source_page_key(), Some(&source));
    assert_eq!(document.pages().count(), page_count);
    assert_eq!(document.blocks().count(), block_count);
    assert!(document.pages().all(|page| !page.dirty));
}
