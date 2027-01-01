use crate::core::document::Document;
use crate::core::document::PageKey;
use crate::core::document::PageOrigin;
use crate::core::index::LinkIndex;
use crate::core::workspace_ui_state::{RecentTarget, WorkspaceUiState};
use crate::ui::text_input::SingleLineTextInputState;
use std::path::Path;

use super::QuickOpenResult;
use super::QuickOpenState;
use super::build_visual_rows;
use super::query_day_key;

impl QuickOpenState {
    pub fn new(max_results: usize) -> Self {
        Self::with_tasks(max_results, false, "Tasks".to_string())
    }

    pub fn with_tasks(max_results: usize, tasks_enabled: bool, tasks_page_title: String) -> Self {
        QuickOpenState {
            open: false,
            input: SingleLineTextInputState::new(),
            selected: 0,
            results: Vec::new(),
            page_results_ambiguous: false,
            scratch: Vec::new(),
            max_results,
            scroll_offset: 0,
            viewport_height: 1,
            tasks_enabled,
            tasks_page_title,
            pinned_pages: Vec::new(),
            recent_targets: Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, document: &Document) {
        self.open = true;
        self.input.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.refresh_with_index(document, None);
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn set_max_results(&mut self, max: usize) {
        self.max_results = max.max(1);
    }

    pub fn refresh(&mut self, document: &Document) {
        self.refresh_with_index(document, None);
    }

    pub fn refresh_with_index(&mut self, document: &Document, link_index: Option<&LinkIndex>) {
        if self.input.value().trim().is_empty() {
            self.results.clear();
            self.results
                .extend(self.pinned_pages.iter().filter_map(|page_key| {
                    document
                        .get_page(page_key)
                        .filter(|page| !page.key.is_journal())
                        .map(|page| QuickOpenResult::PinnedPage {
                            display_name: page.display_name.clone(),
                            page_key: page.key.clone(),
                            origin_label: Some(page_origin_label(page)),
                        })
                }));
            self.results
                .extend(self.recent_targets.iter().filter_map(|target| {
                    if matches!(target, RecentTarget::Page { page_key } if self.pinned_pages.contains(page_key))
                    {
                        return None;
                    }
                    display_name_for_recent_target(
                        target,
                        document,
                        link_index,
                        self.tasks_enabled,
                        &self.tasks_page_title,
                    )
                    .map(|(display_name, origin_label)| QuickOpenResult::RecentTarget {
                        display_name,
                        target: target.clone(),
                        origin_label,
                    })
                })
                .take(10));
            self.selected = 0;
            self.scroll_offset = 0;
            self.page_results_ambiguous = false;
            return;
        }

        self.page_results_ambiguous = super::filter_pages_into_internal(
            document,
            link_index,
            self.input.value(),
            self.max_results,
            self.tasks_enabled,
            &self.tasks_page_title,
            &mut self.scratch,
        );
        self.results.clear();
        self.results.append(&mut self.scratch);

        if should_offer_create_new_page(document, self.input.value()) {
            self.results.push(QuickOpenResult::CreateNewPage {
                title: self.input.value().trim().to_string(),
            });
        }

        super::filter_blocks_into(
            document,
            self.input.value(),
            self.max_results,
            &mut self.scratch,
        );
        self.results.append(&mut self.scratch);

        if self.results.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
        } else if self.selected >= self.results.len() {
            self.selected = self.results.len() - 1;
        }
        self.scroll_selection_into_view();
    }

    pub fn insert_char(&mut self, c: char, document: &Document) {
        self.input.insert_char(c);
        self.refresh_with_index(document, None);
    }

    pub fn insert_char_with_index(
        &mut self,
        c: char,
        document: &Document,
        link_index: Option<&LinkIndex>,
    ) {
        self.input.insert_char(c);
        self.refresh_with_index(document, link_index);
    }

    pub fn backspace(&mut self, document: &Document) {
        self.input.backspace();
        self.refresh_with_index(document, None);
    }

    pub fn backspace_with_index(&mut self, document: &Document, link_index: Option<&LinkIndex>) {
        self.input.backspace();
        self.refresh_with_index(document, link_index);
    }

    pub fn delete(&mut self, document: &Document) {
        self.input.delete();
        self.refresh_with_index(document, None);
    }

    pub fn delete_with_index(&mut self, document: &Document, link_index: Option<&LinkIndex>) {
        self.input.delete();
        self.refresh_with_index(document, link_index);
    }

    pub fn move_input_left(&mut self) {
        self.input.move_left();
    }

    pub fn move_input_right(&mut self) {
        self.input.move_right();
    }

    pub fn move_input_home(&mut self) {
        self.input.move_home();
    }

    pub fn move_input_end(&mut self) {
        self.input.move_end();
    }

    pub fn input(&self) -> &str {
        self.input.value()
    }

    pub fn input_state(&self) -> &SingleLineTextInputState {
        &self.input
    }

    pub fn input_cursor(&self) -> usize {
        self.input.cursor()
    }

    pub fn set_input(&mut self, input: String, document: &Document) {
        self.input.set_value(input);
        self.refresh_with_index(document, None);
    }

    pub fn set_input_with_index(
        &mut self,
        input: String,
        document: &Document,
        link_index: Option<&LinkIndex>,
    ) {
        self.input.set_value(input);
        self.refresh_with_index(document, link_index);
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.results.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
            return;
        }

        let len = self.results.len() as isize;
        let current = self.selected as isize;
        let next = (current + delta).clamp(0, len - 1);

        self.selected = next as usize;
        self.scroll_selection_into_view();
    }

