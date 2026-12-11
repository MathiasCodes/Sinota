use super::*;
use crate::core::commands::test_helpers::{set_cursor, set_selected_block};
use crate::core::commands::types::TableRowSelection;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::{LinkSchemeTable, LinksConfig};
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

fn base_visual_config() -> VisualConfig {
    let mut config = VisualConfig::default();
    config.page_header.enabled = false;
    config
}

fn setup_query_block_executor(query_text: &str) -> (CommandExecutor, BlockId) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(link_index, 1000);
    let block_id = executor
        .editor_mode()
        .cursor()
        .expect("default executor should start in edit mode")
        .block_id;
    executor.execute(Command::InsertText {
        text: query_text.to_string(),
    });

    let target_page = PageKey::from_name("Roadmap");
    executor.document.get_or_create_page("Roadmap".to_string());
    executor
        .document
        .add_property_block(&target_page, "status:: open");
    executor
        .document
        .add_property_block(&target_page, "tags:: Tool, Linux");
    executor
        .document
        .add_property_block(&target_page, "url:: https://roadmap.example");

    let backlog_page = PageKey::from_name("Backlog");
    executor.document.get_or_create_page("Backlog".to_string());
    executor
        .document
        .add_property_block(&backlog_page, "status:: draft");
    executor
        .document
        .add_property_block(&backlog_page, "tags:: Notes");

    (executor, block_id)
}

fn build_page_rows_for_executor(
    executor: &CommandExecutor,
    focus_block: BlockId,
) -> Vec<PageVisualRow> {
    let mut wrap_cache = WrapCache::new();
    build_page_rows_for_executor_with_cache(executor, focus_block, &mut wrap_cache)
}

fn build_page_rows_for_executor_with_cache(
    executor: &CommandExecutor,
    focus_block: BlockId,
    wrap_cache: &mut WrapCache,
) -> Vec<PageVisualRow> {
    let config = base_visual_config();
    build_page_rows_for_executor_with_config(executor, focus_block, wrap_cache, &config)
}

fn build_page_rows_for_executor_with_config(
    executor: &CommandExecutor,
    focus_block: BlockId,
    wrap_cache: &mut WrapCache,
    config: &VisualConfig,
) -> Vec<PageVisualRow> {
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = executor.editor_mode();
    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        config,
        &link_index,
    );

    renderer.build_page_visual_rows(None).0
}

fn block_query_body_rows(rows: &[PageVisualRow], query_block_id: BlockId) -> Vec<String> {
    rows.iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content)
                if content.block_id == query_block_id
                    && content.table_row_role == Some(TableRowRole::Body) =>
            {
                Some(content.text.to_string())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn test_detect_opening_fence() {
    let detection = detect_code_block_state("```rust", CodeBlockState::None);
    assert_eq!(detection.role, Some(CodeBlockRole::Header));
    assert_eq!(detection.language.as_deref(), Some("rust"));
    assert_eq!(
        detection.next_state,
        CodeBlockState::Open(Some("rust".to_string()))
    );
}

#[test]
fn test_detect_closing_fence() {
    let start_state = CodeBlockState::Open(Some("rust".to_string()));
    let detection = detect_code_block_state("```", start_state);
    assert_eq!(detection.role, Some(CodeBlockRole::Footer));
    assert_eq!(detection.language.as_deref(), Some("rust"));
    assert_eq!(detection.next_state, CodeBlockState::None);
}

#[test]
fn test_detect_closing_fence_with_indent() {
    let start_state = CodeBlockState::Open(Some("bash".to_string()));
    let detection = detect_code_block_state("   ```", start_state);
    assert_eq!(detection.role, Some(CodeBlockRole::Footer));
    assert_eq!(detection.next_state, CodeBlockState::None);
}

#[test]
fn test_detect_closing_fence_with_trailing_spaces() {
    let start_state = CodeBlockState::Open(Some("bash".to_string()));
    let detection = detect_code_block_state("```   ", start_state);
    assert_eq!(detection.role, Some(CodeBlockRole::Footer));
    assert_eq!(detection.next_state, CodeBlockState::None);
}

#[test]
fn test_extract_language_trims_and_lowercases() {
    let lang = extract_language("```Python  ");
    assert_eq!(lang.as_deref(), Some("python"));
}

#[test]
fn test_table_analysis_detects_valid_segment_with_alignment() {
    let text =
        "| Name | Owner | Link |\n| :--- | ---: | :---: |\n| Core | Team A | [[Roadmap]] |\n";
    let analysis = analyze_table_segments(text);

    assert_eq!(analysis.segments.len(), 1);
    let segment = &analysis.segments[0];
    assert_eq!(segment.header.role, TableRowRole::Header);
    assert_eq!(segment.delimiter.role, TableRowRole::Delimiter);
    assert_eq!(segment.body_rows.len(), 1);
    assert_eq!(
        segment.alignments,
        vec![
            TableAlignment::Left,
            TableAlignment::Right,
            TableAlignment::Center,
        ]
    );
}

#[test]
fn test_table_analysis_requires_body_row() {
    let text = "| Name | Owner |\n| --- | --- |\n";
    let analysis = analyze_table_segments(text);
    assert!(analysis.segments.is_empty());
}

#[test]
fn test_table_analysis_falls_back_on_malformed_delimiter() {
    let text = "| Name | Owner |\n| --x | --- |\n| Core | Team A |\n";
    let analysis = analyze_table_segments(text);
    assert!(analysis.segments.is_empty());
}

#[test]
fn test_table_analysis_treats_escaped_pipe_as_literal_cell_content() {
    let text = "| Name | Note |\n| --- | --- |\n| Core | A \\| B |\n";
    let analysis = analyze_table_segments(text);
    assert_eq!(analysis.segments.len(), 1);
    assert_eq!(analysis.segments[0].body_rows.len(), 1);
    assert_eq!(analysis.segments[0].body_rows[0].cells.len(), 2);
}

#[test]
fn test_table_analysis_detects_multiple_segments_with_plain_text_between() {
    let text = "| A | B |\n| --- | --- |\n| 1 | 2 |\nplain line\n| C |\n| --- |\n| x |\n";
    let analysis = analyze_table_segments(text);
    assert_eq!(analysis.segments.len(), 2);
    assert_eq!(analysis.segments[0].body_rows.len(), 1);
    assert_eq!(analysis.segments[1].body_rows.len(), 1);
}

#[test]
fn test_table_mapping_transforms_rows_and_preserves_cell_offsets() {
    let text = "| Name | Owner |\n| --- | --- |\n| Core | Team A |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 80);

    assert!(table_mapping.display_text.contains("│ Name "));
    assert!(table_mapping.display_text.contains("│ Core "));
    assert!(!table_mapping.display_text.contains("| --- | --- |"));

    let raw_core = text.find("Core").expect("raw text must contain Core");
    let display_core = table_mapping
        .display_text
        .find("Core")
        .expect("display text must contain Core");
    assert_eq!(table_mapping.display_to_raw[display_core], raw_core);
}

#[test]
fn test_table_mapping_leaves_plain_text_unchanged() {
    let text = "plain line\nwithout table";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 80);

    assert_eq!(table_mapping.display_text, mapping.display_text);
    assert_eq!(table_mapping.display_to_raw, mapping.display_to_raw);
    assert_eq!(table_mapping.raw_to_display, mapping.raw_to_display);
}

#[test]
fn test_table_mapping_falls_back_for_malformed_table() {
    let text = "| Name | Owner |\n| --x | --- |\n| Core | Team A |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 80);

    assert_eq!(table_mapping.display_text, mapping.display_text);
    assert_eq!(table_mapping.display_to_raw, mapping.display_to_raw);
    assert_eq!(table_mapping.raw_to_display, mapping.raw_to_display);
}

#[test]
fn test_table_mapping_respects_padding_and_double_border_style() {
    let text = "| A | B |\n| --- | --- |\n| x | y |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    let mut config = base_visual_config();
    config.table.border_style = BorderStyle::Double;
    config.table.cell_padding_left = 2;
    config.table.cell_padding_right = 0;
    config.table.min_column_width = 6;

    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 80);
    assert!(table_mapping.display_text.contains('║'));
    assert!(table_mapping.display_text.contains('═'));
    assert!(table_mapping.display_text.contains('╬'));
    assert!(table_mapping.display_text.contains("║  A"));
}

#[test]
fn test_table_mapping_keeps_page_link_styling_in_cells() {
    let text = "| Name | Link |\n| --- | --- |\n| Core | [[Roadmap]] |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 80);

    assert!(table_mapping.display_text.contains("Roadmap"));
    assert!(!table_mapping.display_text.contains("[[Roadmap]]"));

    let roadmap_start = table_mapping
        .display_text
        .find("Roadmap")
        .expect("Roadmap should be visible in display text");
    let roadmap_end = roadmap_start + "Roadmap".len();

    let has_page_link_span = table_mapping.display_spans.iter().any(|span| {
        span.style == crate::core::format::SpanStyle::PageLink
            && span.start < roadmap_end
            && span.end > roadmap_start
    });
    assert!(
        has_page_link_span,
        "expected a page-link display span over table cell link text"
    );
}

#[test]
fn test_table_mapping_shrinks_columns_to_fit_available_width_budget() {
    let text = "| Identifier | Description | Status |\n| --- | --- | --- |\n| A | B | C |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();

    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 24);
    let delimiter = table_mapping
        .display_text
        .lines()
        .nth(1)
        .expect("table should contain a delimiter row");
    assert_eq!(UnicodeWidthStr::width(delimiter), 24);
    assert!(!table_mapping.display_text.contains("| --- | --- | --- |"));
}

#[test]
fn test_table_mapping_falls_back_to_raw_when_minimum_width_cannot_fit() {
    let text = "| A | B |\n| --- | --- |\n| 1 | 2 |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let config = base_visual_config();

    // Default config minimum fit for 2 columns is 11:
    // content min (2*3) + padding (2*2) + inner separator (1).
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 10);

    assert_eq!(table_mapping.display_text, mapping.display_text);
    assert_eq!(table_mapping.display_to_raw, mapping.display_to_raw);
    assert_eq!(table_mapping.raw_to_display, mapping.raw_to_display);
}

#[test]
fn test_table_mapping_wrap_mode_renders_multiline_rows_with_borders() {
    let text = "| Notes |\n| --- |\n| hello world |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let mut config = base_visual_config();
    config.table.overflow_mode = TableOverflowMode::Wrap;

    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 9);
    let lines: Vec<&str> = table_mapping.display_text.lines().collect();
    assert!(lines.len() > text.lines().count());
    assert!(lines.iter().any(|line| line.contains("hello")));
    assert!(lines.iter().any(|line| line.contains("world")));
    for line in &lines {
        assert!(
            line.starts_with('│') && line.ends_with('│')
                || line.starts_with('├') && line.ends_with('┤')
                || line.starts_with('╭') && line.ends_with('╮'),
            "expected wrapped table line with borders, got: {line}"
        );
        assert_eq!(UnicodeWidthStr::width(*line), 9);
    }
    assert!(!table_mapping.display_text.contains('…'));
}

