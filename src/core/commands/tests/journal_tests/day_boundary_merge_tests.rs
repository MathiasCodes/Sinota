use super::*;

// ===== JS-F2: Day boundary merge protection tests =====

#[test]
fn test_delete_backward_at_day_boundary_does_not_merge() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create two consecutive days
    let key_19 = PageKey::from_name("2025-12-19");
    let key_20 = PageKey::from_name("2025-12-20");
    document.get_or_create_page("2025-12-19".to_string());
    document.get_or_create_page("2025-12-20".to_string());

    // Add blocks to each day
    let block_19 = document.create_block();
    document.add_root_block_to_page(&key_19, block_19);
    document
        .get_block_mut(&block_19)
        .unwrap()
        .insert_text(0, "Day 19");

    let block_20 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);
    document
        .get_block_mut(&block_20)
        .unwrap()
        .insert_text(0, "Day 20");

    // Cursor at start of Dec 20's first block
    let cursor = Cursor::new(block_20, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::new(date_19, date_20),
    };

    // DeleteBackward at block start should fail (no merge across days)
    let result = executor.execute(Command::DeleteBackward);
    assert!(!result.success);

    // Both blocks should still exist with their original text
    let b19 = executor.document.get_block(&block_19).unwrap();
    let b20 = executor.document.get_block(&block_20).unwrap();
    assert_eq!(b19.text.to_string(), "Day 19");
    assert_eq!(b20.text.to_string(), "Day 20");
}

#[test]
fn test_delete_forward_at_day_boundary_does_not_merge() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create two consecutive days
    let key_19 = PageKey::from_name("2025-12-19");
    let key_20 = PageKey::from_name("2025-12-20");
    document.get_or_create_page("2025-12-19".to_string());
    document.get_or_create_page("2025-12-20".to_string());

    // Add blocks to each day
    let block_19 = document.create_block();
    document.add_root_block_to_page(&key_19, block_19);
    document
        .get_block_mut(&block_19)
        .unwrap()
        .insert_text(0, "Day 19");

    let block_20 = document.create_block();
    document.add_root_block_to_page(&key_20, block_20);
    document
        .get_block_mut(&block_20)
        .unwrap()
        .insert_text(0, "Day 20");

    // Cursor at end of Dec 19's last block
    let cursor = Cursor::new(block_19, 6); // "Day 19" has 6 bytes
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_19,
        loaded_range: DateRange::new(date_19, date_20),
    };

    // DeleteForward at block end should fail (no merge across days)
    let result = executor.execute(Command::DeleteForward);
    assert!(!result.success);

    // Both blocks should still exist
    let b19 = executor.document.get_block(&block_19).unwrap();
    let b20 = executor.document.get_block(&block_20).unwrap();
    assert_eq!(b19.text.to_string(), "Day 19");
    assert_eq!(b20.text.to_string(), "Day 20");
}

#[test]
fn test_merge_within_same_day_still_works() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create one day with two blocks
    let key_20 = PageKey::from_name("2025-12-20");
    document.get_or_create_page("2025-12-20".to_string());

    let block1 = document.create_block();
    document.add_root_block_to_page(&key_20, block1);
    document
        .get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "First");

    let block2 = document.create_block();
    document.add_root_block_to_page(&key_20, block2);
    document
        .get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Second");

    // Cursor at start of second block
    let cursor = Cursor::new(block2, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };

    // DeleteBackward should merge blocks (same day)
    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success);

    // Block1 should now contain merged text, block2 should be gone
    let b1 = executor.document.get_block(&block1).unwrap();
    assert_eq!(b1.text.to_string(), "FirstSecond");
    assert!(executor.document.get_block(&block2).is_none());
}