    pub fn selected_query(&self) -> String {
        if let Some(result) = self.results.get(self.selected) {
            match result {
                QuickOpenResult::RecentTarget { display_name, .. } => display_name.clone(),
                QuickOpenResult::PinnedPage { display_name, .. } => display_name.clone(),
                QuickOpenResult::Page { display_name, .. } => display_name.clone(),
                QuickOpenResult::Tag { display_name, .. } => display_name.clone(),
                QuickOpenResult::PageTagValue { display_name, .. } => display_name.clone(),
                QuickOpenResult::PropertyKey { display_name, .. } => display_name.clone(),
                QuickOpenResult::PropertyValue { display_name, .. } => display_name.clone(),
                QuickOpenResult::CreateNewPage { title } => title.clone(),
                QuickOpenResult::Block { page_name, .. } => page_name.clone(),
            }
        } else {
            self.input.value().trim().to_string()
        }
    }

    pub fn selected_result(&self) -> Option<&QuickOpenResult> {
        self.results.get(self.selected)
    }

    pub fn set_recent_targets(&mut self, recent_targets: Vec<RecentTarget>) {
        self.recent_targets = recent_targets;
    }

    pub fn set_pinned_pages(&mut self, pinned_pages: Vec<PageKey>) {
        self.pinned_pages = pinned_pages
            .into_iter()
            .filter(|page_key| !page_key.is_journal())
            .collect();
    }

    pub fn restore_workspace_ui_state(&mut self, workspace_dir: &Path) {
        let ui_state = WorkspaceUiState::load(workspace_dir);
        self.set_pinned_pages(ui_state.quick_open_pinned_pages);
        self.set_recent_targets(ui_state.quick_open_recent_targets);
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height.max(1);
        self.scroll_selection_into_view();
    }

    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    pub fn recent_targets(&self) -> &[RecentTarget] {
        &self.recent_targets
    }

    pub fn pinned_pages(&self) -> &[PageKey] {
        &self.pinned_pages
    }

    pub fn record_recent_target(&mut self, target: RecentTarget) {
        self.recent_targets.retain(|existing| existing != &target);
        self.recent_targets.insert(0, target);
        self.recent_targets.truncate(50);
    }

    pub fn remove_recent_page_targets(&mut self, page_keys: &[PageKey]) -> bool {
        let original_len = self.recent_targets.len();
        self.recent_targets.retain(|target| {
            !matches!(
                target,
                RecentTarget::Page { page_key } if page_keys.contains(page_key)
            )
        });
        original_len != self.recent_targets.len()
    }

    pub fn pin_page(&mut self, page_key: PageKey) -> bool {
        if page_key.is_journal() || self.pinned_pages.contains(&page_key) {
            return false;
        }
        self.pinned_pages.insert(0, page_key);
        self.pinned_pages.truncate(50);
        true
    }

    pub fn unpin_page(&mut self, page_key: &PageKey) -> bool {
        let original_len = self.pinned_pages.len();
        self.pinned_pages.retain(|existing| existing != page_key);
        original_len != self.pinned_pages.len()
    }

    pub fn move_selected_pinned_page(&mut self, delta: isize) -> Option<PageKey> {
        let QuickOpenResult::PinnedPage { page_key, .. } = self.selected_result()? else {
            return None;
        };
        let page_key = page_key.clone();

        let current_index = self
            .pinned_pages
            .iter()
            .position(|existing| existing == &page_key)?;
        let next_index = (current_index as isize + delta)
            .clamp(0, self.pinned_pages.len().saturating_sub(1) as isize)
            as usize;

        if current_index == next_index {
            return None;
        }

        self.pinned_pages.swap(current_index, next_index);
        Some(page_key)
    }

