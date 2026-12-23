//! Undo and Redo keep the identity of the blocks they remove and restore
//! (`spec/50-command-model.md` §4.2, C21 and C22).

use super::merge_undo_tests::{BlockState, Fixture};
use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};
use crate::core::commands::types::MultiBlockSelection;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, BlockIdType, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::core::view_mode::ViewMode;
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

/// In-memory clipboard, so that the tests leave the system clipboard alone.
#[derive(Default)]
struct MemoryClipboard(String);

impl ClipboardBackend for MemoryClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.0.clone())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.0 = text.to_string();
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn install() -> Self {
        set_test_backend(Box::new(MemoryClipboard::default()));
        ClipboardGuard
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        clear_test_backend();
    }
}

#[derive(Debug, Clone, Copy)]
enum Removal {
    OneByOne,
    MultiSelection,
    CutOneByOne,
    CutMultiSelection,
}

const REMOVALS: [Removal; 4] = [
    Removal::OneByOne,
    Removal::MultiSelection,
    Removal::CutOneByOne,
    Removal::CutMultiSelection,
];

fn select(fixture: &mut Fixture, selected: BlockId) {
    fixture.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

fn select_all(fixture: &mut Fixture, selected: Vec<BlockId>) {
    fixture.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected[0]),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: selected[0],
            selected_block_ids: selected,
        }),
        table_row_selection: None,
    });
}

fn insert(text: &str) -> Command {
    Command::InsertText {
        text: text.to_string(),
    }
}

fn displayed_roots(fixture: &Fixture, page: &PageKey) -> Vec<BlockId> {
    let document = &fixture.executor.document;
    document
        .displayed_root_blocks(document.get_page(page).unwrap())
        .to_vec()
}

/// The blocks of each page, and the number of blocks in the document, which
/// also counts a block that no page holds.
fn states(fixture: &Fixture, pages: &[PageKey]) -> (usize, Vec<Vec<BlockState>>) {
    let count = fixture.executor.document.blocks().count();
    let pages = pages.iter().map(|page| fixture.state_of(page)).collect();
    (count, pages)
}

/// Delete all displayed blocks of `pages`, type into the replacement block of
/// the first page, then undo and redo everything twice, and type once more.
fn assert_emptying_round_trips(fixture: &mut Fixture, pages: &[PageKey], removal: Removal) {
    let _clipboard = ClipboardGuard::install();
    let blocks: Vec<BlockId> = pages
        .iter()
        .flat_map(|page| displayed_roots(fixture, page))
        .collect();
    let mut recorded = vec![states(fixture, pages)];

    match removal {
        Removal::OneByOne | Removal::CutOneByOne => {
            for block in blocks {
                select(fixture, block);
                fixture.run(match removal {
                    Removal::OneByOne => Command::DeleteSelectionSubtree,
                    _ => Command::CutBlockSelection,
                });
                recorded.push(states(fixture, pages));
            }
        }
        Removal::MultiSelection | Removal::CutMultiSelection => {
            select_all(fixture, blocks);
            fixture.run(match removal {
                Removal::MultiSelection => Command::DeleteMultiBlockSelection,
                _ => Command::CutBlockSelection,
            });
            recorded.push(states(fixture, pages));
        }
    }

    let replacement = displayed_roots(fixture, &pages[0])[0];
    fixture.edit(replacement, 0);
    fixture.run(insert("x"));
    recorded.push(states(fixture, pages));

    for round in 0..2 {
        for (step, expected) in recorded.iter().enumerate().rev().skip(1) {
            fixture.run(Command::Undo);
            assert_eq!(
                &states(fixture, pages),
                expected,
                "{removal:?}: Undo to {step}, round {round}"
            );
        }
        for (step, expected) in recorded.iter().enumerate().skip(1) {
            fixture.run(Command::Redo);
            assert_eq!(
                &states(fixture, pages),
                expected,
                "{removal:?}: Redo to {step}, round {round}"
            );
        }
    }

    // Criterion 3: text typed after the redone text can be undone.
    let redone = states(fixture, pages);
    fixture.edit(replacement, 1);
    fixture.run(insert("y"));
    assert_ne!(states(fixture, pages), redone, "{removal:?}");
    fixture.run(Command::Undo);
    let after_undo = states(fixture, pages);
    assert!(
        after_undo == redone || after_undo == recorded[recorded.len() - 2],
        "{removal:?}: {after_undo:?}"
    );
    while fixture.executor.can_undo() {
        fixture.run(Command::Undo);
    }
    assert_eq!(states(fixture, pages), recorded[0], "{removal:?}");
}

