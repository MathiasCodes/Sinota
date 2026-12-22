use super::super::{Command, CommandExecutor, EditorMode};
use crate::core::commands::actionable_target::ActionableTargetOutcome;
use crate::core::config::TasksConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::navigation_history::{HistoryEntry, NavigationHistory};
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
use crate::core::view_state::{PaneId, ViewState, ViewTarget};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

fn build_executor_with_tasks() -> (
    CommandExecutor,
    PageKey,
    PageKey,
    crate::core::document::BlockId,
    crate::core::document::BlockId,
) {
    let mut document = Document::new();

    let alpha = PageKey::from_name("alpha");
    let beta = PageKey::from_name("beta");
    document.get_or_create_page("alpha".to_string());
    document.get_or_create_page("beta".to_string());

    let alpha_task = document.create_block_with_text("TODO alpha task");
    let beta_task = document.create_block_with_text("DOING beta task");
    let done_task = document.create_block_with_text("DONE done task");

    document.add_root_block_to_page(&alpha, alpha_task);
    document.add_root_block_to_page(&beta, beta_task);
    document.add_root_block_to_page(&beta, done_task);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(alpha_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    (executor, alpha, beta, alpha_task, beta_task)
}

#[test]
fn tasks_overview_projection_cache_reuses_unchanged_workspace_and_invalidates_on_mutation() {
    let (mut executor, alpha, _, _, _) = build_executor_with_tasks();

    let initial = executor.collect_tasks_overview_projection();
    assert_eq!(executor.tasks_overview_projection_rebuild_count.get(), 1);
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 1);
    assert_eq!(executor.collect_tasks_overview_projection(), initial);
    assert_eq!(executor.tasks_overview_projection_rebuild_count.get(), 1);
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 1);

    let new_task = executor.document.create_block_with_text("TODO newly added");
    assert!(executor.document.add_root_block_to_page(&alpha, new_task));
    let updated = executor.collect_tasks_overview_projection();
    assert_eq!(executor.tasks_overview_projection_rebuild_count.get(), 2);
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 2);
    assert!(
        updated
            .iter()
            .any(|row| row.source_block_id() == Some(new_task))
    );

    executor.set_tasks_overview_show_completed(true);
    let after_option_change = executor.collect_tasks_overview_projection();
    assert_eq!(executor.tasks_overview_projection_rebuild_count.get(), 3);
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 2);
    assert_ne!(updated, after_option_change);

    assert!(
        executor
            .execute(Command::ToggleTasksOverviewGrouping)
            .success
    );
    executor.collect_tasks_overview_projection();
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 2);
    assert!(
        executor
            .execute(Command::ToggleTasksOverviewCompleted)
            .success
    );
    executor.collect_tasks_overview_projection();
    assert_eq!(executor.tasks_overview_metadata_collection_count.get(), 2);
}

struct Pck11bFixture {
    document: Document,
    ordinary_page: PageKey,
    ordinary_task: BlockId,
    journal_page: PageKey,
    journal_task: BlockId,
    journal_date: NaiveDate,
    seed_page: PageKey,
}

fn pck11b_fixture() -> Pck11bFixture {
    let mut document = Document::new();
    let ordinary_page = PageKey::from_name("Alpha");
    let journal_date = NaiveDate::from_ymd_opt(2026, 2, 20).expect("valid journal date");
    let journal_name = crate::core::journal::format_journal_filename(journal_date);
    let journal_page = PageKey::from_name(&journal_name);
    let seed_page = PageKey::from_name("Reference Seed");
    document.get_or_create_page("Alpha".to_string());
    document.get_or_create_page(journal_name);
    document.get_or_create_page("Reference Seed".to_string());

    let ordinary_task = document.create_block_with_text("TODO ordinary task");
    let journal_task = document.create_block_with_text("DOING journal task");
    let seed_block = document.create_block_with_text("reference seed");
    assert!(document.add_root_block_to_page(&ordinary_page, ordinary_task));
    assert!(document.add_root_block_to_page(&journal_page, journal_task));
    assert!(document.add_root_block_to_page(&seed_page, seed_block));
    document.clear_all_dirty_flags();

    Pck11bFixture {
        document,
        ordinary_page,
        ordinary_task,
        journal_page,
        journal_task,
        journal_date,
        seed_page,
    }
}

fn prepopulate_pck11b_undo_and_redo(executor: &mut CommandExecutor) {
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

fn pck11b_executor(fixture: &Pck11bFixture, selected_block: Option<BlockId>) -> CommandExecutor {
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&fixture.document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        fixture.document.clone(),
        Cursor::new(fixture.ordinary_task, 0),
        index,
        1000,
    );
    prepopulate_pck11b_undo_and_redo(&mut executor);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block,
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.save_current_view_state(0);
    executor.document.clear_all_dirty_flags();
    executor
}

fn assert_pck11b_resolution_read_only(
    executor: &CommandExecutor,
    expected_page: &PageKey,
    expected_block: BlockId,
) {
    let target = executor.current_view_target();
    let mode = executor.editor_mode().clone();
    let panes = executor.pane_state.clone();
    let history = executor.navigation_history.clone();
    let alert = executor.status_alert().cloned();
    let page_count = executor.document.pages().count();
    let block_count = executor.document.blocks().count();

    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingBlock { block_id, page_key }
            if block_id == expected_block && page_key == *expected_page
    ));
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

fn pck11b_active_pair(
    fixture: &Pck11bFixture,
    task: BlockId,
) -> (CommandExecutor, CommandExecutor) {
    let mut legacy = pck11b_executor(fixture, Some(task));
    let mut actionable = pck11b_executor(fixture, Some(task));
    assert!(legacy.execute(Command::EnterEditFromSelection).success);
    let result = actionable.execute(Command::OpenActionableTarget);
    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.view_mode, legacy.view_mode);
    assert_eq!(actionable.editor_mode(), legacy.editor_mode());
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (1, 1)
    );
    assert_eq!(
        actionable
            .document
            .get_block(&task)
            .unwrap()
            .text
            .to_string(),
        fixture.document.get_block(&task).unwrap().text.to_string()
    );
    assert!(actionable.document.pages().all(|page| !page.dirty));
    assert_eq!(
        actionable.navigation_history.can_go_back(),
        legacy.navigation_history.can_go_back()
    );
    (legacy, actionable)
}

fn pck11b_reference_pair(
    fixture: &Pck11bFixture,
    task: BlockId,
) -> (CommandExecutor, CommandExecutor) {
    let mut legacy = pck11b_executor(fixture, Some(task));
    let mut actionable = pck11b_executor(fixture, Some(task));
    for executor in [&mut legacy, &mut actionable] {
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(fixture.seed_page.clone()),
                })
                .success
        );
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
    assert_eq!(
        actionable.pane_state.reference().unwrap().target,
        legacy.pane_state.reference().unwrap().target
    );
    assert_eq!(
        actionable.pane_state.reference().unwrap().state,
        legacy.pane_state.reference().unwrap().state
    );
    assert_eq!(
        (actionable.undo_stack_len(), actionable.redo_stack_len()),
        (1, 1)
    );
    assert_eq!(
        actionable
            .document
            .get_block(&task)
            .unwrap()
            .text
            .to_string(),
        fixture.document.get_block(&task).unwrap().text.to_string()
    );
    assert!(actionable.document.pages().all(|page| !page.dirty));
    (legacy, actionable)
}

#[test]
fn pck11b_ordinary_task_source_resolves_exact_identity_read_only() {
    let fixture = pck11b_fixture();
    let executor = pck11b_executor(&fixture, Some(fixture.ordinary_task));
    assert_pck11b_resolution_read_only(&executor, &fixture.ordinary_page, fixture.ordinary_task);
}

#[test]
fn pck11b_journal_task_source_resolves_exact_identity_read_only() {
    let fixture = pck11b_fixture();
    let executor = pck11b_executor(&fixture, Some(fixture.journal_task));
    assert_pck11b_resolution_read_only(&executor, &fixture.journal_page, fixture.journal_task);
}

#[test]
fn pck11b_active_ordinary_task_matches_legacy_enter_semantics() {
    let fixture = pck11b_fixture();
    let (mut legacy, mut actionable) = pck11b_active_pair(&fixture, fixture.ordinary_task);
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    let mode = actionable.editor_mode();
    let cursor = mode.cursor().expect("edit cursor");
    assert_eq!(cursor.block_id, fixture.ordinary_task);
    assert_eq!(cursor.byte_offset, "TODO ordinary task".len());
    assert!(legacy.execute(Command::NavigateBack).success);
    assert!(actionable.execute(Command::NavigateBack).success);
    assert_eq!(legacy.current_view_target(), ViewTarget::TasksOverview);
    assert_eq!(actionable.current_view_target(), ViewTarget::TasksOverview);
    assert_eq!(actionable.selected_block(), Some(fixture.ordinary_task));
}