#[test]
fn test_table_mapping_ellipsis_mode_clips_deterministically_and_mapping_safe() {
    let text = "| Notes |\n| --- |\n| hello world |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let mut config = base_visual_config();
    config.table.overflow_mode = TableOverflowMode::Ellipsis;

    // one column: 5 content width + default overhead => total row width 9
    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 9);
    assert!(table_mapping.display_text.contains("hell…"));

    let body_line = table_mapping
        .display_text
        .lines()
        .nth(2)
        .expect("body row should exist");
    assert_eq!(UnicodeWidthStr::width(body_line), 9);

    let display_h = table_mapping
        .display_text
        .find("h")
        .expect("clipped content should include first grapheme");
    let raw_h = text
        .find("hello")
        .expect("raw table text should contain hello");
    assert_eq!(table_mapping.display_to_raw[display_h], raw_h);
}

#[test]
fn test_table_mapping_wrap_mode_continuation_cell_offset_maps_to_raw() {
    let text = "| Notes |\n| --- |\n| hello world |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let mut config = base_visual_config();
    config.table.overflow_mode = TableOverflowMode::Wrap;

    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 9);
    let display_world = table_mapping
        .display_text
        .find("world")
        .expect("wrapped continuation line should contain world");
    let raw_world = text.find("world").expect("raw text should contain world");
    assert_eq!(table_mapping.display_to_raw[display_world], raw_world);
}

#[test]
fn test_table_mapping_keeps_page_link_styling_when_link_wraps_across_lines() {
    let text = "| Link |\n| --- |\n| [[VeryLongRoadmapItem]] |\n";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    let mut config = base_visual_config();
    config.table.overflow_mode = TableOverflowMode::Wrap;

    let table_mapping = apply_table_layout_to_mapping(text, &mapping, &config.table, 10);
    let raw_link_start = text
        .find("VeryLongRoadmapItem")
        .expect("raw table text should contain wrapped page-link target");
    let raw_link_end = raw_link_start + "VeryLongRoadmapItem".len();

    let styled_link_positions: Vec<usize> = table_mapping
        .display_to_raw
        .iter()
        .enumerate()
        .filter_map(|(idx, raw)| {
            if *raw < raw_link_start || *raw >= raw_link_end {
                return None;
            }
            let styled = table_mapping.display_spans.iter().any(|span| {
                span.style == crate::core::format::SpanStyle::PageLink
                    && span.start <= idx
                    && span.end > idx
            });
            styled.then_some(idx)
        })
        .collect();

    assert!(
        !styled_link_positions.is_empty(),
        "expected page-link styling on wrapped table link content"
    );

    let mut styled_lines = std::collections::BTreeSet::new();
    for idx in styled_link_positions {
        let line_no = table_mapping.display_text[..idx]
            .bytes()
            .filter(|b| *b == b'\n')
            .count();
        styled_lines.insert(line_no);
    }
    assert!(
        styled_lines.len() >= 2,
        "expected page-link styling to appear on wrapped continuation lines"
    );
}

#[test]
fn test_table_row_roles_are_exposed_in_visual_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Table".to_string());
    let page_key = PageKey::from_name("Table");

    let block = doc.create_block_with_text("| A | B |\n| --- | --- |\n| 1 | 2 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (rows, _, _) = renderer.build_page_visual_rows(None);
    let mut saw_header = false;
    let mut saw_divider = false;
    let mut saw_body = false;
    let mut seen_roles = Vec::new();

    for row in rows {
        if let PageVisualRow::Content(content) = row {
            seen_roles.push(content.table_row_role);
            match content.table_row_role {
                Some(TableRowRole::Header) => saw_header = true,
                Some(TableRowRole::Delimiter) => saw_divider = true,
                Some(TableRowRole::Body) => saw_body = true,
                _ => {}
            }
        }
    }

    assert!(
        saw_header,
        "expected table header role in content rows, got {:?}",
        seen_roles
    );
    assert!(
        saw_divider,
        "expected table divider role in content rows, got {:?}",
        seen_roles
    );
    assert!(
        saw_body,
        "expected table body role in content rows, got {:?}",
        seen_roles
    );
}

#[test]
fn test_selected_table_block_renders_virtual_outer_frame_rows_in_page_buffer() {
    let mut doc = Document::new();
    doc.get_or_create_page("SelectedTableFrame".to_string());
    let page_key = PageKey::from_name("SelectedTableFrame");

    let block = doc.create_block_with_text("| A | B |\n| --- | --- |\n| 1 | 2 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
    widget.render(area, &mut buf);

    let visible_lines: Vec<String> = (0..area.height)
        .map(|y| crate::ui::test_utils::get_buffer_line(&buf, y))
        .collect();
    let top_idx = visible_lines
        .iter()
        .position(|line| line.contains('╭') && line.contains('╮'))
        .expect("selected table should render a virtual rounded top frame row");
    let header_idx = visible_lines
        .iter()
        .position(|line| line.contains("│ A") && line.contains(" B "))
        .expect("selected table should render the header row");
    let bottom_idx = visible_lines
        .iter()
        .position(|line| line.contains('╰') && line.contains('╯'))
        .unwrap_or_else(|| {
            panic!(
                "selected table should render a virtual rounded bottom frame row: {visible_lines:?}"
            )
        });

    assert_eq!(
        top_idx + 1,
        header_idx,
        "top frame must be directly above table header: {visible_lines:?}"
    );
    assert!(
        bottom_idx > header_idx,
        "bottom frame must render after table rows: {visible_lines:?}"
    );
    assert!(
        doc.get_block(&block)
            .expect("block still exists")
            .text_content()
            .contains("| --- | --- |"),
        "virtual frame rows must not be persisted into Markdown"
    );
}

#[test]
fn test_selected_table_block_stream_cursor_targets_header_not_virtual_top_frame() {
    let mut doc = Document::new();
    doc.get_or_create_page("2026-06-12".to_string());
    let page_key = PageKey::from_name("2026-06-12");

    let block = doc.create_block_with_text("| A | B |\n| --- | --- |\n| 1 | 2 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let stream_blocks = vec![crate::core::view_mode::StreamBlock::content_block(
        block,
        page_key,
        chrono::NaiveDate::from_ymd_opt(2026, 6, 12).unwrap(),
    )];

    let (stream_rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);

    let content_rows: Vec<(usize, VisualRow)> = stream_rows
        .into_iter()
        .enumerate()
        .filter_map(|(idx, row)| match row {
            StreamVisualRow::Content(content) if content.block_id == block => Some((idx, content)),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = content_rows
        .iter()
        .map(|(idx, row)| {
            format!(
                "{idx}: line={} selected={} role={:?} text={}",
                row.line_index, row.selected, row.table_row_role, row.text
            )
        })
        .collect();

    let top_idx = content_rows
        .iter()
        .position(|(_, row)| row.line_index == usize::MAX && row.text.contains('╭'))
        .unwrap_or_else(|| panic!("expected virtual top frame row, got {debug_rows:?}"));
    let header_idx = content_rows
        .iter()
        .position(|(_, row)| row.table_row_role == Some(TableRowRole::Header))
        .unwrap_or_else(|| panic!("expected table header row, got {debug_rows:?}"));
    let delimiter_idx = content_rows
        .iter()
        .position(|(_, row)| row.table_row_role == Some(TableRowRole::Delimiter))
        .unwrap_or_else(|| panic!("expected table delimiter row, got {debug_rows:?}"));
    let body_idx = content_rows
        .iter()
        .position(|(_, row)| row.table_row_role == Some(TableRowRole::Body))
        .unwrap_or_else(|| panic!("expected table body row, got {debug_rows:?}"));
    let bottom_idx = content_rows
        .iter()
        .position(|(_, row)| row.line_index == usize::MAX && row.text.contains('╰'))
        .unwrap_or_else(|| panic!("expected virtual bottom frame row, got {debug_rows:?}"));

    assert_eq!(
        [top_idx + 1, header_idx + 1, delimiter_idx + 1, body_idx + 1],
        [header_idx, delimiter_idx, body_idx, bottom_idx],
        "expected top/header/delimiter/body/bottom ordering, got {debug_rows:?}"
    );

    let top_row = &content_rows[top_idx].1;
    let bottom_row = &content_rows[bottom_idx].1;
    assert!(
        !top_row.selected,
        "virtual top frame row must not be selected"
    );
    assert_eq!(top_row.line_index, usize::MAX);
    assert!(
        !bottom_row.selected,
        "virtual bottom frame row must not be selected"
    );
    assert_eq!(bottom_row.line_index, usize::MAX);

    assert_eq!(
        cursor_pos,
        Some((content_rows[header_idx].0, 0)),
        "Select-mode stream cursor must target the actual header content row, not the virtual top frame row: {debug_rows:?}"
    );
    assert_ne!(
        cursor_pos,
        Some((content_rows[top_idx].0, 0)),
        "Select-mode stream cursor must not target the virtual top frame row"
    );
}

#[test]
fn test_selected_code_fence_block_stream_cursor_targets_first_text_row() {
    let mut doc = Document::new();
    doc.get_or_create_page("2026-06-12".to_string());
    let page_key = PageKey::from_name("2026-06-12");

    let block = doc.create_block_with_text("```\nquokka code line\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let stream_blocks = vec![crate::core::view_mode::StreamBlock::content_block(
        block,
        page_key,
        chrono::NaiveDate::from_ymd_opt(2026, 6, 12).unwrap(),
    )];

    let (stream_rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);

    let (row, _) = cursor_pos.expect("selected fenced block must have a cursor row");
    match &stream_rows[row] {
        StreamVisualRow::Content(content) => {
            assert_eq!(content.block_id, block);
            assert!(content.text.contains("quokka code line"), "{content:?}");
        }
        other => panic!("cursor must sit on a content row, got {other:?}"),
    }
}

#[test]
fn test_table_row_selection_highlights_only_active_body_row() {
    let mut doc = Document::new();
    doc.get_or_create_page("Table".to_string());
    let page_key = PageKey::from_name("Table");

    let block = doc.create_block_with_text("| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 1,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        }),
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (rows, _, _) = renderer.build_page_visual_rows(None);
    let content_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) => Some(content),
            _ => None,
        })
        .collect();

    let first_body = content_rows
        .iter()
        .find(|row| row.text.contains("1") && row.table_row_role == Some(TableRowRole::Body))
        .expect("first body row");
    let second_body = content_rows
        .iter()
        .find(|row| row.text.contains("3") && row.table_row_role == Some(TableRowRole::Body))
        .expect("second body row");

    assert!(
        !first_body.selected,
        "non-active table body row should not stay block-selected"
    );
    assert!(
        second_body.selected,
        "active table body row should be selected"
    );
}

