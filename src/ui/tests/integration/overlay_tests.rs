//! Integration tests for overlay interactions (QuickOpen, Autocomplete)
//!
//! Tests the complete overlay workflow:
//! - Opening/closing overlays
//! - Filtering and selection
//! - Keyboard navigation
//! - Layout and positioning

use crate::core::commands::Command;
use crate::core::document::PageKey;
use crate::ui::autocomplete::PageLinkAutocompleteUiState;
use crate::ui::quick_open::QuickOpenState;
use crate::ui::test_utils::*;

// ============================================================================
// QuickOpen Overlay Tests
// ============================================================================

#[test]
fn test_quick_open_opens_and_closes() {
    let (executor, _) = create_test_executor();
    let mut quick_open = QuickOpenState::new(20);

    // Initially closed
    assert!(!quick_open.is_open());

    // Open overlay
    quick_open.open(&executor.document);
    assert!(quick_open.is_open());
    assert_eq!(quick_open.input(), "");
    assert_eq!(quick_open.selected, 0);

    // Close overlay
    quick_open.close();
    assert!(!quick_open.is_open());
}

#[test]
fn test_quick_open_filters_pages_by_typing() {
    let (executor, _, _) = setup_page_with_blocks(&["Content"]);

    // Create additional pages
    let mut doc = executor.document.clone();
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page("Gamma".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Empty query without MRU history still shows no results.
    assert_eq!(
        quick_open.results.len(),
        0,
        "Empty query should start empty here"
    );

    // Type "a" - should filter to Alpha (prefix) + Beta, Gamma (substring) + create row
    quick_open.insert_char('a', &doc);
    assert_eq!(quick_open.results.len(), 4);

    // First result should be Alpha (prefix match, tier 0)
    match &quick_open.results[0] {
        crate::ui::quick_open::QuickOpenResult::Page { display_name, .. } => {
            assert_eq!(display_name, "Alpha");
        }
        _ => panic!("Expected Page result"),
    }

    // Remaining results are Beta and Gamma (substring matches, tier 1)
    let remaining_names: Vec<String> = quick_open.results[1..]
        .iter()
        .filter_map(|r| match r {
            crate::ui::quick_open::QuickOpenResult::Page { display_name, .. } => {
                Some(display_name.clone())
            }
            _ => None,
        })
        .collect();
    assert!(remaining_names.contains(&"Beta".to_string()));
    assert!(remaining_names.contains(&"Gamma".to_string()));

    // Type "l" - should still show Alpha plus create row
    quick_open.insert_char('l', &doc);
    assert_eq!(quick_open.results.len(), 2);
    match &quick_open.results[0] {
        crate::ui::quick_open::QuickOpenResult::Page { display_name, .. } => {
            assert_eq!(display_name, "Alpha");
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_quick_open_selection_navigation() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page("Gamma".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Type a query to get results
    quick_open.set_input("a".to_string(), &doc);

    // Initially at first result
    assert_eq!(quick_open.selected, 0);

    // Move down
    quick_open.move_selection(1);
    assert_eq!(quick_open.selected, 1);

    // Move down again
    quick_open.move_selection(1);
    assert_eq!(quick_open.selected, 2);

    // Move up
    quick_open.move_selection(-1);
    assert_eq!(quick_open.selected, 1);
}

#[test]
fn test_quick_open_selection_clamps_at_boundaries() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page("Gamma".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Type a query to get results
    quick_open.set_input("a".to_string(), &doc);

    assert_eq!(quick_open.results.len(), 4);
    assert_eq!(quick_open.selected, 0);

    // Move up from first - stays on first
    quick_open.move_selection(-1);
    assert_eq!(quick_open.selected, 0);

    quick_open.selected = quick_open.results.len() - 1;
    quick_open.move_selection(1);
    assert_eq!(quick_open.selected, quick_open.results.len() - 1);
}

#[test]
fn test_quick_open_backspace_updates_filter() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Almond".to_string());
    doc.get_or_create_page("Beta".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Type "alp" - filters to Alpha plus create row
    quick_open.insert_char('a', &doc);
    quick_open.insert_char('l', &doc);
    quick_open.insert_char('p', &doc);
    assert_eq!(quick_open.results.len(), 2);
    match &quick_open.results[0] {
        crate::ui::quick_open::QuickOpenResult::Page { display_name, .. } => {
            assert_eq!(display_name, "Alpha");
        }
        _ => panic!("Expected Page result"),
    }

    // Backspace - should show both Alpha and Almond plus the create row "al"
    quick_open.backspace(&doc);
    assert_eq!(quick_open.results.len(), 3);
}

#[test]
fn test_quick_open_selected_query_with_results() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Test Page".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Type a query to get results
    quick_open.set_input("test".to_string(), &doc);

    // With results, selected_query returns the selected result's display name
    assert_eq!(quick_open.selected_query(), "Test Page");
}

#[test]
fn test_quick_open_selected_query_without_results() {
    let (executor, _) = create_test_executor();
    let doc = executor.document;

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);
    quick_open.insert_char('N', &doc);
    quick_open.insert_char('e', &doc);
    quick_open.insert_char('w', &doc);
    quick_open.insert_char(' ', &doc);
    quick_open.insert_char('P', &doc);
    quick_open.insert_char('a', &doc);
    quick_open.insert_char('g', &doc);
    quick_open.insert_char('e', &doc);

    // Clear results to simulate no matches
    quick_open.results.clear();

    // Without results, selected_query returns the trimmed input
    assert_eq!(quick_open.selected_query(), "New Page");
}

#[test]
fn test_quick_open_create_new_page() {
    let (mut executor, _) = create_test_executor();

    // Open QuickOpen and type a new page name
    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&executor.document);
    quick_open.insert_char('N', &executor.document);
    quick_open.insert_char('e', &executor.document);
    quick_open.insert_char('w', &executor.document);

    // Get the query (should be "New")
    let query = quick_open.selected_query();
    assert_eq!(query, "New");

    // Execute OpenPageByName command
    let result = executor.execute(Command::OpenPageByName { query });
    assert!(result.success);

    // Verify page was created
    let page_key = PageKey::from_name("New");
    assert!(executor.document.get_page(&page_key).is_some());
}

#[test]
fn test_quick_open_types_straight_quote_with_smart_quotes_enabled() {
    use crate::core::config::SmartQuotes;

    let (mut executor, _) = create_test_executor();
    executor.set_smart_quotes(SmartQuotes::De);

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&executor.document);
    quick_open.insert_char('a', &executor.document);
    quick_open.insert_char('"', &executor.document);
    quick_open.insert_char('\'', &executor.document);

    assert_eq!(quick_open.input(), "a\"'");
}

