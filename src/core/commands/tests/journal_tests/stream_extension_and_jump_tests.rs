use super::*;

// ============================================================================
// Unloading Tests (Initiative 53: Lazy Loading with Unloading)
// ============================================================================

#[test]
fn test_enforce_max_loaded_days_no_unload_when_under_limit() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 10 journal pages
    for i in 0..10 {
        let date = NaiveDate::from_ymd_opt(2025, 12, 1 + i).unwrap();
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 10 days loaded
    let start_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end_date = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: start_date,
        loaded_range: DateRange::new(start_date, end_date),
    };

    // Enforce max of 30 days (should not unload anything)
    let unloaded = executor.enforce_max_loaded_days(30);
    assert!(!unloaded);

    // Range should be unchanged
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.start, start_date);
        assert_eq!(loaded_range.end, end_date);
        assert_eq!(loaded_range.len(), 10);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_enforce_max_loaded_days_removes_oldest_when_cursor_in_newer_half() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 40 journal pages starting from Nov 1
    let start_date = NaiveDate::from_ymd_opt(2025, 11, 1).unwrap();
    for i in 0..40 {
        let date = start_date + chrono::Duration::days(i);
        let (_, block_id) = add_journal_page(&mut executor.document, date);

        // Place cursor in the newer half (day 30)
        if i == 29 {
            executor.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(block_id, 0),
                char_selection: None,
            };
        }
    }

    // Set up JournalStream with 40 days loaded
    let end_date = start_date + chrono::Duration::days(39);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: start_date,
        loaded_range: DateRange::new(start_date, end_date),
    };

    // Enforce max of 30 days (should remove 10 oldest days)
    let unloaded = executor.enforce_max_loaded_days(30);
    assert!(unloaded);

    // Range should have removed oldest 10 days
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.len(), 30);
        // Start should have moved forward by 10 days
        let expected_start = start_date + chrono::Duration::days(10);
        assert_eq!(loaded_range.start, expected_start);
        assert_eq!(loaded_range.end, end_date);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_enforce_max_loaded_days_removes_newest_when_cursor_in_older_half() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 40 journal pages starting from Nov 1
    let start_date = NaiveDate::from_ymd_opt(2025, 11, 1).unwrap();
    for i in 0..40 {
        let date = start_date + chrono::Duration::days(i);
        let (_, block_id) = add_journal_page(&mut executor.document, date);

        // Place cursor in the older half (day 10)
        if i == 9 {
            executor.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(block_id, 0),
                char_selection: None,
            };
        }
    }

    // Set up JournalStream with 40 days loaded
    let end_date = start_date + chrono::Duration::days(39);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: start_date,
        loaded_range: DateRange::new(start_date, end_date),
    };

    // Enforce max of 30 days (should remove 10 newest days)
    let unloaded = executor.enforce_max_loaded_days(30);
    assert!(unloaded);

    // Range should have removed newest 10 days
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.len(), 30);
        // End should have moved backward by 10 days
        let expected_end = start_date + chrono::Duration::days(29);
        assert_eq!(loaded_range.start, start_date);
        assert_eq!(loaded_range.end, expected_end);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_enforce_max_loaded_days_no_op_in_single_page_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Set up SinglePage mode
    executor.view_mode = ViewMode::SinglePage(PageKey::from_name("Test Page"));

    // Enforce max (should be no-op)
    let unloaded = executor.enforce_max_loaded_days(30);
    assert!(!unloaded);

    // Mode should be unchanged
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));
}

