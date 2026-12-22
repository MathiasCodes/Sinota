//! Tests for stream scroll offset and date range expansion

use std::borrow::Cow;

use ratatui::style::Style;

use crate::app::main_loop_helpers::{
    PendingStreamScrollAnchor, anchored_scroll_offset_after_rebuild,
    expanded_stream_range_to_include_date, stream_row_anchor_key,
};
use crate::core::config::DateHeaderAlignment;
use crate::core::document::BlockId;
use crate::core::view_mode::DateRange;
use crate::ui::renderer::{DateHeaderRow, StreamVisualRow, VisualRow, VisualRowKind};

#[test]
fn test_expanded_stream_range_to_include_date_expands_start() {
    let start = chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 2, 20).unwrap();
    let before = chrono::NaiveDate::from_ymd_opt(2026, 2, 5).unwrap();
    let range = DateRange::new(start, end);

    let expanded = expanded_stream_range_to_include_date(&range, before).expect("expanded");
    assert_eq!(expanded.start, before);
    assert_eq!(expanded.end, end);
}

#[test]
fn test_expanded_stream_range_to_include_date_expands_end() {
    let start = chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 2, 20).unwrap();
    let after = chrono::NaiveDate::from_ymd_opt(2026, 2, 23).unwrap();
    let range = DateRange::new(start, end);

    let expanded = expanded_stream_range_to_include_date(&range, after).expect("expanded");
    assert_eq!(expanded.start, start);
    assert_eq!(expanded.end, after);
}

#[test]
fn test_expanded_stream_range_to_include_date_no_change_when_contained() {
    let start = chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 2, 20).unwrap();
    let inside = chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap();
    let range = DateRange::new(start, end);

    assert!(expanded_stream_range_to_include_date(&range, inside).is_none());
}

#[test]
fn test_anchored_scroll_offset_preserves_row_screen_position() {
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

    let anchor_key = stream_row_anchor_key(&new_rows, 3).expect("anchor key");
    let anchor = PendingStreamScrollAnchor {
        key: anchor_key,
        row_on_screen: 4,
    };

    // Anchor moved to index 3 after prepend, keep it at screen row 4 => offset 0.
    let restored = anchored_scroll_offset_after_rebuild(&new_rows, &anchor);
    assert_eq!(restored, Some(0));
}

#[test]
fn test_anchored_scroll_offset_keeps_specific_decor_row_after_prepend() {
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

    let anchor_key = stream_row_anchor_key(&new_rows, 4).expect("separator anchor");
    let anchor = PendingStreamScrollAnchor {
        key: anchor_key,
        row_on_screen: 2,
    };

    let restored = anchored_scroll_offset_after_rebuild(&new_rows, &anchor);
    assert_eq!(
        restored,
        Some(2),
        "anchored offset must be restored from the same decor row, not a neighboring row"
    );
}
