// Command list overlay state
//
// Responsibilities:
// - Track open/close state and visible entries
// - Manage scrolling for the keymap command list overlay

use crate::ui::text_input::SingleLineTextInputState;
use crate::ui::tui::KeyAction;

#[derive(Debug, Clone, PartialEq)]
pub struct CommandListEntry {
    pub kind: CommandListEntryKind,
    pub label: String,
    pub keys: String,
    pub action: Option<KeyAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandListEntryKind {
    Spacer,
    SectionHeader,
    Binding,
    EmptySectionHint,
}

impl CommandListEntry {
    pub fn spacer() -> Self {
        Self {
            kind: CommandListEntryKind::Spacer,
            label: String::new(),
            keys: String::new(),
            action: None,
        }
    }

    pub fn section_header(label: String) -> Self {
        Self {
            kind: CommandListEntryKind::SectionHeader,
            label,
            keys: String::new(),
            action: None,
        }
    }

    pub fn binding(label: String, keys: String) -> Self {
        Self {
            kind: CommandListEntryKind::Binding,
            label,
            keys,
            action: None,
        }
    }

    pub fn binding_action(label: String, keys: String, action: KeyAction) -> Self {
        Self {
            kind: CommandListEntryKind::Binding,
            label,
            keys,
            action: Some(action),
        }
    }

    pub fn empty_section_hint(label: String) -> Self {
        Self {
            kind: CommandListEntryKind::EmptySectionHint,
            label,
            keys: String::new(),
            action: None,
        }
    }

    pub fn is_selectable(&self) -> bool {
        matches!(self.kind, CommandListEntryKind::Binding)
    }
}

#[derive(Debug, Default)]
pub struct CommandListState {
    open: bool,
    entries: Vec<CommandListEntry>,
    visible_entries: Vec<CommandListEntry>,
    scroll_offset: usize,
    selected_index: Option<usize>,
    viewport_height: usize,
    max_key_len: usize,
    content_width: usize,
    content_height: usize,
    dialog_max_key_len: usize,
    dialog_content_width: usize,
    dialog_content_height: usize,
    filter_input: SingleLineTextInputState,
}

impl CommandListState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, entries: Vec<CommandListEntry>) {
        self.open = true;
        self.entries = entries;
        self.filter_input.clear();
        self.rebuild_visible_entries();
        self.scroll_offset = 0;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn entries(&self) -> &[CommandListEntry] {
        &self.entries
    }

