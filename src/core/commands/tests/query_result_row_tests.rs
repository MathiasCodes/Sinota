use super::super::{Command, CommandExecutor, EditorMode};
use crate::core::commands::actionable_target::ActionableTargetOutcome;
use crate::core::commands::types::TableRowSelection;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::navigation_history::{HistoryEntry, NavigationHistory};
use crate::core::page_query::{PageCandidateOrigin, PageMatchSource, PageMatchTier};
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
use crate::core::view_state::{PaneId, ViewState, ViewTarget};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

fn build_query_executor() -> (CommandExecutor, PageKey, PageKey, PageKey, BlockId) {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let alpha = PageKey::from_name("alpha");
    let beta = PageKey::from_name("beta");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("alpha".to_string());
    document.get_or_create_page("beta".to_string());

    let query_block = document
        .create_block_with_text("{{query\nFROM pages\nSELECT page.link, page.name\nVIEW TABLE\n}}");
    document.add_root_block_to_page(&host, query_block);

    let alpha_block = document.create_block_with_text("alpha body");
    document.add_root_block_to_page(&alpha, alpha_block);
    let beta_block = document.create_block_with_text("beta body");
    document.add_root_block_to_page(&beta, beta_block);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, host, alpha, beta, query_block)
}

fn build_filtered_query_executor() -> (CommandExecutor, PageKey, PageKey, BlockId) {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let alpha = PageKey::from_name("alpha");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("alpha".to_string());

    let query_block = document.create_block_with_text(
        "{{query\nFROM pages\nWHERE page.name IS \"alpha\"\nSELECT page.link, page.name\nVIEW TABLE\n}}",
    );
    document.add_root_block_to_page(&host, query_block);

    let alpha_block = document.create_block_with_text("alpha body");
    document.add_root_block_to_page(&alpha, alpha_block);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, host, alpha, query_block)
}

fn build_list_query_executor() -> (CommandExecutor, PageKey, PageKey, BlockId) {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let alpha = PageKey::from_name("alpha");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("alpha".to_string());

    let query_block = document.create_block_with_text(
        "{{query\nFROM pages\nWHERE page.name IS \"alpha\"\nSELECT page.link, page.name\nVIEW LIST\n}}",
    );
    document.add_root_block_to_page(&host, query_block);

    let alpha_block = document.create_block_with_text("alpha body");
    document.add_root_block_to_page(&alpha, alpha_block);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, host, alpha, query_block)
}

fn build_same_page_block_query_executor() -> (CommandExecutor, PageKey, BlockId, BlockId, BlockId) {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let source_page = PageKey::from_name("source page");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("source page".to_string());

    let query_block = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link, block.page\nVIEW TABLE\n}}",
    );
    document.add_root_block_to_page(&host, query_block);

    let first_source = document.create_block_with_text("First source #Link");
    document.add_root_block_to_page(&source_page, first_source);
    let second_source = document.create_block_with_text("Second source #Link");
    document.add_root_block_to_page(&source_page, second_source);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (
        executor,
        source_page,
        query_block,
        first_source,
        second_source,
    )
}

fn build_journal_block_query_executor() -> (CommandExecutor, PageKey, BlockId, BlockId) {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let journal_page = PageKey::from_name("2026_07_17");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page_with_key(journal_page.clone(), "2026-07-17".to_string());

    let query_block = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link, block.page\nVIEW TABLE\n}}",
    );
    document.add_root_block_to_page(&host, query_block);

    let journal_source = document.create_block_with_text("Journal source #Link");
    document.add_root_block_to_page(&journal_page, journal_source);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, journal_page, query_block, journal_source)
}

#[test]
fn selecting_query_block_can_select_rendered_result_rows_without_mutating_query_text() {
    let (mut executor, _host, _alpha, _beta, query_block) = build_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let before = executor
        .document
        .get_block(&query_block)
        .expect("query block")
        .text
        .to_string();

    let result = executor.execute(Command::SelectNextBlock);

    assert!(result.success);
    let mode = executor.editor_mode();
    assert_eq!(mode.selected_block(), Some(query_block));
    assert!(mode.table_row_selection().is_some());
    let after = executor
        .document
        .get_block(&query_block)
        .expect("query block")
        .text
        .to_string();
    assert_eq!(after, before);
}

#[test]
fn block_query_result_row_selection_remaps_by_page_and_source_block() {
    let (executor, source_page, query_block, first_source, second_source) =
        build_same_page_block_query_executor();
    let previous =
        TableRowSelection::query_result_row_for_source(1, source_page.clone(), Some(second_source));

    let remapped = executor
        .remap_query_result_row_selection(query_block, &previous)
        .expect("selection should remap to matching block-backed row");

    assert_eq!(remapped.active_row_index(), 1);
    assert_eq!(remapped.source_page_key.as_ref(), Some(&source_page));
    assert_eq!(remapped.source_block_id, Some(second_source));
    assert_ne!(remapped.source_block_id, Some(first_source));
}

