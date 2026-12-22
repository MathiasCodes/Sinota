// The numbering line a non-focused block does not show
// (`spec/194-numbered-lists.md` §4.3, NL-6 and NL-7).

use super::callout_tests::{Caches, SELECT, block_rows, edit, line, page_with, render};
use super::*;
use crate::core::commands::Command;
use crate::core::commands::types::TableRowSelection;
use crate::core::config::CalloutsConfig;
use crate::core::view_mode::{
    StreamBlock, TasksOverviewGrouping, TasksOverviewOptions, ViewMode,
    collect_tasks_overview_projection,
};
use crate::ui::page_search::PageSearchState;
use crate::ui::test_utils::{render_page_to_buffer_with_search, setup_page_with_blocks};

const LINE: &str = "list:: numbered";

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.callouts = CalloutsConfig::default();
    config.page_header.enabled = false;
    config.table.outer_border = true;
    config
}

fn paint(rows: &[PageVisualRow], config: &VisualConfig) -> Buffer {
    let area = Rect::new(0, 0, 60, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    PageViewportWidget::new(rows.to_vec(), None, false, config, 0).render(area, &mut buffer);
    buffer
}

fn painted(rows: &[PageVisualRow], config: &VisualConfig) -> Vec<String> {
    let buffer = paint(rows, config);
    (0..rows.len()).map(|y| line(&buffer, y)).collect()
}

/// Screen of a page with one block per text. The second block is focused when
/// `focused`, otherwise nothing is.
fn screen(texts: &[&str], focused: bool, caches: &mut Caches) -> Buffer {
    let (doc, page, ids) = page_with(texts);
    let config = config();
    let mode = if focused { edit(ids[1], 0) } else { SELECT };
    let (rows, _) = render(&doc, &page, &mode, &config, 60, "en", caches);
    paint(&rows, &config)
}

/// `text` with the numbering line before its logical line `index`.
fn with_line(text: &str, index: usize) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    lines.insert(index, LINE);
    lines.join("\n")
}

const BLOCKS: &[&str] = &[
    "plain\nsecond",
    "# Heading\nbody",
    "> quoted\n> more",
    "---",
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "intro\n```rust\nlet a = 1;\n```\noutro",
    "intro\n```mermaid\ngraph TD; A-->B\n```",
    "WARNING: careful\nmore",
    "TODO task **bold**\ntail",
    "{{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}",
];

#[test]
fn a_block_renders_as_if_the_numbering_line_were_absent() {
    for block in BLOCKS {
        let line_count = block.split('\n').count();
        // Behind the last line and between the others. Inside a fence the
        // line has no effect, and a quote or a query around it is not at
        // stake here.
        for index in 1..=line_count {
            let text = with_line(block, index);
            if crate::core::format::effective_numbering_line(&text).is_none() {
                continue;
            }
            let other = "other";
            assert_eq!(
                screen(&[&text, other], false, &mut Caches::new()),
                screen(&[block, other], false, &mut Caches::new()),
                "{text:?}"
            );
            // While another block is edited.
            assert_eq!(
                screen(&[&text, other], true, &mut Caches::new()),
                screen(&[block, other], true, &mut Caches::new()),
                "{text:?}"
            );
        }
    }
}

#[test]
fn only_the_effective_line_is_hidden() {
    let config = config();
    for (text, expected) in [
        (
            "a\nlist:: numbered\nlist:: numbered",
            &["a", "list:: numbered"][..],
        ),
        (
            "a\nlist:: other\nLIST:: Numbered\nb",
            &["a", "list:: other", "b"],
        ),
        ("a\nlist:: other", &["a", "list:: other"]),
        (
            "a\nlist:: numbered\nlist:: other",
            &["a", "list:: numbered", "list:: other"],
        ),
        ("list:: numbered", &["list:: numbered"]),
    ] {
        let (doc, page, ids) = page_with(&[text]);
        let (rows, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut Caches::new());
        let shown: Vec<_> = block_rows(&rows, ids[0])
            .into_iter()
            .map(|(_, row)| row.text.to_string())
            .collect();
        assert_eq!(shown, expected, "{text:?}");
    }

    let fenced = "a\n```\nlist:: numbered\n```";
    let screen = screen(&[fenced], false, &mut Caches::new());
    assert!((0..screen.area.height).any(|y| line(&screen, usize::from(y)).contains(LINE)));
}

