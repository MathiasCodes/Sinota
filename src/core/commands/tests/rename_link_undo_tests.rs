//! Links in the block texts of Undo and Redo steps recorded before a page
//! rename (`spec/50-command-model.md` §3.11 and §4.2, C23).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, save_dirty_pages};
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

const BLOCK: &str = "see [[Foo]] and [Label]([[foo]]) end";
const PAGE: &str = "- one\n- see [[Foo]] and [Label]([[foo]]) end\n    - child [[Foo]]\n- last\n";

/// Only the case changes, so the page key stays the same. On Windows this rename
/// fails, because the page's own file counts as an existing target.
const OTHER_CASE: &str = if cfg!(windows) { "C" } else { "FOO" };

/// Page "Links", which is edited, and page "Foo", which is renamed.
struct Fixture {
    workspace: tempfile::TempDir,
    executor: CommandExecutor,
    renamed_page: String,
}

/// What the user sees after a step.
#[derive(Debug, PartialEq)]
struct State {
    saved: String,
    /// Text in front of the cursor in Edit mode.
    before_cursor: Option<String>,
    selected_table_row: Option<String>,
}

impl Fixture {
    fn new(markdown: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(pages.join("Links.md"), markdown).unwrap();
        std::fs::write(pages.join("Foo.md"), "- target\n").unwrap();

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Links");
        let first = document.get_page(&page).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        executor.set_persistence_context(
            workspace.path().to_path_buf(),
            AppConfig::default().persistence,
        );
        executor.view_mode = ViewMode::single_page(page);
        Fixture {
            workspace,
            executor,
            renamed_page: "Foo".to_string(),
        }
    }

    fn view(&mut self, name: &str) {
        self.executor.view_mode = ViewMode::single_page(PageKey::from_name(name));
    }

    fn block(&self, text: &str) -> BlockId {
        self.executor
            .document
            .blocks()
            .find(|block| block.text_content() == text)
            .unwrap_or_else(|| panic!("no block {text:?}"))
            .id
    }

    /// Put the cursor in the block `text`, in front of `position`.
    fn edit(&mut self, text: &str, position: &str) {
        let byte_offset = text.find(position).unwrap();
        let cursor = Cursor::new(self.block(text), byte_offset);
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor,
            char_selection: None,
        });
    }

    fn edit_end(&mut self, text: &str) {
        let cursor = Cursor::new(self.block(text), text.len());
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor,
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

    fn insert(&mut self, text: &str) {
        self.run(Command::InsertText {
            text: text.to_string(),
        });
    }

    fn rename(&mut self, new_name: &str) {
        let old_name = std::mem::replace(&mut self.renamed_page, new_name.to_string());
        self.view(&old_name);
        self.run(Command::ConfirmRenamePage {
            new_name: new_name.to_string(),
        });
        self.view("Links");
    }

    /// Save as the application does and return the state, with links to the
    /// renamed page written as `[[*]]`. Links to a former name stay as they are.
    fn state(&mut self) -> State {
        save_dirty_pages(
            &mut self.executor.document,
            self.workspace.path(),
            &AppConfig::default(),
        )
        .unwrap();
        let saved = std::fs::read_to_string(self.workspace.path().join("pages/Links.md")).unwrap();
        let before_cursor = self.executor.editor_mode().cursor().map(|cursor| {
            let block = self.executor.document.get_block(&cursor.block_id).unwrap();
            self.neutral(&block.text_content()[..cursor.byte_offset])
        });
        let row = self.executor.active_table_row_selection_text();
        State {
            saved: self.neutral(&saved),
            before_cursor,
            selected_table_row: row.map(|row| self.neutral(&row)),
        }
    }

    fn neutral(&self, text: &str) -> String {
        let text = text.replace(&format!("[[{}]]", self.renamed_page), "[[*]]");
        if self.renamed_page == "Foo" {
            // The page is not renamed yet, and its name is written in two ways.
            text.replace("[[foo]]", "[[*]]")
        } else {
            text
        }
    }

    fn assert_link_index_matches_document(&self) {
        let mut rebuilt = LinkIndex::new();
        rebuilt.rebuild_from_document(&self.executor.document);
        for name in ["Foo", self.renamed_page.as_str()] {
            let key = PageKey::from_name(name);
            let backlinks = |index: &LinkIndex| -> HashSet<BlockId> {
                index.get_page_backlinks(&key).into_iter().collect()
            };
            assert_eq!(
                backlinks(&self.executor.link_index.borrow()),
                backlinks(&rebuilt),
                "backlinks of {name}"
            );
        }
    }
}