#[test]
fn block_query_result_row_selection_remaps_by_source_block_after_page_rename_reorders_rows() {
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let first_page = PageKey::from_name("alpha page");
    let selected_old_page = PageKey::from_name("omega page");

    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("alpha page".to_string());
    document.get_or_create_page("omega page".to_string());

    let query_block = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link, block.page\nVIEW TABLE\n}}",
    );
    document.add_root_block_to_page(&host, query_block);

    let first_source = document.create_block_with_text("First source #Link");
    document.add_root_block_to_page(&first_page, first_source);
    let selected_source = document.create_block_with_text("Selected source #Link");
    document.add_root_block_to_page(&selected_old_page, selected_source);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(query_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    let previous = TableRowSelection::query_result_row_for_source(
        1,
        selected_old_page.clone(),
        Some(selected_source),
    );

    let selected_new_page = executor
        .document
        .rename_page(&selected_old_page, "Aardvark page".to_string())
        .expect("selected source page should rename");
    let table = executor
        .query_result_table_for_block(query_block)
        .expect("block query table after page rename");
    assert_eq!(table.rows[0].source_block_id, Some(selected_source));
    assert_eq!(table.rows[1].source_block_id, Some(first_source));

    let remapped = executor
        .remap_query_result_row_selection(query_block, &previous)
        .expect("selection should remap to the same block-backed row");

    assert_eq!(remapped.active_row_index(), 0);
    assert_eq!(remapped.source_page_key.as_ref(), Some(&selected_new_page));
    assert_eq!(remapped.source_block_id, Some(selected_source));
    assert_ne!(remapped.source_block_id, Some(first_source));
}

#[test]
fn stepping_block_query_result_rows_stores_source_block_identity() {
    let (mut executor, source_page, query_block, _first_source, second_source) =
        build_same_page_block_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::SelectNextBlock).success);

    let mode = executor.editor_mode();
    let selection = mode
        .table_row_selection()
        .expect("second query result row should be selected");
    assert_eq!(selection.active_row_index(), 1);
    assert_eq!(selection.source_page_key.as_ref(), Some(&source_page));
    assert_eq!(selection.source_block_id, Some(second_source));
}

#[test]
fn enter_on_query_result_row_opens_source_page() {
    let (mut executor, _host, alpha, _beta, query_block) = build_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn enter_on_normal_page_block_query_result_row_opens_source_block() {
    let (mut executor, source_page, query_block, _first_source, second_source) =
        build_same_page_block_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::SelectNextBlock).success);

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page));
    assert_eq!(executor.editor_mode().selected_block(), Some(second_source));
    assert!(executor.editor_mode().table_row_selection().is_none());
}

#[test]
fn enter_on_journal_block_query_result_row_opens_journal_stream_source_block() {
    let (mut executor, _journal_page, query_block, journal_source) =
        build_journal_block_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::JournalStream { anchor_date, .. }
            if anchor_date == chrono::NaiveDate::from_ymd_opt(2026, 7, 17).unwrap()
    ));
    assert_eq!(
        executor.editor_mode().selected_block(),
        Some(journal_source)
    );
    assert!(executor.editor_mode().table_row_selection().is_none());
}

#[test]
fn explicit_reference_open_retains_revealed_source_after_focus_navigation_and_history_restore() {
    let (mut executor, _journal_page, query_block, journal_source) =
        build_journal_block_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    let active_target = executor.current_view_target();

    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );

    assert_eq!(executor.current_view_target(), active_target);
    let reference = executor.pane_state.reference().expect("reference pane");
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::JournalStream
    );
    assert_eq!(
        reference
            .state
            .journal_stream_state
            .as_ref()
            .expect("journal routing state")
            .anchor_date,
        chrono::NaiveDate::from_ymd_opt(2026, 7, 17).unwrap()
    );
    assert!(matches!(
        reference.state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert_eq!(reference.state.source_reveal_block, Some(journal_source));
    assert!(executor.document.get_block(&journal_source).is_some());

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.selected_block(), None);
    assert_eq!(executor.editor_mode().cursor(), None);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .state
            .source_reveal_block,
        Some(journal_source)
    );

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Away".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::JournalStream
    );
    let restored = executor
        .pane_state
        .reference()
        .expect("restored reference pane");
    assert_eq!(restored.state.source_reveal_block, Some(journal_source));
    assert_eq!(executor.selected_block(), None);
    assert_eq!(executor.editor_mode().cursor(), None);
}

#[test]
fn opening_block_query_result_source_participates_in_normal_navigation_history() {
    let (mut executor, source_page, query_block, _first_source, second_source) =
        build_same_page_block_query_executor();
    executor.view_mode = ViewMode::single_page(PageKey::from_name("query host"));
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::SelectNextBlock).success);

    let open_result = executor.execute(Command::EnterEditFromSelection);

    assert!(open_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page));
    assert_eq!(executor.editor_mode().selected_block(), Some(second_source));
    assert!(executor.navigation_history.can_go_back());
}

#[test]
fn opening_query_result_source_page_participates_in_normal_navigation_history() {
    let (mut executor, host, alpha, _beta, query_block) = build_query_executor();
    executor.view_mode = ViewMode::single_page(host.clone());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);

    let open_result = executor.execute(Command::EnterEditFromSelection);

    assert!(open_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha));
    assert!(executor.navigation_history.can_go_back());

    let back_result = executor.execute(Command::NavigateBack);

    assert!(back_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(host));
    assert!(executor.navigation_history.can_go_forward());
}

