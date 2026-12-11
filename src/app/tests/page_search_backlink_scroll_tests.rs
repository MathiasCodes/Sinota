//! Regression tests: View Search must scroll the `SinglePage` viewport to an
//! active match inside the rendered backlinks section.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::app::runtime::input_dispatch::page_search::dispatch_page_search_key_event;
use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::{AppConfig, BacklinksSortOrder};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{SinglePageCursorContext, ViewMode};
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::renderer::PageVisualRow;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

const WIDTH: u16 = 80;
const HEIGHT: u16 = 20;

struct Harness {
    config: AppConfig,
    link_index: Rc<RefCell<LinkIndex>>,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    keymap: Keymap,
    terminal: Terminal<TestBackend>,
    first_page_block: BlockId,
    host_match_block: BlockId,
    backlink_block: BlockId,
}

impl Harness {
    /// A host page taller than the viewport, with its only "zebra" match in a
    /// backlink block (and optionally one in the page's first block).
    fn new(with_page_match: bool) -> Self {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = Document::new();

        let host_page = PageKey::from_name("Host");
        executor.document.get_or_create_page("Host".to_string());
        let mut host_blocks = Vec::new();
        for index in 0..40 {
            let text = if index == 0 && with_page_match {
                "zebra in page".to_string()
            } else {
                format!("page line {index}")
            };
            let block = executor.document.create_block_with_text(&text);
            executor.document.add_root_block_to_page(&host_page, block);
            host_blocks.push(block);
        }

        let source_page = PageKey::from_name("Source");
        executor.document.get_or_create_page("Source".to_string());
        let backlink_block = executor
            .document
            .create_block_with_text("[[Host]] backlink zebra here");
        executor
            .document
            .add_root_block_to_page(&source_page, backlink_block);
        Self::finish(
            link_index,
            executor,
            host_page,
            host_blocks[0],
            backlink_block,
            BacklinksSortOrder::Alphabetical,
        )
    }

    /// Mirrors the user's "Scheduling" page (sanitised): a long host page with
    /// "od" matches at the top and every "odb" match in a child or grandchild
    /// of a backlink block, inside fenced or inline code on long lines, from
    /// two journal pages.
    fn scheduling() -> (Self, Vec<BlockId>) {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = Document::new();

        let host_page = PageKey::from_name("Scheduling");
        executor
            .document
            .get_or_create_page("Scheduling".to_string());
        let mut host_blocks = Vec::new();
        for index in 0..236 {
            let text = match index {
                0 => "Code review notes for the module".to_string(),
                1 => "Another code path".to_string(),
                _ => format!("scheduling line {index}"),
            };
            let block = executor.document.create_block_with_text(&text);
            executor.document.add_root_block_to_page(&host_page, block);
            host_blocks.push(block);
        }

        let connection = "System.Data.Odbc|Driver={PostgreSQL Unicode};Server=db.example.invalid;\
                          Port=5432;Database=Solutions.Radiology.Scheduling;Uid=example_user;\
                          Pwd=placeholder;Pooling=true;MinPoolSize=1;MaxPoolSize=20";

        let older = PageKey::from_name("2025_02_18");
        executor
            .document
            .get_or_create_page("2025_02_18".to_string());
        let older_root = executor
            .document
            .create_block_with_text("[[Connection-String]] für [[Scheduling]] im [[Alphasystem]]:");
        executor.document.add_root_block_to_page(&older, older_root);
        let fenced_child = executor
            .document
            .create_block_with_text(&format!("```\n{connection}\n```"));
        executor
            .document
            .set_parent(&fenced_child, Some(older_root));

        let newer = PageKey::from_name("2026_11_23");
        executor
            .document
            .get_or_create_page("2026_11_23".to_string());
        let newer_root = executor
            .document
            .create_block_with_text("# [[Scheduling]] in [[Uhlenbrock]]");
        executor.document.add_root_block_to_page(&newer, newer_root);
        let conf_child = executor
            .document
            .create_block_with_text("Connectionstring in ConfWS eintragen");
        executor.document.set_parent(&conf_child, Some(newer_root));
        let inline_grandchild = executor
            .document
            .create_block_with_text(&format!("Wert: `{connection}`"));
        executor
            .document
            .set_parent(&inline_grandchild, Some(conf_child));
        let driver_child = executor
            .document
            .create_block_with_text("ODBC-Treiber installieren");
        executor
            .document
            .set_parent(&driver_child, Some(newer_root));

        let harness = Self::finish(
            link_index,
            executor,
            host_page,
            host_blocks[0],
            older_root,
            BacklinksSortOrder::MostRecent,
        );
        (harness, vec![fenced_child, inline_grandchild, driver_child])
    }