#[test]
fn test_table_row_selection_highlights_selected_body_row_range() {
    let mut doc = Document::new();
    doc.get_or_create_page("Table".to_string());
    let page_key = PageKey::from_name("Table");

    let block = doc.create_block_with_text("| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 0,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        }),
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (rows, _, _) = renderer.build_page_visual_rows(None);
    let content_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) => Some(content),
            _ => None,
        })
        .collect();

    let first_body = content_rows
        .iter()
        .find(|row| row.text.contains("1") && row.table_row_role == Some(TableRowRole::Body))
        .expect("first body row");
    let second_body = content_rows
        .iter()
        .find(|row| row.text.contains("3") && row.table_row_role == Some(TableRowRole::Body))
        .expect("second body row");

    assert!(first_body.selected, "first body row should be selected");
    assert!(second_body.selected, "second body row should be selected");
}

#[test]
fn test_query_block_shows_raw_text_when_focused_for_editing() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.link \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    set_cursor(&mut executor, block_id, 0);

    let rows = build_page_rows_for_executor(&executor, block_id);
    let content_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) => Some(content),
            _ => None,
        })
        .collect();

    assert!(content_rows.iter().any(|row| row.text.contains("{{query")));
    assert!(
        content_rows.iter().all(|row| row.table_row_role.is_none()),
        "focused query block should stay raw instead of table-rendered"
    );
}

#[test]
fn test_focused_markdown_query_prefix_false_positives_keep_styling() {
    let cases = [
        (
            "single-line query-like text",
            "{{query FROM blocks WHERE block.text CONTAINS \"[[Roadmap]] #Link https://example.test\" }}",
        ),
        (
            "queryx prefix text",
            "{{queryx [[Roadmap]] #Link https://example.test",
        ),
        (
            "indented query-like text",
            "  {{query\n[[Roadmap]] #Link https://example.test\n}}",
        ),
    ];

    for (label, text) in cases {
        let (mut executor, block_id) = setup_query_block_executor(text);
        set_cursor(&mut executor, block_id, text.find("Roadmap").unwrap_or(0));

        let rows = build_page_rows_for_executor(&executor, block_id);
        let block_rows: Vec<_> = rows
            .into_iter()
            .filter_map(|row| match row {
                PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
                _ => None,
            })
            .collect();
        let debug_rows: Vec<_> = block_rows
            .iter()
            .map(|row| format!("spans={:?} :: {}", row.spans, row.text))
            .collect();

        assert!(
            block_rows.iter().all(|row| row.table_row_role.is_none()),
            "{label}: focused ordinary Markdown should not render query result rows, got {:?}",
            debug_rows
        );
        assert!(
            block_rows.iter().any(|row| !row.spans.is_empty()),
            "{label}: focused ordinary Markdown that merely starts with a query-like prefix should keep Markdown link/tag styling, got {:?}",
            debug_rows
        );
    }
}

#[test]
fn test_block_query_raw_edit_text_does_not_receive_result_link_styling() {
    let query = "{{query\nFROM blocks\nWHERE block.text CONTAINS \"[[Roadmap]] #Link\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    set_cursor(
        &mut executor,
        block_id,
        query.find("block.link").expect("query contains block.link"),
    );

    let rows = build_page_rows_for_executor(&executor, block_id);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = query_rows
        .iter()
        .map(|row| {
            format!(
                "{:?} :: spans={:?} :: {}",
                row.table_row_role, row.spans, row.text
            )
        })
        .collect();

    assert!(
        query_rows.iter().any(|row| row.text.contains("block.link")),
        "focused query block should expose raw block.link text, got {:?}",
        debug_rows
    );
    assert!(
        query_rows.iter().all(|row| row.table_row_role.is_none()),
        "focused query block should not render query result rows, got {:?}",
        debug_rows
    );
    assert!(
        query_rows.iter().all(|row| row.spans.is_empty()),
        "focused raw query text should not receive link/tag/result styling, got {:?}",
        debug_rows
    );
}

#[test]
fn test_focused_block_query_raw_edit_text_clears_stale_underlined_final_cells() {
    let query = "{{query\nFROM blocks\nWHERE block.text CONTAINS \"[[Roadmap]] #Tag https://example.test\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    set_cursor(
        &mut executor,
        block_id,
        query.find("block.link").expect("query contains block.link"),
    );

    let mut wrap_cache = WrapCache::new();
    let page_rows = build_page_rows_for_executor_with_cache(&executor, block_id, &mut wrap_cache);
    let area = Rect::new(0, 0, 100, 10);
    let mut buf = Buffer::empty(area);

    // Simulate the runtime final-cell path reusing cells that previously carried
    // link styling from a non-focused query/result render. Intermediate
    // PageVisualRow.spans can be empty and still leave visible underline behind
    // unless the final writer actively clears stale modifiers.
    for y in 0..area.height {
        for x in 0..area.width {
            buf.cell_mut((x, y))
                .expect("cell in test buffer")
                .set_symbol(" ")
                .set_style(
                    ratatui::style::Style::default()
                        .fg(Color::Blue)
                        .add_modifier(Modifier::UNDERLINED),
                );
        }
    }

    let config = base_visual_config();
    let widget = PageViewportWidget::new(page_rows, Some((0, 0)), true, &config, 0);
    widget.render(area, &mut buf);

    let raw_needles = ["block.link", "[[Roadmap]]", "#Tag", "https://example.test"];
    for needle in raw_needles {
        let mut found = false;
        for y in 0..area.height {
            let line = crate::ui::test_utils::get_buffer_line(&buf, y);
            if let Some(start) = line.find(needle) {
                found = true;
                for x in start..start + needle.len() {
                    let cell = buf
                        .cell((x as u16, y))
                        .unwrap_or_else(|| panic!("expected cell for {needle} at x={x} y={y}"));
                    assert!(
                        !cell.modifier.contains(Modifier::UNDERLINED),
                        "focused raw query text segment {needle:?} retained underline at x={x} y={y}: line={line:?}"
                    );
                }
            }
        }
        assert!(
            found,
            "expected focused raw query text to contain {needle:?}"
        );
    }
}

#[test]
fn test_query_block_renders_table_when_non_focused() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let rows = build_page_rows_for_executor(&executor, sibling);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = query_rows
        .iter()
        .map(|row| format!("{:?} :: {}", row.table_row_role, row.text))
        .collect();

    assert!(
        query_rows
            .iter()
            .any(|row| row.table_row_role == Some(TableRowRole::Header)),
        "expected query header rows, got {:?}",
        debug_rows
    );
    assert!(
        query_rows
            .iter()
            .any(|row| row.table_row_role == Some(TableRowRole::Body)),
        "expected query body rows, got {:?}",
        debug_rows
    );
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
    assert!(query_rows.iter().any(|row| row.text.contains("Roadmap")));
    assert!(
        query_rows
            .iter()
            .all(|row| !row.text.contains("[[Roadmap]]"))
    );
}

#[test]
fn test_query_block_renders_view_list_when_non_focused() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW LIST\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let rows = build_page_rows_for_executor(&executor, sibling);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = query_rows
        .iter()
        .map(|row| format!("{:?} :: {}", row.table_row_role, row.text))
        .collect();

    assert!(
        query_rows.iter().any(|row| {
            row.text.contains("Page: Roadmap")
                && row.text.contains("Website:")
                && row.text.contains("https://roadmap.example")
        }),
        "expected compact list row, got {:?}",
        debug_rows
    );
    assert!(query_rows.iter().all(|row| row.table_row_role.is_none()));
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
    assert!(
        query_rows
            .iter()
            .filter(|row| row.text.contains("Page: Roadmap"))
            .all(|row| !row.text.trim_start().starts_with("- "))
    );
    assert!(
        query_rows
            .iter()
            .all(|row| !row.text.contains("[[Roadmap]]"))
    );
}

#[test]
fn test_block_query_renders_view_list_when_non_focused() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.page \"Page\", block.tags \"Tags\"\nVIEW LIST\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor
        .document
        .create_block_with_text("Read later #Link #Tool");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let rows = build_page_rows_for_executor(&executor, sibling);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = query_rows
        .iter()
        .map(|row| format!("{:?} :: {}", row.table_row_role, row.text))
        .collect();

    assert!(
        query_rows.iter().any(|row| {
            row.text.contains("Block: Read later #Link #Tool")
                && row.text.contains("Page: Roadmap")
                && row.text.contains("Tags: Link, Tool")
        }),
        "expected compact block query result row, got {:?}",
        debug_rows
    );
    assert!(query_rows.iter().all(|row| row.table_row_role.is_none()));
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
}

#[test]
fn test_block_query_renders_view_table_when_non_focused() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.text \"Text\", block.page \"Page\", block.tags \"Tags\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor
        .document
        .create_block_with_text("Read later #Tool #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let rows = build_page_rows_for_executor(&executor, sibling);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    let debug_rows: Vec<_> = query_rows
        .iter()
        .map(|row| format!("{:?} :: {}", row.table_row_role, row.text))
        .collect();

    assert!(
        query_rows.iter().any(|row| {
            row.table_row_role == Some(TableRowRole::Header) && row.text.contains("Block")
        }),
        "expected block query table header, got {:?}",
        debug_rows
    );
    assert!(
        query_rows.iter().any(|row| {
            row.table_row_role == Some(TableRowRole::Body)
                && row.text.contains("Read later #Tool #Link")
                && row.text.contains("Roadmap")
                && row.text.contains("Link, Tool")
        }),
        "expected block query table body, got {:?}",
        debug_rows
    );
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
}

#[test]
fn test_query_block_view_list_result_row_selection_highlights_compact_row() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW LIST\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection::query_result_row(
            0,
            PageKey::from_name("Roadmap"),
        )),
    });

    let rows = build_page_rows_for_executor(&executor, block_id);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();

    let selected_list_rows: Vec<_> = query_rows
        .iter()
        .filter(|row| row.selected && row.text.contains("Page: Roadmap"))
        .collect();
    assert_eq!(selected_list_rows.len(), 1);
    assert!(query_rows.iter().all(|row| row.table_row_role.is_none()));
}

#[test]
fn test_block_query_result_row_selection_highlights_matching_source_block_on_same_page() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let first_source = executor
        .document
        .create_block_with_text("First same-page result #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, first_source);
    let second_source = executor
        .document
        .create_block_with_text("Second same-page result #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, second_source);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection::query_result_row_for_source(
            1,
            source_page,
            Some(second_source),
        )),
    });

    let rows = build_page_rows_for_executor(&executor, block_id);
    let selected_body_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content)
                if content.block_id == block_id
                    && content.selected
                    && content.table_row_role == Some(TableRowRole::Body) =>
            {
                Some(content.text)
            }
            _ => None,
        })
        .collect();

    assert_eq!(selected_body_rows.len(), 1, "{selected_body_rows:?}");
    assert!(selected_body_rows[0].contains("Second same-page result #Link"));
    assert!(!selected_body_rows[0].contains("First same-page result #Link"));
}