#[test]
fn pck11b_active_journal_task_matches_legacy_enter_semantics() {
    let fixture = pck11b_fixture();
    let (mut legacy, mut actionable) = pck11b_active_pair(&fixture, fixture.journal_task);
    assert_eq!(
        actionable.view_mode,
        ViewMode::JournalStream {
            anchor_date: fixture.journal_date,
            loaded_range: DateRange::single(fixture.journal_date),
        }
    );
    let mode = actionable.editor_mode();
    let cursor = mode.cursor().expect("edit cursor");
    assert_eq!(cursor.block_id, fixture.journal_task);
    assert_eq!(cursor.byte_offset, "DOING journal task".len());
    assert!(legacy.execute(Command::NavigateBack).success);
    assert!(actionable.execute(Command::NavigateBack).success);
    assert_eq!(legacy.current_view_target(), ViewTarget::TasksOverview);
    assert_eq!(actionable.current_view_target(), ViewTarget::TasksOverview);
    assert_eq!(actionable.selected_block(), Some(fixture.journal_task));
}

#[test]
fn pck11b_reference_ordinary_task_reveals_exact_source() {
    let fixture = pck11b_fixture();
    let (_, actionable) = pck11b_reference_pair(&fixture, fixture.ordinary_task);
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(
        reference.target,
        ViewTarget::SinglePage(fixture.ordinary_page)
    );
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.ordinary_task)
    );
    assert_eq!(reference.state.editor_mode.selected_block(), None);
    assert!(reference.navigation_history.can_go_back());
}

#[test]
fn pck11b_reference_journal_task_uses_journal_stream() {
    let fixture = pck11b_fixture();
    let (_, actionable) = pck11b_reference_pair(&fixture, fixture.journal_task);
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.journal_task)
    );
    assert_eq!(reference.state.editor_mode.selected_block(), None);
    assert_eq!(
        reference
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .anchor_date,
        fixture.journal_date
    );
    assert_eq!(
        reference
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range,
        DateRange::single(fixture.journal_date)
    );
    assert_eq!(
        reference
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .stream_cursor_context,
        StreamCursorContext::MainContent
    );
    assert!(reference.navigation_history.can_go_back());
}

#[test]
fn pck11b_reference_after_focus_switch_updates_only_inactive_pane() {
    let fixture = pck11b_fixture();
    let mut executor = pck11b_executor(&fixture, Some(fixture.ordinary_task));
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(fixture.ordinary_task));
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
        Some(fixture.ordinary_task)
    );
    assert_eq!(
        executor
            .document
            .get_block(&fixture.ordinary_task)
            .unwrap()
            .text
            .to_string(),
        "TODO ordinary task"
    );
}

#[test]
fn pck11b_missing_or_unselected_task_is_no_target() {
    let fixture = pck11b_fixture();
    for selection in [None, Some(BlockId::new())] {
        let mut executor = pck11b_executor(&fixture, selection);
        assert!(matches!(
            executor.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        ));
        let target = executor.current_view_target();
        let mode = executor.editor_mode().clone();
        let panes = executor.pane_state.clone();
        let history = executor.navigation_history.clone();
        for command in [
            Command::OpenActionableTarget,
            Command::OpenActionableTargetInReferencePane,
        ] {
            let result = executor.execute(command);
            assert!(result.success);
            assert_eq!(result.shared_document_mutation, Some(false));
        }
        assert_eq!(executor.current_view_target(), target);
        assert_eq!(executor.editor_mode(), mode);
        assert_eq!(executor.pane_state, panes);
        assert_eq!(executor.navigation_history, history);
        assert_eq!(
            executor
                .document
                .get_block(&fixture.ordinary_task)
                .unwrap()
                .text
                .to_string(),
            "TODO ordinary task"
        );
        assert!(executor.document.pages().all(|page| !page.dirty));
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (1, 1)
        );
    }

    let mut excluded = pck11b_executor(&fixture, Some(fixture.ordinary_task));
    excluded.view_mode = ViewMode::single_page(fixture.ordinary_page);
    assert!(matches!(
        excluded.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

struct Pck11dFixture {
    document: Document,
    alpha: PageKey,
    beta: PageKey,
    beta_block: BlockId,
    seed: PageKey,
}

fn pck11d_fixture() -> Pck11dFixture {
    let mut document = Document::new();
    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    let seed = PageKey::from_name("Reference Seed");
    for name in ["Alpha", "Beta", "Reference Seed"] {
        document.get_or_create_page(name.to_string());
    }
    document.add_property_block(&alpha, "Status:: Open");
    document.add_property_block(&beta, "status:: OPEN");
    let alpha_block = document.create_block_with_text("alpha body");
    let beta_block = document.create_block_with_text("beta body");
    let seed_block = document.create_block_with_text("seed body");
    assert!(document.add_root_block_to_page(&alpha, alpha_block));
    assert!(document.add_root_block_to_page(&beta, beta_block));
    assert!(document.add_root_block_to_page(&seed, seed_block));
    document.clear_all_dirty_flags();
    Pck11dFixture {
        document,
        alpha,
        beta,
        beta_block,
        seed,
    }
}

fn pck11d_executor(fixture: &Pck11dFixture) -> CommandExecutor {
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&fixture.document);
    let alpha_block = fixture
        .document
        .blocks_for_page(&fixture.alpha)
        .into_iter()
        .find(|block| !block.is_property_block())
        .expect("alpha body")
        .id;
    let mut executor = CommandExecutor::with_document_and_cursor(
        fixture.document.clone(),
        Cursor::new(alpha_block, 0),
        index,
        1000,
    );
    prepopulate_pck11b_undo_and_redo(&mut executor);
    executor.document.clear_all_dirty_flags();
    executor
}

fn open_pck11d_key_view(executor: &mut CommandExecutor) {
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status".to_string(),
            })
            .success
    );
    assert_eq!(executor.property_browse_row_position(), Some(0));
}

fn open_pck11d_value_view(executor: &mut CommandExecutor) {
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status/open".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.property_browse_row_position(), Some(1));
}

#[derive(Debug, PartialEq)]
struct Pck11dHistoryIdentity {
    back: Vec<(ViewTarget, ViewState)>,
    forward: Vec<(ViewTarget, ViewState)>,
}

fn pck11d_history_identity(history: &NavigationHistory) -> Pck11dHistoryIdentity {
    let seed = HistoryEntry::new(
        ViewTarget::TasksOverview,
        ViewState::new(
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        ),
    );
    let mut back_history = history.clone();
    let mut back = Vec::new();
    let mut current = seed.clone();
    while let Some(entry) = back_history.navigate_back(current) {
        back.push((entry.target.clone(), entry.state.clone()));
        current = entry;
    }

    let mut forward_history = history.clone();
    let mut forward = Vec::new();
    let mut current = seed;
    while let Some(entry) = forward_history.navigate_forward(current) {
        forward.push((entry.target.clone(), entry.state.clone()));
        current = entry;
    }

    Pck11dHistoryIdentity { back, forward }
}

fn assert_pck11d_history_push(
    before: &Pck11dHistoryIdentity,
    after: &Pck11dHistoryIdentity,
    expected_target: &ViewTarget,
    expected_state: &ViewState,
) {
    assert_eq!(
        after.back.first(),
        Some(&(expected_target.clone(), expected_state.clone()))
    );
    assert_eq!(&after.back[1..], before.back.as_slice());
    assert!(after.forward.is_empty());
}

#[derive(Debug, PartialEq, Eq)]
struct Pck11dTransactionIdentities {
    undo: Vec<String>,
    redo: Vec<String>,
}

fn pck11d_transaction_identities(executor: &CommandExecutor) -> Pck11dTransactionIdentities {
    Pck11dTransactionIdentities {
        undo: executor
            .undo_stack
            .iter()
            .map(|transaction| format!("{transaction:#?}"))
            .collect(),
        redo: executor
            .redo_stack
            .iter()
            .map(|transaction| format!("{transaction:#?}"))
            .collect(),
    }
}

#[test]
fn pck11d_active_value_group_matches_legacy_virtual_target() {
    let fixture = pck11d_fixture();
    let mut legacy = pck11d_executor(&fixture);
    let mut actionable = pck11d_executor(&fixture);
    open_pck11d_key_view(&mut legacy);
    open_pck11d_key_view(&mut actionable);
    legacy.sync_active_pane_from_runtime();
    actionable.sync_active_pane_from_runtime();
    let legacy_source = legacy.pane_state.primary().clone();
    let actionable_source = actionable.pane_state.primary().clone();
    let legacy_history_before = pck11d_history_identity(&legacy.navigation_history);
    let actionable_history_before = pck11d_history_identity(&actionable.navigation_history);
    let legacy_transactions = pck11d_transaction_identities(&legacy);
    let actionable_transactions = pck11d_transaction_identities(&actionable);

    assert!(legacy.execute(Command::OpenTaskSourceFromSelection).success);
    let result = actionable.execute(Command::OpenActionableTarget);

    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.view_mode, legacy.view_mode);
    assert_eq!(actionable.editor_mode(), legacy.editor_mode());
    assert_eq!(
        actionable.property_browse_row_position(),
        legacy.property_browse_row_position()
    );
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::PropertyValueTarget {
            property_key: "status".to_string(),
            property_value: "open".to_string(),
        }
    );
    assert_eq!(actionable.selected_block(), None);
    let legacy_history_after = pck11d_history_identity(&legacy.navigation_history);
    let actionable_history_after = pck11d_history_identity(&actionable.navigation_history);
    assert_pck11d_history_push(
        &legacy_history_before,
        &legacy_history_after,
        &legacy_source.target,
        &legacy_source.state,
    );
    assert_pck11d_history_push(
        &actionable_history_before,
        &actionable_history_after,
        &actionable_source.target,
        &actionable_source.state,
    );
    assert_eq!(actionable_history_after, legacy_history_after);
    assert_eq!(pck11d_transaction_identities(&legacy), legacy_transactions);
    assert_eq!(
        pck11d_transaction_identities(&actionable),
        actionable_transactions
    );
    assert!(legacy.execute(Command::NavigateBack).success);
    assert!(actionable.execute(Command::NavigateBack).success);
    assert_eq!(
        legacy.current_view_target(),
        actionable.current_view_target()
    );
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::PropertyKeyTarget("status".to_string())
    );
}

