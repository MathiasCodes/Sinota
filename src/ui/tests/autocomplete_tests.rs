use super::super::*;
use crate::core::autocomplete::{PageLinkSuggestion, PageLinkSuggestionKind, TagSuggestion};
use crate::core::commands::{
    PageLinkAutocompleteState, PropertyAutocompleteKind, PropertyAutocompleteState,
    TagAutocompleteState,
};
use crate::core::document::BlockId;
use crate::ui::autocomplete::{
    AutocompletePopupRowKind, build_page_link_popup_rows, build_simple_popup_rows,
    build_tag_popup_rows, compute_popup_layout, move_selection_wrapping,
};
use ratatui::layout::Rect;

#[test]
fn selection_resets_on_state_change() {
    let mut ui = autocomplete::PageLinkAutocompleteUiState::new();
    ui.selected = 2;
    let state = PageLinkAutocompleteState {
        block_id: BlockId::new(),
        start_offset: 0,
        query: "alpha".to_string(),
    };
    ui.sync(&Some(state.clone()));
    assert_eq!(ui.selected, 0);
    ui.selected = 1;
    ui.sync(&Some(state));
    assert_eq!(ui.selected, 1);
}

#[test]
fn selection_resets_when_state_clears() {
    let mut ui = autocomplete::PageLinkAutocompleteUiState::new();
    ui.selected = 3;
    ui.sync(&None);
    assert_eq!(ui.selected, 0);
}

#[test]
fn popup_opens_above_when_below_is_too_small() {
    let viewport = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 20,
    };
    let footer = Rect {
        x: 0,
        y: 17,
        width: 80,
        height: 3,
    };
    let cursor = (10, 16);
    let layout = compute_popup_layout(cursor, viewport, footer, 5).unwrap();
    assert!(layout.open_above);
    assert_eq!(layout.area.width, 32);
}

#[test]
fn popup_opens_below_when_space_available() {
    let viewport = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 20,
    };
    let footer = Rect {
        x: 0,
        y: 19,
        width: 80,
        height: 3,
    };
    let cursor = (10, 5);
    let layout = compute_popup_layout(cursor, viewport, footer, 2).unwrap();
    assert!(!layout.open_above);
    assert_eq!(layout.area.height, 4);
}

#[test]
fn popup_rows_insert_separator_before_create_new() {
    let suggestions = vec![
        PageLinkSuggestion {
            title: "Shell".to_string(),
            kind: PageLinkSuggestionKind::Existing,
        },
        PageLinkSuggestion {
            title: "Scripting".to_string(),
            kind: PageLinkSuggestionKind::Alias,
        },
        PageLinkSuggestion {
            title: "Create new page".to_string(),
            kind: PageLinkSuggestionKind::CreateNew,
        },
    ];

    let rows = build_page_link_popup_rows(&suggestions, 2, "Neue Seite anlegen");
    assert_eq!(rows.rows.len(), 4);
    assert_eq!(rows.selected_row, Some(3));
    assert_eq!(rows.content_lines, 4);
    assert!(matches!(
        rows.rows[2].kind,
        AutocompletePopupRowKind::Separator
    ));
    assert_eq!(rows.rows[3].text, "Neue Seite anlegen");
}

#[test]
fn popup_rows_no_separator_when_create_new_is_only_entry() {
    let suggestions = vec![PageLinkSuggestion {
        title: "Create new page".to_string(),
        kind: PageLinkSuggestionKind::CreateNew,
    }];

    let rows = build_page_link_popup_rows(&suggestions, 0, "Create new page");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.selected_row, Some(0));
    assert!(!matches!(
        rows.rows[0].kind,
        AutocompletePopupRowKind::Separator
    ));
}

#[test]
fn selection_resets_on_tag_state_change() {
    let mut ui = autocomplete::PageLinkAutocompleteUiState::new();
    ui.selected = 2;
    let state = TagAutocompleteState {
        block_id: BlockId::new(),
        start_offset: 0,
        query: "alpha".to_string(),
    };
    ui.sync_tag(&Some(state.clone()));
    assert_eq!(ui.selected, 0);
    ui.selected = 1;
    ui.sync_tag(&Some(state));
    assert_eq!(ui.selected, 1);
}

#[test]
fn selection_resets_on_property_state_change() {
    let mut ui = autocomplete::PageLinkAutocompleteUiState::new();
    ui.selected = 2;
    let state = PropertyAutocompleteState {
        block_id: BlockId::new(),
        kind: PropertyAutocompleteKind::Value,
        replace_start: 8,
        replace_end: 12,
        query: "act".to_string(),
        property_key: Some("status".to_string()),
        prefix: false,
    };
    ui.sync_property(&Some(state.clone()));
    assert_eq!(ui.selected, 0);
    ui.selected = 1;
    ui.sync_property(&Some(state));
    assert_eq!(ui.selected, 1);
}

#[test]
fn tag_popup_rows_show_new_tag_action_when_no_matches() {
    let rows = build_tag_popup_rows(&[], 0, "novel", "New tag");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.selected_row, Some(0));
    assert!(matches!(
        rows.rows[0].kind,
        AutocompletePopupRowKind::Action
    ));
    assert_eq!(rows.rows[0].text, "New tag");
}

#[test]
fn tag_popup_rows_render_known_tags_for_empty_query() {
    let suggestions = vec![
        TagSuggestion {
            tag: "alpha".to_string(),
        },
        TagSuggestion {
            tag: "beta".to_string(),
        },
    ];
    let rows = build_tag_popup_rows(&suggestions, 1, "", "New tag");
    assert_eq!(rows.rows.len(), 2);
    assert_eq!(rows.selected_row, Some(1));
    assert!(matches!(
        rows.rows[0].kind,
        AutocompletePopupRowKind::Suggestion
    ));
    assert_eq!(rows.rows[0].text, "alpha");
    assert_eq!(rows.rows[1].text, "beta");
}

#[test]
fn simple_popup_rows_render_plain_suggestions() {
    let rows = build_simple_popup_rows(&["status".to_string(), "tags".to_string()], 1);
    assert_eq!(rows.rows.len(), 2);
    assert_eq!(rows.selected_row, Some(1));
    assert!(matches!(
        rows.rows[0].kind,
        AutocompletePopupRowKind::Suggestion
    ));
    assert_eq!(rows.rows[1].text, "tags");
}

#[test]
fn move_selection_wraps_from_first_to_last_on_up() {
    let next = move_selection_wrapping(0, -1, 3);
    assert_eq!(next, 2);
}

#[test]
fn move_selection_wraps_from_last_to_first_on_down() {
    let next = move_selection_wrapping(2, 1, 3);
    assert_eq!(next, 0);
}
