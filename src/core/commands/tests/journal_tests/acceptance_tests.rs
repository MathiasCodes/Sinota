use super::*;

// ===== Acceptance Tests from spec/80-journal-model.md Section 16 =====

/// JS1 – Open Journal Stream with Sparse Days
///
/// Given: Journal pages exist for 2025-12-29, 2025-12-28, 2025-12-19, 2025-12-18, 2025-12-16
/// Today is 2025-12-31 (no file exists yet)
/// When: ToggleJournalStream
/// Then:
/// - ViewMode is JournalStream
/// - anchor_date is 2025-12-31
/// - 6 days are visible: 2025-12-31, 2025-12-29, 2025-12-28, 2025-12-19, 2025-12-18, 2025-12-16
/// - Days 2025-12-30, 2025-12-27, 2025-12-26, etc. are NOT shown (no files)
/// - Cursor is in first block of 2025-12-31
/// - loaded_range is (2025-12-16 to 2025-12-31)
#[test]
fn test_js1_open_journal_stream_with_sparse_days() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();

    // Create journal pages for sparse dates
    let dates = vec![
        "2025-12-29",
        "2025-12-28",
        "2025-12-19",
        "2025-12-18",
        "2025-12-16",
    ];
    for date_str in &dates {
        let date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").unwrap();
        add_journal_page(&mut document, date);
    }

    // Start with empty document (no cursor yet)
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.document = document;

    // Set "today" to 2025-12-31
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Toggle to JournalStream
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    // Verify ViewMode is JournalStream
    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        // anchor_date should be 2025-12-31 (today)
        let expected_anchor = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        assert_eq!(*anchor_date, expected_anchor);

        // loaded_range should span from 2025-12-16 to 2025-12-31
        let expected_start = chrono::NaiveDate::from_ymd_opt(2025, 12, 16).unwrap();
        let expected_end = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        assert_eq!(loaded_range.start, expected_start);
        assert_eq!(loaded_range.end, expected_end);

        // Verify all expected dates are in range
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 29).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 28).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 18).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 16).unwrap()));
    } else {
        panic!("Expected JournalStream mode");
    }

    // Verify 2025-12-31 page was created
    let today_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    let today_page_name = crate::core::journal::format_journal_filename(today_date);
    let today_page = executor.document.get_page_by_name(&today_page_name);
    assert!(today_page.is_some(), "Today's page should be created");

    // Verify cursor is in first block of 2025-12-31
    let today_page = today_page.unwrap();
    assert_eq!(today_page.root_blocks.len(), 1);
    assert_eq!(cursor_block_id(&executor), today_page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

/// JS2 – Today Always Shown on Stream Open
///
/// Given: No journal pages exist, Today is 2025-12-31
/// When: ToggleJournalStream
/// Then:
/// - ViewMode is JournalStream
/// - 2025-12-31 is shown (page created automatically)
/// - Cursor is in first block of 2025-12-31
/// - loaded_range is (2025-12-31 to 2025-12-31)
#[test]
fn test_js2_today_always_shown_on_stream_open() {
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set "today" to 2025-12-31
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Toggle to JournalStream (no pages exist yet)
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    // Verify ViewMode is JournalStream
    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        // anchor_date should be 2025-12-31 (today)
        let expected_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        assert_eq!(*anchor_date, expected_date);

        // loaded_range should be single day (2025-12-31 to 2025-12-31)
        assert_eq!(loaded_range.start, expected_date);
        assert_eq!(loaded_range.end, expected_date);
    } else {
        panic!("Expected JournalStream mode");
    }

    // Verify 2025-12-31 page was created
    let today_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    let today_page_name = crate::core::journal::format_journal_filename(today_date);
    let today_page = executor.document.get_page_by_name(&today_page_name);
    assert!(today_page.is_some(), "Today's page should be created");

    // Verify cursor is in first block of 2025-12-31
    let today_page = today_page.unwrap();
    assert_eq!(today_page.root_blocks.len(), 1);
    assert_eq!(cursor_block_id(&executor), today_page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

/// JS6 – Lazy Load on Downward Navigation
///
/// Given: In Journal Stream with 2025-12-31, 2025-12-29, 2025-12-28 loaded
/// Journal pages exist for 2025-12-19, 2025-12-18, 2025-12-16, 2025-12-15, 2025-12-14
/// Cursor at last block of 2025-12-28 (oldest loaded day)
/// When: ExtendStreamDownward (triggered by navigation)
/// Then:
/// - Next 7 days with files are loaded: 2025-12-19, 2025-12-18, 2025-12-16, 2025-12-15, 2025-12-14, ...
/// - loaded_range.start extends to include newly loaded days
/// - Previously loaded days remain loaded
#[test]
fn test_js6_lazy_load_on_downward_navigation() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create initial loaded pages
    let mut block_28: Option<BlockId> = None;
    for date_str in &["2025-12-31", "2025-12-29", "2025-12-28"] {
        let date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").unwrap();
        let (_key, block) = add_journal_page(&mut document, date);
        if date_str == &"2025-12-28" {
            block_28 = Some(block);
        }
    }
    let block_28 = block_28.expect("Missing 2025-12-28 block");

    // Create older pages that will be lazy-loaded
    for date_str in &[
        "2025-12-19",
        "2025-12-18",
        "2025-12-16",
        "2025-12-15",
        "2025-12-14",
        "2025-12-13",
        "2025-12-12",
    ] {
        let date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").unwrap();
        add_journal_page(&mut document, date);
    }

    let cursor = Cursor::new(block_28, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    // Set up JournalStream mode with initial loaded range
    let date_28 = chrono::NaiveDate::from_ymd_opt(2025, 12, 28).unwrap();
    let date_31 = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_31,
        loaded_range: DateRange::new(date_28, date_31),
    };

    // Set "today" to 2025-12-31
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Execute ExtendStreamDownward
    let result = executor.execute(Command::ExtendStreamDownward);
    assert!(result.success);

    // Verify loaded_range extended to include older days
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        // Should now include at least 7 more entries
        // The oldest should be around 2025-12-12 or 2025-12-13
        let date_12 = chrono::NaiveDate::from_ymd_opt(2025, 12, 12).unwrap();
        assert!(loaded_range.contains(date_12), "Should contain 2025-12-12");

        // Original dates should still be loaded
        assert!(
            loaded_range.contains(date_28),
            "Should still contain 2025-12-28"
        );
        assert!(
            loaded_range.contains(date_31),
            "Should still contain 2025-12-31"
        );

        // New dates should be loaded
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 18).unwrap()));
        assert!(loaded_range.contains(chrono::NaiveDate::from_ymd_opt(2025, 12, 16).unwrap()));
    } else {
        panic!("Expected JournalStream mode");
    }
}

