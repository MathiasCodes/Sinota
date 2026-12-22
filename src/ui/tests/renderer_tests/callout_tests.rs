// Callout block rendering (`spec/60-content-formatting.md` §3.4B.2): bar after
// the bullet, inserted symbol and label, plain text lines, offset mapping.

use super::*;
use crate::core::commands::types::CharSelection;
use crate::core::config::CalloutsConfig;
use crate::core::format::CalloutKind;
use crate::core::view_mode::StreamBlock;

const WARNING: Color = Color::Rgb(230, 180, 60);
const NOTE: Color = Color::Rgb(100, 150, 255);

pub(super) struct Caches {
    pub(super) wrap: WrapCache,
    pub(super) format: FormatCache,
    pub(super) highlight: SyntaxHighlightCache,
    pub(super) viewport: Viewport,
}

impl Caches {
    pub(super) fn new() -> Self {
        Self {
            wrap: WrapCache::new(),
            format: FormatCache::new(),
            highlight: SyntaxHighlightCache::new(),
            viewport: Viewport::default(),
        }
    }
}

pub(super) const SELECT: EditorMode = EditorMode::Select {
    selected_block: None,
    multi_block_selection: None,
    table_row_selection: None,
};

pub(super) fn edit(block: BlockId, offset: usize) -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(block, offset),
        char_selection: None,
    }
}

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.callouts = CalloutsConfig::default();
    config
}

/// A page with one root block per text; returns the block ids.
pub(super) fn page_with(texts: &[&str]) -> (Document, PageKey, Vec<BlockId>) {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Callouts");
    doc.get_or_create_page("Callouts".to_string());
    let ids = texts
        .iter()
        .map(|text| {
            let id = doc.create_block_with_text(text);
            doc.add_root_block_to_page(&page_key, id);
            id
        })
        .collect();
    (doc, page_key, ids)
}

pub(super) fn render(
    doc: &Document,
    page_key: &PageKey,
    mode: &EditorMode,
    config: &VisualConfig,
    width: usize,
    locale: &'static str,
    caches: &mut Caches,
) -> (Vec<PageVisualRow>, Option<(usize, usize)>) {
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        doc,
        mode,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        width,
        config,
        &link_index,
    );
    renderer.set_locale_for_tests(locale);
    let (rows, cursor, had_error) = renderer.build_page_visual_rows(Some(page_key));
    assert!(!had_error);
    (rows, cursor)
}

pub(super) fn block_rows(rows: &[PageVisualRow], block: BlockId) -> Vec<(usize, VisualRow)> {
    rows.iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            PageVisualRow::Content(content) if content.block_id == block => {
                Some((index, content.clone()))
            }
            _ => None,
        })
        .collect()
}

fn paint(rows: &[PageVisualRow], config: &VisualConfig, width: u16) -> Buffer {
    let area = Rect::new(0, 0, width, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.to_vec(), None, false, config, 0).render(area, &mut buffer);
    buffer
}

/// Painted line; the continuation cell of a wide symbol is skipped.
pub(super) fn line(buffer: &Buffer, y: usize) -> String {
    let mut text = String::new();
    let mut x = 0;
    while x < buffer.area.width {
        let symbol = buffer[(x, y as u16)].symbol();
        text.push_str(symbol);
        x += UnicodeWidthStr::width(symbol).max(1) as u16;
    }
    text.trim_end().to_string()
}

/// Rendered lines of the rows of one block.
fn lines(rows: &[PageVisualRow], config: &VisualConfig, block: BlockId) -> Vec<String> {
    let buffer = paint(rows, config, 60);
    block_rows(rows, block)
        .into_iter()
        .map(|(index, _)| line(&buffer, index))
        .collect()
}

