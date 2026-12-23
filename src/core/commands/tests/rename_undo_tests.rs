//! Undo and Redo of steps recorded before a page rename
//! (`spec/50-command-model.md` §4.2).

use crate::core::commands::types::TableRowSelection;
use crate::core::commands::{Command, CommandExecutor, EditorMode, Transaction, TransactionDelta};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, save_page};
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// Page "Foo" loaded from disk, renamed to "Bar" during the test.
struct Fixture {
    workspace: tempfile::TempDir,
    executor: CommandExecutor,
    page: PageKey,
}

impl Fixture {
    fn new(markdown: &str) -> Self {
        Self::with_pages(&[("Foo", markdown)])
    }

    /// The first page must be "Foo".
    fn with_pages(files: &[(&str, &str)]) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        for (name, markdown) in files {
            std::fs::write(pages.join(format!("{name}.md")), markdown).unwrap();
        }

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Foo");
        let first = document.get_page(&page).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        executor.workspace_dir = Some(workspace.path().to_path_buf());
        executor.view_mode = ViewMode::single_page(page.clone());
        Fixture {
            workspace,
            executor,
            page,
        }
    }

    fn block(&self, text: &str) -> BlockId {
        self.executor
            .document
            .blocks()
            .find(|block| block.text_content() == text)
            .unwrap_or_else(|| panic!("no block {text:?}"))
            .id
    }

    /// Root blocks of the page which are not frontmatter lines.
    fn block_ids_of_content(&self) -> Vec<BlockId> {
        let document = &self.executor.document;
        let roots = &document.get_page(&self.page).unwrap().root_blocks;
        roots
            .iter()
            .copied()
            .filter(|id| !document.get_block(id).unwrap().is_property_block())
            .collect()
    }

    fn edit(&mut self, text: &str, byte_offset: usize) {
        let block = self.block(text);
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, byte_offset),
            char_selection: None,
        });
    }

    fn select(&mut self, texts: &[&str]) {
        let blocks: Vec<_> = texts.iter().map(|text| self.block(text)).collect();
        let mut mode = EditorMode::Select {
            selected_block: Some(blocks[0]),
            multi_block_selection: None,
            table_row_selection: None,
        };
        if blocks.len() > 1 {
            mode.set_multi_block_selection(blocks[0], blocks);
        }
        self.executor.set_editor_mode(mode);
    }

    fn run(&mut self, command: Command) {
        let result = self.executor.execute(command.clone());
        assert!(result.success, "{command:?} failed");
    }

    fn rename(&mut self, new_name: &str) {
        self.run(Command::ConfirmRenamePage {
            new_name: new_name.to_string(),
        });
        self.page = PageKey::from_name(new_name);
    }

    /// Save the page if it is marked as changed, as the application does, and
    /// return its Markdown. Every block must be on the page exactly once, both
    /// in memory and after a reload.
    fn save(&mut self, step: &str) -> String {
        let config = AppConfig::default();
        let document = &mut self.executor.document;
        let blocks = assert_every_block_is_on_the_page(document, &self.page, step);
        if document.get_page(&self.page).unwrap().dirty {
            save_page(document, &self.page, self.workspace.path(), &config).unwrap();
            document.mark_page_clean(&self.page);
        }

        let reloaded = load_document(self.workspace.path(), &config).unwrap();
        assert_eq!(reloaded.pages().count(), 1, "{step}: pages after reload");
        let reloaded_blocks = assert_every_block_is_on_the_page(&reloaded, &self.page, step);
        let mut expected = blocks;
        // Loading adds an empty content block to a page with frontmatter only.
        if !expected.is_empty() && self.block_ids_of_content().is_empty() {
            expected.push((0, String::new()));
        }
        assert_eq!(reloaded_blocks, expected, "{step}: blocks after reload");

        let name = &self
            .executor
            .document
            .get_page(&self.page)
            .unwrap()
            .display_name;
        std::fs::read_to_string(self.workspace.path().join(format!("pages/{name}.md"))).unwrap()
    }
}

/// Returns depth and text of every block in document order.
fn assert_every_block_is_on_the_page(
    document: &Document,
    page: &PageKey,
    step: &str,
) -> Vec<(usize, String)> {
    let roots = &document.get_page(page).unwrap().root_blocks;
    let mut pending: Vec<_> = roots.iter().rev().map(|id| (0, None, *id)).collect();
    let mut seen = HashSet::new();
    let mut blocks = Vec::new();
    while let Some((depth, parent, id)) = pending.pop() {
        assert!(seen.insert(id), "{step}: block on the page twice");
        let block = document
            .get_block(&id)
            .unwrap_or_else(|| panic!("{step}: page refers to a removed block"));
        assert_eq!(block.parent, parent, "{step}: parent of {block:?}");
        blocks.push((depth, block.text_content()));
        pending.extend(
            block
                .children
                .iter()
                .rev()
                .map(|child| (depth + 1, Some(id), *child)),
        );
    }
    let lost: Vec<_> = document
        .blocks()
        .filter(|block| !seen.contains(&block.id))
        .map(|block| block.text_content())
        .collect();
    assert!(lost.is_empty(), "{step}: blocks on no page: {lost:?}");
    blocks
}