/// JS8 – Toggle Stream Mode Re-determines Today
///
/// Given: Viewing single page 2025-12-29, System date changes to 2025-12-31 (simulated)
/// When: ToggleJournalStream
/// Then:
/// - anchor_date is 2025-12-31 (newly determined)
/// - 2025-12-31 is shown at top of stream
/// - Cursor is in first block of 2025-12-31
#[test]
fn test_js8_toggle_stream_mode_redetermines_today() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();

    // Create page for 2025-12-29
    let (key_29, block_29) = add_journal_page(
        &mut document,
        NaiveDate::from_ymd_opt(2025, 12, 29).unwrap(),
    );

    let cursor = Cursor::new(block_29, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::SinglePage(key_29.clone());

    // Set "today" to 2025-12-31 (simulating system date change)
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Toggle to JournalStream
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    // Verify anchor_date is 2025-12-31 (newly determined today)
    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        let expected_today = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        assert_eq!(
            *anchor_date, expected_today,
            "anchor_date should be newly determined today"
        );

        // Verify 2025-12-31 is in loaded range
        assert!(
            loaded_range.contains(expected_today),
            "Today should be in loaded range"
        );
    } else {
        panic!("Expected JournalStream mode");
    }

    // Verify 2025-12-31 page was created
    let today_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    let today_page_name = crate::core::journal::format_journal_filename(today_date);
    let today_page = executor.document.get_page_by_name(&today_page_name);
    assert!(today_page.is_some(), "Today's page should be created");

    // Verify cursor is in first block of 2025-12-31
    let today_page = today_page.unwrap();
    assert_eq!(cursor_block_id(&executor), today_page.root_blocks[0]);
}