#[test]
fn pck11d_reference_value_group_matches_legacy_virtual_target() {
    let fixture = pck11d_fixture();
    let mut legacy = pck11d_executor(&fixture);
    let mut actionable = pck11d_executor(&fixture);
    for executor in [&mut legacy, &mut actionable] {
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(fixture.seed.clone()),
                })
                .success
        );
        open_pck11d_key_view(executor);
    }
    let active_before = actionable.current_view_target();
    let history_before = actionable.navigation_history.clone();
    let legacy_reference_before = legacy.pane_state.reference().unwrap().clone();
    let actionable_reference_before = actionable.pane_state.reference().unwrap().clone();
    let legacy_transactions = pck11d_transaction_identities(&legacy);
    let actionable_transactions = pck11d_transaction_identities(&actionable);

    assert!(
        legacy
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    let result = actionable.execute(Command::OpenActionableTargetInReferencePane);

    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.current_view_target(), active_before);
    assert_eq!(actionable.navigation_history, history_before);
    let legacy_reference = legacy
        .pane_state
        .reference()
        .expect("legacy reference pane");
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(reference.target, legacy_reference.target);
    assert_eq!(reference.state, legacy_reference.state);
    let legacy_history_before =
        pck11d_history_identity(&legacy_reference_before.navigation_history);
    let actionable_history_before =
        pck11d_history_identity(&actionable_reference_before.navigation_history);
    let legacy_history_after = pck11d_history_identity(&legacy_reference.navigation_history);
    let actionable_history_after = pck11d_history_identity(&reference.navigation_history);
    assert_pck11d_history_push(
        &legacy_history_before,
        &legacy_history_after,
        &legacy_reference_before.target,
        &legacy_reference_before.state,
    );
    assert_pck11d_history_push(
        &actionable_history_before,
        &actionable_history_after,
        &actionable_reference_before.target,
        &actionable_reference_before.state,
    );
    assert_eq!(actionable_history_after, legacy_history_after);
    assert_eq!(
        reference.target,
        ViewTarget::PropertyValueTarget {
            property_key: "status".to_string(),
            property_value: "open".to_string(),
        }
    );
    assert_eq!(reference.state.editor_mode.selected_block(), None);
    assert_eq!(reference.state.source_reveal_block, None);
    assert_eq!(pck11d_transaction_identities(&legacy), legacy_transactions);
    assert_eq!(
        pck11d_transaction_identities(&actionable),
        actionable_transactions
    );
}

#[test]
fn pck11d_active_source_page_uses_select_carry_over() {
    let fixture = pck11d_fixture();
    let mut legacy = pck11d_executor(&fixture);
    let mut actionable = pck11d_executor(&fixture);
    for executor in [&mut legacy, &mut actionable] {
        executor.view_mode = ViewMode::single_page(fixture.beta.clone());
        executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(fixture.beta_block, 4),
            char_selection: None,
        });
        executor.save_current_view_state(17);
        open_pck11d_value_view(executor);
        executor.sync_active_pane_from_runtime();
    }
    let legacy_source = legacy.pane_state.primary().clone();
    let actionable_source = actionable.pane_state.primary().clone();
    let legacy_history_before = pck11d_history_identity(&legacy.navigation_history);
    let actionable_history_before = pck11d_history_identity(&actionable.navigation_history);
    let legacy_transactions = pck11d_transaction_identities(&legacy);
    let actionable_transactions = pck11d_transaction_identities(&actionable);

    assert!(legacy.execute(Command::OpenTaskSourceFromSelection).success);
    let result = actionable.execute(Command::OpenActionableTarget);

    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.view_mode, legacy.view_mode);
    assert_eq!(actionable.editor_mode(), legacy.editor_mode());
    assert_eq!(
        actionable.pane_state.primary().state,
        legacy.pane_state.primary().state
    );
    assert_eq!(
        actionable.current_view_target(),
        ViewTarget::SinglePage(fixture.beta.clone())
    );
    assert!(matches!(
        actionable.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert_eq!(actionable.property_browse_row_position(), None);
    assert_eq!(result.restored_scroll_top, None);
    let legacy_history_after = pck11d_history_identity(&legacy.navigation_history);
    let actionable_history_after = pck11d_history_identity(&actionable.navigation_history);
    assert_pck11d_history_push(
        &legacy_history_before,
        &legacy_history_after,
        &legacy_source.target,
        &legacy_source.state,
    );
    assert_pck11d_history_push(
        &actionable_history_before,
        &actionable_history_after,
        &actionable_source.target,
        &actionable_source.state,
    );
    assert_eq!(actionable_history_after, legacy_history_after);
    assert_eq!(pck11d_transaction_identities(&legacy), legacy_transactions);
    assert_eq!(
        pck11d_transaction_identities(&actionable),
        actionable_transactions
    );
}

#[test]
fn pck11d_reference_source_page_opens_unselected_without_reveal() {
    let fixture = pck11d_fixture();
    let mut legacy = pck11d_executor(&fixture);
    let mut actionable = pck11d_executor(&fixture);
    for executor in [&mut legacy, &mut actionable] {
        assert!(
            executor
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(fixture.seed.clone()),
                })
                .success
        );
        open_pck11d_value_view(executor);
    }
    let legacy_active_before = legacy.pane_state.primary().clone();
    let actionable_active_before = actionable.pane_state.primary().clone();
    let legacy_reference_before = legacy.pane_state.reference().unwrap().clone();
    let actionable_reference_before = actionable.pane_state.reference().unwrap().clone();
    let legacy_transactions = pck11d_transaction_identities(&legacy);
    let actionable_transactions = pck11d_transaction_identities(&actionable);

    assert!(
        legacy
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    assert!(
        actionable
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );

    let legacy_reference = legacy
        .pane_state
        .reference()
        .expect("legacy reference pane");
    let reference = actionable.pane_state.reference().expect("reference pane");
    assert_eq!(legacy.pane_state.primary(), &legacy_active_before);
    assert_eq!(actionable.pane_state.primary(), &actionable_active_before);
    assert_eq!(reference.target, legacy_reference.target);
    assert_eq!(reference.state, legacy_reference.state);
    let legacy_history_before =
        pck11d_history_identity(&legacy_reference_before.navigation_history);
    let actionable_history_before =
        pck11d_history_identity(&actionable_reference_before.navigation_history);
    let legacy_history_after = pck11d_history_identity(&legacy_reference.navigation_history);
    let actionable_history_after = pck11d_history_identity(&reference.navigation_history);
    assert_pck11d_history_push(
        &legacy_history_before,
        &legacy_history_after,
        &legacy_reference_before.target,
        &legacy_reference_before.state,
    );
    assert_pck11d_history_push(
        &actionable_history_before,
        &actionable_history_after,
        &actionable_reference_before.target,
        &actionable_reference_before.state,
    );
    assert_eq!(actionable_history_after, legacy_history_after);
    assert_eq!(reference.target, ViewTarget::SinglePage(fixture.beta));
    assert_eq!(reference.state.editor_mode.selected_block(), None);
    assert_eq!(reference.state.source_reveal_block, None);
    assert_eq!(pck11d_transaction_identities(&legacy), legacy_transactions);
    assert_eq!(
        pck11d_transaction_identities(&actionable),
        actionable_transactions
    );
}

