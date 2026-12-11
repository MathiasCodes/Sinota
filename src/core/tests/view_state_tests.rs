use crate::core::commands::CommandExecutor;
use crate::core::commands::EditorMode;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::DateRange;
use crate::core::view_state::{
    JournalStreamViewState, PaneId, PaneState, PaneViewState, ViewState, ViewTarget,
};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

fn edit_state(block_id: BlockId) -> ViewState {
    ViewState::new(
        EditorMode::Edit {
            cursor: Cursor::new(block_id, 3),
            char_selection: None,
        },
        12,
        Some(4),
    )
    .with_tasks_overview_task_position(Some(5))
    .with_property_browse_row_position(Some(6))
    .with_journal_stream_state(Some(JournalStreamViewState {
        anchor_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        loaded_range: DateRange::single(NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()),
        stream_cursor_context: crate::core::view_mode::StreamCursorContext::MainContent,
    }))
}

fn assert_inactive_pane_input_is_cleared(state: &ViewState) {
    assert!(matches!(
        state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        }
    ));
    assert_eq!(state.preferred_visual_x, None);
    assert_eq!(state.tasks_overview_task_position, None);
    assert_eq!(state.property_browse_row_position, None);
    assert_eq!(state.scroll_top, 12);
    assert!(state.journal_stream_state.is_some());
}

#[test]
fn pane_state_without_reference_preserves_single_pane_identity_and_state() {
    let block_id = BlockId::new();
    let primary = PaneViewState::new(
        ViewTarget::SinglePage(PageKey::from_name("Primary")),
        edit_state(block_id),
    );

    let mut panes = PaneState::new(primary.clone());

    assert_eq!(panes.active_pane(), PaneId::Primary);
    assert_eq!(panes.primary(), &primary);
    assert!(panes.reference().is_none());
    assert!(!panes.set_active_pane(PaneId::Reference));
}

#[test]
fn inactive_reference_pane_cannot_keep_edit_or_selection_input() {
    let primary_block = BlockId::new();
    let reference_block = BlockId::new();
    let primary = PaneViewState::new(
        ViewTarget::SinglePage(PageKey::from_name("Primary")),
        edit_state(primary_block),
    );
    let reference = PaneViewState::new(
        ViewTarget::SinglePage(PageKey::from_name("Reference")),
        edit_state(reference_block),
    );

    let panes = PaneState::with_reference(primary, reference, PaneId::Primary);

    assert_eq!(panes.active_pane(), PaneId::Primary);
    assert!(panes.primary().state.editor_mode.is_edit_mode());
    assert_inactive_pane_input_is_cleared(&panes.reference().unwrap().state);
}

#[test]
fn changing_active_pane_discards_the_former_active_input_state() {
    let primary_block = BlockId::new();
    let reference_block = BlockId::new();
    let primary = PaneViewState::new(
        ViewTarget::SinglePage(PageKey::from_name("Primary")),
        edit_state(primary_block),
    );
    let reference = PaneViewState::new(
        ViewTarget::SinglePage(PageKey::from_name("Reference")),
        edit_state(reference_block),
    );
    let mut panes = PaneState::with_reference(primary, reference, PaneId::Reference);

    assert_eq!(panes.active_pane(), PaneId::Reference);
    assert!(panes.reference().unwrap().state.editor_mode.is_edit_mode());
    assert_inactive_pane_input_is_cleared(&panes.primary().state);

    assert!(panes.set_active_pane(PaneId::Primary));
    assert_inactive_pane_input_is_cleared(&panes.reference().unwrap().state);
}

#[test]
fn command_executor_starts_with_explicit_single_primary_pane() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::new(link_index, 1000);

    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert!(executor.pane_state.reference().is_none());
    assert_eq!(
        executor.pane_state.primary().target,
        executor.current_view_target()
    );
}
