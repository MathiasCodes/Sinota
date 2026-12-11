// Integration tests for backlinks edge cases
//
// Tests edge cases and error scenarios:
// - No backlinks (section omitted)
// - Self-references (page links to itself)
// - Circular references (A→B, B→A)
// - Orphaned blocks (block not in any page)
// - Large number of backlinks (100+)
// - Backlinks with deeply nested children

use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn test_no_backlinks_section_omitted() {
    // Create a page with no backlinks
    let mut document = Document::new();
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Open Page A
    executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });

    // Get backlinks for Page A
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    // Verify no backlinks
    assert!(backlinks.is_empty(), "Page A should have no backlinks");
}

#[test]
fn test_self_reference() {
    // Create a page that links to itself
    let mut document = Document::new();
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("This page links to [[Page A]]");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Get backlinks for Page A
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    // Verify Page A has a backlink to itself
    assert_eq!(backlinks.len(), 1, "Page A should have 1 backlink (itself)");
    assert_eq!(
        backlinks[0], page_a_block,
        "Backlink should be the block on Page A"
    );
}

#[test]
fn test_circular_references() {
    // Create two pages that link to each other
    let mut document = Document::new();

    // Page A links to Page B
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Page A links to [[Page B]]");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Page B links to Page A
    document.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let page_b_block = document.create_block_with_text("Page B links to [[Page A]]");
    document.add_root_block_to_page(&page_b_key, page_b_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Get backlinks for Page A
    let backlinks_a = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    // Get backlinks for Page B
    let backlinks_b = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_b_key);

    // Verify circular references
    assert_eq!(
        backlinks_a.len(),
        1,
        "Page A should have 1 backlink (from Page B)"
    );
    assert_eq!(backlinks_a[0], page_b_block);

    assert_eq!(
        backlinks_b.len(),
        1,
        "Page B should have 1 backlink (from Page A)"
    );
    assert_eq!(backlinks_b[0], page_a_block);
}

#[test]
fn test_large_number_of_backlinks() {
    // Create a page with 100+ backlinks
    let mut document = Document::new();

    // Create target page
    document.get_or_create_page("Target".to_string());
    let target_key = PageKey::from_name("Target");
    let target_block = document.create_block_with_text("Target page");
    document.add_root_block_to_page(&target_key, target_block);

    // Create 150 pages that link to Target
    for i in 0..150 {
        let page_name = format!("Source {}", i);
        document.get_or_create_page(page_name.clone());
        let page_key = PageKey::from_name(&page_name);
        let block = document.create_block_with_text(&format!("Links to [[Target]] from {}", i));
        document.add_root_block_to_page(&page_key, block);
    }

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Get backlinks for Target
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&target_key);

    // Verify all 150 backlinks are present
    assert_eq!(backlinks.len(), 150, "Target should have 150 backlinks");
}

#[test]
fn test_orphaned_blocks() {
    // Create a block that's not in any page's root_blocks
    let mut document = Document::new();

    // Create a page
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Normal block on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create an orphaned block (not added to any page's root_blocks)
    let orphaned_block = document.create_block_with_text("Links to [[Page A]]");

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Get backlinks for Page A
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    // Verify orphaned block appears in backlinks (it exists in document.blocks)
    assert_eq!(
        backlinks.len(),
        1,
        "Orphaned block should still appear in backlinks (exists in document.blocks)"
    );
    assert_eq!(backlinks[0], orphaned_block);
}

#[test]
fn test_backlinks_with_deeply_nested_children() {
    // Create a page with a backlink that has deeply nested children
    let mut document = Document::new();

    // Create target page
    document.get_or_create_page("Target".to_string());
    let target_key = PageKey::from_name("Target");
    let target_block = document.create_block_with_text("Target page");
    document.add_root_block_to_page(&target_key, target_block);

    // Create source page with nested structure
    document.get_or_create_page("Source".to_string());
    let source_key = PageKey::from_name("Source");

    // Create root block that links to Target
    let root_block = document.create_block_with_text("Links to [[Target]]");
    document.add_root_block_to_page(&source_key, root_block);

    // Create nested children (5 levels deep)
    let mut parent_id = root_block;
    for i in 1..=5 {
        let child = document.create_block_with_text(&format!("Child level {}", i));
        document.set_parent(&child, Some(parent_id));
        parent_id = child;
    }

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Get backlinks for Target
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&target_key);

    // Verify backlink exists
    assert_eq!(backlinks.len(), 1, "Target should have 1 backlink");
    assert_eq!(backlinks[0], root_block);

    // Verify nested structure is preserved
    let root = executor.document.get_block(&root_block).unwrap();
    assert_eq!(root.children.len(), 1, "Root should have 1 child");

    // Verify 5 levels of nesting
    let mut current_id = root.children[0];
    for i in 1..=5 {
        let block = executor.document.get_block(&current_id).unwrap();
        assert_eq!(
            block.text_content(),
            format!("Child level {}", i),
            "Child level {} should exist",
            i
        );
        if i < 5 {
            assert_eq!(block.children.len(), 1, "Level {} should have 1 child", i);
            current_id = block.children[0];
        } else {
            assert_eq!(block.children.len(), 0, "Level 5 should have no children");
        }
    }
}

#[test]
fn test_backlinks_in_both_view_modes() {
    // Test backlinks in Single Page mode and Journal Stream mode
    let mut document = Document::new();

    // Create a regular page
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create a journal page that links to Page A
    document.get_or_create_page("2026_01_23".to_string());
    let journal_key = PageKey::from_name("2026_01_23");
    let journal_block = document.create_block_with_text("Journal entry links to [[Page A]]");
    document.add_root_block_to_page(&journal_key, journal_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Test in Single Page mode
    executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });

    // Get backlinks in Single Page mode
    let backlinks_single = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    assert_eq!(
        backlinks_single.len(),
        1,
        "Page A should have 1 backlink in Single Page mode"
    );

    // Switch to Journal Stream mode
    executor.execute(Command::OpenTodayJournal);

    // Backlinks should still be available in Journal Stream mode
    let backlinks_journal = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    assert_eq!(
        backlinks_journal.len(),
        1,
        "Page A should have 1 backlink in Journal Stream mode"
    );
}