/// Run `edit`, then undo and redo all its steps twice. `renames` holds new
/// names of the page and the number of Undo and Redo runs before each rename.
fn states(markdown: &str, edit: fn(&mut Fixture), renames: &[(usize, &str)]) -> Vec<State> {
    let mut fixture = Fixture::new(markdown);
    edit(&mut fixture);
    fixture.view("Links");
    let steps = fixture.executor.undo_stack_len();
    assert!(steps > 0, "the edit has undo steps");

    let mut states = vec![fixture.state()];
    for run in 0..4 * steps {
        for (_, new_name) in renames.iter().filter(|(at, _)| *at == run) {
            fixture.rename(new_name);
        }
        let undo = (run / steps).is_multiple_of(2);
        fixture.run(if undo { Command::Undo } else { Command::Redo });
        fixture.assert_link_index_matches_document();
        states.push(fixture.state());
    }
    states
}

/// Compare every state after Undo and Redo with the same run without a rename,
/// for a rename at each point of the first Undo and Redo round.
fn assert_links_stay_rewritten(markdown: &str, edit: fn(&mut Fixture)) {
    assert_links_stay_rewritten_in(markdown, edit, |state| state);
}

fn assert_links_stay_rewritten_in(
    markdown: &str,
    edit: fn(&mut Fixture),
    relevant: fn(State) -> State,
) {
    let relevant = |states: Vec<State>| states.into_iter().map(relevant).collect::<Vec<_>>();
    let expected = relevant(states(markdown, edit, &[]));
    let steps = (expected.len() - 1) / 4;
    for at in 0..=2 * steps {
        for renames in [
            vec![(at, "A longer n\u{e4}me")],
            vec![(at, "B")],
            vec![(at, OTHER_CASE)],
            vec![(at, "A longer n\u{e4}me"), (at, "B")],
            vec![(at, "B"), (at + 1, "A longer n\u{e4}me")],
        ] {
            let actual = relevant(states(markdown, edit, &renames));
            assert_eq!(actual, expected, "renames {renames:?}");
        }
    }
}

#[test]
fn typed_and_deleted_text() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.edit_end(BLOCK);
        fixture.insert(" x");
        fixture.edit(&format!("{BLOCK} x"), "[[Foo]]");
        fixture.run(Command::DeleteWordBackward);
    });
}

#[test]
fn task_status() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.edit(BLOCK, " and");
        fixture.run(Command::CycleTaskStatus);
    });
}

#[test]
fn split_between_links() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.edit(BLOCK, " and");
        fixture.run(Command::SplitBlock);
    });
}

/// Neither half is a link, so a rename after the split leaves both as they are.
#[test]
fn split_inside_a_link() {
    assert_links_stay_rewritten_in(
        PAGE,
        |fixture| {
            fixture.edit(BLOCK, "oo]] and");
            fixture.run(Command::SplitBlock);
        },
        // A cursor inside a rewritten link moves behind it.
        |state| State {
            before_cursor: None,
            ..state
        },
    );
}

#[test]
fn merge_with_the_previous_and_the_next_block() {
    assert_links_stay_rewritten("- first [[Foo]]\n- [[Foo]] end\n- last\n", |fixture| {
        fixture.edit("[[Foo]] end", "[[Foo]]");
        fixture.run(Command::DeleteBackward);
    });
    assert_links_stay_rewritten("- first [[Foo]]\n- [[Foo]] end\n- last\n", |fixture| {
        fixture.edit_end("first [[Foo]]");
        fixture.run(Command::DeleteForward);
    });
}

#[test]
fn deleted_blocks() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.select(&[BLOCK]);
        fixture.run(Command::DeleteSelectionSubtree);
    });
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.select(&["one", BLOCK]);
        fixture.run(Command::DeleteMultiBlockSelection);
    });
}