#[test]
fn pck11d_reference_after_focus_switch_updates_only_inactive_pane() {
    let fixture = pck11d_fixture();
    let mut legacy = pck11d_executor(&fixture);
    let mut actionable = pck11d_executor(&fixture);
    for executor in [&mut legacy, &mut actionable] {
        open_pck11d_value_view(executor);
        assert!(
            executor
                .execute(Command::OpenCurrentTargetInReferencePane)
                .success
        );
        assert!(executor.execute(Command::FocusOtherPane).success);
        assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
        assert_eq!(executor.property_browse_row_position(), Some(0));
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert_eq!(executor.property_browse_row_position(), Some(1));
    }
    let legacy_active_before = legacy.pane_state.reference().unwrap().clone();
    let actionable_active_before = actionable.pane_state.reference().unwrap().clone();
    let legacy_active_history = legacy.navigation_history.clone();
    let actionable_active_history = actionable.navigation_history.clone();
    let legacy_inactive_before = legacy.pane_state.primary().clone();
    let actionable_inactive_before = actionable.pane_state.primary().clone();
    let legacy_transactions = pck11d_transaction_identities(&legacy);
    let actionable_transactions = pck11d_transaction_identities(&actionable);

    assert!(
        legacy
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    let result = actionable.execute(Command::OpenActionableTargetInReferencePane);

    assert!(result.success);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert_eq!(actionable.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(
        legacy.pane_state.reference().unwrap(),
        &legacy_active_before
    );
    assert_eq!(
        actionable.pane_state.reference().unwrap(),
        &actionable_active_before
    );
    assert_eq!(legacy.navigation_history, legacy_active_history);
    assert_eq!(actionable.navigation_history, actionable_active_history);
    let legacy_history_before = pck11d_history_identity(&legacy_inactive_before.navigation_history);
    let actionable_history_before =
        pck11d_history_identity(&actionable_inactive_before.navigation_history);
    let legacy_history_after =
        pck11d_history_identity(&legacy.pane_state.primary().navigation_history);
    let actionable_history_after =
        pck11d_history_identity(&actionable.pane_state.primary().navigation_history);
    assert_pck11d_history_push(
        &legacy_history_before,
        &legacy_history_after,
        &legacy_inactive_before.target,
        &legacy_inactive_before.state,
    );
    assert_pck11d_history_push(
        &actionable_history_before,
        &actionable_history_after,
        &actionable_inactive_before.target,
        &actionable_inactive_before.state,
    );
    assert_eq!(actionable_history_after, legacy_history_after);
    assert_eq!(
        actionable.pane_state.primary().target,
        legacy.pane_state.primary().target
    );
    assert_eq!(
        actionable.pane_state.primary().state,
        legacy.pane_state.primary().state
    );
    assert_eq!(
        actionable.pane_state.primary().target,
        ViewTarget::SinglePage(fixture.beta)
    );
    assert_eq!(
        actionable.pane_state.primary().state.source_reveal_block,
        None
    );
    assert_eq!(pck11d_transaction_identities(&legacy), legacy_transactions);
    assert_eq!(
        pck11d_transaction_identities(&actionable),
        actionable_transactions
    );
}

#[test]
fn pck11d_active_paths_preserve_undo_redo() {
    let fixture = pck11d_fixture();
    for open_view in [
        open_pck11d_key_view as fn(&mut CommandExecutor),
        open_pck11d_value_view,
    ] {
        let mut executor = pck11d_executor(&fixture);
        open_view(&mut executor);
        let transactions = pck11d_transaction_identities(&executor);
        assert!(executor.execute(Command::OpenActionableTarget).success);
        assert_eq!(pck11d_transaction_identities(&executor), transactions);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }
}

#[test]
fn pck11d_reference_paths_preserve_undo_redo() {
    let fixture = pck11d_fixture();
    for open_view in [
        open_pck11d_key_view as fn(&mut CommandExecutor),
        open_pck11d_value_view,
    ] {
        let mut executor = pck11d_executor(&fixture);
        open_view(&mut executor);
        let active_target = executor.current_view_target();
        let active_mode = executor.editor_mode().clone();
        let transactions = pck11d_transaction_identities(&executor);
        assert!(
            executor
                .execute(Command::OpenActionableTargetInReferencePane)
                .success
        );
        assert_eq!(executor.current_view_target(), active_target);
        assert_eq!(executor.editor_mode(), active_mode);
        assert_eq!(pck11d_transaction_identities(&executor), transactions);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }
}

#[test]
fn pck11d_empty_or_stale_property_row_is_no_target() {
    let fixture = pck11d_fixture();
    let mut cases = Vec::new();

    let mut empty = pck11d_executor(&fixture);
    empty.view_mode = ViewMode::PropertyKeyTarget {
        property_key: "absent".to_string(),
    };
    empty.property_browse_row_position = Some(0);
    cases.push(empty);

    let mut invalid_position = pck11d_executor(&fixture);
    invalid_position.view_mode = ViewMode::PropertyValueTarget {
        property_key: "status".to_string(),
        property_value: "open".to_string(),
    };
    invalid_position.property_browse_row_position = Some(99);
    cases.push(invalid_position);

    let mut stale = pck11d_executor(&fixture);
    stale.view_mode = ViewMode::PropertyValueTarget {
        property_key: "status".to_string(),
        property_value: "open".to_string(),
    };
    stale.property_browse_row_position = Some(1);
    assert!(stale.document.remove_page(&fixture.beta));
    cases.push(stale);

    let mut wrong_view = pck11d_executor(&fixture);
    wrong_view.property_browse_row_position = Some(0);
    cases.push(wrong_view);

    for mut executor in cases {
        executor.sync_active_pane_from_runtime();
        assert!(matches!(
            executor.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        ));
        let target = executor.current_view_target();
        let mode = executor.editor_mode().clone();
        let panes = executor.pane_state.clone();
        let history = executor.navigation_history.clone();
        let transactions = pck11d_transaction_identities(&executor);
        let page_count = executor.document.pages().count();
        for command in [
            Command::OpenActionableTarget,
            Command::OpenActionableTargetInReferencePane,
        ] {
            let result = executor.execute(command);
            assert!(result.success);
            assert_eq!(result.shared_document_mutation, Some(false));
        }
        assert_eq!(executor.current_view_target(), target);
        assert_eq!(executor.editor_mode(), mode);
        assert_eq!(executor.pane_state, panes);
        assert_eq!(executor.navigation_history, history);
        assert_eq!(executor.document.pages().count(), page_count);
        assert_eq!(pck11d_transaction_identities(&executor), transactions);
    }
}

#[test]
fn pck11d_property_targets_remain_unmaterialized() {
    let fixture = pck11d_fixture();
    let virtual_page = PageKey::from_name("property:status/open");
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        let mut executor = pck11d_executor(&fixture);
        open_pck11d_key_view(&mut executor);
        let page_count = executor.document.pages().count();
        let block_count = executor.document.blocks().count();

        let result = executor.execute(command);

        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(false));
        assert!(executor.document.get_page(&virtual_page).is_none());
        assert_eq!(executor.document.pages().count(), page_count);
        assert_eq!(executor.document.blocks().count(), block_count);
        assert!(executor.document.pages().all(|page| !page.dirty));
    }
}

#[test]
fn open_tasks_overview_enters_select_mode_with_first_task_selected() {
    let (mut executor, _alpha, _beta, alpha_task, _beta_task) = build_executor_with_tasks();

    let result = executor.execute(Command::OpenTasksOverview);

    assert!(result.success);
    assert!(matches!(executor.view_mode, ViewMode::TasksOverview { .. }));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.selected_block(), Some(alpha_task));
}

#[test]
fn open_task_source_from_selection_opens_single_page_edit_mode() {
    let (mut executor, alpha, _beta, alpha_task, _beta_task) = build_executor_with_tasks();

    assert!(executor.execute(Command::OpenTasksOverview).success);
    let result = executor.execute(Command::OpenTaskSourceFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha));

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit mode");
    };
    assert_eq!(cursor.block_id, alpha_task);
}

#[test]
fn open_task_source_from_selection_opens_journal_stream_for_journal_task() {
    use chrono::NaiveDate;

    let mut document = Document::new();
    let date = NaiveDate::from_ymd_opt(2026, 2, 20).expect("valid date");
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal_key = PageKey::from_name(&journal_name);
    document.get_or_create_page(journal_name.clone());

    let journal_task = document.create_block_with_text("TODO journal task");
    document.add_root_block_to_page(&journal_key, journal_task);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(journal_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(journal_task),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let result = executor.execute(Command::OpenTaskSourceFromSelection);
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::JournalStream { anchor_date, .. } if anchor_date == date
    ));

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit mode");
    };
    assert_eq!(cursor.block_id, journal_task);
    assert_eq!(
        cursor.byte_offset,
        executor
            .document
            .get_block(&journal_task)
            .expect("journal task block")
            .text
            .len_bytes()
    );
}