#[test]
fn enter_on_view_list_query_result_row_opens_source_page() {
    let (mut executor, _host, alpha, query_block) = build_list_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    assert!(executor.execute(Command::SelectNextBlock).success);
    let mode = executor.editor_mode();
    let selection = mode
        .table_row_selection()
        .expect("list query result row should be selected");
    assert!(selection.is_query_result_row());

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn block_query_results_recompute_after_tag_text_and_position_changes() {
    let (mut executor, source_page, query_block, first_source, second_source) =
        build_same_page_block_query_executor();
    let table = executor
        .query_result_table_for_block(query_block)
        .expect("initial block query table");
    assert_eq!(table.rows.len(), 2);

    let second = executor
        .document
        .get_block_mut(&second_source)
        .expect("second source");
    let len = second.text.len_bytes();
    second.text.delete(0, len);
    second.text.insert(0, "Second source without tag");
    let table = executor
        .query_result_table_for_block(query_block)
        .expect("block query table after removing tag");
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].source_block_id, Some(first_source));

    let second = executor
        .document
        .get_block_mut(&second_source)
        .expect("second source");
    let len = second.text.len_bytes();
    second.text.delete(0, len);
    second.text.insert(0, "Second source #Link retagged");
    assert!(
        executor
            .document
            .remove_root_block_from_page(&source_page, &second_source)
    );
    assert!(
        executor
            .document
            .insert_root_block_at(&source_page, 0, second_source)
    );

    let table = executor
        .query_result_table_for_block(query_block)
        .expect("block query table after retagging and moving");
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].source_block_id, Some(second_source));
    assert_eq!(table.rows[1].source_block_id, Some(first_source));
}

#[test]
fn block_query_results_recompute_after_page_rename_and_removal() {
    let (mut executor, source_page, query_block, _first_source, _second_source) =
        build_same_page_block_query_executor();
    let renamed = executor
        .document
        .rename_page(&source_page, "Renamed source".to_string())
        .expect("source page should rename");

    let table = executor
        .query_result_table_for_block(query_block)
        .expect("block query table after page rename");
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows.iter().all(|row| row.source_page_key == renamed));
    assert!(table.rows.iter().all(|row| {
        row.cells
            .iter()
            .any(|cell| cell.value.display_text() == "Renamed source")
    }));

    assert!(executor.document.remove_page(&renamed));
    let table = executor
        .query_result_table_for_block(query_block)
        .expect("block query table after page removal");
    assert!(table.rows.is_empty());
}

#[test]
fn stale_block_query_result_selection_remaps_or_clears_after_recompute() {
    let (mut executor, source_page, query_block, first_source, second_source) =
        build_same_page_block_query_executor();
    let previous =
        TableRowSelection::query_result_row_for_source(1, source_page.clone(), Some(second_source));
    assert!(
        executor
            .document
            .remove_root_block_from_page(&source_page, &second_source)
    );

    let remapped = executor
        .remap_query_result_row_selection(query_block, &previous)
        .expect("selection should fall back deterministically while rows remain");
    assert_eq!(remapped.active_row_index(), 0);
    assert_eq!(remapped.source_block_id, Some(first_source));

    let first = executor
        .document
        .get_block_mut(&first_source)
        .expect("first source");
    let len = first.text.len_bytes();
    first.text.delete(0, len);
    first.text.insert(0, "First source without tag");

    assert!(
        executor
            .remap_query_result_row_selection(query_block, &remapped)
            .is_none()
    );
}

#[test]
fn enter_on_query_result_row_opens_empty_source_page() {
    let (mut executor, _host, _alpha, _beta, query_block) = build_query_executor();
    let empty = PageKey::from_name("empty");
    executor.document.get_or_create_page("empty".to_string());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection::query_result_row(2, empty.clone())),
    });

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(empty));
    assert_eq!(executor.editor_mode().selected_block(), None);
    assert!(executor.editor_mode().table_row_selection().is_none());
}

#[test]
fn enter_on_stale_query_result_row_with_no_rows_clears_selection_without_raw_edit() {
    let (mut executor, host, _alpha, query_block) = build_filtered_query_executor();
    executor.view_mode = ViewMode::single_page(host.clone());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.editor_mode().table_row_selection().is_some());

    let block = executor
        .document
        .get_block_mut(&query_block)
        .expect("query block");
    let len = block.text.len_bytes();
    block.text.delete(0, len);
    block.text.insert(
        0,
        "{{query\nFROM pages\nWHERE page.properties.status IS \"missing\"\nSELECT page.link, page.name\nVIEW TABLE\n}}",
    );
    assert_eq!(
        executor
            .query_result_table_for_block(query_block)
            .expect("query result table")
            .rows
            .len(),
        0
    );

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(host));
    assert_eq!(executor.editor_mode().selected_block(), Some(query_block));
    assert!(executor.editor_mode().table_row_selection().is_none());
    assert!(!matches!(executor.editor_mode(), EditorMode::Edit { .. }));
}