#[test]
fn configured_scheme_query_render_selection_and_source_open_share_effective_results() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"weekly\"\nSELECT block.link \"Block\", block.tags \"Tags\"\nVIEW TABLE\n}}";
    let (mut executor, query_block) = setup_query_block_executor(query);
    let schemes = LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table;
    executor.set_link_schemes(schemes.clone());
    let page = PageKey::from_name("Roadmap");
    let linked_label = executor
        .document
        .create_block_with_text("[Meeting #weekly](onenote:x)");
    executor
        .document
        .add_root_block_to_page(&page, linked_label);
    let actual = executor
        .document
        .create_block_with_text("#Weekly and [Meeting #weekly](onenote:x)");
    executor.document.add_root_block_to_page(&page, actual);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(query_block),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection::query_result_row_for_source(
            0,
            page.clone(),
            Some(actual),
        )),
    });

    let mut visual = base_visual_config();
    visual.link_schemes = schemes;
    let rows = build_page_rows_for_executor_with_config(
        &executor,
        query_block,
        &mut WrapCache::new(),
        &visual,
    );
    let rendered: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content)
                if content.block_id == query_block
                    && content.table_row_role == Some(TableRowRole::Body) =>
            {
                Some((content.selected, &content.text))
            }
            _ => None,
        })
        .collect();
    assert_eq!(rendered.len(), 1, "{rendered:?}");
    assert!(rendered[0].0);
    assert!(rendered[0].1.contains("#Weekly"));

    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert_eq!(
        executor.view_mode,
        crate::core::view_mode::ViewMode::single_page(page)
    );
    assert_eq!(executor.editor_mode().selected_block(), Some(actual));
}

#[test]
fn test_block_query_result_cache_reuses_unchanged_render_snapshot() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor
        .document
        .create_block_with_text("Cached result #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let mut wrap_cache = WrapCache::new();
    crate::core::query_block::reset_block_query_execution_count_for_tests();

    let first_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    assert!(first_rows.iter().any(|row| matches!(
        row,
        PageVisualRow::Content(content)
            if content.block_id == block_id && content.text.contains("Cached result #Link")
    )));
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        1
    );

    let second_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    assert!(second_rows.iter().any(|row| matches!(
        row,
        PageVisualRow::Content(content)
            if content.block_id == block_id && content.text.contains("Cached result #Link")
    )));
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        1,
        "unchanged re-render should reuse the cached block query result"
    );
}

#[test]
fn test_selected_block_query_row_highlighting_reuses_current_result_snapshot() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\", block.page \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor
        .document
        .create_block_with_text("Selected cached result #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection::query_result_row_for_source(
            0,
            source_page,
            Some(source_block),
        )),
    });

    crate::core::query_block::reset_block_query_execution_count_for_tests();
    let rows = build_page_rows_for_executor(&executor, block_id);
    let selected_body_rows: Vec<_> = rows
        .iter()
        .filter(|row| {
            matches!(
                row,
                PageVisualRow::Content(content)
                    if content.block_id == block_id
                        && content.selected
                        && content.table_row_role == Some(TableRowRole::Body)
                        && content.text.contains("Selected cached result #Link")
            )
        })
        .collect();

    assert_eq!(selected_body_rows.len(), 1);
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        1,
        "selection highlighting and display formatting should share one block query execution"
    );
}

#[test]
fn test_block_query_result_cache_invalidates_after_source_tag_edit() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.text \"Text\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor.document.create_block_with_text("Needs tag");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let mut wrap_cache = WrapCache::new();
    crate::core::query_block::reset_block_query_execution_count_for_tests();
    let first_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    assert!(first_rows.iter().all(|row| !matches!(
        row,
        PageVisualRow::Content(content)
            if content.block_id == block_id && content.text.contains("Needs tag #Link")
    )));
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        1
    );

    executor
        .document
        .get_block_mut(&source_block)
        .expect("source block should exist")
        .insert_text("Needs tag".len(), " #Link");
    executor.document.mark_page_dirty(&source_page);

    let second_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    assert!(second_rows.iter().any(|row| matches!(
        row,
        PageVisualRow::Content(content)
            if content.block_id == block_id && content.text.contains("Needs tag #Link")
    )));
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        2,
        "source tag edit should invalidate and refresh the cached block query result"
    );
}

#[test]
fn test_block_query_result_cache_invalidates_after_root_block_reorder() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.text \"Text\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let first_source = executor
        .document
        .create_block_with_text("First source #Link");
    let second_source = executor
        .document
        .create_block_with_text("Second source #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, first_source);
    executor
        .document
        .add_root_block_to_page(&source_page, second_source);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let mut wrap_cache = WrapCache::new();
    crate::core::query_block::reset_block_query_execution_count_for_tests();
    let first_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let first_body_rows = block_query_body_rows(&first_rows, block_id);
    let first_position = first_body_rows
        .iter()
        .position(|row| row.contains("First source #Link"))
        .expect("first source result should be rendered before reorder");
    let second_position = first_body_rows
        .iter()
        .position(|row| row.contains("Second source #Link"))
        .expect("second source result should be rendered before reorder");
    assert!(first_position < second_position, "{first_body_rows:?}");
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        1
    );

    set_selected_block(&mut executor, Some(second_source));
    executor.execute(Command::MoveSelectionUp);
    set_cursor(&mut executor, sibling, 0);

    let second_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let second_body_rows = block_query_body_rows(&second_rows, block_id);
    let first_position = second_body_rows
        .iter()
        .position(|row| row.contains("First source #Link"))
        .expect("first source result should still be rendered after reorder");
    let second_position = second_body_rows
        .iter()
        .position(|row| row.contains("Second source #Link"))
        .expect("second source result should still be rendered after reorder");
    assert!(second_position < first_position, "{second_body_rows:?}");
    assert_eq!(
        crate::core::query_block::block_query_execution_count_for_tests(),
        2,
        "root-block reorder should invalidate and refresh the cached block query result"
    );
}

#[test]
fn test_query_block_cache_refreshes_after_external_page_change_with_reused_wrap_cache() {
    let query = "{{query\nFROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let mut wrap_cache = WrapCache::new();
    let first_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let first_query_rows: Vec<_> = first_rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    assert!(
        first_query_rows
            .iter()
            .any(|row| row.text.contains("Roadmap"))
    );

    let roadmap_key = PageKey::from_name("Roadmap");
    let status_block_id = executor
        .document
        .get_property_blocks(&roadmap_key)
        .into_iter()
        .find(|(_, key, _)| key == "status")
        .map(|(id, _, _)| id)
        .expect("Roadmap status property block should exist");
    let status_block = executor
        .document
        .get_block_mut(&status_block_id)
        .expect("status block should exist");
    let old_len = status_block.text_len_bytes();
    status_block.delete_text(0, old_len);
    status_block.insert_text(0, "status:: closed");
    executor.document.mark_page_dirty(&roadmap_key);

    let second_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let second_query_rows: Vec<_> = second_rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    assert!(
        second_query_rows
            .iter()
            .all(|row| !row.text.contains("Roadmap")),
        "query block should not reuse stale cached rows after external data change"
    );
}

#[test]
fn test_selected_query_block_keeps_whole_block_highlight_without_table_row_targeting() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    set_selected_block(&mut executor, Some(block_id));

    let rows = build_page_rows_for_executor(&executor, block_id);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();

    assert!(
        query_rows
            .iter()
            .any(|row| row.table_row_role == Some(TableRowRole::Header)),
        "expected query block to render through the table pipeline"
    );
    assert!(
        query_rows.iter().all(|row| row.selected),
        "query result tables should remain whole-block selected outside Markdown row targeting"
    );
}

#[test]
fn test_query_block_renders_localized_empty_state_when_non_focused() {
    let query = "{{query\nFROM pages\nWHERE page.properties.status IS \"closed\"\nSELECT page.link \"Page\"\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let rows = build_page_rows_for_executor(&executor, sibling);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();

    let empty_text = rust_i18n::t!("query_blocks.empty").to_string();
    assert!(
        query_rows
            .iter()
            .any(|row| row.text.contains(empty_text.as_str()))
    );
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
}

#[test]
fn test_query_block_renders_localized_analysis_error_when_non_focused() {
    let query = "{{query\nFROM pages\nWHERE page.properties.tags IS \"Linux\"\nSELECT page.link\nVIEW TABLE\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    set_selected_block(&mut executor, Some(block_id));

    let rows = build_page_rows_for_executor(&executor, block_id);
    let query_rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();

    assert!(
        query_rows
            .iter()
            .any(|row| row.text.contains("Abfrage") || row.text.contains("Query error"))
    );
    assert!(query_rows.iter().all(|row| row.table_row_role.is_none()));
    assert!(query_rows.iter().all(|row| !row.text.contains("{{query")));
}

#[test]
fn test_block_query_analysis_error_replaces_rendered_rows_without_stale_results() {
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"Block\"\nVIEW LIST\n}}";
    let (mut executor, block_id) = setup_query_block_executor(query);
    let source_page = PageKey::from_name("Roadmap");
    let source_block = executor.document.create_block_with_text("Read later #Link");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    let page_key = PageKey::from_name("default");
    executor.document.add_root_block_to_page(&page_key, sibling);
    set_cursor(&mut executor, sibling, 0);

    let mut wrap_cache = WrapCache::new();
    let first_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let first_query_rows: Vec<_> = first_rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();
    assert!(
        first_query_rows
            .iter()
            .any(|row| row.text.contains("Read later #Link")),
        "valid block query should render source row before introducing an error"
    );

    let invalid_query = query.replace("block.tags HAS", "block.tags CONTAINS");
    let query_block = executor
        .document
        .get_block_mut(&block_id)
        .expect("query block should exist");
    let old_len = query_block.text_len_bytes();
    query_block.delete_text(0, old_len);
    query_block.insert_text(0, &invalid_query);

    let second_rows = build_page_rows_for_executor_with_cache(&executor, sibling, &mut wrap_cache);
    let second_query_rows: Vec<_> = second_rows
        .into_iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block_id => Some(content),
            _ => None,
        })
        .collect();

    assert!(
        second_query_rows
            .iter()
            .any(|row| row.text.contains("Abfrage") || row.text.contains("Query error")),
        "invalid block query should render localized recoverable error"
    );
    assert!(
        second_query_rows
            .iter()
            .all(|row| { !row.text.contains("Read later #Link") && row.table_row_role.is_none() })
    );
}