    fn finish(
        link_index: Rc<RefCell<LinkIndex>>,
        mut executor: CommandExecutor,
        host_page: PageKey,
        first_page_block: BlockId,
        backlink_block: BlockId,
        sort_order: BacklinksSortOrder,
    ) -> Self {
        executor.set_backlinks_sort_order(sort_order);
        executor.rebuild_link_index();

        executor.view_mode = ViewMode::single_page(host_page);
        executor.set_editor_mode_for_test(EditorMode::Edit {
            cursor: Cursor::new(first_page_block, 0),
            char_selection: None,
        });

        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.visual.backlinks.sort_order = sort_order;
        let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            Path::new("/tmp"),
            &executor,
            false,
        );
        runtime_state.workspace_ready = true;

        Self {
            config,
            link_index,
            executor,
            runtime_state,
            keymap: Keymap::arrow_first(),
            terminal: Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal initialises"),
            first_page_block,
            host_match_block: first_page_block,
            backlink_block,
        }
    }

    fn enter_select_mode(&mut self) {
        self.executor.set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(self.first_page_block),
            multi_block_selection: None,
            table_row_selection: None,
        });
    }

    fn render(&mut self) {
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::default();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut protocol_cache = InlineImageProtocolCache::new();
        let mut image_loader = InlineImageBgLoader::new();
        let mut image_commands = Vec::new();
        let image_machine = InlineImageRenderMachine::Disabled;
        let autocomplete_ui = Default::default();
        process_render_cycle(
            &mut self.terminal,
            RenderCycleContext {
                config: &self.config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: WIDTH as usize,
                inline_image_machine: &image_machine,
                inline_image_protocol_cache: &mut protocol_cache,
                inline_image_bg_loader: &mut image_loader,
                last_inline_image_commands: &mut image_commands,
                link_index: &self.link_index,
                executor: &mut self.executor,
                runtime_state: &mut self.runtime_state,
                keymap: &self.keymap,
                quick_open: &mut quick_open,
                command_list: &mut command_list,
                table_editor: None,
                workspace_switcher: &workspace_switcher,
                rename_page_dialog: &rename_page_dialog,
                delete_page_dialog: &delete_page_dialog,
                move_page_dialog: &move_page_dialog,
                autocomplete_ui: &autocomplete_ui,
                git_worker: None,
            },
        )
        .expect("render cycle succeeds");
    }

    fn press(&mut self, key: NormalizedKey) {
        assert!(dispatch_page_search_key_event(
            &key,
            &mut self.keymap,
            &mut self.executor,
            &mut self.runtime_state,
        ));
        self.render();
    }

    fn open_search_and_type(&mut self, query: &str) {
        assert!(self.runtime_state.page_search.open(&mut self.executor));
        self.render();
        for ch in query.chars() {
            self.press(NormalizedKey::char(ch));
        }
    }

    /// Whether some rendered row of `block_id` lies inside the visible window.
    fn block_row_visible(&self, block_id: BlockId) -> bool {
        let offset = self.runtime_state.viewport.scroll_offset();
        let height = self.runtime_state.last_viewport_area.height as usize;
        self.runtime_state
            .last_page_rows
            .iter()
            .enumerate()
            .any(|(index, row)| {
                matches!(row, PageVisualRow::Content(content) if content.block_id == block_id)
                    && index >= offset
                    && index < offset + height
            })
    }

    fn screen_text(&self) -> String {
        self.terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }
}

fn assert_backlink_match_visible(harness: &Harness) {
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(
        harness.runtime_state.viewport.scroll_offset() > 0,
        "viewport must scroll down to the backlink match"
    );
    assert!(
        harness.block_row_visible(harness.backlink_block),
        "backlink match row must be visible (offset {}, rows {})",
        harness.runtime_state.viewport.scroll_offset(),
        harness.runtime_state.last_page_rows.len()
    );
    assert!(harness.screen_text().contains("backlink zebra here"));
}

#[test]
fn typing_query_scrolls_to_backlink_match_in_edit_mode() {
    let mut harness = Harness::new(false);
    harness.render();
    assert_eq!(harness.runtime_state.viewport.scroll_offset(), 0);

    harness.open_search_and_type("zebra");

    assert_eq!(harness.executor.cursor_block_id(), harness.backlink_block);
    assert_backlink_match_visible(&harness);
}

#[test]
fn typing_query_scrolls_to_backlink_match_in_select_mode() {
    let mut harness = Harness::new(false);
    harness.enter_select_mode();
    harness.render();
    assert_eq!(harness.runtime_state.viewport.scroll_offset(), 0);

    harness.open_search_and_type("zebra");

    assert_eq!(
        harness.executor.selected_block(),
        Some(harness.backlink_block)
    );
    assert_backlink_match_visible(&harness);
}