#[test]
fn enter_on_raw_query_block_selection_enters_edit_mode_for_query_text() {
    let (mut executor, _host, _alpha, _beta, query_block) = build_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit mode");
    };
    assert_eq!(cursor.block_id, query_block);
    assert_eq!(
        cursor.byte_offset,
        executor
            .document
            .get_block(&query_block)
            .expect("query block")
            .text
            .len_bytes()
    );
}

#[test]
fn query_result_row_selection_remaps_across_recomputation() {
    let (mut executor, _host, _alpha, beta, query_block) = build_query_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::SelectNextBlock).success);

    assert!(executor.document.remove_page(&beta));

    let result = executor.execute(Command::SelectNextBlock);

    assert!(result.success);
    let mode = executor.editor_mode();
    assert_eq!(mode.selected_block(), Some(query_block));
    let selection = mode
        .table_row_selection()
        .expect("selection should remap to nearest remaining row");
    assert!(selection.active_row_index() < 3);
}

#[derive(Clone, Copy)]
enum Pck11cSourceKind {
    OrdinaryPage,
    JournalPage,
    OrdinaryBlock,
    JournalBlock,
}

struct Pck11cFixture {
    document: Document,
    host: PageKey,
    ordinary_page: PageKey,
    ordinary_ancestors: [BlockId; 2],
    ordinary_block: BlockId,
    journal_page: PageKey,
    journal_ancestors: [BlockId; 2],
    journal_block: BlockId,
    journal_date: NaiveDate,
    seed_page: PageKey,
    markdown_table: BlockId,
    ordinary_page_query: BlockId,
    journal_page_query: BlockId,
    ordinary_block_query: BlockId,
    journal_block_query: BlockId,
}

impl Pck11cFixture {
    fn query_block(&self, kind: Pck11cSourceKind) -> BlockId {
        match kind {
            Pck11cSourceKind::OrdinaryPage => self.ordinary_page_query,
            Pck11cSourceKind::JournalPage => self.journal_page_query,
            Pck11cSourceKind::OrdinaryBlock => self.ordinary_block_query,
            Pck11cSourceKind::JournalBlock => self.journal_block_query,
        }
    }

    fn source(&self, kind: Pck11cSourceKind) -> (PageKey, Option<BlockId>) {
        match kind {
            Pck11cSourceKind::OrdinaryPage => (self.ordinary_page.clone(), None),
            Pck11cSourceKind::JournalPage => (self.journal_page.clone(), None),
            Pck11cSourceKind::OrdinaryBlock => {
                (self.ordinary_page.clone(), Some(self.ordinary_block))
            }
            Pck11cSourceKind::JournalBlock => (self.journal_page.clone(), Some(self.journal_block)),
        }
    }

    fn first_page_block(&self, kind: Pck11cSourceKind) -> BlockId {
        match kind {
            Pck11cSourceKind::OrdinaryPage | Pck11cSourceKind::OrdinaryBlock => {
                self.ordinary_ancestors[0]
            }
            Pck11cSourceKind::JournalPage | Pck11cSourceKind::JournalBlock => {
                self.journal_ancestors[0]
            }
        }
    }

    fn collapsed_ancestors(&self, kind: Pck11cSourceKind) -> Option<[BlockId; 2]> {
        match kind {
            Pck11cSourceKind::OrdinaryBlock => Some(self.ordinary_ancestors),
            Pck11cSourceKind::JournalBlock => Some(self.journal_ancestors),
            Pck11cSourceKind::OrdinaryPage | Pck11cSourceKind::JournalPage => None,
        }
    }
}

fn pck11c_fixture() -> Pck11cFixture {
    let mut document = Document::new();
    let host = PageKey::from_name("Query Host");
    let ordinary_page = PageKey::from_name("Ordinary Source");
    let journal_date = NaiveDate::from_ymd_opt(2026, 7, 17).expect("valid journal date");
    let journal_page = PageKey::from_name("2026_07_17");
    let seed_page = PageKey::from_name("Reference Seed");
    document.get_or_create_page("Query Host".to_string());
    document.get_or_create_page("Ordinary Source".to_string());
    document.get_or_create_page_with_key(journal_page.clone(), "2026-07-17".to_string());
    document.get_or_create_page("Reference Seed".to_string());

    let ordinary_root = document.create_block_with_text("Ordinary root");
    let ordinary_parent = document.create_block_with_text("Ordinary parent");
    let ordinary_block = document.create_block_with_text("Ordinary source #PckOrdinary");
    let journal_root = document.create_block_with_text("Journal root");
    let journal_parent = document.create_block_with_text("Journal parent");
    let journal_block = document.create_block_with_text("Journal source #PckJournal");
    let seed_block = document.create_block_with_text("reference seed");
    assert!(document.add_root_block_to_page(&ordinary_page, ordinary_root));
    assert!(document.set_parent(&ordinary_parent, Some(ordinary_root)));
    assert!(document.set_parent(&ordinary_block, Some(ordinary_parent)));
    assert!(document.add_root_block_to_page(&journal_page, journal_root));
    assert!(document.set_parent(&journal_parent, Some(journal_root)));
    assert!(document.set_parent(&journal_block, Some(journal_parent)));
    assert!(document.add_root_block_to_page(&seed_page, seed_block));
    for ancestor in [ordinary_root, ordinary_parent, journal_root, journal_parent] {
        document.get_block_mut(&ancestor).unwrap().collapsed = true;
    }

    let ordinary_page_query = document.create_block_with_text(
        "{{query\nFROM pages\nWHERE page.name IS \"Ordinary Source\"\nSELECT page.link\nVIEW TABLE\n}}",
    );
    let journal_page_query = document.create_block_with_text(
        "{{query\nFROM pages\nWHERE page.name IS \"2026-07-17\"\nSELECT page.link\nVIEW TABLE\n}}",
    );
    let ordinary_block_query = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"PckOrdinary\"\nSELECT block.link\nVIEW TABLE\n}}",
    );
    let journal_block_query = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"PckJournal\"\nSELECT block.link\nVIEW TABLE\n}}",
    );
    let markdown_table = document.create_block_with_text("| A |\n|---|\n| B |");
    for block in [
        ordinary_page_query,
        journal_page_query,
        ordinary_block_query,
        journal_block_query,
        markdown_table,
    ] {
        assert!(document.add_root_block_to_page(&host, block));
    }
    document.clear_all_dirty_flags();

    Pck11cFixture {
        document,
        host,
        ordinary_page,
        ordinary_ancestors: [ordinary_root, ordinary_parent],
        ordinary_block,
        journal_page,
        journal_ancestors: [journal_root, journal_parent],
        journal_block,
        journal_date,
        seed_page,
        markdown_table,
        ordinary_page_query,
        journal_page_query,
        ordinary_block_query,
        journal_block_query,
    }
}