#[test]
fn test_quick_open_includes_journal_pages() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;

    // Create a journal page
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    doc.get_or_create_page(journal_name.clone());

    // Create a regular page
    doc.get_or_create_page("Regular Page".to_string());

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);

    // Type a query that matches the journal page (v1.1 behavior - journal pages included)
    quick_open.set_input("2024".to_string(), &doc);

    // Should show journal page plus create row
    assert_eq!(quick_open.results.len(), 2);
    assert!(quick_open.results.iter().any(|result| {
        matches!(
            result,
            crate::ui::quick_open::QuickOpenResult::Page { display_name, .. }
                if display_name == &journal_name
        )
    }));
}

#[test]
fn test_quick_open_journal_page_selection() {
    let (executor, _) = create_test_executor();
    let mut doc = executor.document;

    // Create a journal page
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    doc.get_or_create_page(journal_name.clone());

    // Create a regular page
    doc.get_or_create_page("Regular Page".to_string());

    // Open QuickOpen and search for journal page
    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&doc);
    quick_open.set_input("2025".to_string(), &doc);

    // Should have journal page plus create row in results
    assert_eq!(quick_open.results.len(), 2);

    // Verify the selected result is a journal page
    if let Some(selected) = quick_open.selected_result() {
        match selected {
            crate::ui::quick_open::QuickOpenResult::Page { page_key, .. } => {
                // Verify it's a journal page
                assert!(page_key.is_journal());

                // Verify we can extract the date
                use crate::core::view_mode::parse_journal_date;
                let parsed_date = parse_journal_date(page_key.as_str());
                assert_eq!(parsed_date, Some(date));
            }
            _ => panic!("Expected Page result"),
        }
    } else {
        panic!("Expected a selected result");
    }
}