#[test]
fn test_table_mouse_mapping_resolves_body_cell_offset_to_raw() {
    let mut doc = Document::new();
    doc.get_or_create_page("TableMouseMap".to_string());
    let page_key = PageKey::from_name("TableMouseMap");

    let intro_block = doc.create_block_with_text("intro");
    doc.add_root_block_to_page(&page_key, intro_block);

    let table_text = "| Name | Owner |\n| --- | --- |\n| Core | Team A |\n";
    let table_block = doc.create_block_with_text(table_text);
    doc.add_root_block_to_page(&page_key, table_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(intro_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(intro_block, 0),
        char_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, _, _) = renderer.build_page_visual_rows(None);
    let target_row = page_rows
        .iter()
        .find(|row| {
            matches!(
                row,
                PageVisualRow::Content(content)
                    if content.block_id == table_block && content.text.contains("Core")
            )
        })
        .expect("expected rendered table body row containing Core");

    let content_row = match target_row {
        PageVisualRow::Content(content) => content,
        _ => unreachable!(),
    };
    let core_byte = content_row
        .text
        .find("Core")
        .expect("table row should contain Core");
    let core_col = UnicodeWidthStr::width(&content_row.text[..core_byte]);
    let visual_col = (UnicodeWidthStr::width(config.standard_bullet.as_str()) + core_col) as u16;

    let (block_id, line_index, char_offset) =
        page_visual_row_to_document_position(target_row, visual_col, &config)
            .expect("click position should map to document position");
    assert_eq!(block_id, table_block);

    let revision = doc.get_block(&table_block).expect("table block").revision;
    let wrapped = wrap_cache
        .get(table_block, 40, revision, RenderMode::NonFocusedDisplay)
        .expect("non-focused wrapped table block should be cached");
    let raw_offset = wrapped
        .visual_pos_to_byte_offset(line_index, char_offset)
        .expect("table click should map to raw byte offset");
    let expected_raw = table_text
        .find("Core")
        .expect("raw table text contains Core");
    assert_eq!(raw_offset, expected_raw);
}

#[test]
fn test_table_mouse_mapping_stays_deterministic_on_wrapped_table_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("TableWrappedMouseMap".to_string());
    let page_key = PageKey::from_name("TableWrappedMouseMap");

    let intro_block = doc.create_block_with_text("intro");
    doc.add_root_block_to_page(&page_key, intro_block);

    let table_text =
        "| Name | Description |\n| --- | --- |\n| Core | very long wrapped cell text |\n";
    let table_block = doc.create_block_with_text(table_text);
    doc.add_root_block_to_page(&page_key, table_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(intro_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(intro_block, 0),
        char_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        20,
        &config,
        &link_index,
    );

    let (page_rows, _, _) = renderer.build_page_visual_rows(None);
    let target_row = page_rows
        .iter()
        .find(|row| {
            matches!(
                row,
                PageVisualRow::Content(content)
                    if content.block_id == table_block
                        && content.line_index > 2
                        && content.text.contains("wrapped")
            )
        })
        .expect("expected wrapped table continuation row containing wrapped");

    let content_row = match target_row {
        PageVisualRow::Content(content) => content,
        _ => unreachable!(),
    };
    let wrapped_byte = content_row
        .text
        .find("wrapped")
        .expect("wrapped row should contain wrapped");
    let wrapped_col = UnicodeWidthStr::width(&content_row.text[..wrapped_byte]);
    let visual_col = (UnicodeWidthStr::width(config.standard_bullet.as_str()) + wrapped_col) as u16;

    let (block_id, line_index, char_offset) =
        page_visual_row_to_document_position(target_row, visual_col, &config)
            .expect("click position should map to wrapped table row");
    assert_eq!(block_id, table_block);

    let revision = doc.get_block(&table_block).expect("table block").revision;
    let wrapped = wrap_cache
        .get(table_block, 20, revision, RenderMode::NonFocusedDisplay)
        .expect("non-focused wrapped table block should be cached");
    let raw_offset = wrapped
        .visual_pos_to_byte_offset(line_index, char_offset)
        .expect("wrapped table click should map to raw byte offset");
    let expected_raw = table_text
        .find("wrapped")
        .expect("raw table text contains wrapped");
    assert_eq!(raw_offset, expected_raw);
}

#[test]
fn test_table_visual_styles_apply_header_zebra_and_border_color() {
    let mut doc = Document::new();
    doc.get_or_create_page("StyledTable".to_string());
    let page_key = PageKey::from_name("StyledTable");
    let block =
        doc.create_block_with_text("| Head | Value |\n| --- | --- |\n| one | 1 |\n| two | 2 |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.table.border_style = BorderStyle::Single;
    config.table.border_color = Some(Color::Red);
    config.table.header_foreground = Some(Color::Yellow);
    config.table.header_background = Some(Color::Blue);
    config.table.header_bold = true;
    config.table.zebra_striping = true;
    config.table.zebra_background = Some(Color::Rgb(10, 20, 30));
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let mut saw_header_role = false;
    for row in &page_rows {
        if let PageVisualRow::Content(content) = row
            && content.text.contains("Head")
            && content.table_row_role == Some(TableRowRole::Header)
        {
            saw_header_role = true;
        }
    }
    assert!(saw_header_role, "expected header role on Head row");
    let area = Rect::new(0, 0, 40, 8);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
    widget.render(area, &mut buf);

    let mut saw_header_style = false;
    let mut saw_zebra_row = false;
    let mut saw_border_color = false;
    let mut zebra_row_y: Option<u16> = None;
    let mut header_row_y: Option<u16> = None;
    let mut header_observed = Vec::new();
    let mut header_inner_separator_observed = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            let sym = cell.symbol();
            if sym == "H" {
                header_row_y = Some(y);
                header_observed.push((cell.fg, cell.bg, cell.modifier));
                if cell.fg == Color::Yellow && cell.bg == Color::Blue {
                    saw_header_style = true;
                    assert!(
                        cell.modifier.contains(Modifier::BOLD),
                        "header text should be bold"
                    );
                }
            }
            if sym == "t" && cell.bg == Color::Rgb(10, 20, 30) {
                saw_zebra_row = true;
                zebra_row_y = Some(y);
            }
            if sym == "│" && cell.fg == Color::Red && cell.bg == Color::Blue {
                header_inner_separator_observed = true;
            }
            if sym == "│" && cell.fg == Color::Red {
                saw_border_color = true;
            }
        }
    }

    assert!(
        saw_header_style,
        "expected styled table header cell, got {:?}",
        header_observed
    );
    assert!(saw_zebra_row, "expected zebra background on body row");
    assert!(saw_border_color, "expected colored table borders");
    assert!(
        header_inner_separator_observed,
        "expected inner header separator to keep border foreground and header background"
    );

    let header_y = header_row_y.expect("expected header row in rendered buffer");
    let header_border_positions: Vec<u16> = (0..area.width)
        .filter(|x| buf[(*x, header_y)].symbol() == "│")
        .collect();
    assert!(
        header_border_positions.len() >= 3,
        "expected left, inner, and right border glyphs on header row"
    );
    let left_border = &buf[(header_border_positions[0], header_y)];
    let right_border = &buf[(
        *header_border_positions
            .last()
            .expect("right border position"),
        header_y,
    )];
    assert_eq!(left_border.fg, Color::Red);
    assert_eq!(right_border.fg, Color::Red);
    assert_ne!(
        left_border.bg,
        Color::Blue,
        "outer left header border must not receive header background"
    );
    assert_ne!(
        right_border.bg,
        Color::Blue,
        "outer right header border must not receive header background"
    );
    assert!(
        !left_border.modifier.contains(Modifier::BOLD),
        "outer left header border must not inherit header bold styling"
    );
    assert!(
        !right_border.modifier.contains(Modifier::BOLD),
        "outer right header border must not inherit header bold styling"
    );

    let zebra_y = zebra_row_y.expect("expected zebra row in rendered buffer");
    let mut first_border_x = None;
    for x in 0..area.width {
        if buf[(x, zebra_y)].symbol() == "│" {
            first_border_x = Some(x);
            break;
        }
    }
    let first_border_x = first_border_x.expect("expected left table border on zebra row");
    for x in 0..first_border_x {
        assert_ne!(
            buf[(x, zebra_y)].bg,
            Color::Rgb(10, 20, 30),
            "zebra background must not bleed left of table border"
        );
    }
}

#[test]
fn test_single_column_table_header_separator_stays_flush_and_background_clipped() {
    let mut doc = Document::new();
    doc.get_or_create_page("SingleColumnStyledTable".to_string());
    let page_key = PageKey::from_name("SingleColumnStyledTable");
    let block = doc.create_block_with_text("| Head |\n| --- |\n| one |");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.table.border_style = BorderStyle::Single;
    config.table.border_color = Some(Color::Red);
    config.table.header_background = Some(Color::Blue);
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        24,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 24, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
    widget.render(area, &mut buf);

    let delimiter_y = (0..area.height)
        .find(|y| (0..area.width).any(|x| buf[(x, *y)].symbol() == "├"))
        .expect("expected delimiter row");
    let delimiter_chars: Vec<(u16, String)> = (0..area.width)
        .filter_map(|x| {
            let sym = buf[(x, delimiter_y)].symbol().to_string();
            (!sym.trim().is_empty()).then_some((x, sym))
        })
        .collect();
    assert_eq!(
        delimiter_chars.first().map(|(_, sym)| sym.as_str()),
        Some("├")
    );
    assert_eq!(
        delimiter_chars.last().map(|(_, sym)| sym.as_str()),
        Some("┤")
    );
    assert!(
        delimiter_chars
            .iter()
            .skip(1)
            .take(delimiter_chars.len().saturating_sub(2))
            .all(|(_, sym)| sym == "─"),
        "single-column delimiter should contain only horizontal line glyphs between edge joins"
    );

    let header_y = (0..area.height)
        .find(|y| (0..area.width).any(|x| buf[(x, *y)].symbol() == "H"))
        .expect("expected header row");
    let header_cells: Vec<u16> = (0..area.width)
        .filter(|x| buf[(*x, header_y)].bg == Color::Blue)
        .collect();
    assert!(
        !header_cells.is_empty(),
        "expected header background in single-column table"
    );
    let first_blue = *header_cells.first().expect("first blue header cell");
    let last_blue = *header_cells.last().expect("last blue header cell");
    assert_ne!(
        buf[(first_blue.saturating_sub(1), header_y)].bg,
        Color::Blue,
        "left outer header border must stay outside the header background"
    );
    assert_ne!(
        buf[((last_blue + 1).min(area.width - 1), header_y)].bg,
        Color::Blue,
        "right outer header border must stay outside the header background"
    );
}