#[test]
fn test_extend_stream_upward_triggers_unload() {
    // Set "today" to Nov 20
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 11, 20, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Set max_loaded_days to 10
    executor.set_max_loaded_days(10);

    // Create 20 journal pages starting from Nov 1
    let start_date = NaiveDate::from_ymd_opt(2025, 11, 1).unwrap();
    for i in 0..20 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 8 days loaded (Nov 1-8)
    let end_date = start_date + chrono::Duration::days(7);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: start_date,
        loaded_range: DateRange::new(start_date, end_date),
    };

    // Place cursor in newer half (day 6)
    let cursor_date = start_date + chrono::Duration::days(5);
    let cursor_page_name = crate::core::journal::format_journal_filename(cursor_date);
    let cursor_page_key = PageKey::from_name(&cursor_page_name);
    let cursor_block = executor
        .document
        .get_page(&cursor_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(cursor_block, 0),
        char_selection: None,
    };

    // Extend upward (loads 7 more days: Nov 9-15)
    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(result.success);

    // Should have triggered unload (15 days > 10 max)
    // Upward extension preserves the newly loaded newer side, so oldest 5 days are removed.
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.len(), 10);
        // Range should be Nov 6-15 (removed Nov 1-5)
        let expected_start = start_date + chrono::Duration::days(5); // Nov 6
        let expected_end = start_date + chrono::Duration::days(14); // Nov 15
        assert_eq!(loaded_range.start, expected_start);
        assert_eq!(loaded_range.end, expected_end);
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_enforce_max_loaded_days_keeps_cursor_day_when_boundary_unload_crosses_gap() {
    use crate::core::commands::types::BoundaryDirection;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 21, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let date_01 = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let date_20 = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    add_journal_page(&mut executor.document, date_01);
    let (_, block_20) = add_journal_page(&mut executor.document, date_20);
    add_journal_page(&mut executor.document, date_21);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_01, date_21),
    };
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_20, 0),
        char_selection: None,
    };

    let unloaded =
        executor.enforce_max_loaded_days_for_boundary(5, Some(BoundaryDirection::Oldest));
    assert!(unloaded);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.start, date_01);
        assert_eq!(
            loaded_range.end, date_20,
            "boundary unload must not evict the active day from the loaded range"
        );
    } else {
        panic!("Expected JournalStream mode");
    }
}

#[test]
fn test_extend_stream_upward_does_not_create_missing_days() {
    use crate::core::view_mode::{DateRange, ViewMode};

    // Set "today" to Dec 20 so upward extension has room.
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 20, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Only Dec 10 exists.
    let date_10 = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let (page_key_10, block_10) = add_journal_page(&mut executor.document, date_10);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_10,
        loaded_range: DateRange::single(date_10),
    };
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_10, 0),
        char_selection: None,
    };

    // Extend upward by up to 7 days -> range reaches Dec 17.
    let result = executor.execute(Command::ExtendStreamUpward);
    assert!(result.success);

    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        let expected_end = NaiveDate::from_ymd_opt(2025, 12, 17).unwrap();
        assert_eq!(loaded_range.start, date_10);
        assert_eq!(loaded_range.end, expected_end);
    } else {
        panic!("Expected JournalStream mode");
    }

    // Only original page should exist; missing intermediate days must not be auto-created.
    let existing_page = executor.document.get_page(&page_key_10);
    assert!(existing_page.is_some());
    for day in 11..=17 {
        let date = NaiveDate::from_ymd_opt(2025, 12, day).unwrap();
        let page_name = crate::core::journal::format_journal_filename(date);
        assert!(
            executor.document.get_page_by_name(&page_name).is_none(),
            "Day {} should not be auto-created by upward stream extension",
            page_name
        );
    }
}