/// Run `edit` on `markdown`, rename the page once before Undo and once before
/// Redo, and compare the saved page after every further step.
fn assert_undo_and_redo_survive_a_rename(markdown: &str, edit: fn(&mut Fixture)) {
    assert_undo_and_redo_survive_a_rename_after(markdown, |_| {}, edit);
}

/// As above, with a `set_up` of the loaded page which has no undo step.
fn assert_undo_and_redo_survive_a_rename_after(
    markdown: &str,
    set_up: fn(&mut Fixture),
    edit: fn(&mut Fixture),
) {
    for rename_before_redo in [false, true] {
        let mut fixture = Fixture::new(markdown);
        set_up(&mut fixture);
        let before = fixture.save("before");
        edit(&mut fixture);
        assert_eq!(fixture.executor.undo_stack_len(), 1);
        let after = fixture.save("after the edit");
        assert_ne!(before, after);

        if rename_before_redo {
            fixture.run(Command::Undo);
            assert_eq!(fixture.save("Undo before the rename"), before);
            fixture.rename("Bar");
            assert_eq!(fixture.save("rename"), before);
        } else {
            fixture.rename("Bar");
            assert_eq!(fixture.save("rename"), after);
            fixture.run(Command::Undo);
            assert_eq!(fixture.save("first Undo"), before);
        }
        for _ in 0..2 {
            fixture.run(Command::Redo);
            assert_eq!(fixture.save("Redo"), after);
            fixture.run(Command::Undo);
            assert_eq!(fixture.save("Undo"), before);
        }
    }
}

#[test]
fn root_block_merge() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n    - child\n- C\n", |fixture| {
        fixture.edit("B", 0);
        fixture.run(Command::DeleteBackward);
    });
}

#[test]
fn root_block_split() {
    assert_undo_and_redo_survive_a_rename("- A\n- one two\n- C\n", |fixture| {
        fixture.edit("one two", 3);
        fixture.run(Command::SplitBlock);
    });
}

#[test]
fn text_edit() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n", |fixture| {
        fixture.edit("B", 1);
        fixture.run(Command::InsertText {
            text: "x".to_string(),
        });
    });
}

#[test]
fn task_status() {
    assert_undo_and_redo_survive_a_rename("- A\n- TODO B\n", |fixture| {
        fixture.edit("TODO B", 0);
        fixture.run(Command::CycleTaskStatus);
    });
}

#[test]
fn indent_and_outdent() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n    - child\n- C\n", |fixture| {
        fixture.edit("B", 0);
        fixture.run(Command::Indent);
    });
    assert_undo_and_redo_survive_a_rename("- A\n    - B\n    - C\n- D\n", |fixture| {
        fixture.edit("B", 0);
        fixture.run(Command::Outdent);
    });
}

#[test]
fn indent_and_outdent_of_several_blocks() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n- C\n- D\n", |fixture| {
        fixture.select(&["B", "C"]);
        fixture.run(Command::IndentMultiBlockSelection);
    });
    assert_undo_and_redo_survive_a_rename("- A\n    - B\n    - C\n- D\n", |fixture| {
        fixture.select(&["B", "C"]);
        fixture.run(Command::OutdentMultiBlockSelection);
    });
}

#[test]
fn moved_root_blocks() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n- C\n", |fixture| {
        fixture.select(&["C"]);
        fixture.run(Command::MoveSelectionUp);
    });
    assert_undo_and_redo_survive_a_rename("- A\n- B\n- C\n", |fixture| {
        fixture.select(&["B", "C"]);
        fixture.run(Command::MoveSelectionUp);
    });
}

#[test]
fn deleted_root_blocks() {
    let markdown = "- A\n- B\n    - child\n- C\n";
    assert_undo_and_redo_survive_a_rename(markdown, |fixture| {
        fixture.select(&["B"]);
        fixture.run(Command::DeleteSelectionSubtree);
    });
    assert_undo_and_redo_survive_a_rename(markdown, |fixture| {
        fixture.select(&["B", "C"]);
        fixture.run(Command::DeleteMultiBlockSelection);
    });
    assert_undo_and_redo_survive_a_rename("- A\n", |fixture| {
        fixture.select(&["A"]);
        fixture.run(Command::DeleteSelectionSubtree);
    });
}

