use super::*;

// ============================================================================
// Auto-trigger tests (LL-6, LL-7)
// ============================================================================

#[test]
fn test_auto_trigger_loads_older_days_when_near_oldest_boundary() {
    use crate::core::view_mode::{DateRange, ViewMode};

    // Create document with journal pages for Dec 20-21
    let mut document = Document::new();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let (_, _block_21) = add_journal_page(&mut document, date_21);
    let (_, block_20) = add_journal_page(&mut document, date_20);

    // Create older journal files (Dec 19, 18, 17, 16, 15, 14, 13)
    for day in (13..=19).rev() {
        let date = chrono::NaiveDate::from_ymd_opt(2025, 12, day).unwrap();
        add_journal_page(&mut document, date);
    }

    // Start with cursor on last block of oldest day (Dec 20)
    let cursor = Cursor::new(block_20, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    executor.set_wrap_width(80);

    // Set up JournalStream mode with only Dec 20-21 loaded
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_20, date_21),
    };

    // Verify initial range
    let initial_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
        _ => panic!("Expected JournalStream mode"),
    };
    assert_eq!(initial_range.start, date_20);
    assert_eq!(initial_range.end, date_21);

    // Trigger auto-extension (cursor is on oldest day, so should load older days)
    let extended = executor.auto_trigger_stream_extension();
    assert!(extended, "Should have triggered extension");

    // Verify range was extended downward (older days loaded)
    let new_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range,
        _ => panic!("Expected JournalStream mode"),
    };
    assert!(new_range.start < date_20, "Should have loaded older days");
    assert_eq!(new_range.end, date_21, "End should not change");
}

#[test]
fn test_auto_trigger_loads_newer_days_when_near_newest_boundary() {
    use crate::core::view_mode::{DateRange, ViewMode};

    // Create document with journal pages for Dec 15-16
    let mut document = Document::new();
    let date_16 = chrono::NaiveDate::from_ymd_opt(2025, 12, 16).unwrap();
    let date_15 = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let (_, block_16) = add_journal_page(&mut document, date_16);
    let (_, _block_15) = add_journal_page(&mut document, date_15);

    // Start with cursor on first block of newest day (Dec 16)
    let cursor = Cursor::new(block_16, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    executor.set_wrap_width(80);

    // Set up JournalStream mode with only Dec 15-16 loaded
    // Set "today" to Dec 25 so we can load newer days
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 25, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_16,
        loaded_range: DateRange::new(date_15, date_16),
    };

    // Verify initial range
    let initial_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
        _ => panic!("Expected JournalStream mode"),
    };
    assert_eq!(initial_range.start, date_15);
    assert_eq!(initial_range.end, date_16);

    // Trigger auto-extension (cursor is on newest day, so should load newer days)
    let extended = executor.auto_trigger_stream_extension();
    assert!(extended, "Should have triggered extension");

    // Verify range was extended upward (newer days loaded)
    let new_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range,
        _ => panic!("Expected JournalStream mode"),
    };
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 25).unwrap();
    assert_eq!(new_range.start, date_15, "Start should not change");
    assert!(new_range.end > date_16, "Should have loaded newer days");
    assert!(new_range.end <= today, "Should not load beyond today");
}

#[test]
fn test_auto_trigger_no_infinite_loop_when_no_more_days() {
    use crate::core::view_mode::{DateRange, ViewMode};

    // Create document with only one journal page (Dec 20)
    let mut document = Document::new();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let (_, block_20) = add_journal_page(&mut document, date_20);

    // Start with cursor on the only block
    let cursor = Cursor::new(block_20, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    executor.set_wrap_width(80);

    // Set up JournalStream mode with only Dec 20 loaded
    // Set "today" to Dec 20 so we can't load newer days
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 20, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };

    // Verify initial range
    let initial_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
        _ => panic!("Expected JournalStream mode"),
    };
    assert_eq!(initial_range.start, date_20);
    assert_eq!(initial_range.end, date_20);

    // Trigger auto-extension multiple times
    // Should not extend because:
    // 1. No older days exist
    // 2. Can't load beyond today (which is Dec 20)
    for _ in 0..5 {
        let extended = executor.auto_trigger_stream_extension();
        assert!(!extended, "Should not extend when no more days available");

        // Verify range didn't change
        let current_range = match &executor.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => loaded_range,
            _ => panic!("Expected JournalStream mode"),
        };
        assert_eq!(current_range.start, date_20);
        assert_eq!(current_range.end, date_20);
    }
}

#[test]
fn test_auto_trigger_no_extension_when_not_near_boundary() {
    use crate::core::view_mode::{DateRange, ViewMode};

    // Create document with journal pages for Dec 15-21 (7 days)
    let mut document = Document::new();
    let mut blocks = Vec::new();
    for day in 15..=21 {
        let date = chrono::NaiveDate::from_ymd_opt(2025, 12, day).unwrap();
        let (_, block) = add_journal_page(&mut document, date);
        blocks.push((day, block));
    }

    // Start with cursor on middle day (Dec 18)
    let block_18 = blocks.iter().find(|(d, _)| *d == 18).unwrap().1;
    let cursor = Cursor::new(block_18, 0);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    executor.set_wrap_width(80);

    // Set up JournalStream mode with all days loaded
    let date_15 = chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_15, date_21),
    };

    // Verify initial range
    let initial_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range.clone(),
        _ => panic!("Expected JournalStream mode"),
    };

    // Trigger auto-extension (cursor is in middle, not near any boundary)
    let extended = executor.auto_trigger_stream_extension();
    assert!(!extended, "Should not extend when not near boundary");

    // Verify range didn't change
    let current_range = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range,
        _ => panic!("Expected JournalStream mode"),
    };
    assert_eq!(*current_range, initial_range);
}

#[test]
fn test_auto_trigger_loads_older_days_from_visible_oldest_when_range_start_is_gap() {
    use crate::core::view_mode::{DateRange, ViewMode};

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 21, 12, 0, 0).unwrap()
    }

    let mut document = Document::new();
    let date_01 = chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    add_journal_page(&mut document, date_01);
    let (_, block_20) = add_journal_page(&mut document, date_20);
    add_journal_page(&mut document, date_21);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_20, 0),
        link_index,
        1000,
    );
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(
            chrono::NaiveDate::from_ymd_opt(2025, 12, 17).unwrap(),
            date_21,
        ),
    };

    let extended = executor.auto_trigger_stream_extension();
    assert!(
        extended,
        "visible oldest page should still trigger downward loading"
    );

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.start, date_01);
        assert_eq!(loaded_range.end, date_21);
    } else {
        panic!("Expected JournalStream mode");
    }
}