#[test]
fn the_edited_block_shows_its_raw_text_also_after_a_displayed_render() {
    // A rule must not be recognised from the raw text, and focused styles
    // must not come from the parse of the displayed text.
    // A query shows page links as its result, at other offsets than its text.
    let query = "{{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}";
    for (block, index) in [("---", 1), ("a\n**bold** [[Page]]", 1), (query, 5)] {
        let text = with_line(block, index);
        let mut caches = Caches::new();
        screen(&["x", &text], false, &mut caches);

        let config = config();
        let (mut doc, page, ids) = page_with(&["x", &text]);
        for name in ["Alpha", "Beta", "Gamma"] {
            doc.get_or_create_page(name.to_string());
        }
        let (rows, _) = render(
            &doc,
            &page,
            &edit(ids[1], 0),
            &config,
            60,
            "en",
            &mut Caches::new(),
        );
        assert!(
            painted(&rows, &config)
                .iter()
                .any(|line| line.contains(LINE))
        );

        // Display first, then edit, with one set of caches and one document.
        let mut shared = Caches::new();
        render(&doc, &page, &SELECT, &config, 60, "en", &mut shared);
        let (edited, _) = render(
            &doc,
            &page,
            &edit(ids[1], 0),
            &config,
            60,
            "en",
            &mut shared,
        );
        assert_eq!(paint(&edited, &config), paint(&rows, &config), "{text:?}");

        // And the other way round.
        let (displayed, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut shared);
        let (fresh, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut Caches::new());
        assert_eq!(
            paint(&displayed, &config),
            paint(&fresh, &config),
            "{text:?}"
        );
    }
}

#[test]
fn a_block_reference_before_the_line_keeps_the_rows_aligned() {
    let config = config();
    let build = |with: bool| {
        let (mut doc, page, ids) = page_with(&["x"]);
        let target = doc.create_block_with_text("a much longer referenced text");
        let mut text = format!("(({target}))\n```rust\nlet a = 1;\n```\n**tail**");
        if with {
            text = with_line(&text, 1);
        }
        let block = doc.create_block_with_text(&text);
        doc.add_root_block_to_page(&page, block);
        let (rows, _) = render(&doc, &page, &SELECT, &config, 60, "en", &mut Caches::new());
        assert_eq!(ids.len(), 1);
        paint(&rows, &config)
    };
    assert_eq!(build(true), build(false));
}

#[test]
fn a_selected_table_row_is_highlighted_behind_the_line() {
    let config = config();
    let table = "| a |\n|---|\n| 1 |\n| 2 |";
    let selected = |text: &str| {
        let (doc, page, ids) = page_with(&[text]);
        let mode = EditorMode::Select {
            selected_block: Some(ids[0]),
            multi_block_selection: None,
            table_row_selection: Some(TableRowSelection {
                table_start_offset: text.find('|').unwrap(),
                anchor_row_index: 1,
                head_row_index: 1,
                source_page_key: None,
                source_block_id: None,
            }),
        };
        let (rows, _) = render(&doc, &page, &mode, &config, 60, "en", &mut Caches::new());
        paint(&rows, &config)
    };
    let plain = format!("intro\n{table}");
    assert_eq!(selected(&with_line(&plain, 1)), selected(&plain));
}