const PCK11C_SOURCE_SCROLL_TOP: usize = 37;
const PCK11C_DESTINATION_SCROLL_TOP: usize = 73;

fn pck11c_unselected_state(scroll_top: usize) -> ViewState {
    ViewState::new(
        EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        },
        scroll_top,
        None,
    )
}

fn pck11c_seed_navigation_history(fixture: &Pck11cFixture) -> NavigationHistory {
    let mut history = NavigationHistory::new(50);
    history.push(HistoryEntry::new(
        ViewTarget::SinglePage(fixture.seed_page.clone()),
        pck11c_unselected_state(11),
    ));
    history.push(HistoryEntry::new(
        ViewTarget::SinglePage(fixture.ordinary_page.clone()),
        pck11c_unselected_state(19),
    ));
    let retained_forward = HistoryEntry::new(
        ViewTarget::SinglePage(fixture.journal_page.clone()),
        pck11c_unselected_state(23),
    );
    let previous = history
        .navigate_back(retained_forward)
        .expect("seeded back history");
    assert_eq!(
        previous.target,
        ViewTarget::SinglePage(fixture.ordinary_page.clone())
    );
    assert_eq!(previous.state.scroll_top, 19);
    history
}

type Pck11cHistoryContents = Vec<(ViewTarget, ViewState)>;

fn pck11c_history_contents(
    history: &NavigationHistory,
) -> (Pck11cHistoryContents, Pck11cHistoryContents) {
    let sentinel = || {
        HistoryEntry::new(
            ViewTarget::SinglePage(PageKey::from_name("PCK-11C history sentinel")),
            pck11c_unselected_state(0),
        )
    };
    let mut back_history = history.clone();
    let mut back = Vec::new();
    while let Some(entry) = back_history.navigate_back(sentinel()) {
        back.push((entry.target, entry.state));
    }
    let mut forward_history = history.clone();
    let mut forward = Vec::new();
    while let Some(entry) = forward_history.navigate_forward(sentinel()) {
        forward.push((entry.target, entry.state));
    }
    (back, forward)
}

fn assert_pck11c_history_contents_eq(actionable: &NavigationHistory, legacy: &NavigationHistory) {
    assert_eq!(
        pck11c_history_contents(actionable),
        pck11c_history_contents(legacy)
    );
}

fn seed_pck11c_destination_scroll(
    executor: &mut CommandExecutor,
    fixture: &Pck11cFixture,
    kind: Pck11cSourceKind,
) -> Option<usize> {
    let target = match kind {
        Pck11cSourceKind::OrdinaryPage => ViewTarget::SinglePage(fixture.ordinary_page.clone()),
        Pck11cSourceKind::JournalPage => ViewTarget::SinglePage(fixture.journal_page.clone()),
        Pck11cSourceKind::OrdinaryBlock | Pck11cSourceKind::JournalBlock => return None,
    };
    let state = ViewState::new(
        EditorMode::Select {
            selected_block: Some(fixture.first_page_block(kind)),
            multi_block_selection: None,
            table_row_selection: None,
        },
        PCK11C_DESTINATION_SCROLL_TOP,
        None,
    );
    executor.view_state_store.insert(target, state);
    Some(PCK11C_DESTINATION_SCROLL_TOP)
}

fn pck11c_ancestor_collapse_state(
    executor: &CommandExecutor,
    fixture: &Pck11cFixture,
    kind: Pck11cSourceKind,
) -> Option<[bool; 2]> {
    fixture.collapsed_ancestors(kind).map(|ancestors| {
        ancestors.map(|ancestor| executor.document.get_block(&ancestor).unwrap().collapsed)
    })
}

