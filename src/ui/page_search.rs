use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::document::{BlockId, PageKey};
use crate::core::view_mode::ViewMode;
use crate::core::view_mode::parse_journal_date;
use crate::ui::text_input::SingleLineTextInputState;
use chrono::NaiveDate;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageSearchMatch {
    pub block_id: BlockId,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Default, Clone)]
pub struct PageSearchState {
    open: bool,
    query_input: SingleLineTextInputState,
    matches: Vec<PageSearchMatch>,
    active_index: Option<usize>,
}

impl PageSearchState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn query(&self) -> &str {
        self.query_input.value()
    }

    pub fn cursor(&self) -> usize {
        self.query_input.cursor()
    }

    pub fn input_state(&self) -> &SingleLineTextInputState {
        &self.query_input
    }

    pub fn matches(&self) -> &[PageSearchMatch] {
        &self.matches
    }

    pub fn active_match(&self) -> Option<&PageSearchMatch> {
        self.active_index.and_then(|index| self.matches.get(index))
    }

    pub fn match_count(&self) -> usize {
        self.matches.len()
    }

    pub fn active_match_display_index(&self) -> Option<usize> {
        self.active_index.map(|index| index + 1)
    }

    pub fn open(&mut self, executor: &mut CommandExecutor) -> bool {
        // View search is available in SinglePage, BlockExcerpt, and JournalStream views.
        if !matches!(
            executor.view_mode,
            ViewMode::SinglePage(_)
                | ViewMode::BlockExcerpt { .. }
                | ViewMode::JournalStream { .. }
        ) {
            return false;
        }

        if self.open {
            return true;
        }

        self.open = true;
        self.query_input = SingleLineTextInputState::with_value(seed_query_from_executor(executor));
        self.refresh_matches(executor);
        if !self.query_input.is_empty() {
            self.reveal_active_match(executor);
        }
        true
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query_input.clear();
        self.matches.clear();
        self.active_index = None;
    }

    pub fn insert_char(&mut self, ch: char, executor: &mut CommandExecutor) -> bool {
        if !self.open {
            return false;
        }
        self.query_input.insert_char(ch);
        self.refresh_matches(executor);
        self.reveal_active_match(executor)
    }

    pub fn backspace(&mut self, executor: &mut CommandExecutor) -> bool {
        if !self.open {
            return false;
        }
        if !self.query_input.backspace() {
            return false;
        }
        self.refresh_matches(executor);
        self.reveal_active_match(executor)
    }

    pub fn delete(&mut self, executor: &mut CommandExecutor) -> bool {
        if !self.open {
            return false;
        }
        if !self.query_input.delete() {
            return false;
        }
        self.refresh_matches(executor);
        self.reveal_active_match(executor)
    }

    pub fn move_left(&mut self) -> bool {
        self.query_input.move_left()
    }

    pub fn move_right(&mut self) -> bool {
        self.query_input.move_right()
    }

    pub fn move_home(&mut self) -> bool {
        self.query_input.move_home()
    }

    pub fn move_end(&mut self) -> bool {
        self.query_input.move_end()
    }

    pub fn find_next(&mut self, executor: &mut CommandExecutor) -> bool {
        if !self.open || self.matches.is_empty() {
            return false;
        }
        let next = match self.active_index {
            Some(index) => (index + 1) % self.matches.len(),
            None => 0,
        };
        self.active_index = Some(next);
        self.reveal_active_match(executor)
    }

    pub fn find_previous(&mut self, executor: &mut CommandExecutor) -> bool {
        if !self.open || self.matches.is_empty() {
            return false;
        }
        let previous = match self.active_index {
            Some(0) | None => self.matches.len() - 1,
            Some(index) => index - 1,
        };
        self.active_index = Some(previous);
        self.reveal_active_match(executor)
    }

    pub fn sync_view(&mut self, executor: &mut CommandExecutor) {
        if !self.open || !is_supported_search_view(&executor.view_mode) {
            self.close();
        }
    }

    /// Rebuild match references after the shared document changes. This keeps a
    /// pane's query local while dropping matches for deleted blocks and finding
    /// matches in blocks restored by undo/redo.
    pub fn refresh_after_document_mutation(&mut self, executor: &CommandExecutor) {
        if self.open {
            self.refresh_matches(executor);
        }
    }

    fn refresh_matches(&mut self, executor: &CommandExecutor) {
        self.matches.clear();
        self.active_index = None;

        let Some(search_scope) = current_search_scope(executor) else {
            self.open = false;
            self.query_input.clear();
            return;
        };

        let trimmed = self.query_input.value().trim();
        if trimmed.is_empty() {
            return;
        }

        let block_ids = collect_search_block_ids(executor, search_scope);
        for block_id in block_ids {
            let Some(block) = executor.document.get_block(&block_id) else {
                continue;
            };
            let text = block.text_content();
            for (start, end) in find_case_insensitive_matches(&text, trimmed) {
                self.matches.push(PageSearchMatch {
                    block_id,
                    start,
                    end,
                });
            }
        }

        if self.matches.is_empty() {
            return;
        }

        self.active_index = Some(select_initial_match_index(&self.matches, executor));
    }

    fn reveal_active_match(&self, executor: &mut CommandExecutor) -> bool {
        let Some(active) = self.active_match() else {
            return false;
        };
        executor.focus_match_for_page_search(active.block_id, active.start)
    }
}