#[test]
fn query_result_rows_of_a_block_with_the_line_can_be_stepped_through() {
    let text = with_line("{{query\nFROM pages\nSELECT page.name\nVIEW TABLE\n}}", 5);
    let (mut executor, page, ids) = setup_page_with_blocks(&[&text]);
    for name in ["alpha", "beta"] {
        executor.document.get_or_create_page(name.to_string());
    }
    executor.view_mode = ViewMode::single_page(page.clone());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(ids[0]),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let config = config();

    // Result rows are sorted by page name.
    for expected in ["alpha", "beta"] {
        assert!(executor.execute(Command::SelectNextBlock).success);
        let mode = executor.editor_mode();
        let (rows, _) = render(
            &executor.document,
            &page,
            &mode,
            &config,
            60,
            "en",
            &mut Caches::new(),
        );
        let highlighted: Vec<_> = block_rows(&rows, ids[0])
            .into_iter()
            .filter(|(_, row)| row.selected)
            .map(|(_, row)| row.text.to_string())
            .collect();
        assert_eq!(highlighted.len(), 1, "{highlighted:?}");
        assert!(highlighted[0].contains(expected), "{highlighted:?}");
    }
}

#[test]
fn a_search_match_behind_a_hidden_line_is_highlighted_on_its_text() {
    let (mut executor, _, _) =
        setup_page_with_blocks(&["other", "Ärger 漢字\nlist:: numbered\n**Ｘ** Ziel here"]);
    let mut search = PageSearchState::default();
    assert!(search.open(&mut executor));
    for ch in "Ziel".chars() {
        search.insert_char(ch, &mut executor);
    }
    // Show the block displayed, not as the edited raw text.
    executor.set_editor_mode(SELECT);
    let config = config();

    let buffer = render_page_to_buffer_with_search(&executor, 60, 8, &config, &search);

    let highlighted: String = (0..buffer.area.height)
        .flat_map(|y| (0..buffer.area.width).map(move |x| (x, y)))
        .filter(|&position| buffer[position].bg == Color::Yellow)
        .map(|position| buffer[position].symbol())
        .collect();
    assert_eq!(highlighted, "Ziel");
}

#[test]
fn journal_stream_hides_the_line() {
    let config = config();
    let text = "# Day\nlist:: numbered\nbody";
    let (doc, page, ids) = page_with(&[text]);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
    let blocks = [StreamBlock::content_block(ids[0], page, date)];
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &SELECT,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        60,
        &config,
        &link_index,
    );
    let (rows, _, had_error) = renderer.build_stream_visual_rows(&blocks);
    assert!(!had_error);
    let area = Rect::new(0, 0, 60, rows.len() as u16);
    let mut buffer = Buffer::empty(area);
    StreamViewportWidget::new(rows.to_vec(), None, false, &config, 0).render(area, &mut buffer);
    let lines: Vec<_> = (0..rows.len()).map(|y| line(&buffer, y)).collect();
    assert!(lines.iter().any(|line| line.contains("body")), "{lines:?}");
    assert!(!lines.iter().any(|line| line.contains(LINE)), "{lines:?}");
}

#[test]
fn cockpit_task_and_child_rows_hide_the_line() {
    let (mut doc, page, _) = page_with(&[]);
    let task =
        doc.create_block_with_text("TODO plan\ndue:: 2026-10-27\nlist:: numbered\nafter the line");
    doc.add_root_block_to_page(&page, task);
    let child = doc.create_block_with_text("step\nlist:: numbered");
    doc.get_block_mut(&task).unwrap().children.push(child);
    doc.get_block_mut(&child).unwrap().parent = Some(task);
    let config = config();
    let projection = collect_tasks_overview_projection(
        &doc,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::SourcePage,
            show_completed: false,
            reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
        },
    );
    // Table layout and compact layout.
    for width in [80, 24] {
        let link_index = crate::core::index::LinkIndex::new();
        let mut caches = Caches::new();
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
        let (rows, _, had_error) = renderer.build_tasks_overview_visual_rows("Tasks", &projection);
        assert!(!had_error);
        let lines = painted(&rows, &config);
        let has = |needle: &str| lines.iter().any(|line| line.contains(needle));
        assert!(has("after the line"), "{lines:?}");
        assert!(has("step"), "{lines:?}");
        assert!(!has("list::"), "{lines:?}");
    }
}