#[test]
fn test_table_http_link_icon_keeps_right_border_aligned() {
    let mut doc = Document::new();
    doc.get_or_create_page("HttpTable".to_string());
    let page_key = PageKey::from_name("HttpTable");

    let intro_block = doc.create_block_with_text("intro");
    doc.add_root_block_to_page(&page_key, intro_block);

    let table_block = doc.create_block_with_text(
        "| Name | Link |\n| --- | --- |\n| A | [Example](https://example.com) |\n",
    );
    doc.add_root_block_to_page(&page_key, table_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(intro_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 12);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows.clone(), cursor_pos, false, &config, 0);
    widget.render(area, &mut buf);

    let (target_row_idx, target_text) = page_rows
        .iter()
        .enumerate()
        .find_map(|(idx, row)| {
            let PageVisualRow::Content(content) = row else {
                return None;
            };
            (content.block_id == table_block
                && content.table_row_role == Some(TableRowRole::Body)
                && content.text.contains("Example"))
            .then_some((idx, content.text.clone()))
        })
        .expect("expected rendered table body row with HTTP link");

    let y = target_row_idx as u16;
    let mut actual_right_border_x: Option<u16> = None;
    for x in 0..area.width {
        if buf[(x, y)].symbol() == "│" {
            actual_right_border_x = Some(x);
        }
    }
    let actual_right_border_x =
        actual_right_border_x.expect("expected right border on HTTP-link table row");

    let expected_right_border_x = (UnicodeWidthStr::width(config.standard_bullet.as_str())
        + UnicodeWidthStr::width(target_text.as_ref())
        - 1) as u16;

    assert_eq!(
        actual_right_border_x, expected_right_border_x,
        "right table border should match unicode display width when HTTP icon prefix is rendered"
    );
}

#[test]
fn test_table_http_globe_icon_repro_right_border_misalignment() {
    let mut doc = Document::new();
    doc.get_or_create_page("HttpGlobeRepro".to_string());
    let page_key = PageKey::from_name("HttpGlobeRepro");

    let intro_block = doc.create_block_with_text("intro");
    doc.add_root_block_to_page(&page_key, intro_block);

    let table_text = "| Fraktion                            | Beschreibung                                                                                                                                                                                                |\n\
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |\n\
| Vereinte Nationen von Erde und Luna | Die Vereinten Nationen sind die Regierung der Erde und des Mondes. [Sie sind eine der drei größten Mächte im Sonnensystem](https://en.wikipedia.org/wiki/The_Expanse_%28TV_series%29) |\n\
| Mars-Kongressrepublik               | Die Mars-Kongressrepublik ist die Regierung des Mars. [Sie ist bekannt für ihre militärische Stärke und technologische Überlegenheit](https://en.wikipedia.org/wiki/The_Expanse_%28TV_series%29) |\n\
| Outer Planets Alliance (OPA)        | [Die OPA ist eine lose politische Konföderation von Kolonien, die über den Asteroidengürtel und die Monde von Jupiter und Saturn verstreut sind](https://en.wikipedia.org/wiki/The_Expanse_%28TV_series%29) |\n\
| Protogen Corporation                | Ein Unternehmen, das im Auftrag unbekannter Interessen das Protomolekül untersucht und für eigene Zwecke nutzen will |\n";
    let table_block = doc.create_block_with_text(table_text);
    doc.add_root_block_to_page(&page_key, table_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(intro_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        140,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 200, 40);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows.clone(), cursor_pos, false, &config, 0);
    widget.render(area, &mut buf);

    let mut globe_row_indices = Vec::new();
    for (idx, row) in page_rows.iter().enumerate() {
        let PageVisualRow::Content(content) = row else {
            continue;
        };
        if content.block_id == table_block
            && content.table_row_role.is_some()
            && content.text.contains('🌐')
        {
            globe_row_indices.push(idx);
        }
    }
    assert!(
        !globe_row_indices.is_empty(),
        "repro precondition failed: expected rendered table rows with globe icon"
    );

    let bullet_width = UnicodeWidthStr::width(config.standard_bullet.as_str()) as u16;
    for row_idx in globe_row_indices {
        let row = match &page_rows[row_idx] {
            PageVisualRow::Content(content) => content,
            _ => continue,
        };

        let y = row_idx as u16;
        let mut actual_right_border_x: Option<u16> = None;
        for x in 0..area.width {
            if buf[(x, y)].symbol() == "│" {
                actual_right_border_x = Some(x);
            }
        }
        let actual_right_border_x =
            actual_right_border_x.expect("expected right border in globe row");

        let expected_right_border_x =
            bullet_width + UnicodeWidthStr::width(row.text.as_ref()) as u16 - 1;
        assert_eq!(
            actual_right_border_x, expected_right_border_x,
            "repro: right border is shifted on globe-icon row"
        );
    }
}

#[test]
fn test_code_block_background() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```bash\ngit log\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut saw_background = false;
    let mut saw_ticks = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            if cell.symbol().contains('`') {
                saw_ticks = true;
            }
            if cell.bg != Color::Reset {
                saw_background = true;
            }
        }
    }

    assert!(
        saw_background,
        "Expected code block content to have background color"
    );
    assert!(!saw_ticks, "Fence markers should not be rendered");
}

#[test]
fn test_code_block_wrapping() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\naverylonglinewithnowhitespace\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        10,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 12, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut rows_with_bg = HashSet::new();
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            if cell.bg == Color::Rgb(40, 40, 40) && cell.symbol().trim().len() == 1 {
                rows_with_bg.insert(y);
            }
        }
    }

    assert!(
        rows_with_bg.len() >= 2,
        "Expected wrapped code line to span multiple rows with background"
    );
}

#[test]
fn test_language_label_displayed() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nfn main() {}\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_language_label = true;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut saw_label = false;
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            line.push_str(cell.symbol());
        }
        if line.contains("[rust]") {
            saw_label = true;
            break;
        }
    }

    assert!(saw_label, "Expected language label to be rendered");
}

#[test]
fn test_language_label_disabled() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let open = doc.create_block_with_text("```rust");
    let line1 = doc.create_block_with_text("fn main() {}");
    let close = doc.create_block_with_text("```");

    doc.add_root_block_to_page(&page_key, open);
    doc.add_root_block_to_page(&page_key, line1);
    doc.add_root_block_to_page(&page_key, close);

    let _cursor = Cursor::new(line1, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(line1);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(line1),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_language_label = false;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut saw_label = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            if cell.symbol().contains("[rust]") {
                saw_label = true;
            }
        }
    }

    assert!(!saw_label, "Language label should not render when disabled");
}

#[test]
fn test_language_label_only_first_content_line() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```bash\necho one\necho two\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_language_label = true;
    config.code_block.show_line_numbers = false;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        60,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 60, 10);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut occurrences = 0usize;
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        occurrences += line.matches("[bash]").count();
    }

    assert_eq!(occurrences, 1, "Language label should render only once");
}

#[test]
fn test_code_block_renders_content_and_hides_fences() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let parent = doc.create_block_with_text("Dies ist eine Testseite für Codeblocks.\n```bash\ngit log\n```\nIch bin mir noch nicht sicher, ob das passt.");

    doc.add_root_block_to_page(&page_key, parent);

    let _cursor = Cursor::new(parent, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(parent);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_language_label = true;
    config.code_block.show_line_numbers = false;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 80, 10);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut all_lines = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            all_lines.push_str(buf[(x, y)].symbol());
        }
        all_lines.push('\n');
    }

    assert!(
        !all_lines.contains("```"),
        "Fence markers should not be rendered"
    );
    assert!(
        all_lines.contains("git log"),
        "Code content should be rendered"
    );
    assert!(
        all_lines.contains("[bash]"),
        "Language label should be rendered"
    );
}

#[test]
fn test_line_numbers_displayed() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\nfirst\nsecond\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_line_numbers = true;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut content = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            content.push_str(buf[(x, y)].symbol());
        }
        content.push('\n');
    }

    assert!(content.contains("1 │ "), "Expected line number 1 to render");
    assert!(content.contains("2 │ "), "Expected line number 2 to render");
}

#[test]
fn test_line_numbers_disabled() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\nfirst\nsecond\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_line_numbers = false;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut content = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            content.push_str(buf[(x, y)].symbol());
        }
        content.push('\n');
    }

    assert!(
        !content.contains("1 │ ") && !content.contains("2 │ "),
        "Line numbers should not render when disabled"
    );
}

#[test]
fn test_line_numbers_only_first_wrapped_row() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\naverylonglinewithoutspaceswrappingneeded\n```");

    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_line_numbers = true;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        12,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 20, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut occurrences = 0;
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        if line.contains("1 │ ") {
            occurrences += 1;
        }
    }

    assert_eq!(
        occurrences, 1,
        "Line number should appear only on first wrapped row"
    );
}

#[test]
fn test_code_block_config_changes_apply_background_and_line_numbers() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\nalpha\nbeta\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_line_numbers = true;
    config.code_block.background_color = Some(Color::Blue);

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 8);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut saw_numbers = false;
    let mut rendered = String::new();
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            let sym = cell.symbol();
            line.push_str(sym);
        }
        if line.contains("1 │ ") || line.contains("2 │ ") {
            saw_numbers = true;
        }
        rendered.push_str(&line);
        rendered.push('\n');
    }

    assert!(saw_numbers, "Line numbers should render when enabled");
    // Background color is validated indirectly by code_block_background test; here we care about config flip + numbers.
}

#[test]
fn test_code_block_background_stays_inside_frame() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\nalpha\nbeta\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.background_color = Some(Color::Blue);
    config.code_block.border_style = BorderStyle::Rounded;
    config.code_block.show_line_numbers = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 8);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(
        page_rows,
        cursor_pos,
        editor_mode.is_edit_mode(),
        &config,
        0,
    );
    widget.render(area, &mut buf);

    let content_row_y = (0..area.height)
        .find(|y| {
            let line: String = (0..area.width).map(|x| buf[(x, *y)].symbol()).collect();
            line.contains("alpha")
        })
        .expect("expected rendered code content row containing alpha");
    let left_border_x = (0..area.width)
        .find(|x| buf[(*x, content_row_y)].symbol() == "│")
        .expect("expected left code-frame border on content row");
    let inner_start_x = left_border_x + 1;

    let first_non_reset_x = (0..area.width)
        .find(|x| buf[(*x, content_row_y)].bg != Color::Reset)
        .expect("expected code-frame background on content row");
    assert_eq!(first_non_reset_x, inner_start_x);
    for x in 0..left_border_x {
        assert_eq!(
            buf[(x, content_row_y)].bg,
            Color::Reset,
            "expected no background before code frame at x={x}"
        );
    }
    assert_eq!(buf[(left_border_x, content_row_y)].bg, Color::Reset);
    assert_ne!(buf[(inner_start_x, content_row_y)].bg, Color::Reset);
}

#[test]
fn test_code_block_background_fills_inner_width_to_right_border() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\na\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.background_color = Some(Color::Blue);
    config.code_block.border_style = BorderStyle::Single;
    config.code_block.show_line_numbers = false;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        20,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 20, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let content_row_y = (0..area.height)
        .find(|y| {
            let line: String = (0..area.width).map(|x| buf[(x, *y)].symbol()).collect();
            line.contains("a")
        })
        .expect("expected rendered code content row containing a");
    let left_border_x = (0..area.width)
        .find(|x| buf[(*x, content_row_y)].symbol() == "│")
        .expect("expected left code-frame border on content row");
    let right_border_x = (0..area.width)
        .rev()
        .find(|x| buf[(*x, content_row_y)].symbol() == "│")
        .expect("expected right code-frame border on content row");

    for x in (left_border_x + 1)..right_border_x {
        assert_eq!(
            buf[(x, content_row_y)].bg,
            Color::Blue,
            "expected full inner code-block background fill at x={x}"
        );
    }
    assert_eq!(buf[(right_border_x, content_row_y)].bg, Color::Reset);
}

#[test]
fn test_code_block_visual_rows_skip_fences_for_navigation() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nline1\nline2\nline3\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        60,
        &config,
        &link_index,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let rows_clone = page_rows.clone();
    let mut header_count = 0usize;
    let mut footer_count = 0usize;
    let mut content_lines = 0usize;
    for row in rows_clone {
        if let PageVisualRow::Content(v) = row {
            match v.code_block_role {
                Some(CodeBlockRole::Header) => {
                    header_count += 1;
                    assert!(v.text.is_empty(), "Header row should hide fence text");
                }
                Some(CodeBlockRole::Footer) => {
                    footer_count += 1;
                    assert!(v.text.is_empty(), "Footer row should hide fence text");
                }
                Some(CodeBlockRole::Content) => {
                    content_lines += 1;
                    assert!(
                        !v.text.contains("```"),
                        "Fence markers must be skipped in content rows"
                    );
                }
                None => {}
            }
        }
    }

    assert_eq!(header_count, 1, "Exactly one header row should be inserted");
    assert_eq!(footer_count, 1, "Exactly one footer row should be inserted");
    assert_eq!(
        content_lines, 3,
        "All content lines should appear without fences"
    );
}