#[derive(Clone, Copy)]
enum SearchScope<'a> {
    SinglePage(&'a PageKey),
    BlockExcerpt,
    JournalStream,
}

fn is_supported_search_view(view_mode: &ViewMode) -> bool {
    matches!(
        view_mode,
        ViewMode::SinglePage(_) | ViewMode::BlockExcerpt { .. } | ViewMode::JournalStream { .. }
    )
}

fn current_search_scope(executor: &CommandExecutor) -> Option<SearchScope<'_>> {
    match &executor.view_mode {
        ViewMode::SinglePage(page_key) => Some(SearchScope::SinglePage(page_key)),
        ViewMode::BlockExcerpt { .. } => Some(SearchScope::BlockExcerpt),
        ViewMode::JournalStream { .. } => Some(SearchScope::JournalStream),
        ViewMode::TasksOverview { .. }
        | ViewMode::NamespaceTarget { .. }
        | ViewMode::TagTarget { .. }
        | ViewMode::PropertyKeyTarget { .. }
        | ViewMode::PropertyValueTarget { .. } => None,
    }
}

fn seed_query_from_executor(executor: &CommandExecutor) -> String {
    match executor.editor_mode() {
        EditorMode::Edit {
            cursor,
            char_selection: Some(selection),
        } => {
            let Some(block) = executor.document.get_block(&cursor.block_id) else {
                return String::new();
            };
            let start = selection.anchor_offset.min(cursor.byte_offset);
            let end = selection.anchor_offset.max(cursor.byte_offset);
            if start >= end || end > block.text.len_bytes() {
                return String::new();
            }

            let text = block.text_content();
            let selected = &text[start..end];
            selected.split('\n').next().unwrap_or_default().to_string()
        }
        _ => String::new(),
    }
}

fn collect_search_block_ids(
    executor: &CommandExecutor,
    search_scope: SearchScope<'_>,
) -> Vec<BlockId> {
    match search_scope {
        SearchScope::SinglePage(page_key) => collect_page_block_ids(executor, page_key),
        SearchScope::BlockExcerpt => collect_block_excerpt_block_ids(executor),
        SearchScope::JournalStream => collect_journal_stream_block_ids(executor),
    }
}

fn collect_page_block_ids(executor: &CommandExecutor, page_key: &PageKey) -> Vec<BlockId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let Some(page) = executor.document.get_page(page_key) else {
        return out;
    };

    for root_id in executor.document.displayed_root_blocks(page) {
        collect_block_subtree(executor, *root_id, &mut out, &mut seen);
    }

    let backlink_block_ids = executor.page_backlink_block_ids_in_render_order(page_key);
    for backlink_block_id in backlink_block_ids {
        collect_block_subtree(executor, backlink_block_id, &mut out, &mut seen);
    }

    out
}

fn collect_block_excerpt_block_ids(executor: &CommandExecutor) -> Vec<BlockId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let ViewMode::BlockExcerpt { root_block_id, .. } = &executor.view_mode {
        collect_block_subtree(executor, *root_block_id, &mut out, &mut seen);
    }

    out
}

