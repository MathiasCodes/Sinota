// Block prefix carried by the visual row (`spec/40-rendering-pipeline.md`
// §4.8): drawing, cursor column, click mapping and duration rows follow the
// width of the configured bullets.

use super::callout_tests::{Caches, SELECT, block_rows, edit, line, page_with, render};
use super::*;

const WIDTH: u16 = 20;

/// Bullets of different widths.
fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.standard_bullet = "- ".to_string();
    config.collapsed_bullet = ">>> ".to_string();
    config.indent_width = 2;
    config.page_header.enabled = false;
    config
}

fn paint(
    rows: &[PageVisualRow],
    cursor: Option<(usize, usize)>,
    show_cursor: bool,
    config: &VisualConfig,
    width: u16,
) -> Buffer {
    let area = Rect::new(0, 0, width, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.to_vec(), cursor, show_cursor, config, 0)
        .render(area, &mut buffer);
    buffer
}

/// Screen column and row of the painted cursor.
fn cursor_cell(
    rows: &[PageVisualRow],
    cursor: Option<(usize, usize)>,
    config: &VisualConfig,
) -> (u16, u16) {
    let without = paint(rows, cursor, false, config, WIDTH);
    let with = paint(rows, cursor, true, config, WIDTH);
    let changed: Vec<_> = (0..with.area.height)
        .flat_map(|y| (0..with.area.width).map(move |x| (x, y)))
        .filter(|&position| with[position] != without[position])
        .collect();
    assert_eq!(changed.len(), 1, "exactly the cursor cell differs");
    changed[0]
}

/// A collapsed block with a hidden child, then an expanded block with a child.
fn collapsed_and_expanded() -> (Document, PageKey, Vec<BlockId>) {
    let (mut doc, page, mut ids) = page_with(&["collapsed words that wrap over rows", "expanded"]);
    for (parent, text) in [(ids[0], "hidden"), (ids[1], "child")] {
        let child = doc.create_block_with_text(text);
        doc.get_block_mut(&parent).unwrap().children.push(child);
        doc.get_block_mut(&child).unwrap().parent = Some(parent);
        ids.push(child);
    }
    doc.get_block_mut(&ids[0]).unwrap().collapsed = true;
    (doc, page, ids)
}

#[test]
fn drawing_uses_the_prefix_width_of_each_block() {
    let (doc, page, _) = collapsed_and_expanded();
    let config = config();
    let (rows, _) = render(
        &doc,
        &page,
        &SELECT,
        &config,
        usize::from(WIDTH),
        "en",
        &mut Caches::new(),
    );
    let buffer = paint(&rows, None, false, &config, WIDTH + 4);
    let lines: Vec<_> = (0..rows.len())
        .map(|y| line(&buffer, y))
        .filter(|painted| !painted.is_empty())
        .collect();

    assert_eq!(
        lines,
        [
            ">>> collapsed words that",
            "    wrap over rows",
            "- expanded",
            "  - child",
        ]
    );
}

#[test]
fn cursor_column_follows_the_prefix_of_each_block() {
    let (doc, page, ids) = collapsed_and_expanded();
    let config = config();
    for (block, prefix_column) in [(ids[0], 4), (ids[1], 2), (ids[3], 4)] {
        let mode = edit(block, 3);
        let (rows, cursor) = render(
            &doc,
            &page,
            &mode,
            &config,
            usize::from(WIDTH),
            "en",
            &mut Caches::new(),
        );
        let (row_index, _) = block_rows(&rows, block)[0].clone();

        assert_eq!(
            cursor_cell(&rows, cursor, &config),
            (prefix_column + 3, row_index as u16)
        );
    }
}

#[test]
fn click_column_follows_the_prefix_of_each_block() {
    let (doc, page, ids) = collapsed_and_expanded();
    let config = config();
    let (rows, _) = render(
        &doc,
        &page,
        &SELECT,
        &config,
        usize::from(WIDTH),
        "en",
        &mut Caches::new(),
    );
    for (block, prefix_column) in [(ids[0], 4), (ids[1], 2), (ids[3], 4)] {
        for (index, _) in block_rows(&rows, block) {
            for offset in [0, 3] {
                let (clicked, _, column) = page_visual_row_to_document_position(
                    &rows[index],
                    prefix_column + offset,
                    &config,
                )
                .unwrap();

                assert_eq!((clicked, column), (block, usize::from(offset)));
            }
        }
    }
}

#[test]
fn duration_rows_use_the_width_of_a_wide_bullet() {
    let (doc, page, ids) =
        page_with(&["DONE Review\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00"]);
    let mut config = config();
    config.standard_bullet = ">>>>> ".to_string();
    let width = 14;
    let (rows, _) = render(
        &doc,
        &page,
        &SELECT,
        &config,
        width,
        "en",
        &mut Caches::new(),
    );
    let buffer = paint(&rows, None, false, &config, width as u16);
    let durations: Vec<_> = block_rows(&rows, ids[0])
        .into_iter()
        .filter(|(_, row)| row.kind == VisualRowKind::DerivedDuration)
        .collect();

    assert!(durations.len() > 1, "wraps in the remaining eight cells");
    for (index, row) in durations {
        assert!(row.text.width() <= width - 6);
        assert_eq!(line(&buffer, index), format!("      {}", row.text));
    }
}