fn prepopulate_pck11c_undo_and_redo(executor: &mut CommandExecutor) {
    let before = executor.document.clone();
    let mode = executor.editor_mode().clone();
    executor.record_transaction(
        Command::InsertText {
            text: "first".to_string(),
        },
        before.clone(),
        mode.clone(),
    );
    executor.record_transaction(Command::DeleteForward, before, mode);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

fn pck11c_executor(fixture: &Pck11cFixture, kind: Pck11cSourceKind) -> CommandExecutor {
    let query_block = fixture.query_block(kind);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&fixture.document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        fixture.document.clone(),
        Cursor::new(query_block, 0),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(fixture.host.clone());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    let expected = fixture.source(kind);
    let mode = executor.editor_mode();
    let selection = mode
        .table_row_selection()
        .expect("query result row selection");
    assert_eq!(selection.source_page_key.as_ref(), Some(&expected.0));
    assert_eq!(selection.source_block_id, expected.1);
    prepopulate_pck11c_undo_and_redo(&mut executor);
    executor.navigation_history = pck11c_seed_navigation_history(fixture);
    executor.save_current_view_state(PCK11C_SOURCE_SCROLL_TOP);
    executor.document.clear_all_dirty_flags();
    executor
}

fn assert_pck11c_resolution_read_only(kind: Pck11cSourceKind) {
    let fixture = pck11c_fixture();
    let executor = pck11c_executor(&fixture, kind);
    let (expected_page, expected_block) = fixture.source(kind);
    let target = executor.current_view_target();
    let mode = executor.editor_mode().clone();
    let panes = executor.pane_state.clone();
    let history = executor.navigation_history.clone();
    let alert = executor.status_alert().cloned();
    let page_count = executor.document.pages().count();
    let block_count = executor.document.blocks().count();

    match expected_block {
        Some(expected_block) => assert!(matches!(
            executor.resolve_actionable_target(),
            ActionableTargetOutcome::ExistingBlock { block_id, page_key }
                if block_id == expected_block && page_key == expected_page
        )),
        None => {
            let display_name = executor
                .document
                .get_page(&expected_page)
                .expect("source page")
                .display_name
                .clone();
            assert!(matches!(
                executor.resolve_actionable_target(),
                ActionableTargetOutcome::ExistingPage { query, selected_match }
                    if query == expected_page.as_str()
                        && selected_match.page_key == expected_page
                        && selected_match.display_name == display_name
                        && selected_match.tier == PageMatchTier::Exact
                        && selected_match.source == PageMatchSource::Name
                        && selected_match.origin == PageCandidateOrigin::Existing
            ));
        }
    }
    assert_eq!(executor.current_view_target(), target);
    assert_eq!(executor.editor_mode(), mode);
    assert_eq!(executor.pane_state, panes);
    assert_eq!(executor.navigation_history, history);
    assert_eq!(executor.status_alert(), alert.as_ref());
    assert_eq!(executor.document.pages().count(), page_count);
    assert_eq!(executor.document.blocks().count(), block_count);
    assert!(executor.document.pages().all(|page| !page.dirty));
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

fn pck11c_active_pair(kind: Pck11cSourceKind) -> (Pck11cFixture, CommandExecutor, CommandExecutor) {
    let fixture = pck11c_fixture();
    let mut legacy = pck11c_executor(&fixture, kind);
    let mut actionable = pck11c_executor(&fixture, kind);
    let expected_scroll = seed_pck11c_destination_scroll(&mut legacy, &fixture, kind);
    assert_eq!(
        seed_pck11c_destination_scroll(&mut actionable, &fixture, kind),
        expected_scroll
    );
    let legacy_result = legacy.execute(Command::EnterEditFromSelection);
    let actionable_result = actionable.execute(Command::OpenActionableTarget);
    assert!(legacy_result.success && actionable_result.success);
    assert_eq!(actionable_result.shared_document_mutation, Some(false));
    assert_eq!(actionable.view_mode, legacy.view_mode);
    assert_eq!(actionable.editor_mode(), legacy.editor_mode());
    assert_eq!(
        actionable_result.restored_scroll_top,
        legacy_result.restored_scroll_top
    );
    assert_eq!(actionable_result.restored_scroll_top, expected_scroll);
    assert_pck11c_history_contents_eq(&actionable.navigation_history, &legacy.navigation_history);
    assert_eq!(
        pck11c_ancestor_collapse_state(&actionable, &fixture, kind),
        pck11c_ancestor_collapse_state(&legacy, &fixture, kind)
    );
    if fixture.collapsed_ancestors(kind).is_some() {
        assert_eq!(
            pck11c_ancestor_collapse_state(&actionable, &fixture, kind),
            Some([false, false])
        );
    }
    assert!(legacy.editor_mode().table_row_selection().is_none());
    assert!(actionable.editor_mode().table_row_selection().is_none());
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (legacy.undo_stack_len(), legacy.redo_stack_len())
    );
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (0, 0)
    );
    if fixture.collapsed_ancestors(kind).is_some() {
        let source_page = fixture.source(kind).0;
        for executor in [&legacy, &actionable] {
            assert!(
                executor
                    .document
                    .pages()
                    .all(|page| page.dirty == (page.key == source_page))
            );
        }
    } else {
        assert!(actionable.document.pages().all(|page| !page.dirty));
    }
    (fixture, legacy, actionable)
}