fn collect_journal_stream_block_ids(executor: &CommandExecutor) -> Vec<BlockId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut journal_pages: Vec<(NaiveDate, &crate::core::document::Page)> = executor
        .document
        .pages()
        .filter_map(|page| Some((parse_journal_date(page.key.as_str())?, page)))
        .collect();

    journal_pages.sort_by(|(left_date, _), (right_date, _)| right_date.cmp(left_date));

    for (_, page) in journal_pages {
        for root_id in &page.root_blocks {
            let Some(block) = executor.document.get_block(root_id) else {
                continue;
            };
            if block.is_property_block() {
                continue;
            }
            collect_block_subtree(executor, *root_id, &mut out, &mut seen);
        }
    }

    out
}

fn collect_block_subtree(
    executor: &CommandExecutor,
    block_id: BlockId,
    out: &mut Vec<BlockId>,
    seen: &mut HashSet<BlockId>,
) {
    let Some(block) = executor.document.get_block(&block_id) else {
        return;
    };
    if !seen.insert(block_id) {
        return;
    }
    out.push(block_id);
    for child_id in &block.children {
        collect_block_subtree(executor, *child_id, out, seen);
    }
}

fn select_initial_match_index(matches: &[PageSearchMatch], executor: &CommandExecutor) -> usize {
    match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => matches
            .iter()
            .position(|candidate| {
                candidate.block_id == cursor.block_id && candidate.start >= cursor.byte_offset
            })
            .or_else(|| {
                matches
                    .iter()
                    .position(|candidate| candidate.block_id == cursor.block_id)
            })
            .unwrap_or(0),
        EditorMode::Select { selected_block, .. } => selected_block
            .and_then(|block_id| {
                matches
                    .iter()
                    .position(|candidate| candidate.block_id == block_id)
            })
            .unwrap_or(0),
        EditorMode::Visual { anchor, .. } => matches
            .iter()
            .position(|candidate| candidate.block_id == anchor.block_id)
            .unwrap_or(0),
    }
}

