// Framed callout rendering (`spec/60-content-formatting.md` §3.4B.3): header row
// with symbol and label, content rows inside borders, footer row, viewport
// clipping, blank rows, and offset mapping.

use super::callout_tests::{
    Caches, SELECT, block_rows, edit, line, page_with, render as render_page,
};
use super::*;
use crate::core::config::CalloutsConfig;
use crate::core::view_mode::StreamBlock;

const WARNING: Color = Color::Rgb(230, 180, 60);

/// Config with framed warning and note callouts and no symbols, so the
/// painted frame has only single-width cells.
fn framed(style: BorderStyle) -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.callouts = CalloutsConfig::default();
    for kind in [&mut config.callouts.warning, &mut config.callouts.note] {
        kind.border_style = style;
        kind.symbol = String::new();
    }
    config
}

fn render(
    doc: &Document,
    page: &PageKey,
    mode: &EditorMode,
    config: &VisualConfig,
    width: usize,
    caches: &mut Caches,
) -> (Vec<PageVisualRow>, Option<(usize, usize)>) {
    render_page(doc, page, mode, config, width, "en", caches)
}

/// Paint `rows` into a `width` x `height` area starting at `scroll`.
fn paint_at(
    rows: &[PageVisualRow],
    cursor: Option<(usize, usize)>,
    config: &VisualConfig,
    width: u16,
    height: u16,
    scroll: usize,
) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.to_vec(), cursor, cursor.is_some(), config, scroll)
        .render(area, &mut buffer);
    buffer
}

fn painted(
    rows: &[PageVisualRow],
    config: &VisualConfig,
    width: u16,
    block: BlockId,
) -> Vec<String> {
    let buffer = paint_at(rows, None, config, width, rows.len() as u16, 0);
    block_rows(rows, block)
        .into_iter()
        .map(|(index, _)| line(&buffer, index))
        .collect()
}

#[test]
fn each_border_style_frames_the_callout_with_its_glyphs() {
    let glyphs = [
        (BorderStyle::Single, ['┌', '┐', '└', '┘', '─', '│']),
        (BorderStyle::Double, ['╔', '╗', '╚', '╝', '═', '║']),
        (BorderStyle::Rounded, ['╭', '╮', '╰', '╯', '─', '│']),
    ];
    for (style, [tl, tr, bl, br, h, v]) in glyphs {
        let (doc, page, ids) = page_with(&["WARNING: Text"]);
        let config = framed(style);
        let mut caches = Caches::new();
        let (rows, _) = render(&doc, &page, &SELECT, &config, 40, &mut caches);

        // Bullet column "• " on the header row only; frame is 38 columns wide.
        let header = format!("• {tl}{h} Warning {}{tr}", h.to_string().repeat(26));
        let content = format!("  {v} Text{} {v}", " ".repeat(30));
        let footer = format!("  {bl}{}{br}", h.to_string().repeat(36));
        assert_eq!(
            painted(&rows, &config, 40, ids[0]),
            [header, content, footer],
            "{style:?}"
        );
    }
}

#[test]
fn frame_glyphs_and_label_use_the_callout_colour() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let mut config = framed(BorderStyle::Rounded);
    config.callouts.warning.symbol = "!".to_string();
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, &mut caches);
    let buffer = paint_at(&rows, None, &config, 40, rows.len() as u16, 0);
    let indexes: Vec<usize> = block_rows(&rows, ids[0]).iter().map(|r| r.0).collect();
    let (header, content, footer) = (indexes[0] as u16, indexes[1] as u16, indexes[2] as u16);

    assert_eq!(
        line(&buffer, header as usize),
        format!("• ╭─ ! Warning {}╮", "─".repeat(24))
    );
    assert_eq!(buffer[(2, header)].fg, WARNING);
    assert_eq!(buffer[(5, header)].symbol(), "!");
    assert_eq!(buffer[(5, header)].fg, WARNING);
    assert!(buffer[(5, header)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(2, content)].fg, WARNING);
    assert_eq!(buffer[(39, content)].fg, WARNING);
    assert_eq!(buffer[(2, footer)].fg, WARNING);
    // The bullet column shows no bar on any row.
    for y in [header, content, footer] {
        assert_ne!(buffer[(0, y)].symbol(), "▎");
    }
}

#[test]
fn header_rows_follow_the_locale_and_a_configured_label() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let mut config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    let (rows, _) = render_page(&doc, &page, &SELECT, &config, 40, "de", &mut caches);
    assert!(painted(&rows, &config, 40, ids[0])[0].starts_with("• ┌─ Warnung ─"));

    config.callouts.warning.label = Some("Achtung".to_string());
    let mut caches = Caches::new();
    let (rows, _) = render_page(&doc, &page, &SELECT, &config, 40, "de", &mut caches);
    assert!(painted(&rows, &config, 40, ids[0])[0].starts_with("• ┌─ Achtung ─"));
}