#[test]
fn typing_query_scrolls_to_match_in_backlink_child_block() {
    let mut harness = Harness::new(false);
    harness
        .executor
        .document
        .get_block_mut(&harness.backlink_block)
        .unwrap()
        .text = crate::core::text::TextBuffer::from_str("[[Host]] backlink parent");
    let child = harness
        .executor
        .document
        .create_block_with_text("child zebra line");
    harness
        .executor
        .document
        .set_parent(&child, Some(harness.backlink_block));
    harness.executor.rebuild_link_index();
    harness.render();

    harness.open_search_and_type("zebra");

    assert_eq!(harness.executor.cursor_block_id(), child);
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(harness.runtime_state.viewport.scroll_offset() > 0);
    assert!(harness.block_row_visible(child));
    assert!(harness.screen_text().contains("child zebra line"));
}

#[test]
fn find_next_scrolls_between_page_and_backlink_matches() {
    let mut harness = Harness::new(true);
    harness.render();

    harness.open_search_and_type("zebra");
    assert_eq!(harness.executor.cursor_block_id(), harness.host_match_block);
    assert!(harness.block_row_visible(harness.host_match_block));

    harness.press(NormalizedKey::bare(NormalizedKeyCode::F(3)));
    assert_eq!(harness.executor.cursor_block_id(), harness.backlink_block);
    assert_backlink_match_visible(&harness);

    harness.press(NormalizedKey::bare(NormalizedKeyCode::F(3)));
    assert_eq!(harness.executor.cursor_block_id(), harness.host_match_block);
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(harness.block_row_visible(harness.host_match_block));
}

/// Distinct "odb" blocks in the order their rows appear on screen.
fn rendered_odb_block_order(harness: &Harness, odb_blocks: &[BlockId]) -> Vec<BlockId> {
    let mut order = Vec::new();
    for row in harness.runtime_state.last_page_rows.iter() {
        if let PageVisualRow::Content(content) = row
            && odb_blocks.contains(&content.block_id)
            && !order.contains(&content.block_id)
        {
            order.push(content.block_id);
        }
    }
    order
}

fn assert_scheduling_odb_match_revealed(harness: &Harness, odb_blocks: &[BlockId]) {
    let active = harness
        .runtime_state
        .page_search
        .active_match()
        .expect("odb has a match")
        .block_id;
    assert!(
        odb_blocks.contains(&active),
        "active match is a backlink block"
    );
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(
        harness.runtime_state.viewport.scroll_offset() > 0,
        "viewport must scroll to the backlink match (rows {})",
        harness.runtime_state.last_page_rows.len()
    );
    assert!(
        harness.block_row_visible(active),
        "active backlink match row must be visible (offset {}, rows {})",
        harness.runtime_state.viewport.scroll_offset(),
        harness.runtime_state.last_page_rows.len()
    );
}

#[test]
fn scheduling_typing_odb_scrolls_to_nested_code_backlink_match_in_edit_mode() {
    let (mut harness, odb_blocks) = Harness::scheduling();
    harness.render();

    harness.open_search_and_type("od");
    assert_eq!(harness.runtime_state.viewport.scroll_offset(), 0);
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );

    harness.press(NormalizedKey::char('b'));
    let active = harness
        .runtime_state
        .page_search
        .active_match()
        .unwrap()
        .block_id;
    assert_eq!(active, rendered_odb_block_order(&harness, &odb_blocks)[0]);
    assert_eq!(harness.executor.cursor_block_id(), active);
    assert_scheduling_odb_match_revealed(&harness, &odb_blocks);
}

#[test]
fn scheduling_typing_odb_scrolls_to_nested_code_backlink_match_in_select_mode() {
    let (mut harness, odb_blocks) = Harness::scheduling();
    harness.enter_select_mode();
    harness.render();

    harness.open_search_and_type("od");
    assert_eq!(harness.runtime_state.viewport.scroll_offset(), 0);

    harness.press(NormalizedKey::char('b'));
    let active = harness
        .runtime_state
        .page_search
        .active_match()
        .unwrap()
        .block_id;
    assert_eq!(active, rendered_odb_block_order(&harness, &odb_blocks)[0]);
    assert_eq!(harness.executor.selected_block(), Some(active));
    assert_scheduling_odb_match_revealed(&harness, &odb_blocks);
}

#[test]
fn scheduling_find_next_visits_every_nested_code_backlink_match() {
    for select_mode in [false, true] {
        let (mut harness, odb_blocks) = Harness::scheduling();
        if select_mode {
            harness.enter_select_mode();
        }
        harness.render();
        harness.open_search_and_type("odb");
        let count = harness.runtime_state.page_search.match_count();
        assert!(count >= 3);
        let mut visited = Vec::new();
        for _ in 0..count {
            assert_scheduling_odb_match_revealed(&harness, &odb_blocks);
            visited.push(
                harness
                    .runtime_state
                    .page_search
                    .active_match()
                    .unwrap()
                    .block_id,
            );
            harness.press(NormalizedKey::bare(NormalizedKeyCode::F(3)));
        }
        // MostRecent: 2026_11_23 (inline grandchild, driver child) above
        // 2025_02_18 (fenced child); F3 follows screen order.
        let expected = vec![odb_blocks[1], odb_blocks[2], odb_blocks[0]];
        assert_eq!(visited, expected);
        assert_eq!(rendered_odb_block_order(&harness, &odb_blocks), expected);
    }
}