fn pck11c_reference_pair(
    kind: Pck11cSourceKind,
) -> (Pck11cFixture, CommandExecutor, CommandExecutor) {
    let fixture = pck11c_fixture();
    let mut legacy = pck11c_executor(&fixture, kind);
    let mut actionable = pck11c_executor(&fixture, kind);
    for executor in [&mut legacy, &mut actionable] {
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(fixture.seed_page.clone()),
                })
                .success
        );
        let mut reference = executor.pane_state.reference().unwrap().clone();
        reference.state.scroll_top = 61;
        reference.navigation_history = pck11c_seed_navigation_history(&fixture);
        assert!(executor.pane_state.set_pane(PaneId::Reference, reference));
    }
    let active_target = actionable.current_view_target();
    let active_mode = actionable.editor_mode().clone();
    let active_history = actionable.navigation_history.clone();
    assert!(
        legacy
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    let result = actionable.execute(Command::OpenActionableTargetInReferencePane);
    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.current_view_target(), active_target);
    assert_eq!(actionable.editor_mode(), active_mode);
    assert_eq!(actionable.navigation_history, active_history);
    let legacy_reference = legacy.pane_state.reference().unwrap();
    let actionable_reference = actionable.pane_state.reference().unwrap();
    assert_eq!(actionable_reference.target, legacy_reference.target);
    assert_eq!(actionable_reference.state, legacy_reference.state);
    assert_pck11c_history_contents_eq(
        &actionable_reference.navigation_history,
        &legacy_reference.navigation_history,
    );
    let (destination_back, destination_forward) =
        pck11c_history_contents(&actionable_reference.navigation_history);
    assert!(destination_back.len() >= 2);
    assert!(destination_forward.is_empty());
    assert_eq!(
        pck11c_ancestor_collapse_state(&actionable, &fixture, kind),
        pck11c_ancestor_collapse_state(&legacy, &fixture, kind)
    );
    if fixture.collapsed_ancestors(kind).is_some() {
        assert_eq!(
            pck11c_ancestor_collapse_state(&actionable, &fixture, kind),
            Some([true, true])
        );
    }
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (legacy.undo_stack_len(), legacy.redo_stack_len())
    );
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (1, 1)
    );
    assert!(legacy.document.pages().all(|page| !page.dirty));
    assert!(actionable.document.pages().all(|page| !page.dirty));
    (fixture, legacy, actionable)
}

#[test]
fn pck11c_ordinary_page_query_result_resolves_exact_page_read_only() {
    assert_pck11c_resolution_read_only(Pck11cSourceKind::OrdinaryPage);
}

#[test]
fn pck11c_journal_page_query_result_resolves_exact_page_read_only() {
    assert_pck11c_resolution_read_only(Pck11cSourceKind::JournalPage);
}

#[test]
fn pck11c_ordinary_block_query_result_resolves_exact_block_read_only() {
    assert_pck11c_resolution_read_only(Pck11cSourceKind::OrdinaryBlock);
}

#[test]
fn pck11c_journal_block_query_result_resolves_exact_block_read_only() {
    assert_pck11c_resolution_read_only(Pck11cSourceKind::JournalBlock);
}

#[test]
fn pck11c_active_ordinary_page_result_matches_legacy_enter_semantics() {
    let (fixture, mut legacy, mut actionable) = pck11c_active_pair(Pck11cSourceKind::OrdinaryPage);
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(
        actionable.selected_block(),
        Some(fixture.ordinary_ancestors[0])
    );
    assert!(actionable.editor_mode().table_row_selection().is_none());
    let legacy_back = legacy.execute(Command::NavigateBack);
    let actionable_back = actionable.execute(Command::NavigateBack);
    assert!(legacy_back.success && actionable_back.success);
    assert_eq!(
        legacy_back.restored_scroll_top,
        Some(PCK11C_SOURCE_SCROLL_TOP)
    );
    assert_eq!(
        actionable_back.restored_scroll_top,
        legacy_back.restored_scroll_top
    );
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.host)
    );
    assert_eq!(actionable.editor_mode(), legacy.editor_mode());
    assert_pck11c_history_contents_eq(&actionable.navigation_history, &legacy.navigation_history);
}

#[test]
fn pck11c_active_journal_page_result_matches_legacy_single_page_semantics() {
    let (fixture, _, actionable) = pck11c_active_pair(Pck11cSourceKind::JournalPage);
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.journal_page)
    );
    assert_eq!(
        actionable.selected_block(),
        Some(fixture.journal_ancestors[0])
    );
    assert!(actionable.editor_mode().table_row_selection().is_none());
}

#[test]
fn pck11c_active_ordinary_block_result_matches_legacy_enter_semantics() {
    let (fixture, _, actionable) = pck11c_active_pair(Pck11cSourceKind::OrdinaryBlock);
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(actionable.selected_block(), Some(fixture.ordinary_block));
    assert!(actionable.editor_mode().table_row_selection().is_none());
}

