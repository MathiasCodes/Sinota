use super::super::{Command, CommandExecutor, EditorMode};
use crate::core::commands::actionable_target::ActionableTargetOutcome;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::navigation_history::{HistoryEntry, NavigationHistory};
use crate::core::view_mode::DateRange;
use crate::core::view_state::{PaneId, ViewState, ViewTarget};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
struct Fixture {
    document: Document,
    namespace: PageKey,
    alpha: PageKey,
    beta: PageKey,
    ordinary: PageKey,
    ordinary_block: BlockId,
    journal: PageKey,
    journal_block: BlockId,
    seed: PageKey,
    seed_block: BlockId,
    journal_date: NaiveDate,
}

fn fixture() -> Fixture {
    let mut document = Document::new();
    let namespace = PageKey::from_name("Projects");
    let alpha = PageKey::from_name("Projects/Alpha");
    let beta = PageKey::from_name("Projects/Beta");
    let ordinary = PageKey::from_name("Ordinary");
    let seed = PageKey::from_name("Seed");
    let journal_date = NaiveDate::from_ymd_opt(2026, 9, 4).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(journal_date);
    let journal = PageKey::from_name(&journal_name);
    for name in ["Projects/Alpha", "Projects/Beta", "Ordinary", "Seed"] {
        document.get_or_create_page(name.to_string());
    }
    document.get_or_create_page(journal_name);
    let alpha_block = document.create_block_with_text("alpha");
    let beta_block = document.create_block_with_text("beta");
    let ordinary_block = document.create_block_with_text("ordinary #focus");
    let journal_block = document.create_block_with_text("journal #focus");
    let seed_block = document.create_block_with_text("seed");
    assert!(document.add_root_block_to_page(&alpha, alpha_block));
    assert!(document.add_root_block_to_page(&beta, beta_block));
    assert!(document.add_root_block_to_page(&ordinary, ordinary_block));
    assert!(document.add_root_block_to_page(&journal, journal_block));
    assert!(document.add_root_block_to_page(&seed, seed_block));
    document.clear_all_dirty_flags();
    Fixture {
        document,
        namespace,
        alpha,
        beta,
        ordinary,
        ordinary_block,
        journal,
        journal_block,
        seed,
        seed_block,
        journal_date,
    }
}

fn executor(fixture: &Fixture) -> CommandExecutor {
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&fixture.document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        fixture.document.clone(),
        Cursor::new(fixture.seed_block, 0),
        index,
        1000,
    );
    let before = executor.document.clone();
    let mode = executor.editor_mode().clone();
    executor.record_transaction(
        Command::InsertText { text: "x".into() },
        before.clone(),
        mode.clone(),
    );
    executor.record_transaction(Command::DeleteForward, before, mode);
    assert!(executor.execute(Command::Undo).success);
    executor.document.clear_all_dirty_flags();
    executor
}

fn open_namespace(executor: &mut CommandExecutor) {
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Projects".into()
            })
            .success
    );
    assert_eq!(executor.namespace_tag_row_position(), Some(0));
}

fn open_tag_at(executor: &mut CommandExecutor, position: usize) {
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "tag:focus".into()
            })
            .success
    );
    for _ in 0..position {
        assert!(executor.execute(Command::SelectNextBlock).success);
    }
    assert_eq!(executor.namespace_tag_row_position(), Some(position));
}

fn transaction_identity(executor: &CommandExecutor) -> (Vec<String>, Vec<String>) {
    (
        executor
            .undo_stack
            .iter()
            .map(|value| format!("{value:#?}"))
            .collect(),
        executor
            .redo_stack
            .iter()
            .map(|value| format!("{value:#?}"))
            .collect(),
    )
}

fn assert_clean(executor: &CommandExecutor, transactions: &(Vec<String>, Vec<String>)) {
    assert_eq!(&transaction_identity(executor), transactions);
    assert!(executor.document.pages().all(|page| !page.dirty));
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("tag:focus"))
            .is_none()
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Projects"))
            .is_none()
    );
}

type HistoryIdentity = (Vec<(ViewTarget, ViewState)>, Vec<(ViewTarget, ViewState)>);

fn history_identity(history: &NavigationHistory) -> HistoryIdentity {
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
    (back, forward)
}

