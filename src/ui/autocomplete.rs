// Autocomplete UI state helpers
//
// Responsibilities:
// - Track selection for page link autocomplete popup
// - Reset selection when the active query span changes

use crate::core::autocomplete::{PageLinkSuggestion, PageLinkSuggestionKind, TagSuggestion};
use crate::core::commands::{
    PageLinkAutocompleteState, PropertyAutocompleteState, TagAutocompleteState,
};
use crate::core::document::BlockId;
use ratatui::layout::Rect;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AutocompleteSessionKey {
    kind: AutocompleteSessionKind,
    block_id: BlockId,
    start_offset: usize,
    query: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AutocompleteSessionKind {
    PageLink,
    Property,
    Tag,
}

#[derive(Debug)]
pub struct PageLinkAutocompleteUiState {
    pub selected: usize,
    last_state: Option<AutocompleteSessionKey>,
}

impl PageLinkAutocompleteUiState {
    pub fn new() -> Self {
        PageLinkAutocompleteUiState {
            selected: 0,
            last_state: None,
        }
    }

    pub fn sync(&mut self, state: &Option<PageLinkAutocompleteState>) {
        let state = state.as_ref().map(|state| AutocompleteSessionKey {
            kind: AutocompleteSessionKind::PageLink,
            block_id: state.block_id,
            start_offset: state.start_offset,
            query: state.query.clone(),
        });
        self.sync_session(state);
    }

    pub fn sync_tag(&mut self, state: &Option<TagAutocompleteState>) {
        let state = state.as_ref().map(|state| AutocompleteSessionKey {
            kind: AutocompleteSessionKind::Tag,
            block_id: state.block_id,
            start_offset: state.start_offset,
            query: state.query.clone(),
        });
        self.sync_session(state);
    }

    pub fn sync_property(&mut self, state: &Option<PropertyAutocompleteState>) {
        let state = state.as_ref().map(|state| AutocompleteSessionKey {
            kind: AutocompleteSessionKind::Property,
            block_id: state.block_id,
            start_offset: state.replace_start,
            query: state.query.clone(),
        });
        self.sync_session(state);
    }

    fn sync_session(&mut self, state: Option<AutocompleteSessionKey>) {
        if state.is_none() {
            self.selected = 0;
            self.last_state = None;
            return;
        }
        if self.last_state != state {
            self.selected = 0;
            self.last_state = state;
        }
    }
}

impl Default for PageLinkAutocompleteUiState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupLayout {
    pub area: Rect,
    pub open_above: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutocompletePopupRowKind {
    Suggestion,
    AliasSuggestion,
    Action,
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompletePopupRow {
    pub text: String,
    pub kind: AutocompletePopupRowKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompletePopupRows {
    pub rows: Vec<AutocompletePopupRow>,
    pub selected_row: Option<usize>,
    pub content_lines: usize,
}

pub fn build_page_link_popup_rows(
    suggestions: &[PageLinkSuggestion],
    selected_suggestion: usize,
    create_new_label: &str,
) -> AutocompletePopupRows {
    if suggestions.is_empty() {
        return AutocompletePopupRows {
            rows: Vec::new(),
            selected_row: None,
            content_lines: 1,
        };
    }

    let create_index = suggestions
        .iter()
        .position(|item| item.kind == PageLinkSuggestionKind::CreateNew);
    let show_separator = create_index.is_some() && suggestions.len() > 1;

    let mut rows = Vec::with_capacity(suggestions.len() + usize::from(show_separator));
    let mut suggestion_to_row = Vec::with_capacity(suggestions.len());

    for (idx, suggestion) in suggestions.iter().enumerate() {
        if show_separator && create_index == Some(idx) {
            rows.push(AutocompletePopupRow {
                text: "------------------------------".to_string(),
                kind: AutocompletePopupRowKind::Separator,
            });
        }

        let text = match suggestion.kind {
            PageLinkSuggestionKind::CreateNew => create_new_label.to_string(),
            _ => suggestion.title.clone(),
        };

        let row_index = rows.len();
        rows.push(AutocompletePopupRow {
            text,
            kind: match suggestion.kind {
                PageLinkSuggestionKind::Alias => AutocompletePopupRowKind::AliasSuggestion,
                PageLinkSuggestionKind::CreateNew => AutocompletePopupRowKind::Action,
                PageLinkSuggestionKind::Existing => AutocompletePopupRowKind::Suggestion,
            },
        });
        suggestion_to_row.push(row_index);
    }

    let selected_suggestion = selected_suggestion.min(suggestions.len().saturating_sub(1));
    let selected_row = suggestion_to_row.get(selected_suggestion).copied();

    AutocompletePopupRows {
        content_lines: rows.len().max(1),
        rows,
        selected_row,
    }
}

pub fn build_tag_popup_rows(
    suggestions: &[TagSuggestion],
    selected_suggestion: usize,
    query: &str,
    new_tag_label: &str,
) -> AutocompletePopupRows {
    if suggestions.is_empty() {
        if query.is_empty() {
            return AutocompletePopupRows {
                rows: Vec::new(),
                selected_row: None,
                content_lines: 1,
            };
        }
        return AutocompletePopupRows {
            rows: vec![AutocompletePopupRow {
                text: new_tag_label.to_string(),
                kind: AutocompletePopupRowKind::Action,
            }],
            selected_row: Some(0),
            content_lines: 1,
        };
    }

    let rows: Vec<AutocompletePopupRow> = suggestions
        .iter()
        .map(|suggestion| AutocompletePopupRow {
            text: suggestion.tag.clone(),
            kind: AutocompletePopupRowKind::Suggestion,
        })
        .collect();
    let selected_row = Some(selected_suggestion.min(rows.len().saturating_sub(1)));

    AutocompletePopupRows {
        content_lines: rows.len().max(1),
        rows,
        selected_row,
    }
}

pub fn build_simple_popup_rows(
    suggestions: &[String],
    selected_suggestion: usize,
) -> AutocompletePopupRows {
    if suggestions.is_empty() {
        return AutocompletePopupRows {
            rows: Vec::new(),
            selected_row: None,
            content_lines: 1,
        };
    }

    let rows: Vec<AutocompletePopupRow> = suggestions
        .iter()
        .cloned()
        .map(|text| AutocompletePopupRow {
            text,
            kind: AutocompletePopupRowKind::Suggestion,
        })
        .collect();
    let selected_row = Some(selected_suggestion.min(rows.len().saturating_sub(1)));

    AutocompletePopupRows {
        content_lines: rows.len().max(1),
        rows,
        selected_row,
    }
}

pub fn move_selection_wrapping(selected: usize, direction: i32, suggestion_count: usize) -> usize {
    if suggestion_count == 0 {
        return 0;
    }

    let count = suggestion_count as i32;
    let current = selected.min(suggestion_count - 1) as i32;
    let mut next = (current + direction) % count;
    if next < 0 {
        next += count;
    }
    next as usize
}

pub fn compute_popup_layout(
    cursor_pos: (u16, u16),
    viewport_area: Rect,
    footer_area: Rect,
    content_lines: usize,
) -> Option<PopupLayout> {
    let content = content_lines.clamp(1, 10) as u16;
    let total_height = content.saturating_add(2);
    let popup_width = 32u16; // 30 chars + borders

    if viewport_area.width < 3 {
        return None;
    }

    let max_x = viewport_area.x.saturating_add(viewport_area.width);
    let width = popup_width.min(viewport_area.width);

    let cursor_x = cursor_pos.0;
    let cursor_y = cursor_pos.1;
    let start_y = cursor_y.saturating_add(1);
    let available_below = footer_area.y.saturating_sub(start_y);
    let available_above = cursor_y.saturating_sub(viewport_area.y);

    let open_above = if available_below >= total_height {
        false
    } else if available_above >= total_height {
        true
    } else {
        available_above > available_below
    };

    let available = if open_above {
        available_above
    } else {
        available_below
    };
    let height = total_height.min(available);
    if height < 3 {
        return None;
    }

    let mut x = cursor_x.min(max_x.saturating_sub(width));
    if x < viewport_area.x {
        x = viewport_area.x;
    }

    let y = if open_above {
        cursor_y.saturating_sub(height)
    } else {
        start_y
    };

    Some(PopupLayout {
        area: Rect {
            x,
            y,
            width,
            height,
        },
        open_above,
    })
}