    pub fn visible_entries(&self) -> &[CommandListEntry] {
        &self.visible_entries
    }

    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }

    pub fn selected_entry(&self) -> Option<&CommandListEntry> {
        self.selected_index
            .and_then(|index| self.visible_entries.get(index))
    }

    pub fn selected_action(&self) -> Option<KeyAction> {
        self.selected_entry().and_then(|entry| entry.action.clone())
    }

    pub fn filter_query(&self) -> &str {
        self.filter_input.value()
    }

    pub fn filter_input_state(&self) -> &SingleLineTextInputState {
        &self.filter_input
    }

    pub fn filter_cursor(&self) -> usize {
        self.filter_input.cursor()
    }

    pub fn has_active_filter(&self) -> bool {
        !self.filter_input.is_empty()
    }

    pub fn has_selectable_match(&self) -> bool {
        self.visible_entries
            .iter()
            .any(CommandListEntry::is_selectable)
    }

    pub fn showing_no_results(&self) -> bool {
        self.has_active_filter() && !self.has_selectable_match()
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height.max(1);
        self.clamp_scroll_offset();
        self.ensure_selection_visible(false);
    }

    pub fn max_key_len(&self) -> usize {
        self.max_key_len.max(1)
    }

    pub fn dialog_max_key_len(&self) -> usize {
        self.dialog_max_key_len.max(1)
    }

    pub fn content_width(&self) -> usize {
        self.content_width.max(1)
    }

    pub fn dialog_content_width(&self) -> usize {
        self.dialog_content_width.max(1)
    }

    pub fn content_height(&self) -> usize {
        self.content_height.max(1)
    }

    pub fn dialog_content_height(&self) -> usize {
        self.dialog_content_height.max(1)
    }

    pub fn scroll_by_lines(&mut self, delta: isize) {
        if self.visible_entries.is_empty() || delta == 0 {
            return;
        }
        let max_offset = self.max_scroll_offset() as isize;
        let next = (self.scroll_offset as isize + delta).clamp(0, max_offset);
        self.scroll_offset = next as usize;
        self.ensure_selection_visible(delta < 0);
    }

    pub fn page_up(&mut self) {
        let delta = -(self.page_jump() as isize);
        self.scroll_by_lines(delta);
    }

    pub fn page_down(&mut self) {
        let delta = self.page_jump() as isize;
        self.scroll_by_lines(delta);
    }

    pub fn go_home(&mut self) {
        self.scroll_offset = 0;
        self.ensure_selection_visible(false);
    }

    pub fn go_end(&mut self) {
        self.scroll_offset = self.max_scroll_offset();
        self.ensure_selection_visible(true);
    }

    pub fn select_next(&mut self) {
        let start = self.selected_index.map(|index| index + 1).unwrap_or(0);
        if let Some(index) = self.find_next_selectable(start) {
            self.selected_index = Some(index);
            self.scroll_to_selection();
        }
    }

    pub fn select_previous(&mut self) {
        let start = self.selected_index.unwrap_or(self.visible_entries.len());
        if let Some(index) = self.find_previous_selectable(start) {
            self.selected_index = Some(index);
            self.scroll_to_selection();
        }
    }

    pub fn insert_filter_char(&mut self, c: char) {
        self.filter_input.insert_char(c);
        self.rebuild_visible_entries();
    }

    pub fn backspace_filter_char(&mut self) {
        if self.filter_input.backspace() {
            self.rebuild_visible_entries();
        }
    }

    pub fn delete_filter_char(&mut self) {
        if self.filter_input.delete() {
            self.rebuild_visible_entries();
        }
    }

    pub fn move_filter_left(&mut self) {
        self.filter_input.move_left();
    }

    pub fn move_filter_right(&mut self) {
        self.filter_input.move_right();
    }

    pub fn move_filter_home(&mut self) {
        self.filter_input.move_home();
    }

    pub fn move_filter_end(&mut self) {
        self.filter_input.move_end();
    }

    pub fn set_filter_query(&mut self, query: String) {
        self.filter_input.set_value(query);
        self.rebuild_visible_entries();
    }

    pub fn clear_filter_text(&mut self) {
        if !self.filter_input.is_empty() {
            self.filter_input.clear();
            self.rebuild_visible_entries();
        }
    }

    pub fn clear_filter(&mut self) {
        if self.filter_input.is_empty() {
            return;
        }
        self.filter_input.clear();
        self.rebuild_visible_entries();
    }

    fn page_jump(&self) -> usize {
        self.viewport_height.saturating_sub(1).max(1)
    }

    fn clamp_scroll_offset(&mut self) {
        self.scroll_offset = self.scroll_offset.min(self.max_scroll_offset());
    }

    fn max_scroll_offset(&self) -> usize {
        self.content_height().saturating_sub(self.viewport_height)
    }

    fn rebuild_visible_entries(&mut self) {
        let previous_selection = self.selected_entry().and_then(|entry| entry.action.clone());
        let (dialog_max_key_len, dialog_content_width, dialog_content_height) =
            layout_metrics(&self.entries);
        self.dialog_max_key_len = dialog_max_key_len;
        self.dialog_content_width = dialog_content_width;
        self.dialog_content_height = dialog_content_height;
        self.visible_entries = if self.filter_input.is_empty() {
            self.entries.clone()
        } else {
            filtered_entries(&self.entries, self.filter_input.value())
        };
        self.recompute_layout_metrics();
        self.selected_index = previous_selection
            .and_then(|action| {
                self.visible_entries
                    .iter()
                    .position(|entry| entry.action.as_ref() == Some(&action))
            })
            .or_else(|| self.find_next_selectable(0));
        self.clamp_scroll_offset();
        self.scroll_to_selection();
    }

    fn recompute_layout_metrics(&mut self) {
        let (max_key_len, content_width, content_height) = layout_metrics(&self.visible_entries);

        self.max_key_len = max_key_len;
        self.content_width = content_width;
        self.content_height = content_height + usize::from(self.showing_no_results());
    }

    fn find_next_selectable(&self, start: usize) -> Option<usize> {
        self.visible_entries
            .iter()
            .enumerate()
            .skip(start)
            .find_map(|(index, entry)| entry.is_selectable().then_some(index))
    }

    fn find_previous_selectable(&self, start: usize) -> Option<usize> {
        self.visible_entries
            .iter()
            .enumerate()
            .take(start)
            .rev()
            .find_map(|(index, entry)| entry.is_selectable().then_some(index))
    }

    fn ensure_selection_visible(&mut self, prefer_end: bool) {
        if self.visible_entries.is_empty() || self.viewport_height == 0 {
            return;
        }

        let visible_start = self.scroll_offset;
        let visible_end =
            (self.scroll_offset + self.viewport_height).min(self.visible_entries.len());
        let selected_visible = self
            .selected_index
            .is_some_and(|index| index >= visible_start && index < visible_end);
        if selected_visible {
            return;
        }

        let candidate = if prefer_end {
            self.find_previous_selectable(visible_end)
                .filter(|index| *index >= visible_start)
                .or_else(|| self.find_next_selectable(visible_start))
        } else {
            self.find_next_selectable(visible_start)
                .filter(|index| *index < visible_end)
                .or_else(|| self.find_previous_selectable(visible_end))
        };
        self.selected_index = candidate;
    }

    fn scroll_to_selection(&mut self) {
        if let Some(selected_index) = self.selected_index {
            if selected_index < self.scroll_offset {
                self.scroll_offset = selected_index;
            } else if selected_index >= self.scroll_offset + self.viewport_height {
                self.scroll_offset = selected_index + 1 - self.viewport_height;
            }
        }
        self.clamp_scroll_offset();
    }
}

fn filtered_entries(entries: &[CommandListEntry], query: &str) -> Vec<CommandListEntry> {
    let query = query.to_lowercase();
    entries
        .iter()
        .filter_map(|entry| match entry.kind {
            CommandListEntryKind::Binding => {
                let haystack = format!("{} {}", entry.label, entry.keys).to_lowercase();
                if haystack.contains(&query) {
                    Some(entry.clone())
                } else {
                    None
                }
            }
            CommandListEntryKind::Spacer
            | CommandListEntryKind::SectionHeader
            | CommandListEntryKind::EmptySectionHint => Some(entry.clone()),
        })
        .collect()
}

fn layout_metrics(entries: &[CommandListEntry]) -> (usize, usize, usize) {
    let max_key_len = entries
        .iter()
        .filter(|entry| entry.is_selectable())
        .map(|entry| entry.keys.chars().count())
        .max()
        .unwrap_or(1);

    let content_width = entries
        .iter()
        .map(|entry| {
            if entry.is_selectable() {
                max_key_len + 2 + entry.label.chars().count()
            } else {
                entry.label.chars().count()
            }
        })
        .max()
        .unwrap_or(1);

    (max_key_len, content_width, entries.len().max(1))
}