#[test]
fn pck11c_active_journal_block_result_matches_legacy_enter_semantics() {
    let (fixture, _, actionable) = pck11c_active_pair(Pck11cSourceKind::JournalBlock);
    assert_eq!(
        actionable.view_mode,
        ViewMode::JournalStream {
            anchor_date: fixture.journal_date,
            loaded_range: DateRange::single(fixture.journal_date),
        }
    );
    assert_eq!(actionable.selected_block(), Some(fixture.journal_block));
    assert_eq!(
        actionable.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn pck11c_reference_ordinary_page_result_matches_legacy_without_reveal() {
    let (fixture, _, actionable) = pck11c_reference_pair(Pck11cSourceKind::OrdinaryPage);
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(
        reference.target,
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(reference.state.source_reveal_block, None);
    assert_eq!(reference.state.editor_mode.selected_block(), None);
    assert!(reference.navigation_history.can_go_back());
}

#[test]
fn pck11c_reference_journal_page_result_uses_stream_without_reveal() {
    let (fixture, _, actionable) = pck11c_reference_pair(Pck11cSourceKind::JournalPage);
    let reference = actionable.pane_state.reference().expect("reference pane");
    let stream = reference
        .state
        .journal_stream_state
        .as_ref()
        .expect("journal stream state");
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(reference.state.source_reveal_block, None);
    assert_eq!(stream.anchor_date, fixture.journal_date);
    assert_eq!(stream.loaded_range, DateRange::single(fixture.journal_date));
    assert_eq!(
        stream.stream_cursor_context,
        StreamCursorContext::MainContent
    );
}

#[test]
fn pck11c_reference_ordinary_block_result_reveals_exact_source() {
    let (fixture, _, actionable) = pck11c_reference_pair(Pck11cSourceKind::OrdinaryBlock);
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(
        reference.target,
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.ordinary_block)
    );
    assert_eq!(reference.state.editor_mode.selected_block(), None);
}

#[test]
fn pck11c_reference_journal_block_result_uses_journal_stream() {
    let (fixture, _, actionable) = pck11c_reference_pair(Pck11cSourceKind::JournalBlock);
    let reference = actionable.pane_state.reference().expect("reference pane");
    let stream = reference
        .state
        .journal_stream_state
        .as_ref()
        .expect("journal stream state");
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.journal_block)
    );
    assert_eq!(stream.anchor_date, fixture.journal_date);
    assert_eq!(stream.loaded_range, DateRange::single(fixture.journal_date));
    assert_eq!(
        stream.stream_cursor_context,
        StreamCursorContext::MainContent
    );
}

#[test]
fn pck11c_reference_after_focus_switch_updates_only_inactive_pane() {
    let fixture = pck11c_fixture();
    let mut executor = pck11c_executor(&fixture, Pck11cSourceKind::OrdinaryBlock);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(fixture.ordinary_block_query),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    let active_before = executor.pane_state.reference().unwrap().clone();
    let active_history = executor.navigation_history.clone();
    let inactive_before = executor.pane_state.primary().clone();

    let result = executor.execute(Command::OpenActionableTargetInReferencePane);

    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.pane_state.reference().unwrap(), &active_before);
    assert_eq!(executor.navigation_history, active_history);
    assert_ne!(executor.pane_state.primary(), &inactive_before);
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(
        executor.pane_state.primary().state.source_reveal_block,
        Some(fixture.ordinary_block)
    );
}

#[test]
fn pck11c_stale_or_unselected_query_result_is_no_target() {
    let fixture = pck11c_fixture();
    let mut stale = pck11c_executor(&fixture, Pck11cSourceKind::OrdinaryPage);
    let query = stale
        .document
        .get_block_mut(&fixture.ordinary_page_query)
        .unwrap();
    query.text.delete(0, query.text.len_bytes());
    query.text.insert(0, "{{query\nFROM pages\nWHERE page.properties.status IS \"missing\"\nSELECT page.link\nVIEW TABLE\n}}");
    let stale_mode = stale.editor_mode().clone();
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        assert!(matches!(
            stale.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        ));
        let result = stale.execute(command);
        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(false));
    }
    assert_eq!(stale.editor_mode(), stale_mode);
    assert!(stale.pane_state.reference().is_none());

    let mut unselected = pck11c_executor(&fixture, Pck11cSourceKind::OrdinaryPage);
    unselected.set_editor_mode(EditorMode::Select {
        selected_block: Some(fixture.ordinary_page_query),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(matches!(
        unselected.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
    assert!(unselected.execute(Command::OpenActionableTarget).success);
    assert_eq!(
        unselected.current_view_target(),
        ViewTarget::SinglePage(fixture.host)
    );
}

#[test]
fn pck11c_raw_query_and_markdown_table_rows_remain_excluded() {
    let fixture = pck11c_fixture();
    let mut executor = pck11c_executor(&fixture, Pck11cSourceKind::OrdinaryPage);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(fixture.ordinary_page_query),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(fixture.markdown_table),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 0,
            head_row_index: 0,
            source_page_key: None,
            source_block_id: None,
        }),
    });
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        let result = executor.execute(command);
        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(false));
    }
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(fixture.host)
    );
    assert!(executor.pane_state.reference().is_none());
}