#[test]
fn non_focused_callout_shows_bar_symbol_and_label() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "de", &mut caches);

    assert_eq!(lines(&rows, &config, ids[0]), ["• ▎ ⚡ Warnung: Text"]);
    let (index, row) = block_rows(&rows, ids[0]).remove(0);
    assert_eq!(row.text, "⚡ Warnung: Text");
    let buffer = paint(&rows, &config, 40);
    // The bullet keeps the normal colour; the bar follows it in the callout
    // colour; symbol and label are bold in the callout colour.
    assert_eq!(buffer[(0, index as u16)].fg, Color::Reset);
    assert_eq!(buffer[(2, index as u16)].fg, WARNING);
    assert_eq!(buffer[(4, index as u16)].fg, WARNING);
    assert!(buffer[(4, index as u16)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(7, index as u16)].fg, WARNING);
    // Text keeps the normal text colour.
    let text_x = 4 + UnicodeWidthStr::width("⚡ Warnung: ") as u16;
    assert_eq!(buffer[(text_x, index as u16)].symbol(), "T");
    assert_eq!(buffer[(text_x, index as u16)].fg, Color::Reset);
    assert!(
        !buffer[(text_x, index as u16)]
            .modifier
            .contains(Modifier::BOLD)
    );
}

#[test]
fn default_label_follows_locale() {
    let (doc, page, ids) = page_with(&["NOTE: a", "TIP: b", "IMPORTANT: c", "CAUTION: d"]);
    let config = config();
    for (locale, expected) in [
        (
            "en",
            [
                "📝 Note: a",
                "💡 Tip: b",
                "❗ Important: c",
                "⛔ Caution: d",
            ],
        ),
        (
            "de",
            [
                "📝 Hinweis: a",
                "💡 Tipp: b",
                "❗ Wichtig: c",
                "⛔ Vorsicht: d",
            ],
        ),
    ] {
        let mut caches = Caches::new();
        let (rows, _) = render(&doc, &page, &SELECT, &config, 40, locale, &mut caches);
        let texts: Vec<_> = ids
            .iter()
            .map(|id| block_rows(&rows, *id)[0].1.text.to_string())
            .collect();
        assert_eq!(texts, expected, "{locale}");
    }
}

#[test]
fn configured_label_and_empty_symbol() {
    let (doc, page, ids) = page_with(&["WARNING: Text", "TIP: other"]);
    let mut config = config();
    config.callouts.warning.label = Some("Achtung".to_string());
    config.callouts.warning.symbol = String::new();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "en", &mut caches);
    assert_eq!(lines(&rows, &config, ids[0]), ["• ▎ Achtung: Text"]);
    // Other kinds keep their symbol and localised default label.
    assert_eq!(lines(&rows, &config, ids[1]), ["• ▎ 💡 Tip: other"]);
}

#[test]
fn focused_callout_shows_bar_and_raw_text() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(
        &doc,
        &page,
        &edit(ids[0], 0),
        &config,
        40,
        "de",
        &mut caches,
    );

    assert_eq!(lines(&rows, &config, ids[0]), ["• ▎ WARNING: Text"]);
    let (index, row) = block_rows(&rows, ids[0]).remove(0);
    assert_eq!(row.text, "WARNING: Text");
    let buffer = paint(&rows, &config, 40);
    assert_eq!(buffer[(0, index as u16)].fg, Color::Reset);
    assert_eq!(buffer[(2, index as u16)].fg, WARNING);
}

#[test]
fn bar_appears_on_every_wrapped_and_logical_row_but_not_on_children() {
    let (mut doc, page, ids) = page_with(&["WARNING: aaa bbb ccc ddd eee fff\nsecond line here"]);
    let child = doc.create_block_with_text("child text");
    doc.set_parent(&child, Some(ids[0]));
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 17, "en", &mut caches);

    let callout_lines = lines(&rows, &config, ids[0]);
    assert!(callout_lines.len() >= 4, "{callout_lines:?}");
    // The bullet stands on the first row only; the bar on every row.
    assert!(callout_lines[0].starts_with("• ▎ ⚡ Warning: aaa"));
    assert!(
        callout_lines[1..]
            .iter()
            .all(|line| line.starts_with("  ▎ ")),
        "{callout_lines:?}"
    );
    // The bar segment takes two columns from the wrap width.
    for (_, row) in block_rows(&rows, ids[0]) {
        assert!(UnicodeWidthStr::width(row.text.as_ref()) <= 15, "{row:?}");
    }
    // The child block is an ordinary block with its own bullet.
    assert_eq!(lines(&rows, &config, child), ["  • child text"]);
}