#[test]
fn text_typed_after_emptying_the_page() {
    assert_links_stay_rewritten("- only [[Foo]]\n", |fixture| {
        fixture.select(&["only [[Foo]]"]);
        fixture.run(Command::DeleteSelectionSubtree);
        fixture.edit("", "");
        fixture.insert("new [[Foo]] text");
    });
}

#[test]
fn numbered_list_below_a_block_with_a_link() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.edit("child [[Foo]]", "[[Foo]]");
        fixture.run(Command::ToggleNumberedList);
    });
}

#[test]
fn deleted_excerpt_root() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.select(&[BLOCK]);
        fixture.run(Command::OpenBlockExcerpt);
        fixture.run(Command::DeleteSelectionSubtree);
    });
}

#[test]
fn property_block() {
    assert_links_stay_rewritten("ref:: [[Foo]]\n- one\n", |fixture| {
        fixture.edit_end("ref:: [[Foo]]");
        fixture.insert(" x");
    });
}

#[test]
fn fold_in_the_cockpit() {
    assert_links_stay_rewritten("- TODO see [[Foo]]\n    - child\n", |fixture| {
        fixture.run(Command::OpenTasksOverview);
        fixture.select(&["TODO see [[Foo]]"]);
        fixture.run(Command::CollapseBlock);
    });
}

/// The step between two text changes holds no text itself. Its cursor belongs
/// to the text at that time, not to the one in the document.
#[test]
fn cursor_of_a_step_without_text_between_text_changes() {
    assert_links_stay_rewritten(PAGE, |fixture| {
        fixture.edit(BLOCK, "see");
        fixture.insert("a long beginning ");
        let longer = format!("a long beginning {BLOCK}");
        fixture.edit(&longer, " and");
        fixture.run(Command::Indent);
        fixture.edit(&longer, "[[Foo]]");
        fixture.run(Command::DeleteWordBackward);
        fixture.run(Command::DeleteWordBackward);
    });
}

const TABLE_BLOCK: &str = "see [[Foo]]\n| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | [[Foo]] |";
const TABLE_PAGE: &str =
    "- one\n- see [[Foo]]\n  | A | B |\n  |---|---|\n  | 1 | 2 |\n  | 3 | [[Foo]] |\n- last\n";

fn select_second_table_row(fixture: &mut Fixture) {
    fixture.select(&[TABLE_BLOCK]);
    fixture.run(Command::SelectNextBlock);
    fixture.run(Command::SelectNextBlock);
    assert_eq!(
        fixture.executor.active_table_row_selection_text(),
        Some("| 3 | [[Foo]] |".to_string())
    );
}

#[test]
fn table_row_selection_below_a_link() {
    assert_links_stay_rewritten(TABLE_PAGE, |fixture| {
        select_second_table_row(fixture);
        fixture.run(Command::MoveSelectionUp);
    });
}

#[test]
fn rename_keeps_the_current_table_row_selection() {
    let mut fixture = Fixture::new(TABLE_PAGE);
    select_second_table_row(&mut fixture);

    fixture.rename("A longer name");

    assert_eq!(
        fixture.executor.active_table_row_selection_text(),
        Some("| 3 | [[A longer name]] |".to_string())
    );
}

/// A selection in a text which only the history still has.
#[test]
fn selection_in_a_text_rewritten_only_in_the_history_is_dropped() {
    let mut fixture = Fixture::new("- [[Foo]] word\n");
    fixture.edit("[[Foo]] word", "word");
    for _ in 0..4 {
        fixture.run(Command::ExtendSelectionRight);
    }
    fixture.insert("x");
    let block = fixture.block("[[Foo]] x");
    fixture.edit("[[Foo]] x", " x");
    fixture.run(Command::DeleteWordBackward);
    let text = |fixture: &Fixture| {
        let block = fixture.executor.document.get_block(&block).unwrap();
        block.text_content()
    };
    assert!(!text(&fixture).contains("[[Foo]]"));

    fixture.rename("B");
    fixture.run(Command::Undo);
    fixture.run(Command::Undo);

    assert_eq!(text(&fixture), "[[B]] word");
    assert!(!fixture.executor.editor_mode().has_char_selection());
}