fn assert_panes_equivalent(left: &CommandExecutor, right: &CommandExecutor) {
    assert_eq!(
        left.pane_state.active_pane(),
        right.pane_state.active_pane()
    );
    for pane_id in [PaneId::Primary, PaneId::Reference] {
        match (
            left.pane_state.pane(pane_id),
            right.pane_state.pane(pane_id),
        ) {
            (Some(left), Some(right)) => {
                assert_eq!(left.target, right.target);
                assert_eq!(left.state, right.state);
                assert_eq!(
                    history_identity(&left.navigation_history),
                    history_identity(&right.navigation_history)
                );
            }
            (None, None) => {}
            panes => panic!("pane presence differs: {panes:?}"),
        }
    }
}

#[test]
fn pck11e_namespace_row_resolves_exact_existing_page_read_only() {
    let fixture = fixture();
    let mut executor = executor(&fixture);
    open_namespace(&mut executor);
    assert!(executor.execute(Command::SelectNextBlock).success);
    let target = executor.current_view_target();
    let panes = executor.pane_state.clone();
    let history = executor.navigation_history.clone();
    assert!(matches!(executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingPage { selected_match, .. }
            if selected_match.page_key == fixture.beta));
    assert_eq!(executor.current_view_target(), target);
    assert_eq!(executor.pane_state, panes);
    assert_eq!(executor.navigation_history, history);
}

#[test]
fn pck11e_tag_row_resolves_exact_existing_source_read_only() {
    let fixture = fixture();
    let mut executor = executor(&fixture);
    open_tag_at(&mut executor, 0);
    let panes = executor.pane_state.clone();
    let history = executor.navigation_history.clone();
    assert!(matches!(executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingBlock { page_key, block_id }
            if page_key == fixture.journal && block_id == fixture.journal_block));
    assert_eq!(executor.pane_state, panes);
    assert_eq!(executor.navigation_history, history);
}

fn assert_active_parity(
    fixture: &Fixture,
    open: impl Fn(&mut CommandExecutor),
    expected_target: ViewTarget,
    expected_block: Option<BlockId>,
) {
    let mut ordinary = executor(fixture);
    let mut actionable = executor(fixture);
    open(&mut ordinary);
    open(&mut actionable);
    let transactions = transaction_identity(&actionable);
    assert!(ordinary.execute(Command::EnterEditFromSelection).success);
    assert!(actionable.execute(Command::OpenActionableTarget).success);
    assert_eq!(actionable.current_view_target(), expected_target);
    assert_eq!(actionable.view_mode, ordinary.view_mode);
    assert_eq!(actionable.editor_mode(), ordinary.editor_mode());
    assert_eq!(
        history_identity(&actionable.navigation_history),
        history_identity(&ordinary.navigation_history)
    );
    if let Some(block_id) = expected_block {
        let mode = actionable.editor_mode();
        let cursor = mode.cursor().expect("tag source is editable");
        assert_eq!(cursor.block_id, block_id);
        assert_eq!(
            cursor.byte_offset,
            actionable
                .document
                .get_block(&block_id)
                .unwrap()
                .text
                .len_bytes()
        );
    } else {
        assert!(matches!(
            actionable.editor_mode(),
            EditorMode::Select {
                selected_block: None,
                ..
            }
        ));
    }
    assert_clean(&actionable, &transactions);
}

#[test]
fn pck11e_namespace_active_matches_ordinary_enter() {
    let fixture = fixture();
    assert_active_parity(
        &fixture,
        open_namespace,
        ViewTarget::SinglePage(fixture.alpha.clone()),
        None,
    );
}

#[test]
fn pck11e_tag_active_ordinary_matches_ordinary_enter() {
    let fixture = fixture();
    assert_active_parity(
        &fixture,
        |value| open_tag_at(value, 1),
        ViewTarget::SinglePage(fixture.ordinary.clone()),
        Some(fixture.ordinary_block),
    );
}

#[test]
fn pck11e_tag_active_journal_matches_ordinary_enter() {
    let fixture = fixture();
    assert_active_parity(
        &fixture,
        |value| open_tag_at(value, 0),
        ViewTarget::JournalStream,
        Some(fixture.journal_block),
    );
}

fn reference_pair(
    fixture: &Fixture,
    open: impl Fn(&mut CommandExecutor),
) -> (CommandExecutor, CommandExecutor) {
    let mut legacy = executor(fixture);
    let mut actionable = executor(fixture);
    for value in [&mut legacy, &mut actionable] {
        assert!(
            value
                .execute(Command::OpenInReferencePane {
                    target: ViewTarget::SinglePage(fixture.seed.clone())
                })
                .success
        );
        open(value);
    }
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
    assert_panes_equivalent(&actionable, &legacy);
    (legacy, actionable)
}

