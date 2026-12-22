// Numbered lists (`spec/194-numbered-lists.md` §3 and §4).

use super::callout_tests::{Caches, SELECT, block_rows, edit, line, page_with, render};
use super::*;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::view_mode::{
    StreamBlock, TasksOverviewGrouping, TasksOverviewOptions, collect_tasks_overview_projection,
};
use crate::ui::inline_images::build_page_render_commands;
use std::cell::RefCell;
use std::rc::Rc;

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.standard_bullet = "• ".to_string();
    config.collapsed_bullet = "▶ ".to_string();
    config.indent_width = 4;
    config.page_header.enabled = false;
    config
}

fn add_child(doc: &mut Document, parent: BlockId, text: &str) -> BlockId {
    let child = doc.create_block_with_text(text);
    doc.get_block_mut(&parent).unwrap().children.push(child);
    doc.get_block_mut(&child).unwrap().parent = Some(parent);
    child
}

/// A root block that numbers one child per text.
fn numbered(texts: &[&str]) -> (Document, PageKey, BlockId, Vec<BlockId>) {
    let (mut doc, page, roots) = page_with(&["Title\nlist:: numbered"]);
    let items = texts
        .iter()
        .map(|text| add_child(&mut doc, roots[0], text))
        .collect();
    (doc, page, roots[0], items)
}

/// `count` items named `item 1`, `item 2`, …
fn counted(count: usize) -> (Document, PageKey, BlockId, Vec<BlockId>) {
    let texts: Vec<String> = (1..=count).map(|n| format!("item {n}")).collect();
    numbered(&texts.iter().map(String::as_str).collect::<Vec<_>>())
}

fn paint(rows: &[PageVisualRow], config: &VisualConfig, width: u16) -> Buffer {
    let area = Rect::new(0, 0, width, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.to_vec(), None, false, config, 0).render(area, &mut buffer);
    buffer
}

/// Painted non-empty lines.
fn painted(rows: &[PageVisualRow], config: &VisualConfig) -> Vec<String> {
    let buffer = paint(rows, config, 80);
    (0..rows.len())
        .map(|y| line(&buffer, y))
        .filter(|painted| !painted.is_empty())
        .collect()
}

fn select_rows(
    doc: &Document,
    page: &PageKey,
    config: &VisualConfig,
    width: usize,
    caches: &mut Caches,
) -> Vec<PageVisualRow> {
    render(doc, page, &SELECT, config, width, "en", caches).0
}

fn texts_of(rows: &[PageVisualRow], block: BlockId) -> Vec<String> {
    block_rows(rows, block)
        .into_iter()
        .map(|(_, row)| row.text.to_string())
        .collect()
}

fn prefixes(rows: &[PageVisualRow], blocks: &[BlockId]) -> Vec<String> {
    blocks
        .iter()
        .map(|block| block_rows(rows, *block)[0].1.prefix.text().to_string())
        .collect()
}

#[test]
fn children_are_numbered_and_grandchildren_keep_bullets() {
    let (mut doc, page, _, items) = numbered(&["Milk", "Bread"]);
    add_child(&mut doc, items[0], "low fat");
    let config = config();
    let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());

    assert_eq!(
        painted(&rows, &config),
        [
            "• Title",
            "  list:: numbered",
            "    1. Milk",
            "        • low fat",
            "    2. Bread",
        ]
    );
}

#[test]
fn nested_numbered_and_bulleted_lists_count_on_their_own() {
    let (mut doc, page, _, items) = numbered(&["a\nlist:: numbered", "b"]);
    let inner = [
        add_child(&mut doc, items[0], "x"),
        add_child(&mut doc, items[0], "y"),
    ];
    let bulleted = add_child(&mut doc, items[1], "z");
    let config = config();
    let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());

    assert_eq!(prefixes(&rows, &items), ["1. ", "2. "]);
    assert_eq!(prefixes(&rows, &inner), ["1. ", "2. "]);
    assert_eq!(prefixes(&rows, &[bulleted]), ["• "]);
}

#[test]
fn frontmatter_line_numbers_root_blocks_without_counting_properties() {
    let (mut doc, page, ids) = page_with(&["one", "two"]);
    doc.add_property_block(&page, "tags:: x").unwrap();
    doc.add_property_block(&page, "list:: numbered").unwrap();
    let config = config();
    let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());

    assert_eq!(prefixes(&rows, &ids), ["1. ", "2. "]);
    let lines = painted(&rows, &config);
    assert!(lines.contains(&"1. one".to_string()), "{lines:?}");
    assert!(
        lines.iter().any(|line| line == "• list:: numbered"),
        "{lines:?}"
    );
}