#[test]
fn collapsed_callout_keeps_the_normal_collapsed_bullet() {
    let (mut doc, page, ids) = page_with(&["CAUTION: aaa bbb\nsecond line"]);
    doc.get_block_mut(&ids[0]).unwrap().collapsed = true;
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "en", &mut caches);

    let callout_lines = lines(&rows, &config, ids[0]);
    assert_eq!(callout_lines.len(), 2);
    assert!(callout_lines[0].starts_with("▶ ▎ "), "{callout_lines:?}");
    assert!(callout_lines[1].starts_with("  ▎ "), "{callout_lines:?}");
    let buffer = paint(&rows, &config, 40);
    let positions = block_rows(&rows, ids[0]);
    let caution = Color::Rgb(240, 90, 90);
    // Normal bullet colour, callout-coloured bar on both rows.
    assert_eq!(buffer[(0, positions[0].0 as u16)].fg, Color::Reset);
    assert_eq!(buffer[(2, positions[0].0 as u16)].fg, caution);
    assert_eq!(buffer[(2, positions[1].0 as u16)].fg, caution);
}

#[test]
fn soft_wrapped_callout_wraps_at_the_width_minus_the_bar_segment() {
    // "WARNING: aaa bb" (15 columns) fits one row at width 15 without a bar.
    // The bar segment leaves 13 columns, so "bb" moves to the next row.
    let (doc, page, ids) = page_with(&["WARNING: aaa bb"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(
        &doc,
        &page,
        &edit(ids[0], 0),
        &config,
        15,
        "en",
        &mut caches,
    );
    let texts: Vec<_> = block_rows(&rows, ids[0])
        .into_iter()
        .map(|(_, row)| row.text.to_string())
        .collect();
    assert_eq!(texts, ["WARNING: aaa", "bb"]);
}

#[test]
fn bar_gap_follows_a_wider_standard_bullet() {
    let (doc, page, ids) = page_with(&["NOTE: first\nsecond"]);
    let mut config = config();
    config.standard_bullet = "-   ".to_string();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "en", &mut caches);
    assert_eq!(
        lines(&rows, &config, ids[0]),
        ["-   ▎   📝 Note: first", "    ▎   second"]
    );
}

#[test]
fn inline_markup_is_styled_on_top_of_callout_text_style() {
    let (doc, page, ids) = page_with(&["NOTE: plain **bold** [[Target]]"]);
    let mut config = config();
    let text_color = Color::Rgb(1, 2, 3);
    config.callouts.note.text_color = Some(text_color);
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut caches);
    let (index, row) = block_rows(&rows, ids[0]).remove(0);
    assert_eq!(row.text, "📝 Note: plain bold Target");
    let buffer = paint(&rows, &config, 60);
    let y = index as u16;
    let x_of = |needle: &str| {
        let offset = row.text.find(needle).unwrap();
        4 + UnicodeWidthStr::width(&row.text[..offset]) as u16
    };

    let plain = &buffer[(x_of("plain"), y)];
    assert_eq!(plain.fg, text_color);
    let bold = &buffer[(x_of("bold"), y)];
    assert!(bold.modifier.contains(Modifier::BOLD));
    assert_eq!(bold.fg, text_color);
    let link = &buffer[(x_of("Target"), y)];
    assert_ne!(link.fg, text_color);
    assert_ne!(link.fg, Color::Reset);
    // Symbol and label keep the callout colour.
    assert_eq!(buffer[(4, y)].fg, NOTE);
}

