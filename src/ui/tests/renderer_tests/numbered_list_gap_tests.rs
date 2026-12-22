// Shown numbers after chains of commands (`spec/194-numbered-lists.md` NL-3,
// NL-8 and NL-9).

use super::callout_tests::{Caches, SELECT, block_rows, page_with, render};
use super::*;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::view_mode::StreamBlock;
use std::cell::RefCell;
use std::rc::Rc;

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.standard_bullet = "• ".to_string();
    config.page_header.enabled = false;
    config
}

fn run(executor: &mut CommandExecutor, command: Command) {
    assert!(executor.execute(command.clone()).success, "{command:?}");
}

fn select(executor: &mut CommandExecutor, block: BlockId) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

#[test]
fn moving_and_deleting_a_block_renumbers_the_list() {
    let (mut doc, page, ids) = page_with(&["one", "two", "three"]);
    doc.add_property_block(&page, "list:: numbered").unwrap();
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, Cursor::new(ids[0], 0), link_index, 500);
    let config = config();
    let mut caches = Caches::new();
    let mut shown = |executor: &CommandExecutor, blocks: &[BlockId]| -> Vec<String> {
        let rows = render(
            &executor.document,
            &page,
            &SELECT,
            &config,
            40,
            "en",
            &mut caches,
        )
        .0;
        blocks
            .iter()
            .map(|block| {
                let row = &block_rows(&rows, *block)[0].1;
                format!("{}{}", row.prefix.text(), row.text)
            })
            .collect()
    };

    select(&mut executor, ids[0]);
    run(&mut executor, Command::MoveSelectionDown);
    assert_eq!(
        shown(&executor, &[ids[1], ids[0], ids[2]]),
        ["1. two", "2. one", "3. three"]
    );

    select(&mut executor, ids[0]);
    run(&mut executor, Command::DeleteSelectionSubtree);
    assert_eq!(shown(&executor, &[ids[1], ids[2]]), ["1. two", "2. three"]);

    run(&mut executor, Command::Undo);
    run(&mut executor, Command::Undo);
    assert_eq!(shown(&executor, &ids), ["1. one", "2. two", "3. three"]);
}

/// Stored texts of all root blocks and the shown rows of the day.
fn day(executor: &CommandExecutor, page: &PageKey) -> (Vec<String>, Vec<String>) {
    let document = &executor.document;
    let stored = document.get_page(page).unwrap();
    let texts = stored
        .root_blocks
        .iter()
        .map(|id| document.get_block(id).unwrap().text_content())
        .collect();
    let date = crate::core::view_mode::parse_journal_date(page.as_str()).unwrap();
    let blocks: Vec<_> = document
        .displayed_root_blocks(stored)
        .iter()
        .map(|id| StreamBlock::content_block(*id, page.clone(), date))
        .collect();
    let config = config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let mut renderer = ViewportRenderer::new(
        document,
        &SELECT,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        40,
        &config,
        &link_index,
    );
    let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
    assert!(!error);
    let shown = rows
        .iter()
        .filter_map(|row| match row {
            StreamVisualRow::Content(row) => Some(format!("{}{}", row.prefix.text(), row.text)),
            _ => None,
        })
        .collect();
    (texts, shown)
}

#[test]
fn a_chain_on_the_root_list_of_a_journal_day_survives_undo_and_redo() {
    let date = chrono::NaiveDate::from_ymd_opt(2026, 9, 4).unwrap();
    let page = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    let link_index = Rc::new(RefCell::new(crate::core::index::LinkIndex::new()));
    let mut executor = CommandExecutor::new(link_index, 500);
    run(&mut executor, Command::OpenJournalAtDate { date });
    let first = executor.active_block_id().unwrap();
    executor
        .document
        .get_block_mut(&first)
        .unwrap()
        .insert_text(0, "eins");
    let second = executor.document.create_block_with_text("zwei");
    executor.document.add_root_block_to_page(&page, second);
    select(&mut executor, first);
    run(&mut executor, Command::EnterEditFromSelection);

    let mut states = vec![day(&executor, &page)];
    for command in [
        Command::ToggleNumberedList,
        Command::SplitBlock,
        Command::InsertText { text: "neu".into() },
        Command::DeleteForward,
    ] {
        run(&mut executor, command);
        states.push(day(&executor, &page));
    }

    let expected: [(&[&str], &[&str]); 5] = [
        (&["eins", "zwei"], &["• eins", "• zwei"]),
        (
            &["list:: numbered", "eins", "zwei"],
            &["1. eins", "2. zwei"],
        ),
        (
            &["list:: numbered", "eins", "", "zwei"],
            &["1. eins", "2. ", "3. zwei"],
        ),
        (
            &["list:: numbered", "eins", "neu", "zwei"],
            &["1. eins", "2. neu", "3. zwei"],
        ),
        (
            &["list:: numbered", "eins", "neuzwei"],
            &["1. eins", "2. neuzwei"],
        ),
    ];
    for ((texts, shown), (expected_texts, expected_shown)) in states.iter().zip(expected) {
        assert_eq!(texts, expected_texts);
        assert_eq!(shown, expected_shown);
    }

    for state in states.iter().rev().skip(1) {
        run(&mut executor, Command::Undo);
        assert_eq!(&day(&executor, &page), state);
    }
    for state in states.iter().skip(1) {
        run(&mut executor, Command::Redo);
        assert_eq!(&day(&executor, &page), state);
    }
}