#[test]
fn lines_without_effect_stay_visible_and_keep_bullets() {
    for owner in [
        "list:: numbered",
        "Title\nlist:: other",
        "Title\n```\nlist:: numbered\n```",
    ] {
        let (mut doc, page, ids) = page_with(&[owner]);
        let child = add_child(&mut doc, ids[0], "child");
        let config = config();
        let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());

        assert_eq!(prefixes(&rows, &[child]), ["• "], "{owner:?}");
        assert!(
            painted(&rows, &config)
                .iter()
                .any(|line| line.contains("list::")),
            "{owner:?}"
        );
    }
}

#[test]
fn numbers_align_for_nine_ten_and_hundred_items() {
    for (count, first, last) in [
        (9, "1. ", "9. "),
        (10, " 1. ", "10. "),
        (100, "  1. ", "100. "),
    ] {
        let (doc, page, _, items) = counted(count);
        let rows = select_rows(&doc, &page, &config(), 40, &mut Caches::new());

        assert_eq!(
            prefixes(&rows, &[items[0], items[count - 1]]),
            [first, last]
        );
    }
}

#[test]
fn a_collapsed_item_shows_the_marker_without_moving_its_text() {
    let (mut doc, page, _, items) = counted(10);
    add_child(&mut doc, items[9], "hidden");
    doc.get_block_mut(&items[9]).unwrap().collapsed = true;
    let config = config();
    let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());
    let lines = painted(&rows, &config);

    assert!(lines.contains(&"     9. item 9".to_string()), "{lines:?}");
    assert!(lines.contains(&"    10▶ item 10".to_string()), "{lines:?}");
}

#[test]
fn all_kinds_of_content_block_are_numbered() {
    let (doc, page, _, items) = numbered(&[
        "# Heading",
        "TODO task",
        "```rust\nlet a = 1;\n```",
        "NOTE: framed",
        "WARNING: barred",
        "---",
    ]);
    let mut config = config();
    config.callouts.note.border_style = BorderStyle::Single;
    config.callouts.warning.border_style = BorderStyle::None;
    let rows = select_rows(&doc, &page, &config, 40, &mut Caches::new());

    assert_eq!(
        prefixes(&rows, &items),
        ["1. ", "2. ", "3. ", "4. ", "5. ", "6. "]
    );
    let buffer = paint(&rows, &config, 80);
    let first_line = |block| line(&buffer, block_rows(&rows, block)[0].0);
    assert!(first_line(items[1]).starts_with("    2. TODO task"));
    assert!(first_line(items[3]).starts_with("    4. ┌"));
    assert!(first_line(items[4]).starts_with("    5. ▎ "));
    // A horizontal rule has no bullet, but shows its number.
    assert!(first_line(items[5]).starts_with("    6. ──"));
    for block in &items {
        for (_, row) in block_rows(&rows, *block) {
            assert_eq!(row.prefix.width(), 3);
        }
    }
}

/// Exactly fits an unnumbered and a one-digit item at width 12.
const WRAPPING: &str = "abcd efg hi";

#[test]
fn growing_from_nine_to_ten_items_rewraps_all_items_with_a_warm_cache() {
    let (mut doc, page, owner, items) = numbered(&[WRAPPING; 9]);
    let config = config();
    let mut caches = Caches::new();
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(texts_of(&rows, items[0]), [WRAPPING]);

    let tenth = add_child(&mut doc, owner, "last");
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(texts_of(&rows, items[0]), ["abcd efg", "hi"]);

    doc.get_block_mut(&owner).unwrap().children.pop();
    doc.get_block_mut(&tenth).unwrap().parent = None;
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(texts_of(&rows, items[0]), [WRAPPING]);
}

#[test]
fn editing_the_owner_updates_the_items_on_the_next_render() {
    let (mut doc, page, owner, items) = numbered(&[WRAPPING; 10]);
    let config = config();
    let mut caches = Caches::new();
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(texts_of(&rows, items[0]).len(), 2);

    let block = doc.get_block_mut(&owner).unwrap();
    let length = block.text_len_bytes();
    block.delete_text("Title".len(), length);
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(prefixes(&rows, &items[..1]), ["• "]);
    assert_eq!(texts_of(&rows, items[0]), [WRAPPING]);

    doc.get_block_mut(&owner)
        .unwrap()
        .insert_text("Title".len(), "\nlist:: numbered");
    let rows = select_rows(&doc, &page, &config, 12, &mut caches);
    assert_eq!(prefixes(&rows, &items[..1]), [" 1. "]);
    assert_eq!(texts_of(&rows, items[0]).len(), 2);
}