#[test]
fn fence_mermaid_and_table_render_as_plain_text_lines() {
    let source = "WARNING: intro\n```rust\nlet a = 1;\n```\n```mermaid\ngraph TD\nA-->B\n```\n| A | B |\n|---|---|\n| 1 | 2 |";
    let (doc, page, ids) = page_with(&[source]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "en", &mut caches);

    let block = block_rows(&rows, ids[0]);
    let texts: Vec<_> = block.iter().map(|(_, row)| row.text.to_string()).collect();
    assert_eq!(
        texts,
        [
            "⚡ Warning: intro",
            "```rust",
            "let a = 1;",
            "```",
            "```mermaid",
            "graph TD",
            "A-->B",
            "```",
            "| A | B |",
            "|---|---|",
            "| 1 | 2 |",
        ]
    );
    for (_, row) in &block {
        assert_eq!(row.kind, VisualRowKind::Content);
        assert!(row.code_block_role.is_none(), "{row:?}");
        assert!(row.table_row_role.is_none(), "{row:?}");
        assert!(row.inline_images.is_empty());
        assert_eq!(row.quote_kind, QuoteRowKind::Callout(CalloutKind::Warning));
    }
    let painted = lines(&rows, &config, ids[0]);
    assert!(painted[0].starts_with("• ▎ "));
    assert!(painted[1..].iter().all(|line| line.starts_with("  ▎ ")));
    assert_eq!(painted[1], "  ▎ ```rust");
}

#[test]
fn focused_callout_table_renders_without_table_styling() {
    let source = "WARNING: intro\n| A | B |\n|---|---|\n| 1 | 2 |";
    let (doc, page, ids) = page_with(&[source]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(
        &doc,
        &page,
        &edit(ids[0], 0),
        &config,
        40,
        "en",
        &mut caches,
    );

    let block = block_rows(&rows, ids[0]);
    let texts: Vec<_> = block.iter().map(|(_, row)| row.text.to_string()).collect();
    assert_eq!(
        texts,
        ["WARNING: intro", "| A | B |", "|---|---|", "| 1 | 2 |"]
    );
    assert!(block.iter().all(|(_, row)| row.table_row_role.is_none()));
    let buffer = paint(&rows, &config, 40);
    let header = block[1].0 as u16;
    for x in 2..11 {
        let cell = &buffer[(x, header)];
        assert!(!cell.modifier.contains(Modifier::BOLD), "x={x}");
        assert_eq!(cell.bg, Color::Reset, "x={x}");
    }
}

#[test]
fn inline_image_renders_as_text_without_reserved_rows() {
    let (doc, page, ids) = page_with(&["TIP: see ![Alt](assets/logo.png) here"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut caches);
    let block = block_rows(&rows, ids[0]);
    assert_eq!(block.len(), 1);
    assert_eq!(block[0].1.text, "💡 Tip: see Alt here");
    assert!(block[0].1.inline_images.is_empty());
}

#[test]
fn clicks_on_symbol_and_label_map_to_first_byte_after_the_marker() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, "de", &mut caches);
    let (index, _) = block_rows(&rows, ids[0]).remove(0);
    let revision = doc.get_block(&ids[0]).unwrap().revision;
    let click = |col: u16| {
        let (block, line_index, offset) =
            page_visual_row_to_document_position(&rows[index], col, &config).unwrap();
        caches
            .wrap
            .get(block, 40, revision, RenderMode::NonFocusedDisplay)
            .unwrap()
            .visual_pos_to_byte_offset(line_index, offset)
            .unwrap()
    };
    let text_x = 4 + UnicodeWidthStr::width("⚡ Warnung: ") as u16;
    // The bar segment maps like the first text column.
    assert_eq!(click(2), 9);
    assert_eq!(click(3), 9);
    // Symbol, label and the space after the colon.
    assert_eq!(click(4), 9);
    assert_eq!(click(7), 9);
    assert_eq!(click(text_x - 1), 9);
    // Text after the label: raw offsets include the hidden marker.
    assert_eq!(click(text_x), 9);
    assert_eq!(click(text_x + 2), 11);
    assert_eq!(click(text_x + 20), 13);
}

