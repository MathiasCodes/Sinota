//! Undo and Redo of indenting or outdenting several blocks at once keep every
//! block and its position, also after saving and reloading.

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, save_page};
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

/// Depth and text of every block the page shows, in document order.
fn outline(document: &Document, page: &PageKey) -> Vec<(usize, String)> {
    let roots = &document.get_page(page).unwrap().root_blocks;
    let mut pending: Vec<(usize, BlockId)> = roots.iter().rev().map(|id| (0, *id)).collect();
    let mut outline = Vec::new();
    while let Some((depth, id)) = pending.pop() {
        let block = document.get_block(&id).unwrap();
        outline.push((depth, block.text_content()));
        pending.extend(block.children.iter().rev().map(|child| (depth + 1, *child)));
    }
    outline
}

/// Save the page and return its outline after a reload.
fn reloaded_outline(executor: &CommandExecutor, page: &PageKey) -> Vec<(usize, String)> {
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = executor.document.clone();
    save_page(&mut document, page, workspace.path(), &config).unwrap();
    outline(&load_document(workspace.path(), &config).unwrap(), page)
}

fn assert_undo_and_redo(blocks: &[(usize, &str)], selected: &[&str], command: Command) {
    let mut outlined = Outlined::new(blocks);
    outlined.select(selected);
    let before = outlined.outline();
    assert!(outlined.executor.execute(command).success);
    let after = outlined.outline();
    assert_ne!(before, after);

    for _ in 0..2 {
        outlined.run(Command::Undo, &before);
        outlined.run(Command::Redo, &after);
    }
}

/// An executor showing one page built from depth and text of its blocks.
struct Outlined {
    executor: CommandExecutor,
    page: PageKey,
    ids: Vec<(usize, String, BlockId)>,
}

impl Outlined {
    fn new(blocks: &[(usize, &str)]) -> Self {
        let mut document = Document::new();
        document.get_or_create_page("Foo".to_string());
        let page = PageKey::from_name("Foo");
        let mut ids: Vec<(usize, String, BlockId)> = Vec::new();
        for (depth, text) in blocks {
            let id = document.create_block_with_text(text);
            match ids.iter().rev().find(|(other, ..)| other < depth) {
                Some((.., parent)) => {
                    document.set_parent(&id, Some(*parent));
                }
                None => {
                    document.add_root_block_to_page(&page, id);
                }
            }
            ids.push((*depth, text.to_string(), id));
        }
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(ids[0].2, 0),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        executor.view_mode = ViewMode::single_page(page.clone());
        Outlined {
            executor,
            page,
            ids,
        }
    }

    fn id(&self, text: &str) -> BlockId {
        self.ids
            .iter()
            .find(|(_, other, _)| other == text)
            .unwrap()
            .2
    }

    fn select(&mut self, texts: &[&str]) {
        let selected: Vec<_> = texts.iter().map(|text| self.id(text)).collect();
        let mut mode = EditorMode::Select {
            selected_block: Some(selected[0]),
            multi_block_selection: None,
            table_row_selection: None,
        };
        mode.set_multi_block_selection(selected[0], selected);
        self.executor.set_editor_mode(mode);
    }

    fn cursor(&mut self, text: &str) {
        let cursor = Cursor::new(self.id(text), 0);
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor,
            char_selection: None,
        });
    }

    fn outline(&self) -> Vec<(usize, String)> {
        outline(&self.executor.document, &self.page)
    }

    /// Execute `command` and compare the outline, also after a reload.
    fn run(&mut self, command: Command, expected: &[(usize, String)]) {
        assert!(self.executor.execute(command.clone()).success);
        assert_eq!(self.outline(), expected, "after {command:?}");
        assert_eq!(
            reloaded_outline(&self.executor, &self.page),
            expected,
            "after {command:?} and reload"
        );
    }
}

#[test]
fn undo_of_indenting_the_last_root_blocks_keeps_them() {
    assert_undo_and_redo(
        &[(0, "A"), (0, "B"), (1, "child"), (0, "C")],
        &["B", "C"],
        Command::IndentMultiBlockSelection,
    );
}

#[test]
fn undo_of_indenting_root_blocks_keeps_their_order() {
    assert_undo_and_redo(
        &[(0, "A"), (0, "B"), (0, "C"), (0, "D")],
        &["B", "C"],
        Command::IndentMultiBlockSelection,
    );
}

#[test]
fn undo_of_indenting_nested_blocks_keeps_their_order() {
    assert_undo_and_redo(
        &[(0, "root"), (1, "A"), (1, "B"), (1, "C"), (1, "D")],
        &["B", "C"],
        Command::IndentMultiBlockSelection,
    );
}

#[test]
fn undo_of_outdenting_blocks_keeps_their_order() {
    for blocks in [
        &[(0, "A"), (1, "B"), (1, "C"), (1, "D"), (0, "E")][..],
        &[(0, "root"), (1, "A"), (2, "B"), (2, "C"), (1, "D")][..],
    ] {
        assert_undo_and_redo(blocks, &["B", "C"], Command::OutdentMultiBlockSelection);
    }
}

#[test]
fn redo_after_selecting_other_blocks_can_be_undone() {
    let mut page = Outlined::new(&[(0, "A"), (0, "B"), (0, "C"), (0, "D")]);
    page.select(&["B", "C"]);
    let before = page.outline();
    assert!(
        page.executor
            .execute(Command::IndentMultiBlockSelection)
            .success
    );
    let after = page.outline();

    page.run(Command::Undo, &before);
    page.select(&["C", "D"]);
    page.run(Command::Redo, &after);
    page.run(Command::Undo, &before);
}

#[test]
fn redo_after_moving_the_cursor_can_be_undone() {
    let mut page = Outlined::new(&[(0, "A"), (0, "B"), (0, "C")]);
    page.cursor("B");
    let before = page.outline();
    assert!(page.executor.execute(Command::Indent).success);
    let after = page.outline();

    page.run(Command::Undo, &before);
    page.cursor("C");
    page.run(Command::Redo, &after);
    page.run(Command::Undo, &before);
}

#[test]
fn undo_after_moving_the_cursor_can_be_redone() {
    let mut page = Outlined::new(&[(0, "A"), (0, "B"), (0, "C")]);
    page.cursor("B");
    let before = page.outline();
    assert!(page.executor.execute(Command::Indent).success);
    let after = page.outline();

    page.cursor("C");
    page.run(Command::Undo, &before);
    page.run(Command::Redo, &after);
}