#[test]
fn vertical_cursor_movement_uses_the_wrap_width_of_the_item() {
    let (doc, _, owner, items) = numbered(&[WRAPPING; 9]);
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, Cursor::new(items[0], 0), link_index, 500);
    executor.set_wrap_width(12);
    let move_cursor = |executor: &mut CommandExecutor, command| {
        assert!(executor.execute(command).success);
        let mode = executor.editor_mode();
        let cursor = mode.cursor().unwrap();
        (cursor.block_id, cursor.byte_offset)
    };

    // One row: Down leaves the block and fills the cache.
    assert_eq!(move_cursor(&mut executor, Command::MoveDown), (items[1], 0));
    assert_eq!(move_cursor(&mut executor, Command::MoveUp), (items[0], 0));

    add_child(&mut executor.document, owner, "last");
    assert_eq!(move_cursor(&mut executor, Command::MoveDown), (items[0], 9));
}

#[test]
fn a_callout_item_takes_both_insets_in_rendering_and_cursor_movement() {
    let (doc, page, _, items) = numbered(&["WARNING: abc def ghi"]);
    let config = config();
    let rows = render(
        &doc,
        &page,
        &edit(items[0], 0),
        &config,
        18,
        "en",
        &mut Caches::new(),
    )
    .0;
    // The bar takes two columns and the number one more than the bullet.
    assert_eq!(texts_of(&rows, items[0]), ["WARNING: abc", "def ghi"]);

    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, Cursor::new(items[0], 0), link_index, 500);
    executor.set_wrap_width(18);
    assert!(executor.execute(Command::MoveDown).success);
    let mode = executor.editor_mode();
    assert_eq!(mode.cursor().unwrap().byte_offset, "WARNING: abc ".len());
}

#[test]
fn indent_and_outdent_renumber_without_changing_other_text() {
    let (doc, page, _, items) = numbered(&["a", "b", "c"]);
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, Cursor::new(items[1], 0), link_index, 500);
    let config = config();
    let mut caches = Caches::new();

    assert!(executor.execute(Command::Indent).success);
    let rows = select_rows(&executor.document, &page, &config, 40, &mut caches);
    assert_eq!(prefixes(&rows, &items), ["1. ", "• ", "2. "]);

    assert!(executor.execute(Command::Outdent).success);
    let rows = select_rows(&executor.document, &page, &config, 40, &mut caches);
    assert_eq!(prefixes(&rows, &items), ["1. ", "2. ", "3. "]);
    for (item, text) in items.iter().zip(["a", "b", "c"]) {
        let block = executor.document.get_block(item).unwrap();
        assert_eq!(block.text_content(), text);
    }
}

#[test]
fn clicks_on_a_wrapped_item_with_wide_characters_hit_the_painted_character() {
    let text = "日本語 漢字テキスト 表示";
    let (doc, page, _, items) = numbered(&[text; 10]);
    let config = config();
    let mut caches = Caches::new();
    let rows = select_rows(&doc, &page, &config, 14, &mut caches);
    let buffer = paint(&rows, &config, 40);
    // The application turns a clicked cell into a text offset with the
    // cached wrapped rows of the block.
    let revision = doc.get_block(&items[0]).unwrap().revision;
    let wrapped = caches
        .wrap
        .get(items[0], 14, revision, RenderMode::NonFocusedDisplay)
        .unwrap();
    let item_rows = block_rows(&rows, items[0]);
    assert!(item_rows.len() > 1);

    // Indentation of four cells and the prefix " 1. ".
    let text_column = 8;
    // Text wraps at twelve of the fourteen columns.
    assert!(item_rows.iter().all(|(_, row)| row.text.width() <= 12));
    for (index, row) in item_rows
        .into_iter()
        .filter(|(_, row)| row.text.chars().count() > 1)
    {
        let (clicked, visual_line, column) =
            page_visual_row_to_document_position(&rows[index], text_column + 2, &config).unwrap();
        let offset = wrapped
            .visual_pos_to_byte_offset(visual_line, column)
            .unwrap();
        // The first wide character takes two cells.
        let expected = row.text.chars().nth(1).unwrap();
        assert_eq!(clicked, items[0]);
        assert_eq!(text[offset..].chars().next(), Some(expected), "{row:?}");
        assert_eq!(
            buffer[(text_column + 2, index as u16)].symbol(),
            expected.to_string()
        );
    }
}