#[test]
fn test_empty_code_block_renders_without_content_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let rows_clone = page_rows.clone();

    // Render to ensure we don't emit backticks and we handle empty snippet gracefully
    let area = Rect::new(0, 0, 20, 4);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut content_rows = 0usize;
    let mut rendered = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            rendered.push_str(cell.symbol());
        }
        rendered.push('\n');
    }

    for row in rows_clone {
        if let PageVisualRow::Content(v) = row
            && matches!(v.code_block_role, Some(CodeBlockRole::Content))
        {
            content_rows += 1;
        }
    }

    assert_eq!(
        content_rows, 0,
        "Empty code block should not create content rows"
    );
    assert!(
        !rendered.contains("```"),
        "Fence markers should remain hidden even for empty code blocks"
    );
}

#[test]
fn test_code_block_border_single() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nhello()\n```");
    doc.add_root_block_to_page(&page_key, block);

    let _cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.border_style = BorderStyle::Single;
    config.code_block.show_language_label = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut lines = Vec::new();
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        lines.push(line);
    }

    let header = lines
        .iter()
        .find(|l| l.contains('┌'))
        .expect("header border should render");
    assert!(
        header.contains('┐'),
        "Single border should render right corner"
    );
    assert!(
        header.contains("[rust]"),
        "Language label should appear inside border header"
    );

    let content = lines
        .iter()
        .find(|l| l.contains("hello()"))
        .expect("content line should exist");
    let first_bar = content
        .find('│')
        .expect("content line should have left border");
    let last_bar = content
        .rfind('│')
        .expect("content line should have right border");
    assert!(
        first_bar < last_bar,
        "Content should be wrapped by vertical borders"
    );
}

#[test]
fn test_code_block_border_double_custom_color() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```\ncolor test\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.border_style = BorderStyle::Double;
    config.code_block.border_color = Some(Color::Red);

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        32,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let area = Rect::new(0, 0, 32, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(
        page_rows,
        cursor_pos,
        editor_mode.is_edit_mode(),
        &config,
        0,
    );
    widget.render(area, &mut buf);

    let mut saw_corner = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            if cell.symbol() == "╔" {
                saw_corner = true;
                assert_eq!(cell.fg, Color::Red, "Border color should be applied");
            }
        }
    }
    assert!(saw_corner, "Double border corners should render");
}

#[test]
fn test_code_block_border_rounded_with_label() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```python\nprint('hi')\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.border_style = BorderStyle::Rounded;
    config.code_block.show_language_label = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut header_found = false;
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        if line.contains('╭') && line.contains("[python]") {
            header_found = true;
            assert!(
                line.contains('╮'),
                "Rounded header should close with matching corner"
            );
            break;
        }
    }
    assert!(
        header_found,
        "Rounded border header with label should render"
    );
}

#[test]
fn test_code_block_border_none_does_not_render_frame() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```js\nconsole.log('hi');\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.border_style = BorderStyle::None;
    config.code_block.show_line_numbers = false;
    config.code_block.show_language_label = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut rendered = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            rendered.push_str(buf[(x, y)].symbol());
        }
        rendered.push('\n');
    }

    for ch in ['┌', '┐', '└', '┘', '╔', '╗', '╚', '╝', '╭', '╮', '╰', '╯'] {
        assert!(
            !rendered.contains(ch),
            "Border characters should be absent when border_style is None"
        );
    }
    assert!(
        rendered.contains("[js]"),
        "Language label should render on content when no border is drawn"
    );
}

#[test]
fn test_code_block_focused_edit_shows_raw_text() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nfn main() {}\n```");
    doc.add_root_block_to_page(&page_key, block);

    let cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_language_label = true;
    config.code_block.show_line_numbers = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    widget.render(area, &mut buf);

    let mut text = String::new();
    let mut saw_background = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(x, y)];
            text.push_str(cell.symbol());
            if cell.bg == Color::DarkGray {
                saw_background = true;
            }
        }
        text.push('\n');
    }

    assert!(text.contains("```"), "Focused edit mode should show fences");
    assert!(
        !text.contains("[rust]"),
        "Focused edit mode should not render language label"
    );
    assert!(
        !text.contains("1 │"),
        "Focused edit mode should not render line numbers"
    );
    assert!(
        !saw_background,
        "Focused edit mode should not apply code block background"
    );
}

#[test]
fn test_code_block_focused_edit_selection_is_visible_on_content_line() {
    use crate::core::commands::types::CharSelection;
    use crate::ui::renderer::SELECTION_BG;

    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let text = "```rust\nfn main() {}\nprintln!(\"hi\");\n```";
    let block = doc.create_block_with_text(text);
    doc.add_root_block_to_page(&page_key, block);

    let selection_start = text.find("println").expect("code line should exist");
    let selection_end = selection_start + "println".len();
    let cursor = Cursor::new(block, selection_end);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: Some(CharSelection {
            anchor_offset: selection_start,
        }),
    };

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let config = base_visual_config();

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        60,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);
    let selected_row = rows
        .iter()
        .find(|row| row.block_id == block && row.text.contains("println!"))
        .expect("selected code row should be rendered");

    let selection_spans: Vec<_> = selected_row
        .spans
        .iter()
        .filter(|span| span.style.bg == Some(SELECTION_BG))
        .collect();

    assert_eq!(
        selection_spans.len(),
        1,
        "Expected a visible selection span on the selected code line"
    );

    let row_text = selected_row.text.as_ref();
    let selected_text = &text[selection_start..selection_end];
    let row_selection_start = row_text
        .find(selected_text)
        .expect("selected text should appear in rendered row");

    assert_eq!(selection_spans[0].start, row_selection_start);
    assert_eq!(
        selection_spans[0].end,
        row_selection_start + selected_text.len()
    );
}

#[test]
fn test_syntax_highlighting_rust_display_mode() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nfn main() { println!(\"hi\"); }\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    let content_row = page_rows
        .iter()
        .find_map(|row| {
            if let PageVisualRow::Content(v) = row
                && matches!(v.code_block_role, Some(CodeBlockRole::Content))
                && v.code_line_number == Some(1)
            {
                return Some(v);
            }
            None
        })
        .expect("code block content row should exist");

    assert!(
        !content_row.spans.is_empty(),
        "Syntax highlighting should add spans for Rust code"
    );
    assert!(
        content_row.spans.iter().any(|s| s.style.fg.is_some()),
        "Highlight spans should set foreground colors"
    );
}

#[test]
fn test_syntax_highlighting_unknown_language_falls_back_to_plain_text() {
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```unknownlang\nsome text\n```");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    let content_row = page_rows
        .iter()
        .find_map(|row| {
            if let PageVisualRow::Content(v) = row
                && matches!(v.code_block_role, Some(CodeBlockRole::Content))
                && v.code_line_number == Some(1)
            {
                return Some(v);
            }
            None
        })
        .expect("code block content row should exist");

    assert!(
        content_row.spans.is_empty(),
        "Unknown languages should render without syntax highlight spans"
    );
}

#[test]
fn test_code_block_wrap_lines_align_with_line_numbers() {
    // Long line that will wrap with small width; line numbers enabled
    let mut doc = Document::new();
    doc.get_or_create_page("Code".to_string());
    let page_key = PageKey::from_name("Code");

    let block = doc.create_block_with_text("```rust\nlet greeting = format!(\"Hello, this is a very long line that will wrap\");\n```\n");
    doc.add_root_block_to_page(&page_key, block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.show_line_numbers = true;

    // Force wrapping by using small width; 18 is enough to wrap the code text
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        18,
        &config,
        &link_index,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    // Collect content rows belonging to this code block
    let content_rows: Vec<_> = page_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(v)
                if matches!(v.code_block_role, Some(CodeBlockRole::Content)) =>
            {
                Some(v)
            }
            _ => None,
        })
        .collect();

    assert!(
        content_rows.len() >= 2,
        "expected wrapped code into multiple visual rows"
    );

    let _first = &content_rows[0];
    let _wrap = &content_rows[1];

    // Render to a buffer and compare the column where code starts on first vs wrapped line
    let mut buf = Buffer::empty(Rect::new(0, 0, 18, 10));
    let widget = PageViewportWidget::new(page_rows, None, false, &config, 0);
    widget.render(Rect::new(0, 0, 18, 10), &mut buf);

    let line_as_string = |y: u16| -> String {
        let mut s = String::new();
        for x in 0..18 {
            s.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        s
    };

    // The first code line is at row 4 (after page title, separator, and code block header)
    // Row 4: '  │ 1 │ let gree │' - first line with code text
    // Row 5: '  │   │ format!( │' - wrapped continuation line
    let l1 = line_as_string(4);
    let l2 = line_as_string(5);

    // Find the position of the first alphabetic character (actual code text)
    // This skips the border characters (│) and line numbers
    let col_first = l1
        .chars()
        .position(|c| c.is_alphabetic())
        .expect("first line should contain code text");
    let col_wrap = l2
        .chars()
        .position(|c| c.is_alphabetic())
        .expect("wrapped line should contain code text");

    assert_eq!(
        col_first, col_wrap,
        "wrapped line should align under code start"
    );
}

#[test]
fn test_no_blank_after_code_block() {
    // Build page with a parent bullet and two children: code block then normal text
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Code");
    doc.get_or_create_page("Code".to_string());

    let root = doc.create_block_with_text("Dies ist eine Testseite für Codeblocks.");
    let code = doc.create_block_with_text("```bash\ngit logs\n```");
    let after = doc.create_block_with_text("Über dieser Zeile ist keine Leerzeile zu sehen.");

    doc.add_root_block_to_page(&page_key, root);
    doc.set_parent(&code, Some(root));
    doc.set_parent(&after, Some(root));

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(root);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(root),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = base_visual_config();
    config.code_block.border_style = BorderStyle::Rounded;
    config.code_block.show_line_numbers = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    // Find footer row of the code block and ensure the next content row is not empty
    let footer_idx = page_rows
        .iter()
        .position(|row| {
            matches!(
                row,
                PageVisualRow::Content(v)
                    if matches!(v.code_block_role, Some(CodeBlockRole::Footer))
            )
        })
        .expect("code block footer should exist");

    let next_content = page_rows
        .iter()
        .skip(footer_idx + 1)
        .find_map(|row| {
            if let PageVisualRow::Content(v) = row {
                Some(v)
            } else {
                None
            }
        })
        .expect("there should be a following content row");

    assert!(
        !next_content.text.trim().is_empty(),
        "no blank visual row should be inserted after code block footer"
    );
}

#[test]
fn mermaid_only_selected_block_projects_cursor_and_scrolls_into_view() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Mermaid selection");
    doc.get_or_create_page("Mermaid selection".to_string());
    for index in 0..6 {
        let preceding_text = format!("preceding content row {index}");
        let preceding = doc.create_block_with_text(&preceding_text);
        doc.add_root_block_to_page(&page, preceding);
    }
    let block = doc.create_block_with_text("```mermaid\nflowchart LR\nA --> B\n```");
    doc.add_root_block_to_page(&page, block);
    let mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let links = LinkIndex::new();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        80,
        &config,
        &links,
    );
    let (rows, cursor, had_error) = renderer.build_page_visual_rows(Some(&page));
    assert!(!had_error);
    let (cursor_row, cursor_col) = cursor.expect("diagram-only selection must have an anchor");
    assert_eq!(cursor_col, 0);
    assert!(
        matches!(&rows[cursor_row], PageVisualRow::Content(row) if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram)
    );

    let area = Rect::new(0, 0, 80, 3);
    let mut widget = PageViewportWidget::new(rows, cursor, true, &config, 0);
    widget.scroll_to_cursor(area.height as usize);
    assert!(
        widget.scroll_offset > 0,
        "selected block should scroll into view"
    );
    assert!(widget.scroll_offset <= cursor_row);
    assert!(widget.scroll_offset + area.height as usize > cursor_row);
    let mut buffer = Buffer::empty(area);
    widget.render(area, &mut buffer);
    let painted: Vec<_> = (0..area.height)
        .map(|y| crate::ui::test_utils::get_buffer_line(&buffer, y))
        .collect();
    assert!(
        painted
            .iter()
            .any(|line| line.contains('─') || line.contains('→'))
    );
}

