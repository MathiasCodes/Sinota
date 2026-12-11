use super::super::TableEditorState;
use crate::core::commands::table_editor::{TableAlignment, TableEditorData};
use crate::core::config::TableConfig;
use crate::core::document::BlockId;

fn sample_data() -> TableEditorData {
    TableEditorData {
        block_id: BlockId::new(),
        table_segment_byte_range: 0..32,
        original_block_text: "| Name | Role |\n| --- | --- |\n| Alice | Lead |\n| Bob | Dev |"
            .to_string(),
        headers: vec!["Name".to_string(), "Role".to_string()],
        alignments: vec![TableAlignment::None, TableAlignment::Left],
        rows: vec![
            vec!["Alice".to_string(), "Lead".to_string()],
            vec!["Bob".to_string(), "Dev".to_string()],
        ],
        available_width: 40,
    }
}

fn open_state(data: TableEditorData) -> TableEditorState {
    TableEditorState::open(data, TableConfig::default())
}

#[test]
fn insert_row_below_header_creates_first_body_row_and_selects_it() {
    let mut state = open_state(sample_data());
    state.cursor_row = 0;

    state.insert_row_below();

    assert_eq!(state.cursor_row, 1);
    assert_eq!(state.data.rows.len(), 3);
    assert_eq!(state.data.rows[0], vec![String::new(), String::new()]);
}

#[test]
fn insert_row_above_body_row_inserts_before_current_row() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;

    state.insert_row_above();

    assert_eq!(state.cursor_row, 2);
    assert_eq!(state.data.rows.len(), 3);
    assert_eq!(state.data.rows[1], vec![String::new(), String::new()]);
    assert_eq!(
        state.data.rows[2],
        vec!["Bob".to_string(), "Dev".to_string()]
    );
}

#[test]
fn delete_row_keeps_at_least_one_body_row() {
    let mut data = sample_data();
    data.rows = vec![vec!["Only".to_string(), "Row".to_string()]];
    let mut state = open_state(data);
    state.cursor_row = 1;

    state.delete_row();

    assert_eq!(state.data.rows.len(), 1);
    assert_eq!(state.cursor_row, 1);
}

#[test]
fn delete_row_removes_active_body_row_and_keeps_cursor_in_bounds() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;

    state.delete_row();

    assert_eq!(
        state.data.rows,
        vec![vec!["Alice".to_string(), "Lead".to_string()]]
    );
    assert_eq!(state.cursor_row, 1);
}

#[test]
fn move_row_up_swaps_rows_and_tracks_moved_row() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;

    state.move_row_up();

    assert_eq!(state.cursor_row, 1);
    assert_eq!(
        state.data.rows[0],
        vec!["Bob".to_string(), "Dev".to_string()]
    );
    assert_eq!(
        state.data.rows[1],
        vec!["Alice".to_string(), "Lead".to_string()]
    );
}

#[test]
fn move_row_down_swaps_rows_and_tracks_moved_row() {
    let mut state = open_state(sample_data());
    state.cursor_row = 1;

    state.move_row_down();

    assert_eq!(state.cursor_row, 2);
    assert_eq!(
        state.data.rows[0],
        vec!["Bob".to_string(), "Dev".to_string()]
    );
    assert_eq!(
        state.data.rows[1],
        vec!["Alice".to_string(), "Lead".to_string()]
    );
}

#[test]
fn insert_col_left_keeps_structures_in_sync_and_selects_new_column() {
    let mut state = open_state(sample_data());
    state.cursor_col = 1;

    state.insert_col_left();

    assert_eq!(state.cursor_col, 1);
    assert_eq!(
        state.data.headers,
        vec!["Name".to_string(), String::new(), "Role".to_string()]
    );
    assert_eq!(
        state.data.alignments,
        vec![
            TableAlignment::None,
            TableAlignment::None,
            TableAlignment::Left
        ]
    );
    assert_eq!(
        state.data.rows[0],
        vec!["Alice".to_string(), String::new(), "Lead".to_string()]
    );
}

#[test]
fn delete_col_keeps_at_least_one_column() {
    let mut data = sample_data();
    data.headers = vec!["Name".to_string()];
    data.alignments = vec![TableAlignment::Center];
    data.rows = vec![vec!["Alice".to_string()], vec!["Bob".to_string()]];
    let mut state = open_state(data);

    state.delete_col();

    assert_eq!(state.data.headers, vec!["Name".to_string()]);
    assert_eq!(state.data.alignments, vec![TableAlignment::Center]);
}

#[test]
fn move_col_right_swaps_column_data_and_tracks_moved_column() {
    let mut state = open_state(sample_data());
    state.cursor_col = 0;

    state.move_col_right();

    assert_eq!(state.cursor_col, 1);
    assert_eq!(
        state.data.headers,
        vec!["Role".to_string(), "Name".to_string()]
    );
    assert_eq!(
        state.data.alignments,
        vec![TableAlignment::Left, TableAlignment::None]
    );
    assert_eq!(
        state.data.rows[0],
        vec!["Lead".to_string(), "Alice".to_string()]
    );
}

#[test]
fn cycle_alignment_rotates_through_all_alignment_states() {
    let mut state = open_state(sample_data());
    state.cursor_col = 0;

    state.cycle_alignment();
    assert_eq!(state.data.alignments[0], TableAlignment::Left);

    state.cycle_alignment();
    assert_eq!(state.data.alignments[0], TableAlignment::Center);

    state.cycle_alignment();
    assert_eq!(state.data.alignments[0], TableAlignment::Right);

    state.cycle_alignment();
    assert_eq!(state.data.alignments[0], TableAlignment::None);
}