#[test]
fn test_extend_stream_downward_triggers_unload() {
    // Set "today" to Nov 30
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 11, 30, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    // Set max_loaded_days to 10
    executor.set_max_loaded_days(10);

    // Create 30 journal pages starting from Nov 1
    let start_date = NaiveDate::from_ymd_opt(2025, 11, 1).unwrap();
    for i in 0..30 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 8 days loaded (Nov 23-30)
    let range_start = start_date + chrono::Duration::days(22);
    let range_end = start_date + chrono::Duration::days(29);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: range_start,
        loaded_range: DateRange::new(range_start, range_end),
    };

    // Place cursor in older half (day 25)
    let cursor_date = start_date + chrono::Duration::days(24);
    let cursor_page_name = crate::core::journal::format_journal_filename(cursor_date);
    let cursor_page_key = PageKey::from_name(&cursor_page_name);
    let cursor_block = executor
        .document
        .get_page(&cursor_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(cursor_block, 0),
        char_selection: None,
    };

    // Extend downward (loads 7 more days: Nov 16-22)
    let result = executor.execute(Command::ExtendStreamDownward);
    assert!(result.success);

    // Should have triggered unload (15 days > 10 max)
    // Downward extension preserves the newly loaded older side, so newest 5 days are removed.
    if let ViewMode::JournalStream { loaded_range, .. } = &executor.view_mode {
        assert_eq!(loaded_range.len(), 10);
        // Range should be Nov 16-25 (removed Nov 26-30)
        let expected_start = start_date + chrono::Duration::days(15); // Nov 16
        let expected_end = start_date + chrono::Duration::days(24); // Nov 25
        assert_eq!(loaded_range.start, expected_start);
        assert_eq!(loaded_range.end, expected_end);
    } else {
        panic!("Expected JournalStream mode");
    }
}

// LL-5: Detect Cursor Proximity to Boundary tests

#[test]
fn test_is_cursor_near_boundary_detects_oldest_boundary() {
    use crate::core::commands::types::BoundaryDirection;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 10 journal pages (Dec 1-10)
    let start_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    for i in 0..10 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 7 days loaded (Dec 1-7)
    let range_start = start_date;
    let range_end = start_date + chrono::Duration::days(6);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: range_start,
        loaded_range: DateRange::new(range_start, range_end),
    };

    // Place cursor on oldest day (Dec 1), last block
    let oldest_page_name = crate::core::journal::format_journal_filename(range_start);
    let oldest_page_key = PageKey::from_name(&oldest_page_name);
    let oldest_block = executor
        .document
        .get_page(&oldest_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(oldest_block, 0),
        char_selection: None,
    };

    // Should detect proximity to oldest boundary
    let result = executor.is_cursor_near_boundary(3);
    assert_eq!(result, Some((true, BoundaryDirection::Oldest)));
}

#[test]
fn test_is_cursor_near_boundary_detects_newest_boundary() {
    use crate::core::commands::types::BoundaryDirection;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 10 journal pages (Dec 1-10)
    let start_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    for i in 0..10 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 7 days loaded (Dec 1-7)
    // Today is Dec 10, so newest (Dec 7) < today
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 10, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;

    let range_start = start_date;
    let range_end = start_date + chrono::Duration::days(6);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: range_start,
        loaded_range: DateRange::new(range_start, range_end),
    };

    // Place cursor on newest day (Dec 7), first block
    let newest_page_name = crate::core::journal::format_journal_filename(range_end);
    let newest_page_key = PageKey::from_name(&newest_page_name);
    let newest_block = executor
        .document
        .get_page(&newest_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(newest_block, 0),
        char_selection: None,
    };

    // Should detect proximity to newest boundary
    let result = executor.is_cursor_near_boundary(3);
    assert_eq!(result, Some((true, BoundaryDirection::Newest)));
}

#[test]
fn test_is_cursor_near_boundary_no_detection_in_middle() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 10 journal pages (Dec 1-10)
    let start_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    for i in 0..10 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 7 days loaded (Dec 1-7)
    let range_start = start_date;
    let range_end = start_date + chrono::Duration::days(6);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: range_start,
        loaded_range: DateRange::new(range_start, range_end),
    };

    // Place cursor in middle day (Dec 4)
    let middle_date = start_date + chrono::Duration::days(3);
    let middle_page_name = crate::core::journal::format_journal_filename(middle_date);
    let middle_page_key = PageKey::from_name(&middle_page_name);
    let middle_block = executor
        .document
        .get_page(&middle_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(middle_block, 0),
        char_selection: None,
    };

    // Should NOT detect proximity to any boundary
    let result = executor.is_cursor_near_boundary(3);
    assert_eq!(result, None);
}