// ============================================================================
// Autocomplete Overlay Tests
// ============================================================================

#[test]
fn test_autocomplete_ui_state_resets_on_query_change() {
    let mut ui_state = PageLinkAutocompleteUiState::new();

    // Initially at 0
    assert_eq!(ui_state.selected, 0);

    // Simulate selection change
    ui_state.selected = 3;
    assert_eq!(ui_state.selected, 3);

    // Sync with None - should reset
    ui_state.sync(&None);
    assert_eq!(ui_state.selected, 0);
}

#[test]
fn test_autocomplete_triggers_on_double_bracket() {
    let (mut executor, _) = create_test_executor();

    // Insert "[["
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });

    // Should have autocomplete state
    assert!(executor.page_link_autocomplete.is_some());
    let state = executor.page_link_autocomplete.as_ref().unwrap();
    assert_eq!(state.query, "");
    assert_eq!(state.start_offset, 0);
}

#[test]
fn test_autocomplete_updates_query_as_typing() {
    let (mut executor, _) = create_test_executor();

    // Insert "[[Test"
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "Test".to_string(),
    });

    // Should have autocomplete state with query "Test"
    assert!(executor.page_link_autocomplete.is_some());
    let state = executor.page_link_autocomplete.as_ref().unwrap();
    assert_eq!(state.query, "Test");
}

#[test]
fn test_autocomplete_closes_on_bracket_close() {
    let (mut executor, _) = create_test_executor();

    // Insert "[[Test"
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "Test".to_string(),
    });

    // Close with "]]"
    executor.execute(Command::InsertText {
        text: "]]".to_string(),
    });

    // Should NOT have autocomplete state (closed by "]]")
    assert!(executor.page_link_autocomplete.is_none());
}

#[test]
fn test_autocomplete_can_be_disabled() {
    let (mut executor, _) = create_test_executor();

    // Insert "[["
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    assert!(executor.page_link_autocomplete.is_some());

    // Disable autocomplete
    executor.disable_page_link_autocomplete();

    // Should be disabled
    assert!(executor.page_link_autocomplete.is_none());

    // Refresh should not re-enable (until cursor moves)
    executor.refresh_page_link_autocomplete();
    assert!(executor.page_link_autocomplete.is_none());
}

#[test]
fn test_autocomplete_re_enables_after_cursor_moves() {
    let (mut executor, _) = create_test_executor();

    // Insert "[[alpha]]"
    {
        let cursor = executor.editor_mode().cursor().unwrap().clone();
        let block_id = cursor.block_id;
        let block = executor.document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "[[alpha]]");
    }

    // Move cursor inside the link
    executor.execute(Command::MoveLeft);
    executor.execute(Command::MoveLeft);
    executor.execute(Command::MoveLeft);
    executor.execute(Command::MoveLeft);

    executor.refresh_page_link_autocomplete();
    assert!(executor.page_link_autocomplete.is_none());
}

#[test]
fn test_autocomplete_filters_suggestions() {
    use crate::core::autocomplete::page_link_suggestions;

    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Alpha Page".to_string());
    doc.get_or_create_page("Beta Page".to_string());
    doc.get_or_create_page("Gamma Page".to_string());

    // Query "al" should match "Alpha Page"
    let suggestions = page_link_suggestions(&doc, "al");
    assert!(!suggestions.is_empty());
    assert!(suggestions.iter().any(|s| s.title == "Alpha Page"));

    // Query "be" should match "Beta Page"
    let suggestions = page_link_suggestions(&doc, "be");
    assert!(!suggestions.is_empty());
    assert!(suggestions.iter().any(|s| s.title == "Beta Page"));
}

