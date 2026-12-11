use super::*;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::view_mode::{StreamCursorContext, ViewMode};

#[test]
fn test_select_home_single_page_selects_first_block_and_restores_scroll_top() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let page_key = PageKey::from_name("default");
    let first = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    let second = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, second);
    set_selected_block(&mut executor, Some(second));

    let result = executor.execute(Command::Home);

    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(first));
    assert_eq!(result.restored_scroll_top, Some(0));
}

#[test]
fn test_select_end_moves_to_last_normal_then_last_backlink() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let target_page = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let first = document.create_block();
    let last = document.create_block();
    document.add_root_block_to_page(&target_page, first);
    document.add_root_block_to_page(&target_page, last);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let backlink = document.create_block();
    document.add_root_block_to_page(&source_page, backlink);
    document
        .get_block_mut(&backlink)
        .unwrap()
        .insert_text(0, "See [[Target]]");

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::SinglePage(target_page.clone());
    set_selected_block(&mut executor, Some(first));
    rebuild_link_index(&mut executor);

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(backlink));
}

#[test]
fn test_select_end_without_backlinks_stays_on_last_normal_on_repeat() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let page_key = PageKey::from_name("default");
    let first = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    let last = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, last);

    set_selected_block(&mut executor, Some(first));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));
}

#[test]
fn test_select_home_single_page_returns_to_first_block_from_backlinks() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let target_page = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let first = document.create_block();
    let second = document.create_block();
    document.add_root_block_to_page(&target_page, first);
    document.add_root_block_to_page(&target_page, second);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let backlink = document.create_block();
    document.add_root_block_to_page(&source_page, backlink);
    document
        .get_block_mut(&backlink)
        .unwrap()
        .insert_text(0, "See [[Target]]");

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::SinglePage(target_page.clone());
    set_selected_block(&mut executor, Some(backlink));
    rebuild_link_index(&mut executor);

    let result = executor.execute(Command::Home);

    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(first));
    assert_eq!(result.restored_scroll_top, Some(0));
}

#[test]
fn test_select_home_in_stream_returns_to_first_block_of_same_day_from_backlinks() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let day_key = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let first = document.create_block();
    let second = document.create_block();
    document.add_root_block_to_page(&day_key, first);
    document.add_root_block_to_page(&day_key, second);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let backlink = document.create_block();
    document.add_root_block_to_page(&source_page, backlink);
    document
        .get_block_mut(&backlink)
        .unwrap()
        .insert_text(0, "Reference [[2026-03-14]]");

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    executor.stream_cursor_context = StreamCursorContext::Backlinks {
        host_page_key: day_key.clone(),
    };
    set_selected_block(&mut executor, Some(backlink));
    rebuild_link_index(&mut executor);

    let result = executor.execute(Command::Home);

    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(first));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::MainContent
    );
}

#[test]
fn test_select_end_in_stream_first_press_moves_to_last_normal_block_of_same_day() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let day_key = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let first = document.create_block();
    let second = document.create_block();
    let last = document.create_block();
    document.add_root_block_to_page(&day_key, first);
    document.add_root_block_to_page(&day_key, second);
    document.add_root_block_to_page(&day_key, last);

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    set_selected_block(&mut executor, Some(first));

    let result = executor.execute(Command::End);

    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(last));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::MainContent
    );
}

#[test]
fn test_select_end_in_stream_second_press_moves_to_last_backlink_of_same_day_when_present() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let day_key = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let first = document.create_block();
    let last = document.create_block();
    document.add_root_block_to_page(&day_key, first);
    document.add_root_block_to_page(&day_key, last);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let backlink_first = document.create_block();
    let backlink_last = document.create_block();
    document.add_root_block_to_page(&source_page, backlink_first);
    document.add_root_block_to_page(&source_page, backlink_last);
    document
        .get_block_mut(&backlink_first)
        .unwrap()
        .insert_text(0, "Reference [[2026-03-14]]");
    document
        .get_block_mut(&backlink_last)
        .unwrap()
        .insert_text(0, "Another [[2026-03-14]] reference");

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    set_selected_block(&mut executor, Some(first));
    rebuild_link_index(&mut executor);

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::MainContent
    );

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(backlink_last));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::Backlinks {
            host_page_key: day_key.clone()
        }
    );
}

#[test]
fn test_select_end_in_stream_second_press_without_backlinks_stays_on_last_normal_block() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let day_key = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let first = document.create_block();
    let last = document.create_block();
    document.add_root_block_to_page(&day_key, first);
    document.add_root_block_to_page(&day_key, last);

    let cursor = Cursor::new(first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    set_selected_block(&mut executor, Some(first));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(last));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::MainContent
    );
}

#[test]
fn test_select_end_in_stream_never_jumps_to_other_day_content_or_backlinks() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let day_one_key = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let day_one_first = document.create_block();
    let day_one_last = document.create_block();
    document.add_root_block_to_page(&day_one_key, day_one_first);
    document.add_root_block_to_page(&day_one_key, day_one_last);

    let day_two_key = PageKey::from_name("2026_03_15");
    document.get_or_create_page("2026_03_15".to_string());
    let day_two_last = document.create_block();
    document.add_root_block_to_page(&day_two_key, day_two_last);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let day_one_backlink = document.create_block();
    let day_two_backlink = document.create_block();
    document.add_root_block_to_page(&source_page, day_one_backlink);
    document.add_root_block_to_page(&source_page, day_two_backlink);
    document
        .get_block_mut(&day_one_backlink)
        .unwrap()
        .insert_text(0, "Reference [[2026-03-14]]");
    document
        .get_block_mut(&day_two_backlink)
        .unwrap()
        .insert_text(0, "Reference [[2026-03-15]]");

    let cursor = Cursor::new(day_one_first, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    set_selected_block(&mut executor, Some(day_one_first));
    rebuild_link_index(&mut executor);

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(day_one_last));

    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(day_one_backlink));
    assert_ne!(executor.selected_block(), Some(day_two_last));
    assert_ne!(executor.selected_block(), Some(day_two_backlink));
    assert_eq!(
        *executor.stream_cursor_context(),
        StreamCursorContext::Backlinks {
            host_page_key: day_one_key
        }
    );
}

#[test]
fn test_select_page_up_down_moves_by_viewport_height() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let page_key = PageKey::from_name("default");

    let first = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    let second = executor.document.create_block();
    let third = executor.document.create_block();
    let fourth = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, second);
    executor.document.add_root_block_to_page(&page_key, third);
    executor.document.add_root_block_to_page(&page_key, fourth);

    executor.set_selection_jump_viewport_rows(2);
    set_selected_block(&mut executor, Some(first));

    assert!(executor.execute(Command::SelectPageDown).success);
    assert_eq!(executor.selected_block(), Some(third));

    assert!(executor.execute(Command::SelectPageUp).success);
    assert_eq!(executor.selected_block(), Some(first));
}
