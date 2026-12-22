use crate::core::config::VisualConfig;
use crate::core::document::PageKey;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext};
use crate::ui::renderer::CodeBlockRole;
use crate::ui::renderer::helpers::terminal_safe_display_width;
use crate::ui::renderer::types::{VisualRow, VisualRowKind};
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

pub(super) fn scroll_to_cursor_generic(
    cursor_row: Option<usize>,
    scroll_offset: usize,
    row_count: usize,
    available_height: usize,
    config: &VisualConfig,
) -> usize {
    let cursor_row = match cursor_row {
        Some(row) => row,
        None => return scroll_offset,
    };

    if available_height == 0 {
        return scroll_offset;
    }

    let max_offset = row_count.saturating_sub(available_height);
    let top_guard = config.scrolloff_top.min(available_height.saturating_sub(1));
    let bottom_guard = available_height
        .saturating_sub(1 + config.scrolloff_bottom)
        .min(available_height.saturating_sub(1));

    let top_threshold = scroll_offset.saturating_add(top_guard);
    if cursor_row < top_threshold {
        let mut new_offset = cursor_row.saturating_sub(top_guard);
        if new_offset > max_offset {
            new_offset = max_offset;
        }
        return new_offset;
    }

    let bottom_threshold = scroll_offset + bottom_guard;
    if cursor_row > bottom_threshold {
        let mut new_offset = cursor_row.saturating_sub(bottom_guard);
        if new_offset > max_offset {
            new_offset = max_offset;
        }
        return new_offset;
    }

    scroll_offset
}

pub(super) fn screen_to_visual_row(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    row_count: usize,
) -> Option<usize> {
    if screen_row < viewport_area.y {
        return None;
    }

    let viewport_bottom = viewport_area.y.saturating_add(viewport_area.height);
    if screen_row >= viewport_bottom {
        return None;
    }

    let viewport_row = (screen_row - viewport_area.y) as usize;
    let visual_row_index = viewport_row.saturating_add(scroll_offset);

    if visual_row_index >= row_count {
        return None;
    }

    Some(visual_row_index)
}

#[allow(clippy::too_many_arguments)] // Parameters are needed for accurate column mapping in code blocks
pub(super) fn visual_column_to_char_offset(
    visual_col: u16,
    depth: usize,
    _line_index: usize,
    bullet_prefix: &str,
    code_block_role: Option<CodeBlockRole>,
    _code_line_number: Option<usize>,
    code_total_lines: Option<usize>,
    config: &VisualConfig,
) -> usize {
    let mut col = visual_col as usize;

    let indent_width = depth * config.indent_width;
    col = col.saturating_sub(indent_width);

    let bullet_width = UnicodeWidthStr::width(bullet_prefix);
    col = col.saturating_sub(bullet_width);

    if matches!(code_block_role, Some(CodeBlockRole::Content)) {
        // Continuation rows of a wrapped code line have a blank gutter.
        if config.code_block.show_line_numbers
            && let Some(total) = code_total_lines
        {
            let num_width = total.to_string().len().max(1);
            col = col.saturating_sub(num_width + 3); // number + " │ "
        }

        if !matches!(
            config.code_block.border_style,
            crate::core::config::BorderStyle::None
        ) {
            col = col.saturating_sub(2); // "│ "
        }
    }

    col
}

/// Text offset under `visual_col` in `row`, skipping the painted prefix.
///
/// Task cockpit table rows have their own prefix (bullet and subtree
/// indentation); their text starts in the Task column after the indentation,
/// the leading cells and that prefix (`spec/180-task-cockpit.md` §3.4).
fn row_char_offset(visual_col: u16, row: &VisualRow, config: &VisualConfig) -> usize {
    if let Some(columns) = row.task_table.as_deref() {
        let text_x =
            row.depth * config.indent_width + columns.leading_width() + columns.prefix_width();
        return (visual_col as usize)
            .saturating_sub(text_x)
            .min(columns.task_width.saturating_sub(columns.prefix_width()));
    }
    // Framed callout rows hold no code: they skip the code-block column
    // adjustments and subtract their own border and padding instead.
    visual_column_to_char_offset(
        visual_col,
        row.depth,
        row.line_index,
        row.prefix.text(),
        row.code_style_role(),
        row.code_line_number,
        row.code_total_lines,
        config,
    )
    // A click on the bar segment of a bar-style callout maps to the first text
    // column.
    .saturating_sub(super::callout_bar_width_of(row, config))
    .saturating_sub(super::code_block::callout_frame_content_offset(row))
    .saturating_sub(language_label_width(row, config))
}

/// Columns of the language label that a borderless code block paints before
/// the text of its first code line.
fn language_label_width(row: &VisualRow, config: &VisualConfig) -> usize {
    let painted = config.code_block.show_language_label
        && matches!(
            config.code_block.border_style,
            crate::core::config::BorderStyle::None
        )
        && row.code_line_number == Some(1)
        && matches!(row.code_style_role(), Some(CodeBlockRole::Content));
    match &row.code_block_language {
        Some(language) if painted => UnicodeWidthStr::width(language.as_str()) + 3, // "[lang] "
        _ => 0,
    }
}