    pub fn can_move_selected_pinned_page(&self, delta: isize) -> bool {
        let Some(QuickOpenResult::PinnedPage { page_key, .. }) = self.selected_result() else {
            return false;
        };
        let Some(current_index) = self
            .pinned_pages
            .iter()
            .position(|existing| existing == page_key)
        else {
            return false;
        };
        let next_index = current_index as isize + delta;
        next_index >= 0 && next_index < self.pinned_pages.len() as isize
    }

    pub fn selected_page_for_pinning(&self) -> Option<&PageKey> {
        match self.selected_result()? {
            QuickOpenResult::PinnedPage { page_key, .. }
            | QuickOpenResult::Page { page_key, .. } => {
                (!page_key.is_journal()).then_some(page_key)
            }
            QuickOpenResult::RecentTarget {
                target: RecentTarget::Page { page_key },
                ..
            } => (!page_key.is_journal()).then_some(page_key),
            _ => None,
        }
    }

    pub fn selected_page_is_pinned(&self) -> bool {
        self.selected_page_for_pinning()
            .is_some_and(|page_key| self.pinned_pages.contains(page_key))
    }

    pub fn select_page_result(&mut self, page_key: &PageKey) {
        let Some(index) = self.results.iter().position(|result| {
            matches!(
                result,
                QuickOpenResult::PinnedPage {
                    page_key: result_page_key,
                    ..
                } if result_page_key == page_key
            )
        }) else {
            return;
        };

        self.selected = index;
        self.scroll_selection_into_view();
    }

    fn scroll_selection_into_view(&mut self) {
        let rows = build_visual_rows(&self.results, self.input.value().trim().is_empty());
        if rows.is_empty() {
            self.scroll_offset = 0;
            return;
        }

        let max_offset = rows.len().saturating_sub(self.viewport_height);
        let Some(selected_visual_index) = rows.iter().position(
            |row| matches!(row, super::QuickOpenVisualRow::Result(index) if *index == self.selected),
        ) else {
            self.scroll_offset = self.scroll_offset.min(max_offset);
            return;
        };

        if selected_visual_index < self.scroll_offset {
            self.scroll_offset = selected_visual_index;
        } else if selected_visual_index >= self.scroll_offset + self.viewport_height {
            self.scroll_offset = selected_visual_index + 1 - self.viewport_height;
        }

        self.scroll_offset = self.scroll_offset.min(max_offset);
    }
}

impl Default for QuickOpenState {
    fn default() -> Self {
        Self::new(20)
    }
}

fn should_offer_create_new_page(document: &Document, input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return false;
    }
    if is_reserved_virtual_target_query(trimmed) {
        return false;
    }
    // A date means the journal day; a normal page of that name does not count.
    if let Some(day_key) = query_day_key(trimmed) {
        return document.get_page(&day_key).is_none();
    }

    let query_key = PageKey::from_name(trimmed);
    !document
        .pages()
        .filter(|page| !page.is_default())
        .any(|page| PageKey::from_name(&page.display_name) == query_key)
}

fn is_reserved_virtual_target_query(query: &str) -> bool {
    query
        .split_once(':')
        .is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case("property"))
}

fn display_name_for_recent_target(
    target: &RecentTarget,
    document: &Document,
    link_index: Option<&LinkIndex>,
    tasks_enabled: bool,
    tasks_page_title: &str,
) -> Option<(String, Option<String>)> {
    match target {
        RecentTarget::Page { page_key } => document
            .get_page(page_key)
            .map(|page| (page.display_name.clone(), Some(page_origin_label(page)))),
        RecentTarget::TasksOverview => tasks_enabled.then(|| (tasks_page_title.to_string(), None)),
        RecentTarget::NamespaceTarget { namespace_key } => Some((
            link_index
                .and_then(|index| index.display_name_for_page_target(namespace_key))
                .unwrap_or_else(|| namespace_key.as_str().to_string()),
            None,
        )),
        RecentTarget::TagTarget { tag_key } => Some((format!("tag:{tag_key}"), None)),
        RecentTarget::PropertyKeyTarget { property_key } => {
            Some((format!("property:{property_key}"), None))
        }
        RecentTarget::PropertyValueTarget {
            property_key,
            property_value,
        } => Some((format!("property:{property_key}/{property_value}"), None)),
    }
}

fn page_origin_label(page: &crate::core::document::Page) -> String {
    match &page.origin {
        PageOrigin::Mounted { mount_alias, .. } => mount_alias.clone(),
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => "local".to_string(),
    }
}