#[test]
fn clicks_in_focused_callout_map_to_raw_offsets() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, _) = render(
        &doc,
        &page,
        &edit(ids[0], 0),
        &config,
        40,
        "de",
        &mut caches,
    );
    let (index, _) = block_rows(&rows, ids[0]).remove(0);
    let revision = doc.get_block(&ids[0]).unwrap().revision;
    let click = |col: u16| {
        let (block, line_index, offset) =
            page_visual_row_to_document_position(&rows[index], col, &config).unwrap();
        caches
            .wrap
            .get(block, 40, revision, RenderMode::FocusedRaw)
            .unwrap()
            .visual_pos_to_byte_offset(line_index, offset)
            .unwrap()
    };
    assert_eq!(click(2), 0);
    assert_eq!(click(3), 0);
    assert_eq!(click(4), 0);
    assert_eq!(click(4 + 9), 9);
    assert_eq!(click(4 + 11), 11);
}

#[test]
fn focused_cursor_and_selection_use_raw_offsets_after_the_bar() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let (rows, cursor) = render(
        &doc,
        &page,
        &edit(ids[0], 11),
        &config,
        40,
        "de",
        &mut caches,
    );
    let (index, _) = block_rows(&rows, ids[0]).remove(0);
    assert_eq!(cursor, Some((index, 11)));
    // The cursor column adds the bullet and the bar segment width.
    let area = Rect::new(0, 0, 40, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.clone(), cursor, true, &config, 0).render(area, &mut buffer);
    assert_eq!(buffer[(4 + 11, index as u16)].symbol(), "x");
    assert_eq!(buffer[(4 + 11, index as u16)].bg, Color::White);

    let mode = EditorMode::Edit {
        cursor: Cursor::new(ids[0], 12),
        char_selection: Some(CharSelection { anchor_offset: 9 }),
    };
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &mode, &config, 40, "de", &mut caches);
    let (_, row) = block_rows(&rows, ids[0]).remove(0);
    assert_eq!(row.text, "WARNING: Text");
    assert!(
        row.spans
            .iter()
            .any(|span| span.start == 9 && span.end == 12),
        "{:?}",
        row.spans
    );
}

#[test]
fn journal_stream_renders_callout_bar_and_label() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = config();
    let mut caches = Caches::new();
    let link_index = crate::core::index::LinkIndex::new();
    let rows = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &SELECT,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            40,
            &config,
            &link_index,
        );
        renderer.set_locale_for_tests("de");
        let blocks = [StreamBlock::content_block(
            ids[0],
            page,
            chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
        )];
        let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        rows
    };
    let area = Rect::new(0, 0, 40, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    StreamViewportWidget::new(rows.clone(), None, false, &config, 0).render(area, &mut buffer);
    let index = rows
        .iter()
        .position(|row| matches!(row, StreamVisualRow::Content(row) if row.block_id == ids[0]))
        .unwrap();
    assert_eq!(line(&buffer, index), "• ▎ ⚡ Warnung: Text");
    assert_eq!(buffer[(2, index as u16)].fg, WARNING);
}

#[test]
fn backlinks_section_renders_callout_bar_and_label() {
    let (mut doc, page, _) = page_with(&["Target"]);
    let source_key = PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    let source = doc.create_block_with_text("NOTE: see [[Callouts]]");
    doc.add_root_block_to_page(&source_key, source);
    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);
    let config = config();
    let mut caches = Caches::new();
    let rows = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &SELECT,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            40,
            &config,
            &link_index,
        );
        renderer.set_locale_for_tests("en");
        let (rows, _, error) = renderer.build_page_visual_rows(Some(&page));
        assert!(!error);
        rows
    };
    let backlink = block_rows(&rows, source);
    assert_eq!(backlink.len(), 1, "{backlink:?}");
    let buffer = paint(&rows, &config, 40);
    assert_eq!(line(&buffer, backlink[0].0), "• ▎ 📝 Note: see Callouts");
}