#[test]
fn text_typed_on_an_emptied_page_is_redone() {
    for removal in REMOVALS {
        for content in [
            "- a\n    - child\n- b\n",
            "alias:: other\nstatus:: active\n\n- a\n- b\n",
        ] {
            let mut fixture = Fixture::new(content);
            let page = fixture.page.clone();
            assert_emptying_round_trips(&mut fixture, &[page], removal);
        }
    }
}

/// A fixture showing the journal stream over `days`, newest first.
fn journal_fixture(days: &[&str], content: &str) -> (Fixture, Vec<PageKey>) {
    let workspace = tempfile::tempdir().unwrap();
    let journals = workspace.path().join("journals");
    std::fs::create_dir_all(&journals).unwrap();
    for day in days {
        std::fs::write(journals.join(format!("{day}.md")), content).unwrap();
    }
    let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
    let pages: Vec<PageKey> = days.iter().map(|day| PageKey::from_name(day)).collect();
    let first = document.get_page(&pages[0]).unwrap().root_blocks[0];
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
    executor.view_mode =
        ViewMode::journal_stream(NaiveDate::parse_from_str(days[0], "%Y_%m_%d").unwrap());
    let fixture = Fixture {
        workspace,
        executor,
        page: pages[0].clone(),
    };
    (fixture, pages)
}

#[test]
fn text_typed_on_emptied_journal_days_is_redone() {
    for removal in REMOVALS {
        for days in [&["2026_01_02"][..], &["2026_01_02", "2026_01_01"][..]] {
            let (mut fixture, pages) = journal_fixture(days, "title:: Day\n\n- a\n- b\n");
            assert_eq!(displayed_roots(&fixture, &pages[0]).len(), 2);
            assert_emptying_round_trips(&mut fixture, &pages, removal);
        }
    }
}

/// Make `block` permanent, then Redo and Undo, or Undo and Redo, twice. The
/// block keeps its ID wherever it exists.
fn assert_stays_permanent(
    fixture: &mut Fixture,
    block: BlockId,
    commands: [Command; 2],
    present_after_first: bool,
) {
    select(fixture, block);
    fixture.run(Command::CopyBlockReference);
    let promoted = fixture.state();
    let saved = fixture.save();
    assert!(saved.contains(&format!("id:: {block}")), "{saved}");

    for _ in 0..2 {
        fixture.run(commands[0].clone());
        assert_eq!(
            fixture.executor.document.get_block(&block).is_some(),
            present_after_first
        );
        fixture.run(commands[1].clone());
        assert_eq!(fixture.state(), promoted);
        assert_eq!(fixture.save(), saved);
        let id_type = fixture.executor.document.get_block(&block).unwrap().id_type;
        assert_eq!(id_type, BlockIdType::Permanent);
    }
}

#[test]
fn a_deleted_block_keeps_an_id_made_permanent_after_undo() {
    let _clipboard = ClipboardGuard::install();
    for (content, target) in [
        ("- keep\n- gone\n", "gone"),
        ("- parent\n    - gone\n", "gone"),
    ] {
        for command in [Command::DeleteSelectionSubtree, Command::CutBlockSelection] {
            let mut fixture = Fixture::new(content);
            let block = fixture.block(target);
            select(&mut fixture, block);
            fixture.run(command);
            fixture.run(Command::Undo);
            assert_stays_permanent(&mut fixture, block, [Command::Redo, Command::Undo], false);
        }
    }
}

