use super::super::TableEditorState;
use crate::core::commands::table_editor::{TableAlignment, TableEditorData};
use crate::core::config::TableConfig;
use crate::core::document::BlockId;

fn sample_data() -> TableEditorData {
    TableEditorData {
        block_id: BlockId::new(),
        table_segment_byte_range: 4..42,
        original_block_text: "| Name | Role |\n| --- | --- |\n| Alice | Lead |\n| Bob | Dev |"
            .to_string(),
        headers: vec!["Name".to_string(), "Role".to_string()],
        alignments: vec![TableAlignment::Left, TableAlignment::Right],
        rows: vec![
            vec!["Alice".to_string(), "Lead".to_string()],
            vec!["Bob".to_string(), "Dev".to_string()],
        ],
        available_width: 40,
    }
}

fn tall_table_data(row_count: usize) -> TableEditorData {
    let mut data = sample_data();
    data.rows = (0..row_count)
        .map(|idx| vec![format!("Person {}", idx + 1), format!("Role {}", idx + 1)])
        .collect();
    data
}

fn open_state(data: TableEditorData) -> TableEditorState {
    TableEditorState::open(data, TableConfig::default())
}

#[test]
fn navigation_stays_within_top_left_boundary() {
    let mut state = open_state(sample_data());

    state.move_up();
    state.move_left();
    state.prev_cell();

    assert_eq!(state.cursor_row, 0);
    assert_eq!(state.cursor_col, 0);
}

#[test]
fn navigation_stays_within_bottom_right_boundary_for_arrow_keys() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;
    state.cursor_col = 1;

    state.move_down();
    state.move_right();

    assert_eq!(state.cursor_row, 2);
    assert_eq!(state.cursor_col, 1);
}

#[test]
fn next_cell_wraps_to_next_row_start() {
    let mut state = open_state(sample_data());
    state.cursor_row = 0;
    state.cursor_col = 1;

    state.next_cell();

    assert_eq!(state.cursor_row, 1);
    assert_eq!(state.cursor_col, 0);
}

#[test]
fn prev_cell_wraps_to_previous_row_end() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;
    state.cursor_col = 0;

    state.prev_cell();

    assert_eq!(state.cursor_row, 1);
    assert_eq!(state.cursor_col, 1);
}

#[test]
fn next_cell_appends_new_row_at_end_of_table() {
    let mut state = open_state(sample_data());
    state.cursor_row = 2;
    state.cursor_col = 1;

    state.next_cell();

    assert_eq!(state.cursor_row, 3);
    assert_eq!(state.cursor_col, 0);
    assert_eq!(state.data.rows.len(), 3);
    assert_eq!(state.data.rows[2], vec![String::new(), String::new()]);
}

#[test]
fn close_serializes_current_table_and_marks_state_closed() {
    let mut state = open_state(sample_data());
    state.data.rows[0][0] = "Alice Cooper".to_string();

    let (block_id, range, markdown) = state.close();

    assert_eq!(block_id, state.data.block_id);
    assert_eq!(range, 4..42);
    assert!(!state.is_open());
    assert!(markdown.contains("Alice Cooper"));
    assert!(markdown.contains("| Name"));
}

#[test]
fn open_computes_column_widths_with_available_width_cap() {
    let mut data = sample_data();
    data.headers = vec![
        "Very Wide Header".to_string(),
        "Another Wide Header".to_string(),
        "Third Wide Header".to_string(),
    ];
    data.alignments = vec![
        TableAlignment::Left,
        TableAlignment::Center,
        TableAlignment::Right,
    ];
    data.rows = vec![vec![
        "Long long content".to_string(),
        "Even longer content".to_string(),
        "Much longer content".to_string(),
    ]];
    data.available_width = 18;

    let state = open_state(data);

    assert_eq!(state.column_widths, vec![3, 3, 3]);
}

#[test]
fn enter_cell_edit_uses_active_cell_content_and_confirm_persists_it() {
    let mut state = open_state(sample_data());
    state.cursor_row = 1;
    state.cursor_col = 0;

    state.enter_cell_edit();
    state.insert_char('!');
    state.confirm_cell_edit();

    assert!(!state.editing);
    assert_eq!(state.data.rows[0][0], "Alice!");
}

#[test]
fn cancel_cell_edit_restores_original_cell_content() {
    let mut state = open_state(sample_data());
    state.cursor_row = 0;
    state.cursor_col = 1;

    state.enter_cell_edit();
    state.delete_backward();
    state.insert_char('X');
    state.cancel_cell_edit();

    assert!(!state.editing);
    assert_eq!(state.data.headers[1], "Role");
}

#[test]
fn edit_cursor_moves_and_delete_forward_removes_character_at_cursor() {
    let mut state = open_state(sample_data());

    state.enter_cell_edit();
    state.move_cell_cursor_left();
    state.move_cell_cursor_left();
    state.delete_forward();
    state.confirm_cell_edit();

    assert_eq!(state.data.headers[0], "Nae");
}

#[test]
fn edit_backspace_removes_whole_emoji_zwj_sequence() {
    let mut state = open_state(sample_data());

    state.enter_cell_edit();
    for ch in "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}".chars() {
        state.insert_char(ch);
    }
    state.delete_backward();
    state.confirm_cell_edit();

    assert_eq!(state.data.headers[0], "Name");
}

#[test]
fn open_clips_multiline_cells_to_first_line_with_indicator() {
    let mut data = sample_data();
    data.headers[0] = "Name\nAlias".to_string();
    data.rows[0][1] = "Lead\nManager".to_string();

    let state = open_state(data);

    assert_eq!(state.data.headers[0], "Name…");
    assert_eq!(state.data.rows[0][1], "Lead…");
}

#[test]
fn small_terminal_scrolls_body_to_keep_active_row_visible() {
    let mut state = open_state(tall_table_data(5));
    state.set_terminal_height(7);

    state.move_down();
    state.move_down();
    state.move_down();
    state.move_down();

    assert_eq!(state.cursor_row, 4);
    assert_eq!(state.body_scroll_offset, 1);

    state.move_down();

    assert_eq!(state.cursor_row, 5);
    assert_eq!(state.body_scroll_offset, 2);
    assert_eq!(state.visible_body_row_range_for_height(7), 2..5);
}

#[test]
fn row_operations_keep_scroll_offset_valid_in_small_terminal() {
    let mut state = open_state(tall_table_data(5));
    state.set_terminal_height(6);
    state.cursor_row = 5;
    state.ensure_active_row_visible();

    assert_eq!(state.body_scroll_offset, 3);

    state.insert_row_below();
    assert_eq!(state.cursor_row, 6);
    assert_eq!(state.body_scroll_offset, 4);

    state.delete_row();
    assert_eq!(state.cursor_row, 5);
    assert_eq!(state.body_scroll_offset, 3);
}

#[test]
fn open_uses_explicit_table_config_for_column_widths() {
    let mut data = sample_data();
    data.headers = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    data.alignments = vec![
        TableAlignment::Left,
        TableAlignment::Left,
        TableAlignment::Left,
    ];
    data.rows = vec![vec!["x".to_string(), "y".to_string(), "z".to_string()]];
    data.available_width = 8;

    let table_config = TableConfig {
        min_column_width: 2,
        cell_padding_left: 0,
        cell_padding_right: 0,
        outer_border: false,
        ..TableConfig::default()
    };
    let default_state = open_state(data.clone());
    let configured_state = TableEditorState::open(data, table_config);

    assert_eq!(default_state.column_widths, vec![3, 3, 3]);
    assert_eq!(configured_state.column_widths, vec![2, 2, 2]);
}
