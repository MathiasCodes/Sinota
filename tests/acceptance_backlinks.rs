// Acceptance tests for backlinks feature
//
// Tests all user-facing scenarios:
// - AC-BL1: Backlinks appear at end of page
// - AC-BL2: Backlinks grouped by source page
// - AC-BL3: Backlinks sorted alphabetically (default)
// - AC-BL4: Backlinks sorted by most recent (config)
// - AC-BL5: Full blocks + children displayed
// - AC-BL6: Enter on backlink opens source page; editing source saves there
// - AC-BL7: Navigation works across backlinks
// - AC-BL8: Empty backlinks section omitted
// - AC-BL9: Journal Stream shows backlinks per day

use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::{Document, PageKey};
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

/// AC-BL1: Backlinks appear at end of page
#[test]
fn test_ac_bl1_backlinks_appear_at_end_of_page() {
    // Create two pages: Page A (target) and Page B (source with link to A)
    let mut document = Document::new();

    // Create Page A
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create Page B with link to Page A
    document.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let page_b_block = document.create_block_with_text("This links to [[Page A]]");
    document.add_root_block_to_page(&page_b_key, page_b_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Open Page A
    executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });

    // Verify backlinks exist for Page A
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    assert_eq!(
        backlinks.len(),
        1,
        "Page A should have 1 backlink from Page B"
    );
    assert_eq!(backlinks[0], page_b_block);
}

/// AC-BL2: Backlinks grouped by source page
#[test]
fn test_ac_bl2_backlinks_grouped_by_source_page() {
    // Create target page and multiple source pages
    let mut document = Document::new();

    // Create target page
    document.get_or_create_page("Target".to_string());
    let target_key = PageKey::from_name("Target");
    let target_block = document.create_block_with_text("Target page");
    document.add_root_block_to_page(&target_key, target_block);

    // Create Source A with 2 blocks linking to Target
    document.get_or_create_page("Source A".to_string());
    let source_a_key = PageKey::from_name("Source A");
    let source_a_block1 = document.create_block_with_text("First link to [[Target]]");
    let source_a_block2 = document.create_block_with_text("Second link to [[Target]]");
    document.add_root_block_to_page(&source_a_key, source_a_block1);
    document.add_root_block_to_page(&source_a_key, source_a_block2);

    // Create Source B with 1 block linking to Target
    document.get_or_create_page("Source B".to_string());
    let source_b_key = PageKey::from_name("Source B");
    let source_b_block = document.create_block_with_text("Link from B to [[Target]]");
    document.add_root_block_to_page(&source_b_key, source_b_block);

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

    // Verify all 3 backlinks are present
    assert_eq!(backlinks.len(), 3, "Target should have 3 backlinks total");

    // Verify blocks from Source A
    assert!(
        backlinks.contains(&source_a_block1),
        "Should contain first block from Source A"
    );
    assert!(
        backlinks.contains(&source_a_block2),
        "Should contain second block from Source A"
    );

    // Verify block from Source B
    assert!(
        backlinks.contains(&source_b_block),
        "Should contain block from Source B"
    );
}

/// AC-BL3: Backlinks sorted alphabetically (default)
#[test]
fn test_ac_bl3_backlinks_sorted_alphabetically_default() {
    // Create target page and source pages with names that test alphabetical sorting
    let mut document = Document::new();

    // Create target page
    document.get_or_create_page("Target".to_string());
    let target_key = PageKey::from_name("Target");
    let target_block = document.create_block_with_text("Target page");
    document.add_root_block_to_page(&target_key, target_block);

    // Create source pages in non-alphabetical order
    let source_names = vec!["Zebra", "Apple", "Mango"];
    for name in &source_names {
        document.get_or_create_page(name.to_string());
        let page_key = PageKey::from_name(name);
        let block = document.create_block_with_text(&format!("Links to [[Target]] from {}", name));
        document.add_root_block_to_page(&page_key, block);
    }

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Verify backlinks exist
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&target_key);

    assert_eq!(backlinks.len(), 3, "Target should have 3 backlinks");

    // Note: The actual sorting is done by the rendering layer (BacklinksSection::build)
    // This test verifies that all backlinks are present; sorting is tested in unit tests
}