#[test]
fn explicit_reference_open_on_task_source_preserves_active_overview() {
    let (mut executor, alpha, _beta, alpha_task, _beta_task) = build_executor_with_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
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
        crate::core::view_state::ViewTarget::SinglePage(alpha)
    );
    assert!(matches!(
        reference.state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert_eq!(reference.state.source_reveal_block, Some(alpha_task));
    assert!(executor.document.get_block(&alpha_task).is_some());
}

#[test]
fn text_edit_commands_are_noop_in_tasks_overview() {
    let (mut executor, _alpha, _beta, alpha_task, _beta_task) = build_executor_with_tasks();

    assert!(executor.execute(Command::OpenTasksOverview).success);
    let before = executor
        .document
        .get_block(&alpha_task)
        .expect("alpha block")
        .text
        .to_string();

    let commands = vec![
        Command::InsertText {
            text: "x".to_string(),
        },
        Command::SplitBlock,
        Command::DeleteBackward,
        Command::DeleteForward,
        Command::DeleteWordBackward,
        Command::DeleteWordForward,
    ];

    for command in commands {
        let result = executor.execute(command);
        assert!(result.success);
    }

    let after = executor
        .document
        .get_block(&alpha_task)
        .expect("alpha block")
        .text
        .to_string();
    assert_eq!(before, after);
}

#[test]
fn cycle_task_status_in_tasks_overview_mutates_source_and_remaps_selection() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());

    let task_a = document.create_block_with_text("TODO A");
    let task_b = document.create_block_with_text("DOING B");
    document.add_root_block_to_page(&page, task_a);
    document.add_root_block_to_page(&page, task_b);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task_a, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let task_b_text = executor
        .document
        .get_block(&task_b)
        .expect("task b")
        .text
        .to_string();
    assert_eq!(task_b_text, "DONE B");

    // DONE rows are filtered from overview, so selection should remap to nearest remaining task.
    assert_eq!(executor.selected_block(), Some(task_a));
}

#[test]
fn cycle_task_status_rejects_stale_tasks_overview_row_without_mutation_or_history() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());
    let task = document.create_block_with_text("DOING stale cockpit task");
    document.add_root_block_to_page(&page, task);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.document.remove_block(&task));
    let depth = executor.undo_stack_len();
    assert!(!executor.execute(Command::CycleTaskStatus).success);
    assert_eq!(executor.undo_stack_len(), depth);
}

#[test]
fn invalid_doing_tracking_status_cycle_in_tasks_overview_reports_repair_reason() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());
    let task = document.create_block_with_text("DOING cockpit task\ntime:: malformed");
    document.add_root_block_to_page(&page, task);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let original = executor.document.get_block(&task).unwrap().text_content();
    let revision = executor.document.get_block(&task).unwrap().revision;
    let dirty = executor.document.get_page(&page).unwrap().dirty;
    let undo_before = executor.undo_stack_len();

    let result = executor.execute(Command::CycleTaskStatus);

    assert!(!result.success);
    assert_eq!(
        result.failure_reason,
        Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().revision,
        revision
    );
    assert_eq!(executor.document.get_page(&page).unwrap().dirty, dirty);
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn task_tracking_in_tasks_overview_records_source_text_for_undo_redo() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());
    let task = document.create_block_with_text("TODO cockpit task");
    document.add_root_block_to_page(&page, task);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = || {
        chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07Z")
            .unwrap()
            .to_utc()
    };
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::StartTaskTracking).success);
    let started = executor.document.get_block(&task).unwrap().text_content();
    assert!(started.starts_with("DOING cockpit task\ntime:: 2026-03-04T"));
    assert!(executor.execute(Command::FinishTaskTracking).success);
    let finished = executor.document.get_block(&task).unwrap().text_content();
    assert!(finished.starts_with("DONE cockpit task"));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        started
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        finished
    );
}

#[test]
fn source_start_tracking_redo_keeps_original_target_after_cockpit_remap() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());
    let reopened = document.create_block_with_text("DONE reopened task");
    let other = document.create_block_with_text("TODO other task");
    document.add_root_block_to_page(&page, reopened);
    document.add_root_block_to_page(&page, other);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(reopened, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = || {
        chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07Z")
            .unwrap()
            .to_utc()
    };
    let other_revision = executor.document.get_block(&other).unwrap().revision;

    assert!(executor.execute(Command::StartTaskTracking).success);
    let started = executor
        .document
        .get_block(&reopened)
        .unwrap()
        .text_content();
    assert!(
        started.starts_with("DOING reopened task\ntime:: "),
        "{started:?}"
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(other),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&reopened)
            .unwrap()
            .text_content(),
        "DONE reopened task"
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert_eq!(executor.selected_block(), Some(other));
    let after_undo = executor.collect_tasks_overview_projection();
    assert!(
        !after_undo
            .iter()
            .any(|row| row.source_block_id() == Some(reopened))
    );
    assert!(
        after_undo
            .iter()
            .any(|row| row.source_block_id() == Some(other))
    );
    assert!(executor.document.get_page(&page).unwrap().dirty);

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&reopened)
            .unwrap()
            .text_content(),
        started
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    let after_redo = executor.collect_tasks_overview_projection();
    assert!(
        after_redo
            .iter()
            .any(|row| row.source_block_id() == Some(reopened))
    );
    assert!(
        after_redo
            .iter()
            .any(|row| row.source_block_id() == Some(other))
    );
    assert_eq!(executor.selected_block(), Some(other));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&reopened)
            .unwrap()
            .text_content(),
        "DONE reopened task"
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert_eq!(executor.selected_block(), Some(other));
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&reopened)
            .unwrap()
            .text_content(),
        started
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().revision,
        other_revision
    );
}

#[test]
fn source_pause_tracking_redo_keeps_original_target_after_selection_change() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());
    let tracked =
        document.create_block_with_text("DOING tracked task\ntime:: 2026-03-04T04:00:00+00:00");
    let other = document.create_block_with_text("TODO other task");
    document.add_root_block_to_page(&page, tracked);
    document.add_root_block_to_page(&page, other);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(tracked, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = || {
        chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07Z")
            .unwrap()
            .to_utc()
    };

    let original = executor
        .document
        .get_block(&tracked)
        .unwrap()
        .text_content();
    let original_revision = executor.document.get_block(&tracked).unwrap().revision;
    let other_revision = executor.document.get_block(&other).unwrap().revision;
    assert!(executor.execute(Command::PauseTaskTracking).success);
    let paused = executor
        .document
        .get_block(&tracked)
        .unwrap()
        .text_content();
    // The end stamp uses the local offset, so derive it from the host zone.
    let paused_at = chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07Z")
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%dT%H:%M:%S%:z");
    assert_eq!(
        paused,
        format!("DOING tracked task\ntime:: 2026-03-04T04:00:00+00:00 / {paused_at}")
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(other),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&tracked)
            .unwrap()
            .text_content(),
        original
    );
    assert!(executor.document.get_block(&tracked).unwrap().revision > original_revision);
    assert_eq!(executor.selected_block(), Some(other));
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(tracked))
    );
    assert!(executor.document.get_page(&page).unwrap().dirty);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(other),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&tracked)
            .unwrap()
            .text_content(),
        paused
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&tracked)
            .unwrap()
            .text_content(),
        original
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert_eq!(executor.selected_block(), Some(other));
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&tracked)
            .unwrap()
            .text_content(),
        paused
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().text_content(),
        "TODO other task"
    );
    assert_eq!(
        executor.document.get_block(&other).unwrap().revision,
        other_revision
    );
}

#[test]
fn tasks_overview_finish_undo_redo_restores_selected_source_and_fold_state() {
    let (mut executor, _alpha, _beta, alpha_task, beta_task) = build_executor_with_tasks();
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(beta_task));
    executor.document.get_block_mut(&beta_task).unwrap().text =
        crate::core::text::TextBuffer::from_str(
            "DOING beta task\ntime:: 2026-03-04T04:00:00+00:00",
        );
    executor.set_task_status_auto_fold(true);
    executor.now_fn = || {
        chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07Z")
            .unwrap()
            .to_utc()
    };
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });

    assert!(executor.execute(Command::FinishTaskTracking).success);
    assert_eq!(executor.selected_block(), Some(alpha_task));
    assert!(executor.document.get_block(&beta_task).unwrap().collapsed);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.selected_block(), Some(beta_task));
    let restored = executor.document.get_block(&beta_task).unwrap();
    assert!(!restored.collapsed);
    assert_eq!(
        restored.text_content(),
        "DOING beta task\ntime:: 2026-03-04T04:00:00+00:00"
    );

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(executor.selected_block(), Some(alpha_task));
    assert!(executor.document.get_block(&beta_task).unwrap().collapsed);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.selected_block(), Some(beta_task));
    let restored = executor.document.get_block(&beta_task).unwrap();
    assert!(!restored.collapsed);
    assert_eq!(
        restored.text_content(),
        "DOING beta task\ntime:: 2026-03-04T04:00:00+00:00"
    );
}

#[test]
fn enter_edit_from_selection_in_tasks_overview_opens_task_source() {
    let (mut executor, alpha, _beta, alpha_task, _beta_task) = build_executor_with_tasks();

    assert!(executor.execute(Command::OpenTasksOverview).success);
    let result = executor.execute(Command::EnterEditFromSelection);

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha));

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("expected edit mode");
    };
    assert_eq!(cursor.block_id, alpha_task);
}

#[test]
fn open_tasks_overview_uses_configured_title() {
    let (mut executor, _alpha, _beta, _alpha_task, _beta_task) = build_executor_with_tasks();
    executor.set_tasks_config(TasksConfig {
        enabled: true,
        page_title: "Inbox Tasks".to_string(),
    });

    let result = executor.execute(Command::OpenTasksOverview);
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::TasksOverview { page_title } if page_title == "Inbox Tasks"
    ));
}