/// JS10 – No Future Days Shown
///
/// Given: Journal pages exist for 2025-12-31, 2026-01-01, 2026-01-02
/// Today is 2025-12-31
/// When: ToggleJournalStream
/// Then:
/// - Only 2025-12-31 is shown
/// - 2026-01-01 and 2026-01-02 are NOT shown (future dates)
#[test]
fn test_js10_no_future_days_shown() {
    use crate::core::view_mode::ViewMode;

    let mut document = Document::new();

    // Create journal pages including future dates
    for date_str in &["2025-12-31", "2026-01-01", "2026-01-02"] {
        let date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").unwrap();
        add_journal_page(&mut document, date);
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.document = document;

    // Set "today" to 2025-12-31
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Toggle to JournalStream
    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);

    // Verify only 2025-12-31 is in loaded range (no future dates)
    if let ViewMode::JournalStream {
        anchor_date,
        loaded_range,
    } = &executor.view_mode
    {
        let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        let future_1 = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let future_2 = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();

        // anchor_date should be today
        assert_eq!(*anchor_date, today);

        // Today should be in range
        assert!(
            loaded_range.contains(today),
            "Today should be in loaded range"
        );

        // Future dates should NOT be in range
        assert!(
            !loaded_range.contains(future_1),
            "2026-01-01 should NOT be in loaded range"
        );
        assert!(
            !loaded_range.contains(future_2),
            "2026-01-02 should NOT be in loaded range"
        );

        // loaded_range.end should not exceed today
        assert!(
            loaded_range.end <= today,
            "loaded_range.end should not exceed today"
        );
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_jump_to_today_and_edit_in_journal_stream() {
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let today = executor.today_date();

    // Create a journal page for yesterday
    let yesterday = today - chrono::Duration::days(1);
    let (_yesterday_key, yesterday_block) = add_journal_page(&mut executor.document, yesterday);

    // Switch to JournalStream mode
    executor.view_mode = ViewMode::journal_stream(yesterday);
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(yesterday_block, 0),
        char_selection: None,
    };

    // Execute JumpToTodayAndEdit
    let result = executor.execute(Command::JumpToTodayAndEdit);
    assert!(result.success);

    // Should be in Edit mode
    assert!(matches!(executor.editor_mode, EditorMode::Edit { .. }));

    // Cursor should be in today's page
    let cursor_block = cursor_block_id(&executor);
    let page = executor.document.find_page_of_block(&cursor_block).unwrap();
    let expected_page_name = crate::core::journal::format_journal_filename(today);
    assert_eq!(page.key.as_str(), expected_page_name);

    // Cursor should be at start of first block
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_jump_to_today_and_edit_creates_block_if_empty() {
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let today = executor.today_date();

    // Create today's page but with no blocks
    let today_filename = crate::core::journal::format_journal_filename(today);
    let today_key = PageKey::from_name(&today_filename);
    let display_name = format_journal_display_name(today, JOURNAL_DISPLAY_TEMPLATE);
    executor
        .document
        .get_or_create_page_with_key(today_key.clone(), display_name);

    // Switch to JournalStream mode
    executor.view_mode = ViewMode::journal_stream(today);
    executor.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    // Execute JumpToTodayAndEdit
    let result = executor.execute(Command::JumpToTodayAndEdit);
    assert!(result.success);

    // Should be in Edit mode
    assert!(matches!(executor.editor_mode, EditorMode::Edit { .. }));

    // Today's page should now have one block
    let page = executor.document.get_page(&today_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);

    // Cursor should be at start of that block
    let cursor_block = cursor_block_id(&executor);
    assert_eq!(cursor_block, page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_jump_to_today_and_edit_replaces_range() {
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let today = executor.today_date();

    // Create journal pages for a large date range (730 days ago to yesterday)
    let far_past = today - chrono::Duration::days(730);
    let yesterday = today - chrono::Duration::days(1);

    // Create pages at far_past, yesterday, and a few in between
    let (_far_past_key, far_past_block) = add_journal_page(&mut executor.document, far_past);
    let _day_minus_365 =
        add_journal_page(&mut executor.document, today - chrono::Duration::days(365));
    let _day_minus_180 =
        add_journal_page(&mut executor.document, today - chrono::Duration::days(180));
    let _yesterday = add_journal_page(&mut executor.document, yesterday);

    // Switch to JournalStream mode with large loaded_range (far_past to yesterday)
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: far_past,
        loaded_range: crate::core::view_mode::DateRange::new(far_past, yesterday),
    };
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(far_past_block, 0),
        char_selection: None,
    };

    // Verify initial range is large (730 days)
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        let initial_days = (loaded_range.end - loaded_range.start).num_days() + 1;
        assert!(
            initial_days > 700,
            "Initial range should be large (730 days)"
        );
    }

    // Execute JumpToTodayAndEdit
    let result = executor.execute(Command::JumpToTodayAndEdit);
    assert!(result.success);

    // Verify range was REPLACED (not extended) with fresh 7-day range
    if let ViewMode::JournalStream {
        loaded_range,
        anchor_date,
    } = &executor.view_mode
    {
        // Anchor should be today
        assert_eq!(*anchor_date, today);

        // Range end should be today
        assert_eq!(loaded_range.end, today);

        // Range should contain at most 7 days (today + 6 most recent files)
        let days_loaded = (loaded_range.end - loaded_range.start).num_days() + 1;
        assert!(
            days_loaded <= 7,
            "Range should be at most 7 days, got {}",
            days_loaded
        );

        // Range should NOT extend back to far_past
        assert!(
            loaded_range.start > far_past,
            "Range should not include far past"
        );
    } else {
        panic!("Expected JournalStream mode");
    }

    // Cursor should be in today's page
    let cursor_block = cursor_block_id(&executor);
    let page = executor.document.find_page_of_block(&cursor_block).unwrap();
    let expected_page_name = crate::core::journal::format_journal_filename(today);
    assert_eq!(page.key.as_str(), expected_page_name);
}

#[test]
fn test_jump_to_today_and_edit_no_op_in_single_page() {
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create a regular page
    let page_key = PageKey::from_name("test-page");
    executor
        .document
        .get_or_create_page("test-page".to_string());
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);

    // Stay in SinglePage mode
    executor.view_mode = ViewMode::SinglePage(page_key.clone());
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    };

    // Execute JumpToTodayAndEdit - should fail (no-op)
    let result = executor.execute(Command::JumpToTodayAndEdit);
    assert!(!result.success);

    // Should still be in SinglePage mode
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));

    // Cursor should be unchanged
    assert_eq!(cursor_block_id(&executor), block);
}