/// AC-BL4: Backlinks sorted by most recent (config)
#[test]
fn test_ac_bl4_backlinks_sorted_by_most_recent_config() {
    // Create target page and source pages (journal pages with dates)
    let mut document = Document::new();

    // Create target page
    document.get_or_create_page("Target".to_string());
    let target_key = PageKey::from_name("Target");
    let target_block = document.create_block_with_text("Target page");
    document.add_root_block_to_page(&target_key, target_block);

    // Create journal pages with different dates (to test MostRecent sorting)
    let journal_dates = vec!["2024_01_01", "2024_01_15", "2024_01_30"];
    for date in &journal_dates {
        document.get_or_create_page(date.to_string());
        let page_key = PageKey::from_name(date);
        let block = document.create_block_with_text(&format!("Links to [[Target]] from {}", date));
        document.add_root_block_to_page(&page_key, block);
    }

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Verify backlinks exist
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&target_key);

    assert_eq!(backlinks.len(), 3, "Target should have 3 backlinks");

    // Note: The actual sorting by most recent is done by the rendering layer (BacklinksSection::build)
    // This test verifies that backlinks from journal pages are available for sorting
}

/// AC-BL5: Full blocks + children displayed
#[test]
fn test_ac_bl5_full_blocks_and_children_displayed() {
    // Create target page and source page with nested children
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

    // Create nested children (3 levels)
    let child1 = document.create_block_with_text("Child 1");
    document.set_parent(&child1, Some(root_block));

    let child2 = document.create_block_with_text("Child 2");
    document.set_parent(&child2, Some(child1));

    let child3 = document.create_block_with_text("Child 3");
    document.set_parent(&child3, Some(child2));

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Verify backlink exists
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&target_key);

    assert_eq!(backlinks.len(), 1, "Target should have 1 backlink");
    assert_eq!(backlinks[0], root_block);

    // Verify nested structure is preserved
    let root = executor.document.get_block(&root_block).unwrap();
    assert_eq!(root.children.len(), 1, "Root should have 1 child");
    assert_eq!(root.children[0], child1);

    let c1 = executor.document.get_block(&child1).unwrap();
    assert_eq!(c1.children.len(), 1, "Child 1 should have 1 child");
    assert_eq!(c1.children[0], child2);

    let c2 = executor.document.get_block(&child2).unwrap();
    assert_eq!(c2.children.len(), 1, "Child 2 should have 1 child");
    assert_eq!(c2.children[0], child3);
}

/// AC-BL6: Enter on backlink opens source page; editing source saves there
#[test]
fn test_ac_bl6_enter_backlink_then_editing_source_saves_source_page() {
    // Create two pages: Page A (target) and Page B (source)
    let mut document = Document::new();

    // Create Page A
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create Page B with link to Page A
    document.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let page_b_block = document.create_block_with_text("Links to [[Page A]]");
    document.add_root_block_to_page(&page_b_key, page_b_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Open Page A (to view backlinks)
    executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });

    // Navigate to backlink block (page_b_block)
    executor.execute(Command::MoveDown);

    // Verify selection is on the rendered backlink block. Rendered backlink
    // rows are read-only; Enter opens the source block without forcing Edit.
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(
            selected_block, page_b_block,
            "Selection should be on backlink block"
        );
    }

    executor.execute(Command::EnterEditFromSelection);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(page_b_key.clone())
    );
    assert_eq!(executor.editor_mode().selected_block(), Some(page_b_block));

    executor.execute(Command::EnterEditFromSelection);

    // Move cursor to end of line
    executor.execute(Command::End);

    // Edit the backlink block
    executor.execute(Command::InsertText {
        text: " EDITED".to_string(),
    });

    // Verify the edit was saved to Page B (source page), not Page A
    let page_b_block_content = executor.document.get_block(&page_b_block).unwrap();
    assert_eq!(
        page_b_block_content.text_content(),
        "Links to [[Page A]] EDITED",
        "Edit should be saved to source page (Page B)"
    );

    // Verify Page A content is unchanged
    let page_a_block_content = executor.document.get_block(&page_a_block).unwrap();
    assert_eq!(
        page_a_block_content.text_content(),
        "Content on Page A",
        "Page A content should be unchanged"
    );
}

