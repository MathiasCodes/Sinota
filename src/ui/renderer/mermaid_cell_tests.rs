use super::*;
use crate::core::config::VisualConfig;
use crate::core::document::BlockId;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use std::borrow::Cow;

fn diagram_row(text: &'static str, selected: bool) -> VisualRow {
    VisualRow {
        block_id: BlockId::new(),
        line_index: 0,
        text: Cow::Borrowed(text),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::MermaidDiagram,
        selected,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Vec::new(),
        quote_kind: Default::default(),
        task_table: None,
    }
}

#[test]
fn page_and_stream_keep_combining_mark_with_base_and_following_cell() {
    let config = VisualConfig::default();
    let row = diagram_row("e\u{0301}X", true);

    let mut page = Buffer::empty(Rect::new(0, 0, 6, 1));
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 6, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "e\u{0301}");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), "X");
    assert_eq!(page.cell((2, 0)).unwrap().bg, config.selection_bg);

    let mut stream = Buffer::empty(Rect::new(0, 0, 6, 1));
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 6, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "e\u{0301}");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), "X");
    assert_eq!(stream.cell((2, 0)).unwrap().bg, config.selection_bg);
}

#[test]
fn page_and_stream_clip_wide_grapheme_at_narrow_pane_edge() {
    let config = VisualConfig::default();
    let row = diagram_row("A界Z", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 4, 1));
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 4, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), " ");

    let mut stream = Buffer::empty(Rect::new(0, 0, 4, 1));
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 4, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), " ");
}

#[test]
fn page_and_stream_sanitise_escape_without_shifting_following_cell() {
    let config = VisualConfig::default();
    let row = diagram_row("A\u{001b}B", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 5, 1));
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 5, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), " ");
    assert_eq!(page.cell((4, 0)).unwrap().symbol(), "B");

    let mut stream = Buffer::empty(Rect::new(0, 0, 5, 1));
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 5, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), " ");
    assert_eq!(stream.cell((4, 0)).unwrap().symbol(), "B");
}

#[test]
fn page_and_stream_skip_standalone_mark_when_no_content_columns_remain() {
    let config = VisualConfig::default();
    let row = diagram_row("\u{0301}A", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 3, 1));
    page[(2, 0)].set_symbol("S");
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 2, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "S");

    let mut stream = Buffer::empty(Rect::new(0, 0, 3, 1));
    stream[(2, 0)].set_symbol("S");
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 2, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "S");
}

#[test]
fn page_and_stream_skip_standalone_mark_after_content_edge() {
    let config = VisualConfig::default();
    let row = diagram_row("A\u{0301}\u{0301}", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 4, 1));
    page[(3, 0)].set_symbol("S");
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 3, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "A\u{0301}\u{0301}");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), "S");

    let mut stream = Buffer::empty(Rect::new(0, 0, 4, 1));
    stream[(3, 0)].set_symbol("S");
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 3, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "A\u{0301}\u{0301}");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), "S");
}

#[test]
fn page_and_stream_keep_accent_in_last_content_cell_and_clip_following_glyph() {
    let config = VisualConfig::default();
    let row = diagram_row("Ae\u{0301}X", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 5, 1));
    page[(4, 0)].set_symbol("S");
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 4, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), "e\u{0301}");
    assert_eq!(page.cell((4, 0)).unwrap().symbol(), "S");

    let mut stream = Buffer::empty(Rect::new(0, 0, 5, 1));
    stream[(4, 0)].set_symbol("S");
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 4, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), "e\u{0301}");
    assert_eq!(stream.cell((4, 0)).unwrap().symbol(), "S");
}

#[test]
fn page_and_stream_fit_wide_grapheme_at_right_edge() {
    let config = VisualConfig::default();
    let row = diagram_row("AB界", false);

    let mut page = Buffer::empty(Rect::new(0, 0, 6, 1));
    PageViewportWidget::new(
        vec![PageVisualRow::Content(row.clone())],
        None,
        false,
        &config,
        0,
    )
    .render(Rect::new(0, 0, 6, 1), &mut page);
    assert_eq!(page.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(page.cell((3, 0)).unwrap().symbol(), "B");
    assert_eq!(page.cell((4, 0)).unwrap().symbol(), "界");
    assert_eq!(page.cell((5, 0)).unwrap().symbol(), " ");

    let mut stream = Buffer::empty(Rect::new(0, 0, 6, 1));
    StreamViewportWidget::new(vec![StreamVisualRow::content(row)], None, false, &config, 0)
        .render(Rect::new(0, 0, 6, 1), &mut stream);
    assert_eq!(stream.cell((2, 0)).unwrap().symbol(), "A");
    assert_eq!(stream.cell((3, 0)).unwrap().symbol(), "B");
    assert_eq!(stream.cell((4, 0)).unwrap().symbol(), "界");
    assert_eq!(stream.cell((5, 0)).unwrap().symbol(), " ");
}