#[test]
fn test_open_journal_at_date_from_single_page() {
    use crate::core::journal::format_journal_filename;
    use crate::core::view_mode::ViewMode;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();

    // Start in SinglePage mode
    let page_key = {
        let page = executor
            .document
            .get_or_create_page("Test Page".to_string());
        page.key.clone()
    };
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);
    executor.view_mode = ViewMode::SinglePage(page_key.clone());
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    };

    // Execute OpenJournalAtDate
    let result = executor.execute(Command::OpenJournalAtDate { date });
    assert!(result.success);

    // Should switch to JournalStream mode
    match &executor.view_mode {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range,
        } => {
            assert_eq!(*anchor_date, date);
            assert_eq!(loaded_range.start, date);
            assert_eq!(loaded_range.end, date);
        }
        _ => panic!("Expected JournalStream mode"),
    }

    // Should create journal page and move cursor to first block
    let page_name = format_journal_filename(date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(cursor_block_id(&executor), page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_journal_at_date_from_journal_stream() {
    use crate::core::journal::format_journal_filename;
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create initial journal page
    let initial_date = NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();
    let (_initial_key, initial_block) = add_journal_page(&mut executor.document, initial_date);

    // Start in JournalStream mode
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: initial_date,
        loaded_range: DateRange::single(initial_date),
    };
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(initial_block, 0),
        char_selection: None,
    };

    // Jump to a different date
    let target_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let result = executor.execute(Command::OpenJournalAtDate { date: target_date });
    assert!(result.success);

    // Should stay in JournalStream mode with extended range
    match &executor.view_mode {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range,
        } => {
            assert_eq!(*anchor_date, target_date);
            assert_eq!(loaded_range.start, initial_date);
            assert_eq!(loaded_range.end, target_date);
        }
        _ => panic!("Expected JournalStream mode"),
    }

    // Should create target page and move cursor to first block
    let page_name = format_journal_filename(target_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(cursor_block_id(&executor), page.root_blocks[0]);
    assert_eq!(cursor_byte_offset(&executor), 0);
}
