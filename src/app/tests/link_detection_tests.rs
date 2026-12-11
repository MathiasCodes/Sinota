//! Tests for link detection in statusbar (detect_link_for_statusbar, count_links_in_block, format_link_target)

use std::cell::RefCell;
use std::rc::Rc;

use crate::app::main_loop_helpers::{
    count_links_in_block, detect_link_for_statusbar, format_link_target,
};
use crate::core::commands::CommandExecutor;
use crate::core::commands::types::TableRowSelection;
use crate::core::config::LinkSchemeTable;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::LinkTarget;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;

#[test]
fn test_detect_link_edit_mode_page_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Target Page]] for details");

    // Cursor inside link (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_some());
    let info = link_info.unwrap();
    assert_eq!(info.lines, vec!["Target Page".to_string()]);
    assert_eq!(info.link_count, 1);
    assert_eq!(info.keyboard_slots, 0);
}

#[test]
fn test_detect_link_edit_mode_no_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Plain text without links");

    // Cursor at offset 5 (not in any link)
    let cursor = Cursor::new(block_id, 5);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_none());
}

#[test]
fn test_detect_link_select_mode_page_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Target Page]] for details");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);

    // Switch to Select mode
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_some());
    let info = link_info.unwrap();
    assert_eq!(info.lines, vec!["1. Target Page".to_string()]);
    assert_eq!(info.link_count, 1);
    assert_eq!(info.keyboard_slots, 1);
}

#[test]
fn test_detect_link_select_mode_no_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Plain text without links");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);

    // Switch to Select mode
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_none());
}

#[test]
fn test_detect_link_select_mode_multiple_links() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Page A]] and [[Page B]] and [[Page C]]");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);

    // Switch to Select mode
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_some());
    let info = link_info.unwrap();
    assert_eq!(
        info.lines,
        vec![
            "1. Page A".to_string(),
            "2. Page B".to_string(),
            "3. Page C".to_string()
        ]
    );
    assert_eq!(info.link_count, 3);
    assert_eq!(info.keyboard_slots, 3);
}

#[test]
fn test_detect_link_select_mode_uses_active_table_row_scope() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(
        0,
        "| Name | Link |\n| --- | --- |\n| One | [[Page A]] |\n| Two | [[Page B]] |",
    );

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.set_editor_mode(crate::core::commands::EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 1,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        }),
    });

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(link_info.lines, vec!["1. Page B".to_string()]);
    assert_eq!(link_info.link_count, 1);
    assert_eq!(link_info.keyboard_slots, 1);
}

#[test]
fn test_detect_link_select_mode_markdown_block_ref_uses_alias_label() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let target_block_id = document.create_block();
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(
        0,
        &format!("Siehe neues [Installations-Protokoll]((({target_block_id})))"),
    );

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(
        link_info.lines,
        vec!["1. Installations-Protokoll".to_string()]
    );
    assert_eq!(link_info.link_count, 1);
    assert_eq!(link_info.keyboard_slots, 1);
}

#[test]
fn test_detect_link_select_mode_markdown_empty_label_falls_back_to_target() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let target_block_id = BlockId::new();
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, &format!("Siehe []((({target_block_id})))"));

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(link_info.lines, vec![format!("1. (({}))", target_block_id)]);
}

#[test]
fn test_detect_link_http_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check https://example.com for info");

    // Cursor inside HTTP link (offset 10)
    let cursor = Cursor::new(block_id, 10);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_some());
    let info = link_info.unwrap();
    assert_eq!(info.lines, vec!["https://example.com".to_string()]);
    assert_eq!(info.link_count, 1);
    assert_eq!(info.keyboard_slots, 0);
}

#[test]
fn test_detect_link_markdown_link() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [my notes]([[Project Notes]]) for context");

    // Cursor in display text (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let link_info = detect_link_for_statusbar(&executor);
    assert!(link_info.is_some());
    let info = link_info.unwrap();
    assert_eq!(info.lines, vec!["Project Notes".to_string()]);
    assert_eq!(info.link_count, 1);
    assert_eq!(info.keyboard_slots, 0);
}

#[test]
fn test_detect_link_select_mode_markdown_http_link_shows_url_not_alias() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(
        0,
        "Siehe [Projektboard](https://example.com/board) fuer Details",
    );

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.execute(crate::core::commands::Command::EnterSelectionMode);

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(
        link_info.lines,
        vec!["1. https://example.com/board".to_string()]
    );
    assert_eq!(link_info.link_count, 1);
    assert_eq!(link_info.keyboard_slots, 1);
}

