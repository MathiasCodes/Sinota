use crate::core::commands::table_editor::{
    ParsedTable, TableAlignment, parse_table_segment, serialize_table_to_markdown,
};

#[test]
fn table_parser_round_trip_preserves_structure() {
    let source = "| Name | Notes |\n| :--- | :---: |\n| Ada | uses \\| pipes |\n| Bob | |\n";

    let parsed = parse_table_segment(source).expect("parsed table");
    let serialized = serialize_table_to_markdown(&parsed.headers, &parsed.alignments, &parsed.rows);
    let reparsed = parse_table_segment(&serialized).expect("reparsed table");

    assert_eq!(reparsed, parsed);
}

#[test]
fn table_parser_preserves_alignment_markers() {
    let serialized = serialize_table_to_markdown(
        &[
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
        ],
        &[
            TableAlignment::None,
            TableAlignment::Left,
            TableAlignment::Center,
            TableAlignment::Right,
        ],
        &[vec![
            "1".to_string(),
            "2".to_string(),
            "3".to_string(),
            "4".to_string(),
        ]],
    );

    let lines: Vec<&str> = serialized.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1], "| --- | :-- | :-: | --: |");
}

#[test]
fn table_parser_handles_unicode_cells_with_display_width_padding() {
    let serialized = serialize_table_to_markdown(
        &["Name".to_string(), "City".to_string()],
        &[TableAlignment::Left, TableAlignment::None],
        &[vec!["李雷".to_string(), "東京".to_string()]],
    );

    let lines: Vec<&str> = serialized.lines().collect();
    assert_eq!(lines[0], "| Name | City |");
    assert_eq!(lines[1], "| :--- | ---- |");
    assert_eq!(lines[2], "| 李雷 | 東京 |");

    let reparsed = parse_table_segment(&serialized).expect("unicode reparsed");
    assert_eq!(reparsed.headers, vec!["Name", "City"]);
    assert_eq!(
        reparsed.rows,
        vec![vec!["李雷".to_string(), "東京".to_string()]]
    );
}

#[test]
fn table_parser_handles_empty_cells_and_ragged_rows() {
    let parsed = parse_table_segment("| A | B | C |\n| --- | --- | --- |\n| 1 | 2 |\n| | | 3 |")
        .expect("ragged table");

    assert_eq!(
        parsed,
        ParsedTable {
            headers: vec!["A".to_string(), "B".to_string(), "C".to_string()],
            alignments: vec![
                TableAlignment::None,
                TableAlignment::None,
                TableAlignment::None,
            ],
            rows: vec![
                vec!["1".to_string(), "2".to_string(), String::new()],
                vec![String::new(), String::new(), "3".to_string()],
            ],
        }
    );
}

#[test]
fn table_parser_serializes_escaped_pipes() {
    let serialized = serialize_table_to_markdown(
        &["Expr".to_string()],
        &[TableAlignment::None],
        &[vec!["a | b".to_string()]],
    );

    assert_eq!(serialized, "| Expr   |\n| ------ |\n| a \\| b |");

    let reparsed = parse_table_segment(&serialized).expect("escaped pipe reparsed");
    assert_eq!(reparsed.rows, vec![vec!["a | b".to_string()]]);
}

#[test]
fn table_parser_supports_single_column_and_single_row() {
    let source = "| Value |\n| ---: |\n| 42 |";

    let parsed = parse_table_segment(source).expect("single column table");
    assert_eq!(parsed.headers, vec!["Value"]);
    assert_eq!(parsed.alignments, vec![TableAlignment::Right]);
    assert_eq!(parsed.rows, vec![vec!["42".to_string()]]);

    let serialized = serialize_table_to_markdown(&parsed.headers, &parsed.alignments, &parsed.rows);
    assert_eq!(parse_table_segment(&serialized), Some(parsed));
}