#[test]
fn focused_framed_callout_keeps_the_frame_and_shows_the_raw_text() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    let (rows, cursor) = render(&doc, &page, &edit(ids[0], 11), &config, 40, &mut caches);

    let lines = painted(&rows, &config, 40, ids[0]);
    assert_eq!(lines.len(), 3);
    assert!(lines[0].starts_with("• ┌─ Warning ─"), "{lines:?}");
    assert_eq!(lines[1], format!("  │ WARNING: Text{} │", " ".repeat(21)));
    assert_eq!(lines[2], format!("  └{}┘", "─".repeat(36)));

    // The cursor column skips border and padding of the frame.
    let content_index = block_rows(&rows, ids[0])[1].0;
    assert_eq!(cursor, Some((content_index, 11)));
    let buffer = paint_at(&rows, cursor, &config, 40, rows.len() as u16, 0);
    assert_eq!(buffer[(2 + 2 + 11, content_index as u16)].symbol(), "x");
    assert_eq!(buffer[(2 + 2 + 11, content_index as u16)].bg, Color::White);
}

#[test]
fn wrapped_framed_callout_keeps_every_row_inside_the_frame() {
    for mode_focused in [false, true] {
        let (doc, page, ids) = page_with(&["NOTE: aaaa bbbb cccc dddd eeee"]);
        let config = framed(BorderStyle::Single);
        let mut caches = Caches::new();
        let mode = if mode_focused {
            edit(ids[0], 0)
        } else {
            SELECT
        };
        // The wrap width leaves the two bullet-column cells out, like the
        // viewport wrap margin of the application.
        let (rows, _) = render(&doc, &page, &mode, &config, 22, &mut caches);
        let lines = painted(&rows, &config, 24, ids[0]);

        assert_eq!(lines.len(), 4, "{lines:?}");
        for line in &lines {
            assert_eq!(UnicodeWidthStr::width(line.as_str()), 24, "{line:?}");
        }
        assert!(lines[0].starts_with("• ┌─ Note ─"));
        assert!(lines[1].starts_with("  │ "));
        assert!(lines[2].starts_with("  │ "));
        assert!(lines[1].ends_with(" │") && lines[2].ends_with(" │"));
        assert!(lines[3].starts_with("  └"));
        let text = if mode_focused {
            "NOTE: aaaa bbbb cccc dddd eeee"
        } else {
            "aaaa bbbb cccc dddd eeee"
        };
        let joined: String = lines[1..3]
            .iter()
            .map(|line| line.trim_start_matches("  │ ").trim_end_matches([' ', '│']))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(joined, text, "{lines:?}");
    }
}

#[test]
fn clipped_header_or_footer_keeps_the_frame_on_visible_content_rows() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, &mut caches);
    let first = block_rows(&rows, ids[0])[0].0;
    let content = format!("  │ Text{} │", " ".repeat(30));

    // Without the header the first visible row shows the block bullet, as
    // for any block cut at the viewport edge; the frame itself stays whole.
    let after_bullet = |buffer: &Buffer| line(buffer, 0).chars().skip(2).collect::<String>();
    let frame_body: String = content.chars().skip(2).collect();

    // Header scrolled out: the content row and the footer remain.
    let buffer = paint_at(&rows, None, &config, 40, 2, first + 1);
    assert_eq!(after_bullet(&buffer), frame_body);
    assert!(line(&buffer, 1).starts_with("  └"));

    // Footer cut off: header and content row remain.
    let buffer = paint_at(&rows, None, &config, 40, 2, first);
    assert!(line(&buffer, 0).starts_with("• ┌─ Warning"));
    assert_eq!(line(&buffer, 1), content);

    // Only the content row visible: the full frame geometry stays.
    let buffer = paint_at(&rows, None, &config, 40, 1, first + 1);
    assert_eq!(after_bullet(&buffer), frame_body);
}

#[test]
fn framed_callout_adds_only_header_and_footer_rows_and_keeps_a_following_empty_block() {
    let texts = ["WARNING: Text", ""];
    let (doc, page, ids) = page_with(&texts);
    let bar = {
        let mut config = framed(BorderStyle::None);
        config.callouts.warning.border_style = BorderStyle::None;
        config
    };
    let mut caches = Caches::new();
    let (bar_rows, _) = render(&doc, &page, &SELECT, &bar, 40, &mut caches);

    let config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, &mut caches);

    assert_eq!(rows.len(), bar_rows.len() + 2);
    let callout = block_rows(&rows, ids[0]);
    let empty = block_rows(&rows, ids[1]);
    assert_eq!(callout.len(), 3);
    assert_eq!(empty.len(), 1, "{empty:?}");
    // The empty block follows the footer directly and keeps its own row.
    assert_eq!(empty[0].0, callout[2].0 + 1);
    assert_eq!(empty[0].1.text, "");
}