#[test]
fn open_tasks_overview_fails_when_disabled() {
    let (mut executor, _alpha, _beta, _alpha_task, _beta_task) = build_executor_with_tasks();
    executor.set_tasks_config(TasksConfig {
        enabled: false,
        page_title: "Tasks".to_string(),
    });

    let result = executor.execute(Command::OpenTasksOverview);
    assert!(!result.success);
    assert!(!matches!(
        executor.view_mode,
        ViewMode::TasksOverview { .. }
    ));
}

#[test]
fn open_page_by_name_configured_tasks_title_opens_virtual_overview_without_page_creation() {
    let (mut executor, _alpha, _beta, _alpha_task, _beta_task) = build_executor_with_tasks();
    executor.set_tasks_config(TasksConfig {
        enabled: true,
        page_title: "My Tasks".to_string(),
    });

    let tasks_key = PageKey::from_name("My Tasks");
    assert!(executor.document.get_page(&tasks_key).is_none());

    let result = executor.execute(Command::OpenPageByName {
        query: "my tasks".to_string(),
    });
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::TasksOverview { page_title } if page_title == "My Tasks"
    ));
    assert!(executor.document.get_page(&tasks_key).is_none());
}

#[test]
fn select_next_prev_in_tasks_overview_navigates_only_task_rows() {
    let (mut executor, _alpha, _beta, alpha_task, beta_task) = build_executor_with_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(alpha_task));

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(beta_task));

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(beta_task));
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(beta_task));

    assert!(executor.execute(Command::SelectPrevBlock).success);
    assert_eq!(executor.selected_block(), Some(alpha_task));
    assert!(executor.execute(Command::SelectPrevBlock).success);
    assert_eq!(executor.selected_block(), Some(alpha_task));
}

#[test]
fn tasks_overview_boundaries_cover_groupings_completed_bootstrap_and_empty_projection() {
    use crate::core::view_mode::TasksOverviewGrouping;

    let (mut executor, _alpha, _beta, alpha_task, beta_task) = build_executor_with_tasks();
    let done_task = executor
        .document
        .blocks()
        .find(|block| block.text.to_string() == "DONE done task")
        .unwrap()
        .id;
    for grouping in [
        TasksOverviewGrouping::Date,
        TasksOverviewGrouping::SourcePage,
    ] {
        executor.set_tasks_overview_grouping(grouping);
        executor.set_tasks_overview_show_completed(true);
        assert!(executor.execute(Command::OpenTasksOverview).success);

        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(alpha_task),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let undo_before = executor.undo_stack_len();
        let redo_before = executor.redo_stack_len();
        executor.document.clear_all_dirty_flags();
        for _ in 0..3 {
            assert!(executor.execute(Command::SelectPrevBlock).success);
            assert_eq!(executor.selected_block(), Some(alpha_task));
        }
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert_eq!(executor.selected_block(), Some(beta_task));
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert_eq!(executor.selected_block(), Some(done_task));
        for _ in 0..3 {
            assert!(executor.execute(Command::SelectNextBlock).success);
            assert_eq!(executor.selected_block(), Some(done_task));
        }
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert_eq!(executor.redo_stack_len(), redo_before);
        assert!(executor.document.pages().all(|page| !page.dirty));

        executor.set_editor_mode(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });
        assert!(executor.execute(Command::SelectPrevBlock).success);
        assert_eq!(executor.selected_block(), Some(done_task));
        executor.set_editor_mode(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        });
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert_eq!(executor.selected_block(), Some(alpha_task));
    }

    let mut empty = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    assert!(empty.execute(Command::OpenTasksOverview).success);
    for command in [Command::SelectPrevBlock, Command::SelectNextBlock] {
        assert!(empty.execute(command).success);
        assert_eq!(empty.selected_block(), None);
    }
}

#[test]
fn tasks_overview_navigation_uses_date_sorted_projection_order() {
    let reference_date = chrono::Local::now().date_naive();
    let earlier = (reference_date + chrono::Duration::days(2)).format("%Y-%m-%d");
    let later = (reference_date + chrono::Duration::days(5)).format("%Y-%m-%d");
    let page = PageKey::from_name("Dates");
    let mut document = Document::new();
    document.get_or_create_page("Dates".to_string());
    let later_task = document.create_block_with_text(&format!("TODO later\ndue:: {later}"));
    let earlier_task = document.create_block_with_text(&format!("TODO earlier\ndue:: {earlier}"));
    document.add_root_block_to_page(&page, later_task);
    document.add_root_block_to_page(&page, earlier_task);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(later_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(earlier_task));
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.selected_block(), Some(later_task));
}

#[test]
fn tasks_overview_history_restores_projection_selection_and_session_options() {
    let reference_date = chrono::Local::now().date_naive();
    let earlier = (reference_date + chrono::Duration::days(2)).format("%Y-%m-%d");
    let later = (reference_date + chrono::Duration::days(5)).format("%Y-%m-%d");
    let page = PageKey::from_name("Dates");
    let mut document = Document::new();
    document.get_or_create_page("Dates".to_string());
    let later_task = document.create_block_with_text(&format!("TODO later\ndue:: {later}"));
    let earlier_task = document.create_block_with_text(&format!("TODO earlier\ndue:: {earlier}"));
    let completed_task = document.create_block_with_text("DONE completed");
    for task in [later_task, earlier_task, completed_task] {
        document.add_root_block_to_page(&page, task);
    }
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(later_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_tasks_overview_show_completed(true);

    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(earlier_task));
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(completed_task))
    );
    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert!(executor.execute(Command::NavigateBack).success);

    assert_eq!(executor.selected_block(), Some(earlier_task));
    assert!(executor.tasks_overview_options().show_completed);
    assert_eq!(
        executor.tasks_overview_options().grouping,
        crate::core::view_mode::TasksOverviewGrouping::Date
    );
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(completed_task))
    );

    let fresh_executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    assert!(!fresh_executor.tasks_overview_options().show_completed);
    assert_eq!(
        fresh_executor.tasks_overview_options().grouping,
        crate::core::view_mode::TasksOverviewGrouping::Date
    );
}

#[test]
fn tasks_overview_session_options_reset_when_workspace_context_changes() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_persistence_context(
        std::path::PathBuf::from("workspace-one"),
        crate::core::config::PersistenceConfig::default(),
    );
    executor.set_tasks_overview_grouping(crate::core::view_mode::TasksOverviewGrouping::SourcePage);
    executor.set_tasks_overview_show_completed(true);

    executor.set_persistence_context(
        std::path::PathBuf::from("workspace-two"),
        crate::core::config::PersistenceConfig::default(),
    );

    assert_eq!(
        executor.tasks_overview_options().grouping,
        crate::core::view_mode::TasksOverviewGrouping::Date
    );
    assert!(!executor.tasks_overview_options().show_completed);
}

#[test]
fn navigate_back_to_tasks_overview_restores_selection_and_configured_title() {
    let (mut executor, _alpha, _beta, _alpha_task, beta_task) = build_executor_with_tasks();
    executor.set_tasks_config(TasksConfig {
        enabled: true,
        page_title: "Overview".to_string(),
    });

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.save_current_view_state(17);

    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    let result = executor.execute(Command::NavigateBack);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(17));
    assert!(matches!(
        executor.view_mode,
        ViewMode::TasksOverview { ref page_title } if page_title == "Overview"
    ));
    assert_eq!(executor.selected_block(), Some(beta_task));
}

#[test]
fn cockpit_enter_opens_selected_task_on_its_exact_page_across_sources() {
    let (mut executor, alpha, beta, _alpha_task, beta_task) = build_executor_with_tasks();
    assert_ne!(alpha, beta);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let source_before = executor
        .document
        .get_block(&beta_task)
        .unwrap()
        .text
        .to_string();
    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(beta));
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit { cursor, .. } if cursor.block_id == beta_task
    ));
    assert_eq!(
        executor
            .document
            .get_block(&beta_task)
            .unwrap()
            .text
            .to_string(),
        source_before
    );
    assert_ne!(executor.view_mode, ViewMode::single_page(alpha));
    assert_eq!(executor.selected_block(), None);
}

#[test]
fn navigate_back_to_tasks_overview_restores_same_task_position_when_selected_task_disappears() {
    let mut document = Document::new();
    let page = PageKey::from_name("alpha");
    document.get_or_create_page("alpha".to_string());

    let task_a = document.create_block_with_text("TODO A");
    let task_b = document.create_block_with_text("TODO B");
    let task_c = document.create_block_with_text("TODO C");
    document.add_root_block_to_page(&page, task_a);
    document.add_root_block_to_page(&page, task_b);
    document.add_root_block_to_page(&page, task_c);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task_a, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_tasks_config(TasksConfig {
        enabled: true,
        page_title: "Overview".to_string(),
    });

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task_b),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.save_current_view_state(9);

    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert!(executor.execute(Command::CycleTaskStatus).success);
    assert!(executor.execute(Command::CycleTaskStatus).success);

    let result = executor.execute(Command::NavigateBack);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(9));
    assert!(matches!(
        executor.view_mode,
        ViewMode::TasksOverview { ref page_title } if page_title == "Overview"
    ));
    assert_eq!(executor.selected_block(), Some(task_c));
}