#[test]
fn a_pasted_block_keeps_an_id_made_permanent() {
    let _clipboard = ClipboardGuard::install();
    let mut fixture = Fixture::new("- source\n- target\n");
    let source = fixture.block("source");
    let target = fixture.block("target");
    select(&mut fixture, source);
    fixture.run(Command::CopyBlockSelection);
    select(&mut fixture, target);
    fixture.run(Command::PasteBlocksFromClipboard);
    let pasted = fixture.state()[2].id;
    assert_eq!(fixture.state()[2].text, "source");

    assert_stays_permanent(&mut fixture, pasted, [Command::Undo, Command::Redo], false);
}

#[test]
fn a_child_of_a_cleared_excerpt_root_keeps_an_id_made_permanent() {
    let _clipboard = ClipboardGuard::install();
    let mut fixture = Fixture::new("- root\n    - child\n");
    let root = fixture.block("root");
    let child = fixture.block("child");
    fixture.executor.view_mode = ViewMode::block_excerpt(fixture.page.clone(), root);
    select(&mut fixture, root);
    fixture.run(Command::DeleteSelectionSubtree);
    fixture.run(Command::Undo);

    assert_stays_permanent(&mut fixture, child, [Command::Redo, Command::Undo], false);
}

#[test]
fn links_typed_into_the_replacement_block_are_indexed() {
    let mut fixture = Fixture::new("- only\n");
    let only = fixture.block("only");
    select(&mut fixture, only);
    fixture.run(Command::DeleteSelectionSubtree);
    let replacement = fixture.block("");
    fixture.edit(replacement, 0);
    fixture.run(insert("[[Linked]]"));

    let backlinks = |fixture: &Fixture| {
        fixture
            .executor
            .link_index
            .borrow()
            .get_page_backlinks(&PageKey::from_name("Linked"))
    };
    assert_eq!(backlinks(&fixture), [replacement]);

    for _ in 0..2 {
        fixture.run(Command::Undo);
        assert_eq!(backlinks(&fixture), []);
        fixture.run(Command::Undo);
        fixture.run(Command::Redo);
        fixture.run(Command::Redo);
        assert_eq!(backlinks(&fixture), [replacement]);
    }
}

#[test]
fn undo_adds_no_block_to_a_day_which_held_only_frontmatter() {
    let (mut fixture, pages) = journal_fixture(&["2026_01_02"], "title:: Day\n");
    // Loading added an empty content block; the day is to have none.
    for block in displayed_roots(&fixture, &pages[0]) {
        fixture.executor.document.remove_root_block(&block);
        fixture.executor.document.remove_block(&block);
    }
    let before = states(&fixture, &pages);
    assert_eq!(before.1[0].len(), 1);
    let frontmatter = before.1[0][0].id;

    // In the journal stream the cursor would leave the hidden line, which
    // provides a content block of its own.
    fixture.executor.view_mode = ViewMode::property_key_target("title".to_string());
    select(&mut fixture, frontmatter);
    fixture.run(Command::DeleteSelectionSubtree);
    assert!(fixture.executor.document.get_block(&frontmatter).is_none());
    let deleted = states(&fixture, &pages);

    for _ in 0..2 {
        fixture.run(Command::Undo);
        assert_eq!(states(&fixture, &pages), before);
        fixture.run(Command::Redo);
        assert_eq!(states(&fixture, &pages), deleted);
    }
}

#[test]
fn a_restored_block_keeps_a_collapsed_state_changed_after_the_step() {
    let mut fixture = Fixture::new("- keep\n- gone\n    - child\n");
    let gone = fixture.block("gone");
    select(&mut fixture, gone);
    fixture.run(Command::DeleteSelectionSubtree);
    fixture.run(Command::Undo);
    // Folding would record a step and clear the redo stack.
    let block = fixture.executor.document.get_block_mut(&gone).unwrap();
    block.collapsed = true;
    let collapsed = fixture.state();

    for _ in 0..2 {
        fixture.run(Command::Redo);
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), collapsed);
    }
}