#[test]
fn test_jump_to_previous_day_extends_range_then_jumps_at_newest_boundary() {
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 25, 12, 0, 0).unwrap()
    }

    let mut document = Document::new();
    let date_21 = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let date_22 = NaiveDate::from_ymd_opt(2025, 12, 22).unwrap();
    let date_20 = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

    let (_, _block_20) = add_journal_page(&mut document, date_20);
    let (_, block_21) = add_journal_page(&mut document, date_21);
    let (_, block_22) = add_journal_page(&mut document, date_22);

    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_20, date_21),
    };

    let result = executor.execute(Command::JumpToPreviousDay);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block_22);

    match &executor.view_mode {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range,
        } => {
            assert_eq!(*anchor_date, date_22);
            assert!(loaded_range.contains(date_22));
        }
        _ => panic!("expected JournalStream mode"),
    }
}

#[test]
fn test_jump_to_previous_day_fails_when_no_newer_day_can_be_loaded() {
    use crate::core::view_mode::ViewMode;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 21, 12, 0, 0).unwrap()
    }

    let mut document = Document::new();
    let date_21 = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let (_, block_21) = add_journal_page(&mut document, date_21);

    let cursor = Cursor::new(block_21, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::single(date_21),
    };

    let result = executor.execute(Command::JumpToPreviousDay);
    assert!(!result.success);
    assert_eq!(cursor_block_id(&executor), block_21);
    match &executor.view_mode {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range,
        } => {
            assert_eq!(*anchor_date, date_21);
            assert_eq!(*loaded_range, DateRange::single(date_21));
        }
        _ => panic!("expected JournalStream mode"),
    }
}

#[test]
fn test_split_block_creates_block_in_same_page() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut document = Document::new();

    // Create a journal day
    let key_20 = PageKey::from_name("2025-12-20");
    document.get_or_create_page("2025-12-20".to_string());

    let block = document.create_block();
    document.add_root_block_to_page(&key_20, block);
    document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Hello World");

    // Cursor in middle of block
    let cursor = Cursor::new(block, 5); // After "Hello"
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_20,
        loaded_range: DateRange::single(date_20),
    };

    // Split block
    let result = executor.execute(Command::SplitBlock);
    assert!(result.success);

    // Both blocks should be in the same page
    let page = executor.document.get_page(&key_20).unwrap();
    assert_eq!(page.root_blocks.len(), 2);

    // Verify content split correctly
    let b1 = executor.document.get_block(&page.root_blocks[0]).unwrap();
    let b2 = executor.document.get_block(&page.root_blocks[1]).unwrap();
    assert_eq!(b1.text.to_string(), "Hello");
    assert_eq!(b2.text.to_string(), " World");
}

#[test]
fn test_move_left_across_blocks_moves_to_previous_end() {
    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");

    let block1 = document.create_block();
    {
        let block = document.get_block_mut(&block1).unwrap();
        block.text = TextBuffer::from_str("abcd");
    }

    let block2 = document.create_block();
    {
        let block = document.get_block_mut(&block2).unwrap();
        block.text = TextBuffer::from_str("xyz");
    }

    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let cursor = Cursor::new(block2, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(4);

    let result = executor.execute(Command::MoveLeft);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block1);

    let wrapped1 = executor.wrap_block_for(block1).unwrap();
    let (line, x) = wrapped1
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    assert_eq!(line, wrapped1.rows.len() - 1);
    assert!(x > 0);
    assert_eq!(cursor_preferred_x(&executor), Some(x));
}

#[test]
fn test_move_right_across_blocks_moves_to_next_start() {
    let mut document = Document::new();
    document.get_or_create_page("page".to_string());
    let page_key = PageKey::from_name("page");

    let block1 = document.create_block();
    {
        let block = document.get_block_mut(&block1).unwrap();
        block.text = TextBuffer::from_str("hi");
    }

    let block2 = document.create_block();
    {
        let block = document.get_block_mut(&block2).unwrap();
        block.text = TextBuffer::from_str("next");
    }

    document.add_root_block_to_page(&page_key, block1);
    document.add_root_block_to_page(&page_key, block2);

    let cursor = Cursor::new(block1, 2); // end of "hi"
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_wrap_width(4);

    let result = executor.execute(Command::MoveRight);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), block2);
    assert_eq!(cursor_byte_offset(&executor), 0);

    let wrapped2 = executor.wrap_block_for(block2).unwrap();
    let (_line, x) = wrapped2
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    assert_eq!(cursor_preferred_x(&executor), Some(x));
}