#[test]
fn property_key_target_navigation_and_enter_open_selected_value_target() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let notes = PageKey::from_name("Notes");
    let ideas = PageKey::from_name("Ideas");
    executor.document.get_or_create_page("Notes".to_string());
    executor.document.get_or_create_page("Ideas".to_string());
    executor
        .document
        .add_property_block(&notes, "status:: Open");
    executor
        .document
        .add_property_block(&ideas, "status:: Closed");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status".to_string(),
            })
            .success
    );
    assert_eq!(executor.property_browse_row_position(), Some(0));

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.property_browse_row_position(), Some(1));

    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert_eq!(
        executor.view_mode,
        ViewMode::PropertyValueTarget {
            property_key: "status".to_string(),
            property_value: "open".to_string(),
        }
    );
}

#[test]
fn property_value_target_enter_opens_selected_source_page() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    executor.document.get_or_create_page("Beta".to_string());
    executor.document.get_or_create_page("Alpha".to_string());
    executor.document.add_property_block(&beta, "status:: Open");
    executor
        .document
        .add_property_block(&alpha, "status:: Open");
    let alpha_block = executor.document.create_block_with_text("alpha body");
    executor
        .document
        .add_root_block_to_page(&alpha, alpha_block);
    let beta_block = executor.document.create_block_with_text("beta body");
    executor.document.add_root_block_to_page(&beta, beta_block);
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status/open".to_string(),
            })
            .success
    );
    assert_eq!(executor.property_browse_row_position(), Some(0));
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(executor.property_browse_row_position(), Some(1));

    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(beta));
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
}

#[test]
fn explicit_reference_open_on_property_rows_uses_same_virtual_and_source_targets() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let alpha = PageKey::from_name("Alpha");
    executor.document.get_or_create_page("Alpha".to_string());
    executor
        .document
        .add_property_block(&alpha, "status:: Open");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status".to_string()
            })
            .success
    );
    assert!(executor.execute(Command::SelectNextBlock).success);
    let active_target = executor.current_view_target();
    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        crate::core::view_state::ViewTarget::PropertyValueTarget {
            property_key: "status".to_string(),
            property_value: "open".to_string(),
        }
    );

    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        crate::core::view_state::ViewTarget::SinglePage(alpha)
    );
}

#[test]
fn tasks_overview_completed_toggle_remaps_selection_and_rejects_hidden_source() {
    let (mut executor, _, beta, _, beta_task) = build_executor_with_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.toggle_tasks_overview_grouping();
    assert_eq!(executor.selected_block(), Some(beta_task));
    executor.toggle_tasks_overview_completed();
    let done_task = executor.document.get_page(&beta).unwrap().root_blocks[1];
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(done_task),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.toggle_tasks_overview_completed();
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select { selected_block: Some(selected), .. } if selected == beta_task
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(done_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(
        !executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
}

#[test]
fn task_cockpit_toggle_commands_update_projection_without_document_history() {
    let (mut executor, _, beta, _, beta_task) = build_executor_with_tasks();
    let done_task = executor.document.get_page(&beta).unwrap().root_blocks[1];
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.document.clear_all_dirty_flags();
    let undo_before = executor.undo_stack_len();
    let redo_before = executor.redo_stack_len();
    let history_before = executor.navigation_history.clone();

    let grouping = executor.execute(Command::ToggleTasksOverviewGrouping);
    assert!(grouping.success);
    assert!(
        grouping
            .invalidations
            .invalidations
            .contains(&crate::core::commands::Invalidation::Viewport)
    );
    assert_eq!(executor.selected_block(), Some(beta_task));
    assert_eq!(
        executor.tasks_overview_options().grouping,
        crate::core::view_mode::TasksOverviewGrouping::SourcePage
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(executor.redo_stack_len(), redo_before);
    assert_eq!(executor.navigation_history, history_before);
    assert!(executor.document.pages().all(|page| !page.dirty));

    let completed = executor.execute(Command::ToggleTasksOverviewCompleted);
    assert!(completed.success);
    assert!(
        completed
            .invalidations
            .invalidations
            .contains(&crate::core::commands::Invalidation::Viewport)
    );
    assert!(executor.tasks_overview_options().show_completed);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(done_task))
    );
    assert_eq!(executor.selected_block(), Some(beta_task));
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(executor.redo_stack_len(), redo_before);
    assert_eq!(executor.navigation_history, history_before);
    assert!(executor.document.pages().all(|page| !page.dirty));
}

#[test]
fn tasks_overview_empty_projection_has_no_selection_or_enter_target() {
    let mut executor = CommandExecutor::with_document_and_cursor(
        Document::new(),
        Cursor::new(BlockId::new(), 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert!(!executor.execute(Command::EnterEditFromSelection).success);
    assert!(
        !executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
}

#[test]
fn tasks_overview_keeps_nested_task_selection_under_collapsed_parent() {
    let mut document = Document::new();
    let page = PageKey::from_name("Nested");
    document.get_or_create_page("Nested".to_string());
    let parent = document.create_block_with_text("collapsed parent");
    let child = document.create_block_with_text("TODO nested task");
    assert!(document.add_root_block_to_page(&page, parent));
    assert!(document.set_parent(&child, Some(parent)));
    document.get_block_mut(&parent).unwrap().collapsed = true;
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(parent, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select { selected_block: Some(selected), .. } if selected == child
    ));
    assert!(matches!(executor.view_mode, ViewMode::TasksOverview { .. }));
    assert_eq!(executor.selected_block(), Some(child));
    assert!(!executor.ensure_visible_selection());
    assert_eq!(executor.selected_block(), Some(child));
    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert!(
        matches!(
            executor.editor_mode(),
            EditorMode::Edit { cursor, .. } if cursor.block_id == child
        ),
        "child={child:?}, parent={parent:?}, editor mode after Enter: {:?}",
        executor.editor_mode()
    );
}

#[test]
fn tasks_overview_reprojects_template_ancestry_after_indent_undo_and_redo() {
    let page = PageKey::from_name("Templates");
    let mut document = Document::new();
    document.get_or_create_page("Templates".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let task = document.create_block_with_text("TODO move into template");
    assert!(document.add_root_block_to_page(&page, template));
    assert!(document.add_root_block_to_page(&page, task));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(task))
    );
    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert!(executor.execute(Command::Indent).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().parent,
        Some(template)
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(
        !executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(task))
    );

    assert!(executor.execute(Command::NavigateBack).success);
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(task))
    );

    assert!(executor.execute(Command::NavigateBack).success);
    assert!(executor.execute(Command::Redo).success);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    let rows = executor.collect_tasks_overview_projection();
    assert!(!rows.iter().any(|row| row.source_block_id() == Some(task)));
    assert!(executor.document.get_block(&task).is_some());
}

/// Two tasks on one page; the first has a long subtree of ordinary blocks and
/// a nested task (spec 180 §3.5, TC-28).
fn executor_with_subtree_tasks() -> (CommandExecutor, BlockId, BlockId, BlockId, Vec<BlockId>) {
    let mut document = Document::new();
    let page = PageKey::from_name("subtree");
    document.get_or_create_page("subtree".to_string());
    let outer = document.create_block_with_text("TODO outer");
    let nested = document.create_block_with_text("TODO nested");
    let last = document.create_block_with_text("TODO last");
    document.add_root_block_to_page(&page, outer);
    document.add_root_block_to_page(&page, last);
    let mut children = Vec::new();
    for index in 0..12 {
        let child = document.create_block_with_text(&format!("child {index}"));
        document.set_parent(&child, Some(outer));
        children.push(child);
    }
    document.set_parent(&nested, Some(outer));
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(outer, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    (executor, outer, nested, last, children)
}

#[test]
fn tasks_overview_navigation_skips_subtree_rows_and_keeps_boundaries() {
    let (mut executor, outer, nested, last, children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(outer));

    for expected in [nested, last, last, last] {
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert_eq!(executor.selected_block(), Some(expected));
        assert!(!children.contains(&executor.selected_block().unwrap()));
    }
    for expected in [nested, outer, outer, outer] {
        assert!(executor.execute(Command::SelectPrevBlock).success);
        assert_eq!(executor.selected_block(), Some(expected));
    }
}

#[test]
fn tasks_overview_page_jump_selects_only_task_rows() {
    let (mut executor, outer, nested, last, children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    // A viewport much taller than the task list, filled mostly by the subtree.
    executor.set_selection_jump_viewport_rows(14);
    assert!(executor.execute(Command::SelectPageDown).success);
    assert_eq!(executor.selected_block(), Some(last));
    assert!(executor.execute(Command::SelectPageUp).success);
    assert_eq!(executor.selected_block(), Some(outer));
    executor.set_selection_jump_viewport_rows(1);
    assert!(executor.execute(Command::SelectPageDown).success);
    assert_eq!(executor.selected_block(), Some(nested));
    assert!(!children.contains(&nested));
}

#[test]
fn clicking_a_task_in_the_overview_selects_it_without_expanding_ancestors() {
    let (mut executor, outer, nested, last, children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.document.get_block_mut(&outer).unwrap().collapsed = true;
    // The nested task sits below a collapsed ancestor; selecting it from the
    // cockpit must not reveal it in the source.
    let result = executor.execute(Command::ClickToPosition {
        block_id: nested,
        char_offset: 0,
    });
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(nested));
    assert!(executor.document.get_block(&outer).unwrap().collapsed);
    let result = executor.execute(Command::ClickToPosition {
        block_id: last,
        char_offset: 0,
    });
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(last));
    assert!(!children.contains(&last));
}

fn select_in_cockpit(executor: &mut CommandExecutor, block: Option<BlockId>) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: block,
        multi_block_selection: None,
        table_row_selection: None,
    });
}

