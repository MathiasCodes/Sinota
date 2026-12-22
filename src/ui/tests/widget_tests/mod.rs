//! Widget behavior tests
//!
//! Tests for ViewportWidget, StreamViewportWidget, and PageViewportWidget
//! scrolling, cursor positioning, and scrolloff guards.

use crate::core::config::{BorderStyle, VisualConfig};
use crate::core::document::BlockId;
use crate::ui::renderer::*;
use crate::ui::test_utils::get_buffer_line;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

fn content_row(block_id: BlockId, line_index: usize, text: impl Into<String>) -> VisualRow {
    VisualRow {
        block_id,
        line_index,
        text: text.into().into(),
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
    }
}

fn content_rows(block_id: BlockId, count: usize) -> Vec<VisualRow> {
    (0..count)
        .map(|i| content_row(block_id, i, format!("Line {}", i)))
        .collect()
}

fn heading_separator_row(
    block_id: BlockId,
    line_index: usize,
    text: impl Into<String>,
) -> VisualRow {
    VisualRow {
        block_id,
        line_index,
        text: text.into().into(),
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
    }
}

mod page_viewport_widget_tests;
mod stream_viewport_widget_tests;
mod viewport_widget_tests;