fn find_case_insensitive_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    if query.is_empty() {
        return matches;
    }

    let query_folded: String = query.chars().flat_map(|c| c.to_lowercase()).collect();
    let starts: Vec<usize> = text.char_indices().map(|(idx, _)| idx).collect();

    for start in starts {
        let mut folded = String::new();
        let mut end;
        for (relative_idx, ch) in text[start..].char_indices() {
            folded.extend(ch.to_lowercase());
            end = start + relative_idx + ch.len_utf8();
            if folded.len() >= query_folded.len() {
                if folded == query_folded {
                    matches.push((start, end));
                }
                break;
            }
        }
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::test_helpers::{rebuild_link_index, set_selected_block};
    use crate::core::commands::{Command, CommandExecutor};
    use crate::core::cursor::Cursor;
    use crate::core::index::LinkIndex;
    use crate::core::text::TextBuffer;
    use crate::core::view_mode::SinglePageCursorContext;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn setup_executor_with_page(blocks: &[&str]) -> CommandExecutor {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page_key = PageKey::from_name("Search");
        executor.document = crate::core::document::Document::new();
        executor.document.get_or_create_page("Search".to_string());
        let mut block_ids = Vec::new();
        for text in blocks {
            let block_id = executor.document.create_block();
            executor
                .document
                .add_root_block_to_page(&page_key, block_id);
            executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
            block_ids.push(block_id);
        }
        executor.view_mode = ViewMode::single_page(page_key);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(block_ids[0], 0),
            char_selection: None,
        });
        executor
    }

    fn add_journal_page(
        executor: &mut CommandExecutor,
        date: NaiveDate,
        blocks: &[&str],
    ) -> Vec<BlockId> {
        let page_name = crate::core::journal::format_journal_filename(date);
        let page_key = PageKey::from_name(&page_name);
        executor.document.get_or_create_page(page_name);

        let mut block_ids = Vec::new();
        for text in blocks {
            let block_id = executor.document.create_block();
            executor
                .document
                .add_root_block_to_page(&page_key, block_id);
            executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
            block_ids.push(block_id);
        }

        block_ids
    }

    #[test]
    fn open_seeds_query_from_selection_first_line_only() {
        let mut executor = setup_executor_with_page(&["alpha\nbeta", "other"]);
        let cursor = Cursor::new(executor.active_block_id().unwrap(), 10);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor,
            char_selection: Some(crate::core::commands::types::CharSelection { anchor_offset: 0 }),
        });
        let mut search = PageSearchState::default();

        assert!(search.open(&mut executor));
        assert_eq!(search.query(), "alpha");
    }

    #[test]
    fn refresh_finds_case_insensitive_matches_across_blocks() {
        let mut executor = setup_executor_with_page(&["Alpha beta", "gamma ALPHA"]);
        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));

        search.insert_char('a', &mut executor);
        search.insert_char('l', &mut executor);
        search.insert_char('p', &mut executor);
        search.insert_char('h', &mut executor);
        search.insert_char('a', &mut executor);

        assert_eq!(search.matches().len(), 2);
        assert_eq!(
            search.active_match().unwrap().block_id,
            executor.cursor_block_id()
        );
    }

    #[test]
    fn next_and_previous_wrap_matches() {
        let mut executor = setup_executor_with_page(&["alpha one alpha two"]);
        let mut search = PageSearchState::default();
        search.open(&mut executor);
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        let first = search.active_match().unwrap().start;
        assert!(search.find_next(&mut executor));
        let second = search.active_match().unwrap().start;
        assert!(second > first);
        assert!(search.find_next(&mut executor));
        assert_eq!(search.active_match().unwrap().start, first);
        assert!(search.find_previous(&mut executor));
        assert_eq!(search.active_match().unwrap().start, second);
    }

    #[test]
    fn find_methods_are_noop_without_active_query() {
        let mut executor = setup_executor_with_page(&["alpha"]);
        let mut search = PageSearchState::default();
        search.open(&mut executor);

        assert!(!search.find_next(&mut executor));
        assert!(!search.find_previous(&mut executor));
        assert!(search.matches().is_empty());
    }

    #[test]
    fn open_is_ignored_outside_single_page() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        executor.view_mode = ViewMode::tasks_overview("Tasks".to_string());
        set_selected_block(&mut executor, None);
        let mut search = PageSearchState::default();

        assert!(!search.open(&mut executor));
        assert!(!search.is_open());
    }

    #[test]
    fn open_succeeds_in_journal_stream() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        let today = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let block_ids = add_journal_page(&mut executor, today, &["today entry"]);
        executor.view_mode = ViewMode::journal_stream(today);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(block_ids[0], 0),
            char_selection: None,
        });
        let mut search = PageSearchState::default();

        assert!(search.open(&mut executor));
        assert!(search.is_open());
    }

    #[test]
    fn journal_stream_search_collects_all_real_journal_pages_newest_first() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        executor.document = crate::core::document::Document::new();

        let newest = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let older = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let oldest = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let newest_blocks = add_journal_page(
            &mut executor,
            newest,
            &["alpha newest first", "alpha newest second"],
        );
        let older_blocks = add_journal_page(&mut executor, older, &["alpha older"]);
        let oldest_blocks = add_journal_page(&mut executor, oldest, &["alpha oldest"]);

        let normal_page = PageKey::from_name("Normal");
        executor.document.get_or_create_page("Normal".to_string());
        let normal_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&normal_page, normal_block);
        executor.document.get_block_mut(&normal_block).unwrap().text =
            TextBuffer::from_str("alpha normal page");

        executor.view_mode = ViewMode::JournalStream {
            anchor_date: newest,
            loaded_range: crate::core::view_mode::DateRange::single(newest),
        };
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(newest_blocks[0], 0),
            char_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        let match_block_ids: Vec<BlockId> = search.matches().iter().map(|m| m.block_id).collect();
        assert_eq!(
            match_block_ids,
            vec![
                newest_blocks[0],
                newest_blocks[1],
                older_blocks[0],
                oldest_blocks[0]
            ]
        );
        assert!(!match_block_ids.contains(&normal_block));
    }

    #[test]
    fn journal_stream_search_excludes_properties_and_backlinks() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();

        let today = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let journal_name = crate::core::journal::format_journal_filename(today);
        let journal_key = PageKey::from_name(&journal_name);
        executor.document.get_or_create_page(journal_name);
        let property_block = executor
            .document
            .add_property_block(&journal_key, "tags:: alpha property")
            .unwrap();
        let real_journal_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&journal_key, real_journal_block);
        executor
            .document
            .get_block_mut(&real_journal_block)
            .unwrap()
            .text = TextBuffer::from_str("journal entry");

        let backlink_page = PageKey::from_name("BacklinkSource");
        executor
            .document
            .get_or_create_page("BacklinkSource".to_string());
        let backlink_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&backlink_page, backlink_block);
        executor
            .document
            .get_block_mut(&backlink_block)
            .unwrap()
            .text = TextBuffer::from_str("[[2026_07_08]] alpha backlink");
        rebuild_link_index(&mut executor);

        executor.view_mode = ViewMode::journal_stream(today);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(real_journal_block, 0),
            char_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        assert!(search.matches().is_empty());
        assert!(!collect_journal_stream_block_ids(&executor).contains(&property_block));
        assert!(!collect_journal_stream_block_ids(&executor).contains(&backlink_block));
    }

    #[test]
    fn journal_stream_reveal_extends_loaded_range_to_unloaded_match_in_edit_mode() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        executor.document = crate::core::document::Document::new();

        let newest = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let unloaded = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let newest_blocks = add_journal_page(&mut executor, newest, &["today entry"]);
        let unloaded_blocks = add_journal_page(&mut executor, unloaded, &["prefix alpha older"]);

        executor.view_mode = ViewMode::JournalStream {
            anchor_date: newest,
            loaded_range: crate::core::view_mode::DateRange::single(newest),
        };
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(newest_blocks[0], 0),
            char_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        match &executor.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => {
                assert!(loaded_range.contains(unloaded));
                assert!(loaded_range.contains(newest));
            }
            _ => panic!("expected JournalStream"),
        }
        assert_eq!(executor.cursor_block_id(), unloaded_blocks[0]);
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 7);
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name("2026_07_01"))
                .is_none(),
            "range expansion must not materialize missing intermediate dates"
        );
    }

    #[test]
    fn journal_stream_find_next_and_previous_wrap_across_unloaded_dates() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        executor.document = crate::core::document::Document::new();

        let newest = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let unloaded = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let newest_blocks = add_journal_page(&mut executor, newest, &["alpha newest"]);
        let unloaded_blocks = add_journal_page(&mut executor, unloaded, &["alpha older"]);

        executor.view_mode = ViewMode::JournalStream {
            anchor_date: newest,
            loaded_range: crate::core::view_mode::DateRange::single(newest),
        };
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(newest_blocks[0], 0),
            char_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        assert_eq!(search.active_match().unwrap().block_id, newest_blocks[0]);
        assert!(search.find_previous(&mut executor));
        assert_eq!(search.active_match().unwrap().block_id, unloaded_blocks[0]);
        assert_eq!(executor.cursor_block_id(), unloaded_blocks[0]);
        match &executor.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => {
                assert!(loaded_range.contains(unloaded));
            }
            _ => panic!("expected JournalStream"),
        }

        assert!(search.find_next(&mut executor));
        assert_eq!(search.active_match().unwrap().block_id, newest_blocks[0]);
        assert_eq!(executor.cursor_block_id(), newest_blocks[0]);
    }

    #[test]
    fn journal_stream_reveal_selects_unloaded_match_in_select_mode() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(link_index, 1000);
        executor.document = crate::core::document::Document::new();

        let newest = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
        let unloaded = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let newest_blocks = add_journal_page(&mut executor, newest, &["today entry"]);
        let unloaded_blocks = add_journal_page(&mut executor, unloaded, &["alpha older"]);

        executor.view_mode = ViewMode::JournalStream {
            anchor_date: newest,
            loaded_range: crate::core::view_mode::DateRange::single(newest),
        };
        executor.set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(newest_blocks[0]),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        assert_eq!(executor.selected_block(), Some(unloaded_blocks[0]));
        match &executor.view_mode {
            ViewMode::JournalStream { loaded_range, .. } => {
                assert!(loaded_range.contains(unloaded));
            }
            _ => panic!("expected JournalStream"),
        }
    }

    #[test]
    fn reveal_active_match_moves_select_mode_selection() {
        let mut executor = setup_executor_with_page(&["zero", "alpha", "omega"]);
        let second = collect_page_block_ids(&executor, &PageKey::from_name("Search"))[1];
        executor.execute(Command::EnterSelectionMode);
        set_selected_block(&mut executor, Some(second));
        let mut search = PageSearchState::default();

        search.open(&mut executor);
        for ch in "omega".chars() {
            search.insert_char(ch, &mut executor);
        }

        assert_eq!(
            executor.selected_block(),
            collect_page_block_ids(&executor, &PageKey::from_name("Search"))
                .get(2)
                .copied()
        );
    }

    #[test]
    fn refresh_finds_matches_in_rendered_backlink_blocks() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();

        let search_page = executor
            .document
            .get_or_create_page("Search".to_string())
            .key
            .clone();
        let host_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&search_page, host_block);
        executor.document.get_block_mut(&host_block).unwrap().text = TextBuffer::from_str("host");

        let source_page = executor
            .document
            .get_or_create_page("Source".to_string())
            .key
            .clone();
        let backlink_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&source_page, backlink_block);
        executor
            .document
            .get_block_mut(&backlink_block)
            .unwrap()
            .text = TextBuffer::from_str("[[Search]] alpha backlink");

        rebuild_link_index(&mut executor);
        executor.view_mode = ViewMode::single_page(search_page);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(host_block, 0),
            char_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        assert_eq!(search.matches().len(), 1);
        assert_eq!(search.active_match().unwrap().block_id, backlink_block);
    }

    /// Host page "Search" with one non-matching block; the cursor starts there.
    fn setup_sorted_backlink_host(
        sort_order: crate::core::config::BacklinksSortOrder,
    ) -> CommandExecutor {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();
        executor.set_backlinks_sort_order(sort_order);
        let host_page = executor
            .document
            .get_or_create_page("Search".to_string())
            .key
            .clone();
        let host_block = executor.document.create_block_with_text("host");
        executor
            .document
            .add_root_block_to_page(&host_page, host_block);
        executor.view_mode = ViewMode::single_page(host_page);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(host_block, 0),
            char_selection: None,
        });
        executor
    }

    fn add_backlink_source(executor: &mut CommandExecutor, page_name: &str, text: &str) -> BlockId {
        let page_key = executor
            .document
            .get_or_create_page(page_name.to_string())
            .key
            .clone();
        let block = executor.document.create_block_with_text(text);
        executor.document.add_root_block_to_page(&page_key, block);
        block
    }

    fn search_alpha(executor: &mut CommandExecutor) -> PageSearchState {
        rebuild_link_index(executor);
        let mut search = PageSearchState::default();
        assert!(search.open(executor));
        for ch in "alpha".chars() {
            search.insert_char(ch, executor);
        }
        search
    }

    fn match_block_ids(search: &PageSearchState) -> Vec<BlockId> {
        search.matches().iter().map(|m| m.block_id).collect()
    }

    #[test]
    fn backlink_matches_follow_most_recent_sort_order() {
        let mut executor =
            setup_sorted_backlink_host(crate::core::config::BacklinksSortOrder::MostRecent);
        let older = add_backlink_source(&mut executor, "2025_02_18", "[[Search]] alpha older");
        let regular = add_backlink_source(&mut executor, "Zeta", "[[Search]] alpha regular");
        let newer = add_backlink_source(&mut executor, "2026_11_23", "[[Search]] alpha newer");

        let search = search_alpha(&mut executor);

        assert_eq!(match_block_ids(&search), vec![newer, older, regular]);
        assert_eq!(search.active_match().unwrap().block_id, newer);
        assert_eq!(executor.cursor_block_id(), newer);
    }

    #[test]
    fn backlink_matches_follow_alphabetical_sort_order() {
        let mut executor =
            setup_sorted_backlink_host(crate::core::config::BacklinksSortOrder::Alphabetical);
        let charlie = add_backlink_source(&mut executor, "Charlie", "[[Search]] alpha c");
        let alpha = add_backlink_source(&mut executor, "Alpha", "[[Search]] alpha a");
        let bravo = add_backlink_source(&mut executor, "Bravo", "[[Search]] alpha b");

        let search = search_alpha(&mut executor);

        assert_eq!(match_block_ids(&search), vec![alpha, bravo, charlie]);
        assert_eq!(executor.cursor_block_id(), alpha);
    }

    #[test]
    fn backlink_matches_within_one_source_page_follow_document_order() {
        let mut executor =
            setup_sorted_backlink_host(crate::core::config::BacklinksSortOrder::MostRecent);
        let source = executor
            .document
            .get_or_create_page("Source".to_string())
            .key
            .clone();
        let later = executor
            .document
            .create_block_with_text("[[Search]] alpha later");
        let earlier = executor
            .document
            .create_block_with_text("[[Search]] alpha earlier");
        let earlier_child = executor.document.create_block_with_text("alpha child");
        executor.document.add_root_block_to_page(&source, earlier);
        executor.document.set_parent(&earlier_child, Some(earlier));
        executor.document.add_root_block_to_page(&source, later);
        executor.document.get_block_mut(&earlier).unwrap().collapsed = true;

        let search = search_alpha(&mut executor);

        assert_eq!(
            match_block_ids(&search),
            vec![earlier, earlier_child, later]
        );
    }

    struct BacklinkFixture {
        executor: CommandExecutor,
        host_page: PageKey,
        host_block: BlockId,
        backlink_block: BlockId,
        backlink_child: BlockId,
        unrelated_block: BlockId,
    }

    fn setup_backlink_fixture(
        host_text: &str,
        backlink_text: &str,
        child_text: &str,
    ) -> BacklinkFixture {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();

        let host_page = executor
            .document
            .get_or_create_page("Search".to_string())
            .key
            .clone();
        let host_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&host_page, host_block);
        executor.document.get_block_mut(&host_block).unwrap().text =
            TextBuffer::from_str(host_text);

        let source_page = executor
            .document
            .get_or_create_page("Source".to_string())
            .key
            .clone();
        let backlink_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&source_page, backlink_block);
        executor
            .document
            .get_block_mut(&backlink_block)
            .unwrap()
            .text = TextBuffer::from_str(backlink_text);
        let backlink_child = executor.document.create_block();
        executor
            .document
            .set_parent(&backlink_child, Some(backlink_block));
        executor
            .document
            .get_block_mut(&backlink_child)
            .unwrap()
            .text = TextBuffer::from_str(child_text);
        let unrelated_block = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&source_page, unrelated_block);
        executor
            .document
            .get_block_mut(&unrelated_block)
            .unwrap()
            .text = TextBuffer::from_str("alpha unrelated");

        rebuild_link_index(&mut executor);
        executor.view_mode = ViewMode::single_page(host_page.clone());
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(host_block, 0),
            char_selection: None,
        });

        BacklinkFixture {
            executor,
            host_page,
            host_block,
            backlink_block,
            backlink_child,
            unrelated_block,
        }
    }

    fn type_query(search: &mut PageSearchState, executor: &mut CommandExecutor, query: &str) {
        for ch in query.chars() {
            search.insert_char(ch, executor);
        }
    }

    #[test]
    fn typing_query_moves_edit_cursor_to_backlink_match() {
        let BacklinkFixture {
            mut executor,
            host_page,
            backlink_block,
            ..
        } = setup_backlink_fixture("host", "[[Search]] alpha backlink", "child");

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        type_query(&mut search, &mut executor, "alpha");

        assert_eq!(executor.cursor_block_id(), backlink_block);
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 11);
        assert_eq!(executor.view_mode, ViewMode::single_page(host_page));
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
    }

    #[test]
    fn find_next_moves_between_page_and_backlink_matches() {
        let BacklinkFixture {
            mut executor,
            host_page,
            host_block,
            backlink_block,
            ..
        } = setup_backlink_fixture("alpha host", "[[Search]] alpha backlink", "child");

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        type_query(&mut search, &mut executor, "alpha");
        assert_eq!(executor.cursor_block_id(), host_block);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::MainContent
        );

        assert!(search.find_next(&mut executor));
        assert_eq!(executor.cursor_block_id(), backlink_block);
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 11);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );

        assert!(search.find_next(&mut executor));
        assert_eq!(executor.cursor_block_id(), host_block);
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 0);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::MainContent
        );

        assert!(search.find_previous(&mut executor));
        assert_eq!(executor.cursor_block_id(), backlink_block);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
        assert_eq!(executor.view_mode, ViewMode::single_page(host_page));
    }

    #[test]
    fn typing_query_selects_backlink_block_in_select_mode() {
        let BacklinkFixture {
            mut executor,
            host_block,
            backlink_block,
            ..
        } = setup_backlink_fixture("host", "[[Search]] alpha backlink", "child");
        executor.set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(host_block),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        type_query(&mut search, &mut executor, "alpha");

        assert_eq!(executor.selected_block(), Some(backlink_block));
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
    }

    #[test]
    fn typing_query_reveals_match_in_collapsed_backlink_child() {
        let BacklinkFixture {
            mut executor,
            backlink_block,
            backlink_child,
            ..
        } = setup_backlink_fixture("host", "[[Search]] parent", "child alpha");
        executor
            .document
            .get_block_mut(&backlink_block)
            .unwrap()
            .collapsed = true;

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        type_query(&mut search, &mut executor, "alpha");

        assert_eq!(executor.cursor_block_id(), backlink_child);
        assert_eq!(executor.editor_mode().cursor().unwrap().byte_offset, 6);
        assert!(
            !executor
                .document
                .get_block(&backlink_block)
                .unwrap()
                .collapsed
        );
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::Backlinks
        );
    }

    #[test]
    fn focus_rejects_block_outside_page_and_rendered_backlinks() {
        let BacklinkFixture {
            mut executor,
            host_block,
            unrelated_block,
            ..
        } = setup_backlink_fixture("host", "[[Search]] alpha backlink", "child");

        assert!(!executor.focus_match_for_page_search(unrelated_block, 0));
        assert_eq!(executor.cursor_block_id(), host_block);
        assert_eq!(
            executor.single_page_cursor_context(),
            SinglePageCursorContext::MainContent
        );
    }

    /// BEV-8 / T6: In BlockExcerpt mode, page search must scope to the
    /// excerpt subtree only — blocks outside the subtree must not match.
    #[test]
    fn search_in_block_excerpt_scopes_to_subtree_only() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();

        let page_key = PageKey::from_name("Excerpt");
        executor.document.get_or_create_page("Excerpt".to_string());

        // Build: root_a (with child_a1) and root_b (sibling, outside excerpt).
        let root_a = executor.document.create_block();
        executor.document.add_root_block_to_page(&page_key, root_a);
        executor.document.get_block_mut(&root_a).unwrap().text = TextBuffer::from_str("alpha root");

        let child_a1 = executor.document.create_block();
        executor.document.set_parent(&child_a1, Some(root_a));
        executor.document.get_block_mut(&child_a1).unwrap().text =
            TextBuffer::from_str("alpha child");

        let root_b = executor.document.create_block();
        executor.document.add_root_block_to_page(&page_key, root_b);
        executor.document.get_block_mut(&root_b).unwrap().text =
            TextBuffer::from_str("alpha sibling");

        // Switch to BlockExcerpt on root_a.
        executor.view_mode = ViewMode::block_excerpt(page_key.clone(), root_a);
        executor.set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(root_a),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(
            search.open(&mut executor),
            "open should succeed in BlockExcerpt"
        );

        for ch in "alpha".chars() {
            search.insert_char(ch, &mut executor);
        }

        // Must find 2 matches (root_a and child_a1), NOT root_b.
        assert_eq!(
            search.matches().len(),
            2,
            "should find matches only in excerpt subtree"
        );
        let match_block_ids: HashSet<BlockId> =
            search.matches().iter().map(|m| m.block_id).collect();
        assert!(match_block_ids.contains(&root_a), "root_a should match");
        assert!(match_block_ids.contains(&child_a1), "child_a1 should match");
        assert!(
            !match_block_ids.contains(&root_b),
            "root_b (outside excerpt) must NOT match"
        );
    }

    #[test]
    fn block_excerpt_search_selects_matches_and_rejects_outside_blocks() {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = crate::core::document::Document::new();

        let page_key = PageKey::from_name("Excerpt");
        executor.document.get_or_create_page("Excerpt".to_string());
        let root_a = executor.document.create_block_with_text("alpha root");
        executor.document.add_root_block_to_page(&page_key, root_a);
        let child = executor.document.create_block_with_text("alpha child");
        executor.document.set_parent(&child, Some(root_a));
        let root_b = executor.document.create_block_with_text("alpha sibling");
        executor.document.add_root_block_to_page(&page_key, root_b);

        executor.view_mode = ViewMode::block_excerpt(page_key, root_a);
        executor.set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(root_a),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut search = PageSearchState::default();
        assert!(search.open(&mut executor));
        type_query(&mut search, &mut executor, "alpha");
        assert_eq!(executor.selected_block(), Some(root_a));

        search.find_next(&mut executor);
        assert_eq!(executor.selected_block(), Some(child));

        assert!(!executor.focus_match_for_page_search(root_b, 0));
        assert_eq!(executor.selected_block(), Some(child));
    }
}