#[test]
fn cockpit_collapse_expand_and_toggle_write_source_state_in_one_transaction_each() {
    let (mut executor, outer, nested, _last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(outer));
    let page = PageKey::from_name("subtree");
    executor.document.clear_all_dirty_flags();
    assert_eq!(executor.document.dirty_page_count(), 0);

    assert!(executor.execute(Command::CollapseBlock).success);
    assert!(executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.document.dirty_page_count(), 1);
    assert!(executor.document.get_page(&page).is_some_and(|p| p.dirty));
    assert_eq!(executor.selected_block(), Some(outer));
    // Idempotent: no second transaction.
    let depth = executor.undo_stack_len();
    assert!(executor.execute(Command::CollapseBlock).success);
    assert_eq!(executor.undo_stack_len(), depth);

    assert!(executor.execute(Command::ExpandBlock).success);
    assert!(!executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.undo_stack_len(), depth + 1);
    assert!(executor.execute(Command::ExpandBlock).success);
    assert_eq!(executor.undo_stack_len(), depth + 1);

    assert!(executor.execute(Command::ToggleBlockCollapse).success);
    assert!(executor.document.get_block(&outer).unwrap().collapsed);
    assert!(executor.execute(Command::ToggleBlockCollapse).success);
    assert!(!executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.selected_block(), Some(outer));
    // Nested task stays a task row of the projection.
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(nested))
    );
}

#[test]
fn cockpit_collapse_leaf_task_without_selection_or_with_missing_source_is_noop() {
    let (mut executor, _alpha, _beta, alpha_task, beta_task) = build_executor_with_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    let depth = executor.undo_stack_len();

    // Leaf task.
    select_in_cockpit(&mut executor, Some(alpha_task));
    for command in [
        Command::CollapseBlock,
        Command::ExpandBlock,
        Command::ToggleBlockCollapse,
    ] {
        assert!(executor.execute(command).success);
    }
    assert_eq!(executor.undo_stack_len(), depth);

    // No selection: must not fall back to the first block in view.
    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(alpha_task));
    select_in_cockpit(&mut executor, None);
    for command in [Command::CollapseBlock, Command::ToggleBlockCollapse] {
        assert!(executor.execute(command).success);
    }
    assert!(!executor.document.get_block(&alpha_task).unwrap().collapsed);
    assert_eq!(executor.undo_stack_len(), depth);

    // Selected block that is not a projected task row.
    let plain = executor.document.create_block_with_text("plain note");
    executor
        .document
        .add_root_block_to_page(&PageKey::from_name("alpha"), plain);
    let plain_child = executor.document.create_block();
    executor.document.set_parent(&plain_child, Some(plain));
    select_in_cockpit(&mut executor, Some(plain));
    assert!(executor.execute(Command::CollapseBlock).success);
    assert!(!executor.document.get_block(&plain).unwrap().collapsed);
    let _ = beta_task;
    assert_eq!(executor.undo_stack_len(), depth);
}

#[test]
fn cockpit_collapse_undo_redo_restores_state_and_selection() {
    let (mut executor, outer, _nested, _last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(executor.execute(Command::CollapseBlock).success);
    assert!(executor.document.get_block(&outer).unwrap().collapsed);

    assert!(executor.execute(Command::Undo).success);
    assert!(!executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.selected_block(), Some(outer));
    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.selected_block(), Some(outer));
}

#[test]
fn cockpit_collapse_persists_to_the_right_source_block() {
    let (mut executor, outer, _nested, last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(executor.execute(Command::CollapseBlock).success);
    let page = executor
        .document
        .find_page_of_block(&outer)
        .unwrap()
        .clone();
    let saved =
        crate::core::persistence::PageFile::from_page_in_document(&page, &executor.document)
            .to_markdown();
    assert_eq!(saved.matches("collapsed:: true").count(), 1);
    let (_, blocks, _) =
        crate::core::persistence::PageFile::from_markdown(&saved, "subtree", "subtree")
            .to_page_and_blocks();
    let collapsed: Vec<_> = blocks.values().filter(|b| b.collapsed).collect();
    assert_eq!(collapsed.len(), 1);
    assert_eq!(collapsed[0].text_content(), "TODO outer");
    assert!(
        executor
            .document
            .get_block(&last)
            .is_some_and(|b| !b.collapsed)
    );

    assert!(executor.execute(Command::ExpandBlock).success);
    let saved =
        crate::core::persistence::PageFile::from_page_in_document(&page, &executor.document)
            .to_markdown();
    assert!(!saved.contains("collapsed::"));
}

#[test]
fn cockpit_collapse_undo_marks_source_page_dirty() {
    let (mut executor, outer, _nested, _last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert!(executor.execute(Command::CollapseBlock).success);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::Undo).success);
    assert!(!executor.document.get_block(&outer).unwrap().collapsed);
    assert_eq!(executor.document.dirty_page_count(), 1);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(executor.document.dirty_page_count(), 1);
}

#[test]
fn collapse_noops_never_mark_pages_dirty() {
    let (mut executor, outer, _nested, last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    // An earlier collapse transaction sits on the undo stack.
    assert!(executor.execute(Command::CollapseBlock).success);
    executor.document.clear_all_dirty_flags();
    let depth = executor.undo_stack_len();

    // Leaf task, already-collapsed block, expand of a collapsed-no-more state,
    // and no selection.
    select_in_cockpit(&mut executor, Some(last));
    for command in [
        Command::CollapseBlock,
        Command::ExpandBlock,
        Command::ToggleBlockCollapse,
    ] {
        assert!(executor.execute(command).success);
    }
    select_in_cockpit(&mut executor, Some(outer));
    assert!(executor.execute(Command::CollapseBlock).success);
    select_in_cockpit(&mut executor, None);
    assert!(executor.execute(Command::ToggleBlockCollapse).success);
    assert_eq!(executor.document.dirty_page_count(), 0);
    assert_eq!(executor.undo_stack_len(), depth);
}

#[test]
fn ordinary_page_collapse_noops_never_mark_pages_dirty() {
    let (mut executor, outer, _nested, last, _children) = executor_with_subtree_tasks();
    select_in_cockpit(&mut executor, Some(outer));
    assert!(executor.execute(Command::CollapseBlock).success);
    executor.document.clear_all_dirty_flags();
    select_in_cockpit(&mut executor, Some(last));
    assert!(executor.execute(Command::CollapseBlock).success);
    select_in_cockpit(&mut executor, Some(outer));
    assert!(executor.execute(Command::CollapseBlock).success);
    assert_eq!(executor.document.dirty_page_count(), 0);
}

#[test]
fn ordinary_page_collapse_undo_redo_in_cockpit_keeps_history_neutral() {
    let (mut executor, outer, _nested, last, _children) = executor_with_subtree_tasks();
    select_in_cockpit(&mut executor, Some(outer));
    assert!(executor.execute(Command::CollapseBlock).success);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    select_in_cockpit(&mut executor, Some(last));
    let text = executor.document.get_block(&last).unwrap().text_content();

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);
    assert!(!executor.document.get_block(&last).unwrap().collapsed);
    assert_eq!(
        executor.document.get_block(&last).unwrap().text_content(),
        text
    );
    // Neither stack holds a snapshot of the unrelated cockpit task.
    for transaction in executor.undo_stack.iter().chain(&executor.redo_stack) {
        assert!(matches!(
            transaction.delta,
            crate::core::commands::TransactionDelta::CursorOnly
        ));
    }
    assert!(executor.document.get_block(&outer).unwrap().collapsed);
}

#[test]
fn cockpit_click_does_not_dirty_pages_or_bump_the_generation() {
    let (mut executor, outer, nested, _last, _children) = executor_with_subtree_tasks();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.document.clear_all_dirty_flags();
    let generation = executor.document.workspace_generation();
    // A click on a task row, and one on a child row (which selects its task).
    for block_id in [nested, outer] {
        assert!(
            executor
                .execute(Command::ClickToPosition {
                    block_id,
                    char_offset: 0,
                })
                .success
        );
        assert_eq!(executor.selected_block(), Some(block_id));
        assert_eq!(executor.document.dirty_page_count(), 0);
        assert_eq!(executor.document.workspace_generation(), generation);
    }
}