#[test]
fn test_detect_link_select_mode_backlink_context_single_page_uses_selected_backlink_text() {
    let mut document = Document::new();

    let target_page = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("target");
    document.add_root_block_to_page(&target_page, target_block);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source_block = document.create_block_with_text("[[Linked]] then [[Target]]");
    document.add_root_block_to_page(&source_page, source_block);

    let linked_page = PageKey::from_name("Linked");
    document.get_or_create_page("Linked".to_string());
    let linked_block = document.create_block_with_text("linked");
    document.add_root_block_to_page(&linked_page, linked_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::single_page(target_page);
    executor.set_editor_mode(crate::core::commands::EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(
        link_info.lines,
        vec!["1. Linked".to_string(), "2. Target".to_string()]
    );
    assert_eq!(link_info.link_count, 2);
    assert_eq!(link_info.keyboard_slots, 2);
}

#[test]
fn test_detect_link_select_mode_backlink_context_journal_stream_uses_same_gating_data() {
    let mut document = Document::new();

    let host_day = PageKey::from_name("2026_03_14");
    document.get_or_create_page("2026_03_14".to_string());
    let day_block = document.create_block_with_text("day");
    document.add_root_block_to_page(&host_day, day_block);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let source_block = document.create_block_with_text("[[Linked]] then [[2026-03-14]]");
    document.add_root_block_to_page(&source_page, source_block);

    let linked_page = PageKey::from_name("Linked");
    document.get_or_create_page("Linked".to_string());
    let linked_block = document.create_block_with_text("linked");
    document.add_root_block_to_page(&linked_page, linked_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(day_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.rebuild_link_index();
    executor.view_mode =
        ViewMode::journal_stream(chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    executor.set_stream_cursor_context(crate::core::view_mode::StreamCursorContext::Backlinks {
        host_page_key: host_day,
    });
    executor.set_editor_mode(crate::core::commands::EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let link_info = detect_link_for_statusbar(&executor).expect("link info");
    assert_eq!(
        link_info.lines,
        vec!["1. Linked".to_string(), "2. 2026-03-14".to_string()]
    );
    assert_eq!(link_info.link_count, 2);
    assert_eq!(link_info.keyboard_slots, 2);
}

#[test]
fn test_count_links_in_block() {
    // No links
    assert_eq!(
        count_links_in_block("Plain text", &LinkSchemeTable::default()),
        0
    );

    // Single link
    assert_eq!(
        count_links_in_block("See [[Page A]]", &LinkSchemeTable::default()),
        1
    );

    // Multiple links
    assert_eq!(
        count_links_in_block("See [[Page A]] and [[Page B]]", &LinkSchemeTable::default()),
        2
    );

    // Mixed link types
    assert_eq!(
        count_links_in_block(
            "See [[Page A]] and https://example.com",
            &LinkSchemeTable::default()
        ),
        2
    );

    // Markdown link counts as one
    assert_eq!(
        count_links_in_block(
            "See [link](https://example.com)",
            &LinkSchemeTable::default()
        ),
        1
    );
}

#[test]
fn test_format_link_target() {
    // Page link
    let target = LinkTarget::PageLink("My Page".to_string());
    assert_eq!(format_link_target(&target), "My Page");

    // Block reference
    let block_id = BlockId::new();
    let target = LinkTarget::BlockRef(block_id);
    assert_eq!(format_link_target(&target), format!("(({}))", block_id));

    // HTTP link
    let target = LinkTarget::HttpLink("https://example.com".to_string());
    assert_eq!(format_link_target(&target), "https://example.com");
}

const ONENOTE_TARGET: &str =
    "onenote:https://d.docs.live.net/x/Notes.one#Meeting&section-id={A}&end";

fn executor_with_block_text(
    text: &str,
    cursor_offset: usize,
    schemes: LinkSchemeTable,
) -> CommandExecutor {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block_with_text(text);
    document.add_root_block_to_page(&page_key, block_id);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, cursor_offset),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_link_schemes(schemes);
    executor.view_mode = ViewMode::single_page(page_key);
    executor
}

fn with_onenote() -> LinkSchemeTable {
    crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table
}

#[test]
fn link_target_box_shows_mailto_uri_for_bare_email_in_edit_and_select_mode() {
    let mut executor =
        executor_with_block_text("Write to max@example.com", 12, LinkSchemeTable::default());

    let edit_info = detect_link_for_statusbar(&executor).expect("edit link info");
    assert_eq!(edit_info.lines, vec!["mailto:max@example.com".to_string()]);

    executor.execute(crate::core::commands::Command::EnterSelectionMode);
    let select_info = detect_link_for_statusbar(&executor).expect("select link info");
    assert_eq!(
        select_info.lines,
        vec!["1. mailto:max@example.com".to_string()]
    );
}

#[test]
fn link_target_box_shows_full_uri_for_configured_scheme_markdown_link() {
    let text = format!("See [Meeting]({ONENOTE_TARGET})");
    let mut executor = executor_with_block_text(&text, 6, with_onenote());

    let edit_info = detect_link_for_statusbar(&executor).expect("edit link info");
    assert_eq!(edit_info.lines, vec![ONENOTE_TARGET.to_string()]);

    executor.execute(crate::core::commands::Command::EnterSelectionMode);
    let select_info = detect_link_for_statusbar(&executor).expect("select link info");
    assert_eq!(select_info.lines, vec![format!("1. {ONENOTE_TARGET}")]);
}

#[test]
fn link_target_box_shows_angle_bracket_target_without_brackets() {
    let text = "Guide [Docs](<http://host/A Guide (v2).html>) here";
    let target = "http://host/A Guide (v2).html";
    let mut executor = executor_with_block_text(text, 8, LinkSchemeTable::default());

    let edit_info = detect_link_for_statusbar(&executor).expect("edit link info");
    assert_eq!(edit_info.lines, vec![target.to_string()]);

    executor.execute(crate::core::commands::Command::EnterSelectionMode);
    let select_info = detect_link_for_statusbar(&executor).expect("select link info");
    assert_eq!(select_info.lines, vec![format!("1. {target}")]);
}