#[test]
fn test_is_cursor_near_boundary_no_detection_at_today() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 7 journal pages (Dec 1-7)
    let start_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    for i in 0..7 {
        let date = start_date + chrono::Duration::days(i);
        add_journal_page(&mut executor.document, date);
    }

    // Set up JournalStream with 7 days loaded (Dec 1-7)
    // Today is Dec 7 (newest == today)
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 7, 12, 0, 0).unwrap()
    }
    executor.now_fn = fixed_now;

    let range_start = start_date;
    let range_end = start_date + chrono::Duration::days(6);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: range_start,
        loaded_range: DateRange::new(range_start, range_end),
    };

    // Place cursor on newest day (Dec 7 = today), first block
    let newest_page_name = crate::core::journal::format_journal_filename(range_end);
    let newest_page_key = PageKey::from_name(&newest_page_name);
    let newest_block = executor
        .document
        .get_page(&newest_page_key)
        .unwrap()
        .root_blocks[0];
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(newest_block, 0),
        char_selection: None,
    };

    // Should NOT detect proximity to newest boundary (already at today)
    let result = executor.is_cursor_near_boundary(3);
    assert_eq!(result, None);
}

#[test]
fn test_is_cursor_near_boundary_returns_none_in_single_page_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create a normal page
    let page_key = PageKey::from_name("Test Page");
    executor
        .document
        .get_or_create_page("Test Page".to_string());
    let block = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, block);

    // Set up SinglePage mode
    executor.view_mode = ViewMode::single_page(page_key);
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    };

    // Should return None (not in JournalStream mode)
    let result = executor.is_cursor_near_boundary(3);
    assert_eq!(result, None);
}

#[test]
fn test_check_stream_extension_for_viewport_detects_oldest_boundary() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    // "today" far enough in the future so upward extension is available if needed.
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Near bottom of viewport -> should load older days.
    let cmd =
        executor.check_stream_extension_for_viewport(87, 10, 100, Some(BoundaryDirection::Oldest));
    assert!(matches!(cmd, Some(Command::ExtendStreamDownward)));
}

#[test]
fn test_check_stream_extension_for_viewport_detects_newest_boundary() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Near top of viewport -> should load newer days.
    let cmd =
        executor.check_stream_extension_for_viewport(2, 10, 100, Some(BoundaryDirection::Newest));
    assert!(matches!(cmd, Some(Command::ExtendStreamUpward)));
}

#[test]
fn test_check_stream_extension_for_viewport_uses_boundary_hint_for_short_stream() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Entire stream fits into viewport (both boundaries "near").
    let cmd_oldest =
        executor.check_stream_extension_for_viewport(0, 30, 20, Some(BoundaryDirection::Oldest));
    assert!(matches!(cmd_oldest, Some(Command::ExtendStreamDownward)));

    let cmd_newest =
        executor.check_stream_extension_for_viewport(0, 30, 20, Some(BoundaryDirection::Newest));
    assert!(matches!(cmd_newest, Some(Command::ExtendStreamUpward)));
}

#[test]
fn test_check_stream_extension_for_viewport_does_not_fallback_to_opposite_direction() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    // newest == today -> upward extension unavailable.
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 10, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Entire stream fits: both boundaries near.
    // For explicit Newest hint (wheel up), we must not fall back to downward.
    let cmd =
        executor.check_stream_extension_for_viewport(0, 30, 20, Some(BoundaryDirection::Newest));
    assert!(cmd.is_none());
}

#[test]
fn test_check_stream_extension_for_viewport_newest_hint_ignores_oldest_boundary() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Simulate viewport near oldest boundary only.
    let cmd =
        executor.check_stream_extension_for_viewport(90, 10, 100, Some(BoundaryDirection::Newest));
    assert!(cmd.is_none());
}

#[test]
fn test_check_stream_extension_for_viewport_oldest_hint_ignores_newest_boundary() {
    use crate::core::commands::types::BoundaryDirection;
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();

    let start = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: end,
        loaded_range: DateRange::new(start, end),
    };

    // Simulate viewport near newest boundary only.
    let cmd =
        executor.check_stream_extension_for_viewport(2, 10, 100, Some(BoundaryDirection::Oldest));
    assert!(cmd.is_none());
}