#[test]
fn empty_property_exit_creating_a_content_block() {
    // Loading adds an empty content block to a page without one; remove it,
    // so that Enter has to create the block.
    let remove_content = |fixture: &mut Fixture| {
        let content = fixture.block_ids_of_content();
        assert_eq!(content.len(), 1);
        fixture.executor.document.remove_root_block(&content[0]);
        fixture.executor.document.remove_block(&content[0]);
    };
    assert_undo_and_redo_survive_a_rename_after(
        "title:: T\n\ntags:: a\n",
        remove_content,
        |fixture| {
            fixture.edit("", 0);
            fixture.run(Command::SplitBlock);
            assert_eq!(fixture.block_ids_of_content().len(), 1);
        },
    );
}

#[test]
fn empty_property_exit_to_existing_content() {
    assert_undo_and_redo_survive_a_rename("title:: T\n\ntags:: a\n- B\n", |fixture| {
        fixture.edit("", 0);
        fixture.run(Command::SplitBlock);
    });
}

#[test]
fn toggle_numbered_list() {
    for markdown in ["list:: numbered\n- A\n- B\n", "title:: T\n- A\n- B\n"] {
        assert_undo_and_redo_survive_a_rename(markdown, |fixture| {
            fixture.edit("A", 0);
            fixture.run(Command::ToggleNumberedList);
        });
    }
}

#[test]
fn deleted_excerpt_root() {
    assert_undo_and_redo_survive_a_rename("- A\n- B\n    - child\n- C\n", |fixture| {
        fixture.select(&["B"]);
        fixture.run(Command::OpenBlockExcerpt);
        fixture.run(Command::DeleteSelectionSubtree);
        // Only a single page can be renamed.
        fixture.executor.view_mode = ViewMode::single_page(fixture.page.clone());
    });
}

#[test]
fn a_step_on_another_page_stays_on_that_page() {
    let mut fixture = Fixture::with_pages(&[("Foo", "- A\n"), ("Other", "- X\n- Y\n")]);
    let other = PageKey::from_name("Other");
    let roots = fixture
        .executor
        .document
        .get_page(&other)
        .unwrap()
        .root_blocks
        .clone();

    fixture.executor.view_mode = ViewMode::single_page(other.clone());
    fixture.select(&["Y"]);
    fixture.run(Command::DeleteSelectionSubtree);
    fixture.executor.view_mode = ViewMode::single_page(fixture.page.clone());
    fixture.rename("Bar");
    fixture.executor.document.clear_all_dirty_flags();

    fixture.run(Command::Undo);

    let document = &fixture.executor.document;
    let other_page = document.get_page(&other).unwrap();
    assert_eq!(other_page.root_blocks, roots);
    assert!(other_page.dirty);
    let renamed = document.get_page(&fixture.page).unwrap();
    assert_eq!(renamed.root_blocks.len(), 1);
    assert!(!renamed.dirty);
}

#[test]
fn renamed_twice_before_undo() {
    let mut fixture = Fixture::new("- A\n- B\n- C\n");
    let before = fixture.save("before");
    fixture.edit("B", 0);
    fixture.run(Command::DeleteBackward);
    let after = fixture.save("after the edit");

    fixture.rename("Bar");
    fixture.rename("Baz");
    fixture.run(Command::Undo);
    assert_eq!(fixture.save("Undo"), before);
    fixture.run(Command::Redo);
    assert_eq!(fixture.save("Redo"), after);
}

#[test]
fn table_row_source_and_backlinks_host_are_remapped() {
    let old = PageKey::from_name("Foo");
    let new = PageKey::from_name("Bar");
    for (key, expected) in [
        (&old, &new),
        (&PageKey::from_name("Other"), &PageKey::from_name("Other")),
    ] {
        let mut transaction = Transaction::new(
            Command::DeleteBackward,
            TransactionDelta::CursorOnly,
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: Some(TableRowSelection {
                    table_start_offset: 0,
                    anchor_row_index: 0,
                    head_row_index: 0,
                    source_page_key: Some(key.clone()),
                    source_block_id: None,
                }),
            },
            StreamCursorContext::Backlinks {
                host_page_key: key.clone(),
            },
            SinglePageCursorContext::MainContent,
        );
        transaction.touched_pages.insert(key.clone());

        transaction.remap_single_page_target(&old, &new);

        let EditorMode::Select {
            table_row_selection: Some(selection),
            ..
        } = &transaction.before_mode
        else {
            panic!("table row selection lost");
        };
        assert_eq!(selection.source_page_key.as_ref(), Some(expected));
        assert_eq!(
            transaction.before_stream_cursor_context,
            StreamCursorContext::Backlinks {
                host_page_key: expected.clone(),
            }
        );
        assert_eq!(transaction.touched_pages, HashSet::from([expected.clone()]));
    }
}