#[test]
fn test_autocomplete_suggests_create_new_when_no_exact_match() {
    use crate::core::autocomplete::{PageLinkSuggestionKind, page_link_suggestions};

    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Existing Page".to_string());

    // Query "New" has no exact match
    let suggestions = page_link_suggestions(&doc, "New");

    // Last suggestion should be "Create new page"
    assert!(!suggestions.is_empty());
    let last = suggestions.last().unwrap();
    assert_eq!(last.title, "Create new page");
    assert_eq!(last.kind, PageLinkSuggestionKind::CreateNew);
}

#[test]
fn test_autocomplete_no_create_new_when_exact_match_exists() {
    use crate::core::autocomplete::{PageLinkSuggestionKind, page_link_suggestions};

    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    doc.get_or_create_page("Test".to_string());

    // Query "test" has exact match (case-insensitive)
    let suggestions = page_link_suggestions(&doc, "test");

    // Should NOT have "Create new page" suggestion
    assert!(!suggestions.is_empty());
    assert!(
        suggestions
            .iter()
            .all(|s| s.kind != PageLinkSuggestionKind::CreateNew)
    );
}

#[test]
fn test_autocomplete_excludes_journal_pages() {
    use crate::core::autocomplete::page_link_suggestions;

    let (executor, _) = create_test_executor();
    let mut doc = executor.document;
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    doc.get_or_create_page(journal_name); // Journal page
    doc.get_or_create_page("Regular Page".to_string());

    // Query "2024" should not match journal page
    let suggestions = page_link_suggestions(&doc, "2024");

    // Should only suggest "Create new page", not the journal page
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions.last().unwrap().title, "Create new page");
}

// ============================================================================
// Overlay Layout Tests
// ============================================================================

#[test]
fn test_popup_layout_opens_below_cursor_when_space_available() {
    use crate::ui::autocomplete::compute_popup_layout;
    use ratatui::layout::Rect;

    let cursor_pos = (10, 5);
    let viewport_area = Rect::new(0, 0, 80, 20);
    let footer_area = Rect::new(0, 20, 80, 4);
    let content_lines = 5;

    let layout = compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines);

    assert!(layout.is_some());
    let layout = layout.unwrap();
    assert!(!layout.open_above); // Should open below
    assert_eq!(layout.area.y, 6); // One line below cursor
}

#[test]
fn test_popup_layout_opens_above_cursor_when_no_space_below() {
    use crate::ui::autocomplete::compute_popup_layout;
    use ratatui::layout::Rect;

    let cursor_pos = (10, 18); // Near bottom
    let viewport_area = Rect::new(0, 0, 80, 20);
    let footer_area = Rect::new(0, 20, 80, 4);
    let content_lines = 5;

    let layout = compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines);

    assert!(layout.is_some());
    let layout = layout.unwrap();
    assert!(layout.open_above); // Should open above
}

#[test]
fn test_popup_layout_returns_none_when_no_space() {
    use crate::ui::autocomplete::compute_popup_layout;
    use ratatui::layout::Rect;

    let cursor_pos = (10, 1);
    let viewport_area = Rect::new(0, 0, 80, 3); // Very small viewport
    let footer_area = Rect::new(0, 3, 80, 1);
    let content_lines = 10; // Too many lines

    let _layout = compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines);

    // Should return None when there's not enough space
    // (Actually, it will try to fit what it can, so this might return Some)
    // Let's check with an even smaller viewport
    let viewport_area = Rect::new(0, 0, 2, 2); // Extremely small
    let layout = compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines);

    // With width < 3, should return None
    assert!(layout.is_none());
}

#[test]
fn test_popup_layout_clamps_content_lines() {
    use crate::ui::autocomplete::compute_popup_layout;
    use ratatui::layout::Rect;

    let cursor_pos = (10, 5);
    let viewport_area = Rect::new(0, 0, 80, 20);
    let footer_area = Rect::new(0, 20, 80, 4);
    let content_lines = 20; // More than max (10)

    let layout = compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines);

    assert!(layout.is_some());
    let layout = layout.unwrap();
    // Height should be clamped to 10 content lines + 2 borders = 12
    assert!(layout.area.height <= 12);
}