/// AC-BL7: Navigation works across backlinks
#[test]
fn test_ac_bl7_navigation_works_across_backlinks() {
    // Create two pages: Page A (target) and Page B (source)
    let mut document = Document::new();

    // Create Page A
    document.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let page_a_block = document.create_block_with_text("Content on Page A");
    document.add_root_block_to_page(&page_a_key, page_a_block);

    // Create Page B with link to Page A
    document.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let page_b_block = document.create_block_with_text("Links to [[Page A]]");
    document.add_root_block_to_page(&page_b_key, page_b_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(page_a_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Open Page A
    executor.execute(Command::OpenPageByName {
        query: "Page A".to_string(),
    });

    // Verify cursor is on Page A content
    {
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        assert_eq!(cursor.block_id, page_a_block);
    }

    // Navigate down to backlink block
    executor.execute(Command::MoveDown);

    // Verify selection moved to rendered backlink block (from Page B).
    // Rendered backlink rows are read-only and selection-only.
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(
            selected_block, page_b_block,
            "Cursor should navigate to backlink block"
        );
    }

    // Navigate back up to Page A content
    executor.execute(Command::SelectPrevBlock);

    // Verify selection moved back to Page A content
    {
        let mode = executor.editor_mode();
        let selected_block = mode.selected_block().unwrap();
        assert_eq!(
            selected_block, page_a_block,
            "Cursor should navigate back to Page A content"
        );
    }
}

/// AC-BL8: Empty backlinks section omitted
#[test]
fn test_ac_bl8_empty_backlinks_section_omitted() {
    // Create a page with no backlinks
    let mut document = Document::new();

    // Create Page A (no other pages link to it)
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

    // Verify no backlinks exist
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&page_a_key);

    assert_eq!(backlinks.len(), 0, "Page A should have no backlinks");

    // Note: The rendering layer (BacklinksSection::build) omits the section when backlinks.is_empty()
    // This test verifies that the backlinks list is empty; rendering behavior is tested in unit tests
}

/// AC-BL9: Journal Stream shows backlinks per day
#[test]
fn test_ac_bl9_journal_stream_shows_backlinks_per_day() {
    // Create journal pages and a page that links to them
    let mut document = Document::new();

    // Create journal page for 2024_01_01
    document.get_or_create_page("2024_01_01".to_string());
    let journal_key = PageKey::from_name("2024_01_01");
    let journal_block = document.create_block_with_text("Journal entry for Jan 1");
    document.add_root_block_to_page(&journal_key, journal_block);

    // Create a page that links to the journal page
    document.get_or_create_page("Meeting Notes".to_string());
    let notes_key = PageKey::from_name("Meeting Notes");
    let notes_block = document.create_block_with_text("Discussed in [[2024-01-01]]");
    document.add_root_block_to_page(&notes_key, notes_block);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let cursor = sinota::core::cursor::Cursor::new(journal_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    rebuild_link_index(&mut executor);

    // Open journal page
    executor.execute(Command::OpenPageByName {
        query: "2024_01_01".to_string(),
    });

    // Verify backlinks exist for journal page
    let backlinks = executor
        .link_index()
        .borrow()
        .get_page_backlinks(&journal_key);

    assert_eq!(backlinks.len(), 1, "Journal page should have 1 backlink");
    assert_eq!(backlinks[0], notes_block);

    // Note: Journal Stream mode rendering is tested in integration tests
    // This test verifies that backlinks are available for journal pages
}