#[test]
fn select_mode_search_scrolls_to_page_block_starting_with_code_fence() {
    let mut harness = Harness::new(false);
    let page = PageKey::from_name("Host");
    let fenced = harness
        .executor
        .document
        .create_block_with_text("```\nquokka code line\n```");
    harness
        .executor
        .document
        .add_root_block_to_page(&page, fenced);
    harness.enter_select_mode();
    harness.render();

    harness.open_search_and_type("quokka");

    assert_eq!(harness.executor.selected_block(), Some(fenced));
    assert_eq!(
        harness.executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(harness.runtime_state.viewport.scroll_offset() > 0);
    assert!(harness.block_row_visible(fenced));
    assert!(harness.screen_text().contains("quokka code line"));
}

#[test]
fn block_excerpt_search_expands_collapsed_descendant_and_scrolls() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.document = Document::new();

    let page = PageKey::from_name("Excerpt");
    executor.document.get_or_create_page("Excerpt".to_string());
    let root = executor.document.create_block_with_text("excerpt root");
    executor.document.add_root_block_to_page(&page, root);
    for index in 0..40 {
        let block = executor
            .document
            .create_block_with_text(&format!("filler line {index}"));
        executor.document.set_parent(&block, Some(root));
    }
    let collapsed = executor.document.create_block_with_text("collapsed holder");
    executor.document.set_parent(&collapsed, Some(root));
    let target = executor.document.create_block_with_text("hidden zebra");
    executor.document.set_parent(&target, Some(collapsed));
    executor
        .document
        .get_block_mut(&collapsed)
        .unwrap()
        .collapsed = true;

    let mut harness = Harness::finish(
        link_index,
        executor,
        page.clone(),
        root,
        root,
        BacklinksSortOrder::Alphabetical,
    );
    harness.executor.view_mode = ViewMode::block_excerpt(page, root);
    harness
        .executor
        .set_editor_mode_for_test(EditorMode::Select {
            selected_block: Some(root),
            multi_block_selection: None,
            table_row_selection: None,
        });
    harness.render();
    assert_eq!(harness.runtime_state.viewport.scroll_offset(), 0);

    harness.open_search_and_type("zebra");

    assert_eq!(harness.executor.selected_block(), Some(target));
    assert!(
        !harness
            .executor
            .document
            .get_block(&collapsed)
            .unwrap()
            .collapsed
    );
    assert!(harness.runtime_state.viewport.scroll_offset() > 0);
    assert!(harness.block_row_visible(target));
}

#[test]
fn select_mode_search_scrolls_to_stream_block_starting_with_code_fence() {
    let mut harness = Harness::new(false);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 6, 12).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal = PageKey::from_name(&journal_name);
    harness
        .executor
        .document
        .get_or_create_page(journal_name.clone());
    let mut first = None;
    for index in 0..40 {
        let block = harness
            .executor
            .document
            .create_block_with_text(&format!("journal line {index}"));
        harness
            .executor
            .document
            .add_root_block_to_page(&journal, block);
        first.get_or_insert(block);
    }
    let fenced = harness
        .executor
        .document
        .create_block_with_text("```\nquokka code line\n```");
    harness
        .executor
        .document
        .add_root_block_to_page(&journal, fenced);
    harness.executor.rebuild_link_index();
    harness.executor.view_mode = ViewMode::journal_stream(date);
    harness
        .executor
        .set_editor_mode_for_test(EditorMode::Select {
            selected_block: first,
            multi_block_selection: None,
            table_row_selection: None,
        });
    harness.render();

    harness.open_search_and_type("quokka");

    assert_eq!(harness.executor.selected_block(), Some(fenced));
    let offset = harness.runtime_state.viewport.scroll_offset();
    assert!(offset > 0);
    let height = harness.runtime_state.last_viewport_area.height as usize;
    let visible = harness
        .runtime_state
        .last_stream_rows
        .iter()
        .enumerate()
        .any(|(index, row)| {
            matches!(row, crate::ui::renderer::StreamVisualRow::Content(content)
                if content.block_id == fenced)
                && index >= offset
                && index < offset + height
        });
    assert!(
        visible,
        "fenced block row must be visible (offset {offset})"
    );
    assert!(harness.screen_text().contains("quokka code line"));
}