#[test]
fn clicks_inside_a_framed_callout_map_to_raw_offsets_in_both_focus_modes() {
    let (doc, page, ids) = page_with(&["NOTE: Text"]);
    let config = framed(BorderStyle::Single);
    let revision = doc.get_block(&ids[0]).unwrap().revision;

    // Non-focused: the marker is hidden, "Text" starts after bullet column,
    // border and padding.
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &SELECT, &config, 40, &mut caches);
    let content = block_rows(&rows, ids[0])[1].0;
    let click = |col: u16, mode: RenderMode, rows: &[PageVisualRow], caches: &Caches| {
        let (block, line_index, offset) =
            page_visual_row_to_document_position(&rows[content], col, &config).unwrap();
        caches
            .wrap
            .get(block, 40, revision, mode)
            .expect("wrapped block is cached under the viewport width")
            .visual_pos_to_byte_offset(line_index, offset)
            .unwrap()
    };
    assert_eq!(click(4, RenderMode::NonFocusedDisplay, &rows, &caches), 6);
    assert_eq!(click(6, RenderMode::NonFocusedDisplay, &rows, &caches), 8);
    assert_eq!(click(30, RenderMode::NonFocusedDisplay, &rows, &caches), 10);
    // Bullet column, border and padding map to the start of the text.
    assert_eq!(click(1, RenderMode::NonFocusedDisplay, &rows, &caches), 6);
    assert_eq!(click(2, RenderMode::NonFocusedDisplay, &rows, &caches), 6);

    // Focused: raw text including the marker.
    let mut caches = Caches::new();
    let (rows, _) = render(&doc, &page, &edit(ids[0], 0), &config, 40, &mut caches);
    assert_eq!(click(4, RenderMode::FocusedRaw, &rows, &caches), 0);
    assert_eq!(click(4 + 6, RenderMode::FocusedRaw, &rows, &caches), 6);
    assert_eq!(click(4 + 8, RenderMode::FocusedRaw, &rows, &caches), 8);
}

#[test]
fn journal_stream_renders_the_frame() {
    let (doc, page, ids) = page_with(&["WARNING: Text"]);
    let config = framed(BorderStyle::Rounded);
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
        renderer.set_locale_for_tests("en");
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
    let first = rows
        .iter()
        .position(|row| matches!(row, StreamVisualRow::Content(row) if row.block_id == ids[0]))
        .unwrap();
    assert!(line(&buffer, first).starts_with("• ╭─ Warning ─"));
    assert_eq!(
        line(&buffer, first + 1),
        format!("  │ Text{} │", " ".repeat(30))
    );
    assert!(line(&buffer, first + 2).starts_with("  ╰"));
    assert_eq!(buffer[(2, first as u16)].fg, WARNING);
}

#[test]
fn backlinks_section_renders_the_frame() {
    let (mut doc, page, _) = page_with(&["Target"]);
    let source_key = PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    let source = doc.create_block_with_text("NOTE: see [[Callouts]]");
    doc.add_root_block_to_page(&source_key, source);
    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);
    let config = framed(BorderStyle::Single);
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
    let lines = painted(&rows, &config, 40, source);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("┌─ Note ─"), "{lines:?}");
    assert!(lines[1].contains("│ see Callouts"), "{lines:?}");
    assert!(lines[2].contains('└'), "{lines:?}");
}

fn connector_kinds(row: &VisualRow) -> Vec<String> {
    row.parent_focus_connector
        .iter()
        .map(|c| format!("{:?}", c.kind))
        .collect()
}

#[test]
fn focused_framed_child_gets_the_connector_corner_on_its_header_row() {
    let mut doc = Document::new();
    doc.get_or_create_page("Callouts".to_string());
    let page = PageKey::from_name("Callouts");
    let parent = doc.create_block_with_text("parent");
    doc.add_root_block_to_page(&page, parent);
    let child = doc.create_block_with_text("NOTE: Text");
    doc.set_parent(&child, Some(parent));
    let config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    caches.viewport.set_focus(child);
    let (rows, _) = render(&doc, &page, &edit(child, 0), &config, 40, &mut caches);
    let rows = block_rows(&rows, child);

    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].1.code_block_role, Some(CodeBlockRole::Header));
    assert_eq!(connector_kinds(&rows[0].1), ["Corner"]);
    assert!(connector_kinds(&rows[1].1).is_empty());
    assert!(connector_kinds(&rows[2].1).is_empty());
}

#[test]
fn framed_parent_of_the_focused_child_bridges_from_the_first_content_row() {
    let mut doc = Document::new();
    doc.get_or_create_page("Callouts".to_string());
    let page = PageKey::from_name("Callouts");
    let parent = doc.create_block_with_text("NOTE: Text");
    doc.add_root_block_to_page(&page, parent);
    let child = doc.create_block_with_text("child");
    doc.set_parent(&child, Some(parent));
    let config = framed(BorderStyle::Single);
    let mut caches = Caches::new();
    caches.viewport.set_focus(child);
    let (rows, _) = render(&doc, &page, &edit(child, 0), &config, 40, &mut caches);
    let parent_rows = block_rows(&rows, parent);

    assert_eq!(parent_rows.len(), 3);
    // The bullet stays free of a connector; content and footer continue it.
    assert!(connector_kinds(&parent_rows[0].1).is_empty());
    assert_eq!(connector_kinds(&parent_rows[1].1), ["Vertical"]);
    assert_eq!(connector_kinds(&parent_rows[2].1), ["Vertical"]);
    let child_rows = block_rows(&rows, child);
    assert_eq!(connector_kinds(&child_rows[0].1), ["Corner"]);
}