#[test]
fn pck11e_namespace_reference_matches_legacy_selected_source() {
    let fixture = fixture();
    let (_, actionable) = reference_pair(&fixture, open_namespace);
    let reference = actionable.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::SinglePage(fixture.alpha));
    assert_eq!(reference.state.source_reveal_block, None);
}

#[test]
fn pck11e_tag_reference_ordinary_reveals_exact_source() {
    let fixture = fixture();
    let (_, actionable) = reference_pair(&fixture, |value| open_tag_at(value, 1));
    let reference = actionable.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::SinglePage(fixture.ordinary));
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.ordinary_block)
    );
}

#[test]
fn pck11e_tag_reference_journal_reveals_exact_source() {
    let fixture = fixture();
    let (_, actionable) = reference_pair(&fixture, |value| open_tag_at(value, 0));
    let reference = actionable.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(
        reference.state.source_reveal_block,
        Some(fixture.journal_block)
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
}

#[test]
fn pck11e_reference_after_focus_switch_updates_only_inactive_pane() {
    let fixture = fixture();
    let mut executor = executor(&fixture);
    open_tag_at(&mut executor, 0);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert!(executor.execute(Command::SelectNextBlock).success);
    let active = executor.pane_state.reference().unwrap().clone();
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.pane_state.reference().unwrap(), &active);
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(fixture.ordinary)
    );
    assert_eq!(
        executor.pane_state.primary().state.source_reveal_block,
        Some(fixture.ordinary_block)
    );
}

#[test]
fn pck11e_empty_or_stale_rows_are_no_target() {
    let fixture = fixture();
    let mut cases = Vec::new();
    let mut empty = executor(&fixture);
    assert!(
        empty
            .execute(Command::OpenPageByName {
                query: "tag:absent".into()
            })
            .success
    );
    cases.push(empty);
    let mut invalid = executor(&fixture);
    open_namespace(&mut invalid);
    invalid.namespace_tag_row_position = Some(99);
    cases.push(invalid);
    let mut stale = executor(&fixture);
    open_tag_at(&mut stale, 1);
    assert!(stale.document.remove_page(&fixture.ordinary));
    stale.document.clear_all_dirty_flags();
    cases.push(stale);
    for mut executor in cases {
        executor.sync_active_pane_from_runtime();
        assert!(matches!(
            executor.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        ));
        let before = format!("{executor:#?}");
        assert!(executor.execute(Command::OpenActionableTarget).success);
        assert!(
            executor
                .execute(Command::OpenActionableTargetInReferencePane)
                .success
        );
        assert_eq!(format!("{executor:#?}"), before);
    }
}

#[test]
fn pck11e_active_paths_preserve_undo_redo() {
    let fixture = fixture();
    for open in [
        open_namespace as fn(&mut CommandExecutor),
        |value| open_tag_at(value, 1),
        |value| open_tag_at(value, 0),
    ] {
        let mut executor = executor(&fixture);
        open(&mut executor);
        let transactions = transaction_identity(&executor);
        assert!(executor.execute(Command::OpenActionableTarget).success);
        assert_clean(&executor, &transactions);
    }
}

#[test]
fn pck11e_reference_paths_preserve_undo_redo() {
    let fixture = fixture();
    for open in [
        open_namespace as fn(&mut CommandExecutor),
        |value| open_tag_at(value, 1),
        |value| open_tag_at(value, 0),
    ] {
        let mut executor = executor(&fixture);
        open(&mut executor);
        let transactions = transaction_identity(&executor);
        assert!(
            executor
                .execute(Command::OpenActionableTargetInReferencePane)
                .success
        );
        assert_clean(&executor, &transactions);
    }
}

#[test]
fn pck11e_virtual_targets_remain_unmaterialized() {
    let fixture = fixture();
    let mut executor = executor(&fixture);
    for open in [open_namespace as fn(&mut CommandExecutor), |value| {
        open_tag_at(value, 0)
    }] {
        open(&mut executor);
        assert!(executor.document.get_page(&fixture.namespace).is_none());
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name("tag:focus"))
                .is_none()
        );
    }
}