#[test]
fn journal_stream_shows_source_numbers_and_maps_the_wider_prefix() {
    let (doc, page, _, items) = numbered(&[
        "first",
        "DONE Review\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    ]);
    let mut config = config();
    config.standard_bullet = "- ".to_string();
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let mode = edit(items[1], 3);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
    let blocks: Vec<_> = items
        .iter()
        .map(|id| StreamBlock::content_block(*id, page.clone(), date))
        .collect();
    let (rows, cursor) = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            40,
            &config,
            &link_index,
        );
        renderer.set_locale_for_tests("en");
        let (rows, cursor, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        (rows, cursor)
    };
    let area = Rect::new(0, 0, 40, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    StreamViewportWidget::new(rows.clone(), cursor, false, &config, 0).render(area, &mut buffer);
    let mut with_cursor = Buffer::empty(area);
    StreamViewportWidget::new(rows.clone(), cursor, true, &config, 0)
        .render(area, &mut with_cursor);

    let content: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            StreamVisualRow::Content(row) if row.block_id == items[1] => Some((index, row)),
            _ => None,
        })
        .collect();
    let (task_line, _) = content[0];
    let (duration_line, duration) = content
        .iter()
        .find(|(_, row)| row.kind == VisualRowKind::DerivedDuration)
        .unwrap();
    // The focus connector of the parent takes the indentation.
    assert!(line(&buffer, task_line).contains("2. DONE Review"));
    assert_eq!(
        line(&buffer, *duration_line),
        format!("       {}", duration.text)
    );

    // Cursor on the fourth character, behind four cells of indentation and
    // three of the number.
    let changed: Vec<_> = (0..area.width)
        .filter(|x| with_cursor[(*x, task_line as u16)] != buffer[(*x, task_line as u16)])
        .collect();
    assert_eq!(changed, [10]);
    let (clicked, _, offset) =
        stream_visual_row_to_document_position(&rows[task_line], 10, &config).unwrap();
    assert_eq!((clicked, offset), (items[1], 3));
}

#[test]
fn an_inline_image_starts_behind_the_number() {
    let workspace = tempfile::tempdir().unwrap();
    image::DynamicImage::new_rgba8(20, 20)
        .save(workspace.path().join("picture.png"))
        .unwrap();
    let (doc, page, _, _) = numbered(&["![alt](picture.png)"; 10]);
    let config = config();
    let link_index = crate::core::index::LinkIndex::new();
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
        renderer.set_inline_images_active(true);
        renderer.set_inline_image_workspace_dir(workspace.path());
        renderer.set_inline_image_cell_size((10, 10));
        renderer.build_page_visual_rows(Some(&page)).0
    };
    let commands = build_page_render_commands(
        &rows,
        0,
        Rect::new(0, 0, 40, rows.len() as u16),
        &config,
        &doc,
        workspace.path(),
        &mut Default::default(),
    );

    assert_eq!(commands.len(), 10);
    assert!(commands.iter().all(|command| command.x == 8));
}

#[test]
fn backlinks_show_source_numbers() {
    let (mut doc, page, _) = page_with(&["Target"]);
    let source_key = PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    for text in ["plain", "see [[Callouts]]"] {
        let id = doc.create_block_with_text(text);
        doc.add_root_block_to_page(&source_key, id);
    }
    doc.add_property_block(&source_key, "list:: numbered")
        .unwrap();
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
        renderer.build_page_visual_rows(Some(&page)).0
    };
    let lines = painted(&rows, &config);

    assert!(
        lines.iter().any(|line| line == "2. see Callouts"),
        "{lines:?}"
    );
}

#[test]
fn the_excerpt_root_keeps_its_source_number() {
    let (doc, page, _, items) = numbered(&["first", "second"]);
    let config = config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    caches.viewport.set_focus(items[1]);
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
        renderer
            .build_block_excerpt_visual_rows(&page, items[1], "Excerpt")
            .0
    };

    assert_eq!(painted(&rows, &config), ["2. second"]);
}