pub(super) fn screen_to_page_visual_row_index(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    page_rows: &[super::super::PageVisualRow],
) -> Option<usize> {
    if screen_row < viewport_area.y {
        return None;
    }

    let viewport_bottom = viewport_area.y.saturating_add(viewport_area.height);
    if screen_row >= viewport_bottom {
        return None;
    }

    let viewport_row = (screen_row - viewport_area.y) as usize;
    let page_row_index = viewport_row + scroll_offset;

    if page_row_index >= page_rows.len() {
        return None;
    }

    match page_rows.get(page_row_index) {
        Some(super::super::PageVisualRow::Content(row)) => {
            if matches!(
                row.kind,
                VisualRowKind::Content | VisualRowKind::MermaidDiagram
            ) {
                Some(page_row_index)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn page_visual_row_context(
    page_row_index: usize,
    page_rows: &[super::super::PageVisualRow],
) -> Option<SinglePageCursorContext> {
    matches!(
        page_rows.get(page_row_index),
        Some(super::super::PageVisualRow::Content(_))
    )
    .then(|| {
        let in_backlinks = page_rows[..page_row_index].iter().any(|row| {
            matches!(
                row,
                super::super::PageVisualRow::BacklinksHeader {
                    is_section_header: true,
                    ..
                }
            )
        });
        if in_backlinks {
            SinglePageCursorContext::Backlinks
        } else {
            SinglePageCursorContext::MainContent
        }
    })
}

pub(super) fn screen_to_stream_visual_row_index(
    screen_row: u16,
    viewport_area: Rect,
    scroll_offset: usize,
    stream_rows: &[super::super::StreamVisualRow],
) -> Option<usize> {
    if screen_row < viewport_area.y {
        return None;
    }

    let viewport_bottom = viewport_area.y.saturating_add(viewport_area.height);
    if screen_row >= viewport_bottom {
        return None;
    }

    let viewport_row = (screen_row - viewport_area.y) as usize;
    let stream_row_index = viewport_row + scroll_offset;

    if stream_row_index >= stream_rows.len() {
        return None;
    }

    Some(stream_row_index)
}

pub(super) fn visual_row_to_document_position(
    visual_row_index: usize,
    visual_col: u16,
    rows: &[VisualRow],
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    let row = rows.get(visual_row_index)?;

    if row.kind != VisualRowKind::Content {
        return None;
    }

    let char_offset_in_row = row_char_offset(visual_col, row, config);

    let text_width = terminal_safe_display_width(row.text.as_ref());
    let clamped_offset = char_offset_in_row.min(text_width);

    Some((row.block_id, row.line_index, clamped_offset))
}

pub(super) fn page_visual_row_to_document_position(
    page_row: &super::super::PageVisualRow,
    visual_col: u16,
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    let row = match page_row {
        super::super::PageVisualRow::Content(row) => row,
        super::super::PageVisualRow::PageHeader { .. }
        | super::super::PageVisualRow::Property { .. }
        | super::super::PageVisualRow::PropertySeparator { .. }
        | super::super::PageVisualRow::BacklinksHeader { .. }
        | super::super::PageVisualRow::StyledBacklinksHeader { .. }
        | super::super::PageVisualRow::BacklinksSpacing => return None,
    };

    if row.kind == VisualRowKind::MermaidDiagram {
        return Some((row.block_id, 0, 0));
    }
    if row.kind != VisualRowKind::Content {
        return None;
    }

    let char_offset_in_row = row_char_offset(visual_col, row, config);

    Some((row.block_id, row.line_index, char_offset_in_row))
}

pub(super) fn stream_visual_row_to_document_position(
    stream_row: &super::super::StreamVisualRow,
    visual_col: u16,
    config: &VisualConfig,
) -> Option<(crate::core::document::BlockId, usize, usize)> {
    let row = match stream_row {
        super::super::StreamVisualRow::Content(row) => row,
        super::super::StreamVisualRow::DateHeader { .. }
        | super::super::StreamVisualRow::BacklinksHeader { .. }
        | super::super::StreamVisualRow::BacklinksSpacing => return None,
    };

    if row.kind != VisualRowKind::Content {
        return None;
    }

    let char_offset_in_row = row_char_offset(visual_col, row, config);

    Some((row.block_id, row.line_index, char_offset_in_row))
}

pub(super) fn stream_visual_row_context(
    stream_row_index: usize,
    stream_rows: &[super::super::StreamVisualRow],
) -> Option<StreamCursorContext> {
    let row = stream_rows.get(stream_row_index)?;
    if !matches!(row, super::super::StreamVisualRow::Content(_)) {
        return None;
    }

    let mut host_date = None;
    for idx in (0..=stream_row_index).rev() {
        if let super::super::StreamVisualRow::DateHeader { date, .. } = stream_rows[idx] {
            host_date = Some(date);
            break;
        }
    }
    let host_date = host_date?;

    let mut in_backlinks_section = false;
    for idx in (0..stream_row_index).rev() {
        match &stream_rows[idx] {
            super::super::StreamVisualRow::DateHeader { .. } => break,
            super::super::StreamVisualRow::BacklinksHeader { .. }
            | super::super::StreamVisualRow::BacklinksSpacing => {
                in_backlinks_section = true;
                break;
            }
            super::super::StreamVisualRow::Content(_) => {}
        }
    }

    if in_backlinks_section {
        let host_page_key =
            PageKey::from_name(&crate::core::journal::format_journal_filename(host_date));
        Some(StreamCursorContext::Backlinks { host_page_key })
    } else {
        Some(StreamCursorContext::MainContent)
    }
}