#[test]
fn mermaid_page_rows_reuse_cached_result_across_renderer_instances() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Mermaid");
    doc.get_or_create_page("Mermaid".to_string());
    let parent = doc.create_block_with_text("nested container");
    doc.add_root_block_to_page(&page, parent);
    let source = "```mermaid\n```\n```rust\nlet ordinary = true;\n```\nbefore ordinary prose wraps across the available block width before the first diagram and should remain rendered by the standard wrapped-row pipeline\n```mermaid\ngraph TD; A-->B; B-->C; C-->D; D-->E; E-->F; F-->G; G-->H; H-->I; I-->J; J-->K; K-->L\n```\nmiddle\n```mermaid\nflowchart LR\nX --> Y\n```\n```mermaid\nnot a diagram\n```\nafter";
    let block = doc.create_block_with_text(source);
    doc.set_parent(&block, Some(parent));
    let mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let links = LinkIndex::new();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let mut mermaid_cache = crate::ui::renderer::mermaid::MermaidRenderCache::default();
    for width in [80, 30] {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            width,
            &config,
            &links,
        );
        renderer.set_mermaid_cache(&mut mermaid_cache);
        let (rows, cursor, _) = renderer.build_page_visual_rows(Some(&page));
        let first_selectable_block_row = rows
            .iter()
            .position(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.line_index == 0 && row.kind != VisualRowKind::MermaidDiagram))
            .expect("prose should provide the first selectable source row");
        assert_eq!(cursor, Some((first_selectable_block_row, 0)));
        let diagram_rows: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                PageVisualRow::Content(row)
                    if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram =>
                {
                    Some(row)
                }
                _ => None,
            })
            .collect();
        assert!(!diagram_rows.is_empty());
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.kind == VisualRowKind::ErrorPlaceholder && row.text.contains("Empty Mermaid snippet"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("standard"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("pipeline"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.code_block_language.as_deref() == Some("rust") && row.text.contains("ordinary"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.kind == VisualRowKind::ErrorPlaceholder && row.text.contains("Mermaid render error"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("middle"))));
        assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("after"))));
        if width == 80 {
            let area = Rect::new(0, 0, 80, rows.len() as u16);
            let mut buffer = Buffer::empty(area);
            PageViewportWidget::new(rows.clone(), None, false, &config, 0)
                .render(area, &mut buffer);
            let painted: Vec<_> = (0..area.height)
                .map(|y| crate::ui::test_utils::get_buffer_line(&buffer, y))
                .collect();
            assert!(
                painted
                    .iter()
                    .any(|line| line.contains("Empty Mermaid snippet"))
            );
            assert!(painted.iter().any(|line| line.contains("let ordinary")));
            assert!(painted.iter().any(|line| line.contains("after")));
        }
        let row_text: Vec<_> = rows.iter().map(PageVisualRow::text).collect();
        let rust_row = row_text
            .iter()
            .position(|text| text.contains("let ordinary"))
            .unwrap();
        let prose_before = row_text
            .iter()
            .position(|text| text.contains("before"))
            .unwrap();
        let diagram = rows.iter().position(|row| matches!(row, PageVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram)).unwrap();
        let error = row_text
            .iter()
            .position(|text| text.contains("Mermaid render error"))
            .unwrap();
        let middle = row_text
            .iter()
            .position(|text| text.contains("middle"))
            .unwrap();
        let after = row_text
            .iter()
            .position(|text| text.contains("after"))
            .unwrap();
        assert!(
            rust_row < prose_before
                && prose_before < diagram
                && diagram < middle
                && middle < error
                && error < after,
            "row order indexes: prose={prose_before}, diagram={diagram}, error={error}, middle={middle}, after={after}"
        );
        if width == 30 {
            assert!(
                diagram_rows.len() > 2,
                "expected tall diagram rows for viewport scrolling"
            );
            let mut wide_rows = rows.clone();
            let wide_row = wide_rows
                .iter_mut()
                .find_map(|row| match row {
                    PageVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram => {
                        Some(row)
                    }
                    _ => None,
                })
                .unwrap();
            wide_row.text = std::borrow::Cow::Owned("ab界".to_string());
            let area = Rect::new(0, 0, 4, 1);
            let mut buffer = Buffer::empty(area);
            PageViewportWidget::new(wide_rows, None, false, &config, diagram)
                .render(area, &mut buffer);
            assert_ne!(
                buffer[(3, 0)].symbol(),
                "界",
                "wide glyph must not be partially written at pane edge"
            );
            assert!(
                buffer
                    .content
                    .iter()
                    .all(|cell| cell.symbol().chars().all(|ch| !ch.is_control()))
            );

            let mut scroll_widget = PageViewportWidget::new(rows.clone(), None, false, &config, 0);
            scroll_widget.scroll_by(rows.len() as i32, 2);
            let scroll_area = Rect::new(0, 0, 30, 2);
            let mut scroll_buffer = Buffer::empty(scroll_area);
            scroll_widget.render(scroll_area, &mut scroll_buffer);
            assert!((0..2).any(|y| {
                crate::ui::test_utils::get_buffer_line(&scroll_buffer, y).contains("after")
            }));
        }
    }
    assert_eq!(mermaid_cache.render_count(), 6);

    let old_source = doc.get_block(&block).unwrap().text_content().to_string();
    let edited_source = old_source.replace("K-->L", "K-->M");
    let block_mut = doc.get_block_mut(&block).unwrap();
    block_mut.delete_text(0, old_source.len());
    block_mut.insert_text(0, &edited_source);
    let mut edited_renderer = ViewportRenderer::new(
        &doc,
        &mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        30,
        &config,
        &links,
    );
    edited_renderer.set_mermaid_cache(&mut mermaid_cache);
    let (edited_rows, _, _) = edited_renderer.build_page_visual_rows(Some(&page));
    assert!(edited_rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram)));
    assert_eq!(
        mermaid_cache.render_count(),
        7,
        "edited Mermaid source should render once"
    );
    let mut reused_renderer = ViewportRenderer::new(
        &doc,
        &mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        30,
        &config,
        &links,
    );
    reused_renderer.set_mermaid_cache(&mut mermaid_cache);
    reused_renderer.build_page_visual_rows(Some(&page));
    assert_eq!(
        mermaid_cache.render_count(),
        7,
        "unchanged edited source should reuse cache"
    );

    let edit_mode = EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(block, 0),
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &edit_mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        80,
        &config,
        &links,
    );
    let (rows, _, _) = renderer.build_page_visual_rows(Some(&page));
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.text.contains("```mermaid"))));
    assert!(!rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram)));
}

#[test]
fn unclosed_fence_with_mermaid_fence_line_remains_source_and_preserves_sibling() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Unclosed Mermaid");
    doc.get_or_create_page("Unclosed Mermaid".to_string());
    let source_block =
        doc.create_block_with_text("```text\nordinary source\n```mermaid\ngraph LR; A-->B\n");
    let sibling = doc.create_block_with_text("following independent block");
    doc.add_root_block_to_page(&page, source_block);
    doc.add_root_block_to_page(&page, sibling);
    let mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = base_visual_config();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let links = LinkIndex::new();
    let mut cache = crate::ui::renderer::mermaid::MermaidRenderCache::default();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        60,
        &config,
        &links,
    );
    renderer.set_mermaid_cache(&mut cache);
    let (rows, _, _) = renderer.build_page_visual_rows(Some(&page));
    assert!(!rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram)));
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == source_block && row.text.contains("ordinary source"))));
    assert!(rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == sibling && row.text.contains("following independent block"))));

    let edit_mode = EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(source_block, 0),
        char_selection: None,
    };
    let mut edit_renderer = ViewportRenderer::new(
        &doc,
        &edit_mode,
        &mut wrap,
        &mut format,
        &mut highlight,
        &mut viewport,
        60,
        &config,
        &links,
    );
    let (edit_rows, _, _) = edit_renderer.build_page_visual_rows(Some(&page));
    assert!(edit_rows.iter().any(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == source_block && row.text.contains("```mermaid"))));
}
