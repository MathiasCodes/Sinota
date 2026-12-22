//! Tests for stream anchor tracking (stream_row_anchor_key, find_stream_row_index_by_anchor)

use std::borrow::Cow;

use ratatui::style::Style;

use crate::app::main_loop_helpers::{find_stream_row_index_by_anchor, stream_row_anchor_key};
use crate::core::config::DateHeaderAlignment;
use crate::core::document::BlockId;
use crate::ui::renderer::{DateHeaderRow, StreamVisualRow, VisualRow, VisualRowKind};

#[test]
fn test_stream_anchor_tracks_row_after_prepend() {
    let block = BlockId::new();
    let date_old = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_new = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let old_rows = vec![
        StreamVisualRow::DateHeader {
            date: date_old,
            row_type: DateHeaderRow::DateText,
            text: "old".to_string(),
            alignment: DateHeaderAlignment::Left,
            style: Style::default(),
        },
        StreamVisualRow::Content(VisualRow {
            block_id: block,
            line_index: 0,
            text: Cow::Borrowed("anchor"),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];

    let anchor = stream_row_anchor_key(&old_rows, 1).expect("anchor");

    let mut new_rows = vec![
        StreamVisualRow::DateHeader {
            date: date_new,
            row_type: DateHeaderRow::DateText,
            text: "new".to_string(),
            alignment: DateHeaderAlignment::Left,
            style: Style::default(),
        },
        StreamVisualRow::Content(VisualRow {
            block_id: BlockId::new(),
            line_index: 0,
            text: Cow::Borrowed("prepended"),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];
    new_rows.extend(old_rows);

    let index = find_stream_row_index_by_anchor(&new_rows, &anchor).expect("found");
    assert_eq!(index, 3);
}

#[test]
fn test_stream_anchor_disambiguates_main_and_backlinks_content() {
    let block = BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

    let rows = vec![
        StreamVisualRow::DateHeader {
            date,
            row_type: DateHeaderRow::DateText,
            text: "date".to_string(),
            alignment: DateHeaderAlignment::Left,
            style: Style::default(),
        },
        StreamVisualRow::Content(VisualRow {
            block_id: block,
            line_index: 0,
            text: Cow::Borrowed("main"),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::BacklinksHeader {
            text: "Backlinks".to_string(),
            style: Style::default(),
            is_section_header: true,
        },
        StreamVisualRow::Content(VisualRow {
            block_id: block,
            line_index: 0,
            text: Cow::Borrowed("backlink"),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Content,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];

    let main_anchor = stream_row_anchor_key(&rows, 1).expect("main anchor");
    let backlinks_anchor = stream_row_anchor_key(&rows, 3).expect("backlinks anchor");

    assert_eq!(
        find_stream_row_index_by_anchor(&rows, &main_anchor),
        Some(1)
    );
    assert_eq!(
        find_stream_row_index_by_anchor(&rows, &backlinks_anchor),
        Some(3)
    );
}

#[test]
fn test_stream_anchor_disambiguates_decor_rows_with_same_line_index() {
    let block = BlockId::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

    let rows = vec![
        StreamVisualRow::DateHeader {
            date,
            row_type: DateHeaderRow::DateText,
            text: "date".to_string(),
            alignment: DateHeaderAlignment::Left,
            style: Style::default(),
        },
        StreamVisualRow::Content(VisualRow {
            block_id: block,
            line_index: usize::MAX,
            text: Cow::Borrowed(""),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::Spacing,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
        StreamVisualRow::Content(VisualRow {
            block_id: block,
            line_index: usize::MAX,
            text: Cow::Borrowed("---"),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: Vec::new(),
            kind: VisualRowKind::HeadingSeparator,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        }),
    ];

    let separator_anchor = stream_row_anchor_key(&rows, 2).expect("separator anchor");
    assert_eq!(
        find_stream_row_index_by_anchor(&rows, &separator_anchor),
        Some(2),
        "anchor resolution must not collapse decor rows that share block_id/line_index"
    );
}