#[test]
fn cockpit_task_rows_keep_bullets_and_child_rows_show_numbers() {
    let (mut doc, _, _, items) = numbered(&["TODO first\nlist:: numbered", "TODO second"]);
    add_child(&mut doc, items[0], "step one");
    add_child(&mut doc, items[0], "step two");
    let config = config();
    let projection = collect_tasks_overview_projection(
        &doc,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::SourcePage,
            show_completed: true,
            reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
        },
    );
    // Table layout and compact layout.
    for width in [80, 24] {
        let link_index = crate::core::index::LinkIndex::new();
        let mut caches = Caches::new();
        let rows = {
            let mut renderer = ViewportRenderer::new(
                &doc,
                &SELECT,
                &mut caches.wrap,
                &mut caches.format,
                &mut caches.highlight,
                &mut caches.viewport,
                width,
                &config,
                &link_index,
            );
            renderer
                .build_tasks_overview_visual_rows("Tasks", &projection)
                .0
        };
        let lines = painted(&rows, &config);
        let has = |needle: &str| lines.iter().any(|line| line.contains(needle));

        assert!(has("• "), "{lines:?}");
        assert!(!has("2. second"), "{lines:?}");
        assert!(!has("1. first"), "{lines:?}");
        assert!(has("1. step one"), "{lines:?}");
        assert!(has("2. step two"), "{lines:?}");
    }
}

#[test]
fn the_focus_connector_never_overwrites_a_number_at_indent_width_one() {
    let (doc, page, _, items) = numbered(&["first", "second"]);
    let mut config = config();
    config.indent_width = 1;
    let rows = render(
        &doc,
        &page,
        &edit(items[0], 0),
        &config,
        40,
        "en",
        &mut Caches::new(),
    )
    .0;
    let buffer = paint(&rows, &config, 40);
    let first = line(&buffer, block_rows(&rows, items[0])[0].0);

    assert_eq!(first, "╰1. first");
}

#[test]
fn a_rule_in_a_cockpit_child_subtree_stays_in_the_task_column() {
    let (mut doc, _, _, items) = numbered(&["TODO first\nlist:: numbered"]);
    add_child(&mut doc, items[0], "step");
    add_child(&mut doc, items[0], "---");
    let config = config();
    let projection = collect_tasks_overview_projection(
        &doc,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::SourcePage,
            show_completed: true,
            reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
        },
    );
    // Table layout and compact layout.
    for width in [80, 24] {
        let link_index = crate::core::index::LinkIndex::new();
        let mut caches = Caches::new();
        let rows = {
            let mut renderer = ViewportRenderer::new(
                &doc,
                &SELECT,
                &mut caches.wrap,
                &mut caches.format,
                &mut caches.highlight,
                &mut caches.viewport,
                width,
                &config,
                &link_index,
            );
            renderer
                .build_tasks_overview_visual_rows("Tasks", &projection)
                .0
        };
        let lines = painted(&rows, &config);
        let column = |needle: &str| {
            lines
                .iter()
                .find_map(|line| line.find(needle).map(|at| line[..at].width()))
                .unwrap_or_else(|| panic!("{needle:?} missing in {lines:?}"))
        };

        assert_eq!(column("2. ─"), column("1. step"), "{lines:?}");
    }
}

/// Texts of the code or frame content rows of a block.
fn content_texts(rows: &[PageVisualRow], block: BlockId) -> Vec<String> {
    block_rows(rows, block)
        .into_iter()
        .filter(|(_, row)| row.code_block_role == Some(CodeBlockRole::Content))
        .map(|(_, row)| row.text.to_string())
        .collect()
}

#[test]
fn a_numbered_code_block_takes_the_number_and_its_decoration() {
    let code = "```\nabcdefghijklmnopqrst\n```";
    let (doc, page, _, items) = numbered(&[code; 10]);
    let mut config = config();
    config.code_block.border_style = BorderStyle::Single;
    config.code_block.show_line_numbers = false;
    let rows = select_rows(&doc, &page, &config, 20, &mut Caches::new());

    // Twenty columns less four for the border and two for " 1. ".
    assert_eq!(content_texts(&rows, items[0]), ["abcdefghijklmn", "opqrst"]);
}

#[test]
fn a_numbered_framed_callout_takes_the_number_and_its_frame() {
    let (doc, page, _, items) = numbered(&["NOTE: abcdefghijklmnopqrst"; 10]);
    let mut config = config();
    config.callouts.note.border_style = BorderStyle::Single;
    let rows = select_rows(&doc, &page, &config, 20, &mut Caches::new());

    assert_eq!(content_texts(&rows, items[0]), ["abcdefghijklmn", "opqrst"]);
}
