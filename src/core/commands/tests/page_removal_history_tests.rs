//! Undo and Redo after a page was deleted or moved to another workspace
//! (`spec/50-command-model.md` §4, `spec/95-persistence.md` §10.2).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::{AppConfig, DeleteStrategy, PersistenceConfig};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const PLACEHOLDER: &str = "Moved away";

/// Workspace "source" with the pages "Foo", "Linked", "Other" and "Spare".
struct Fixture {
    root: tempfile::TempDir,
    executor: CommandExecutor,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("source");
        let pages = workspace.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        for (name, markdown) in [
            ("Foo", "- alpha\n- beta\n- gamma\n- delta\n"),
            ("Linked", "- linked\n"),
            ("Other", "- other\n"),
            ("Spare", "- spare\n"),
        ] {
            std::fs::write(pages.join(format!("{name}.md")), markdown).unwrap();
        }

        let document = load_document(&workspace, &AppConfig::default()).unwrap();
        let foo = PageKey::from_name("Foo");
        let first = document.get_page(&foo).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        let mut persistence = PersistenceConfig::default();
        persistence.delete.strategy = DeleteStrategy::HardDelete;
        executor.set_persistence_context(workspace, persistence);
        executor.view_mode = ViewMode::single_page(foo);
        Fixture { root, executor }
    }

    fn workspace(&self) -> PathBuf {
        self.root.path().join("source")
    }

    fn run(&mut self, command: Command) {
        let result = self.executor.execute(command.clone());
        assert!(result.success, "{command:?} failed");
    }

    fn block(&self, text: &str) -> BlockId {
        self.executor
            .document
            .blocks()
            .find(|block| block.text_content() == text)
            .unwrap_or_else(|| panic!("no block {text:?}"))
            .id
    }

    fn edit(&mut self, page: &str, text: &str, byte_offset: usize) {
        self.executor.view_mode = ViewMode::single_page(PageKey::from_name(page));
        let block = self.block(text);
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, byte_offset),
            char_selection: None,
        });
    }

    fn insert(&mut self, page: &str, text: &str) {
        self.edit(page, text, 0);
        self.run(Command::InsertText {
            text: "+".to_string(),
        });
    }

    /// Split, merge, delete and text edits on "Foo" and a text edit on
    /// "Linked", between two text edits on "Other". The last step on "Foo" is
    /// undone, so both stacks hold steps of "Foo". "Foo" is shown afterwards.
    fn record_steps(&mut self) {
        self.insert("Other", "other");
        self.insert("Linked", "linked");
        self.edit("Foo", "alpha", 2);
        self.run(Command::SplitBlock);
        self.edit("Foo", "beta", 0);
        self.run(Command::DeleteBackward);
        self.insert("Foo", "gamma");
        let delta = self.block("delta");
        self.executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(delta),
            multi_block_selection: None,
            table_row_selection: None,
        });
        self.run(Command::DeleteSelectionSubtree);
        self.insert("Other", "+other");
        self.run(Command::Undo);
        self.run(Command::Undo);
        assert!(self.executor.redo_stack_len() > 0);
        self.executor.view_mode = ViewMode::single_page(PageKey::from_name("Foo"));
    }

    /// Texts of the root blocks of the page; the fixture creates no children.
    fn texts(&self, page: &str) -> Vec<String> {
        let document = &self.executor.document;
        document
            .get_page(&PageKey::from_name(page))
            .unwrap_or_else(|| panic!("no page {page:?}"))
            .root_blocks
            .iter()
            .map(|id| document.get_block(id).unwrap().text_content())
            .collect()
    }

    /// Run every Redo and every Undo and check after each that the pages did
    /// not change.
    fn assert_history_leaves_alone(&mut self, pages: &[&str]) {
        let expected: Vec<_> = pages.iter().map(|page| self.texts(page)).collect();
        for command in [Command::Redo, Command::Undo, Command::Redo] {
            loop {
                let available = match command {
                    Command::Redo => self.executor.can_redo(),
                    _ => self.executor.can_undo(),
                };
                if !available {
                    break;
                }
                self.run(command.clone());
                let actual: Vec<_> = pages.iter().map(|page| self.texts(page)).collect();
                assert_eq!(actual, expected, "after {command:?}");
            }
        }
    }

    fn open(&mut self, name: &str) {
        self.run(Command::OpenPageByName {
            query: name.to_string(),
        });
    }

    fn rename_spare_to_foo(&mut self) {
        self.executor.view_mode = ViewMode::single_page(PageKey::from_name("Spare"));
        let spare = self.block("spare");
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(spare, 0),
            char_selection: None,
        });
        self.run(Command::ConfirmRenamePage {
            new_name: "Foo".to_string(),
        });
    }

    fn move_command(&self, keep_placeholder_page: bool, linked: &[&str]) -> Command {
        Command::ConfirmMovePageToWorkspace {
            target_workspace_path: self.root.path().join("target"),
            target_workspace_creation_confirmed: true,
            keep_placeholder_page,
            linked_page_keys: linked.iter().map(|name| PageKey::from_name(name)).collect(),
            placeholder_text: keep_placeholder_page.then(|| PLACEHOLDER.to_string()),
        }
    }

    /// The edits on "Other" are still in both stacks and still work.
    fn assert_other_steps_work(&mut self) {
        assert_eq!(self.texts("Other"), ["+other"]);
        self.run(Command::Redo);
        assert_eq!(self.texts("Other"), ["++other"]);
        while self.executor.can_undo() {
            self.run(Command::Undo);
        }
        assert_eq!(self.texts("Other"), ["other"]);
    }

    fn assert_cursor_is_valid(&self) {
        let block = self.executor.active_block_id().expect("an active block");
        assert!(self.executor.document.get_block(&block).is_some());
    }
}

#[test]
fn a_deleted_page_leaves_no_steps_for_a_page_opened_by_its_name() {
    let mut fixture = Fixture::new();
    fixture.record_steps();
    fixture.run(Command::ConfirmDeletePage);
    fixture.open("Foo");

    fixture.assert_other_steps_work();
    // "Linked" was not removed, so its step still works.
    assert_eq!(fixture.texts("Linked"), ["linked"]);
    fixture.assert_history_leaves_alone(&["Foo", "Spare"]);
}

#[test]
fn a_deleted_page_leaves_no_steps_for_a_page_renamed_to_its_name() {
    let mut fixture = Fixture::new();
    fixture.record_steps();
    fixture.run(Command::ConfirmDeletePage);
    fixture.rename_spare_to_foo();

    fixture.assert_other_steps_work();
    fixture.assert_history_leaves_alone(&["Foo"]);
    assert_eq!(fixture.texts("Foo"), ["spare"]);
}

#[test]
fn a_moved_page_and_its_linked_pages_leave_no_steps() {
    let mut fixture = Fixture::new();
    fixture.record_steps();
    let command = fixture.move_command(false, &["Linked"]);
    fixture.run(command);
    fixture.open("Foo");
    fixture.open("Linked");

    fixture.assert_other_steps_work();
    fixture.assert_history_leaves_alone(&["Foo", "Linked", "Spare"]);
}

#[test]
fn a_placeholder_page_leaves_no_steps() {
    let mut fixture = Fixture::new();
    fixture.record_steps();
    let command = fixture.move_command(true, &["Linked"]);
    fixture.run(command);
    assert_eq!(fixture.texts("Foo"), [PLACEHOLDER]);
    fixture.open("Linked");

    fixture.assert_other_steps_work();
    fixture.assert_history_leaves_alone(&["Foo", "Linked", "Spare"]);
}

#[test]
fn a_failed_delete_keeps_both_stacks() {
    let mut fixture = Fixture::new();
    fixture.record_steps();
    let mut persistence = PersistenceConfig::default();
    persistence.delete.strategy = DeleteStrategy::SystemTrashAuto;
    let workspace = fixture.workspace();
    fixture
        .executor
        .set_persistence_context(workspace, persistence);
    fixture
        .executor
        .set_trash_delete_for_test(|_| Err(std::io::Error::other("no trash")));
    let stacks = (
        fixture.executor.undo_stack_len(),
        fixture.executor.redo_stack_len(),
    );

    assert!(!fixture.executor.execute(Command::ConfirmDeletePage).success);

    assert_eq!(
        stacks,
        (
            fixture.executor.undo_stack_len(),
            fixture.executor.redo_stack_len()
        )
    );
}

#[test]
fn a_failed_move_keeps_both_stacks() {
    // The first move fails before anything is written, the second one when the
    // placeholder cannot be saved and the document is restored.
    for keep_placeholder_page in [false, true] {
        let mut fixture = Fixture::new();
        fixture.record_steps();
        if keep_placeholder_page {
            let source = fixture.workspace().join("pages/Foo.md");
            std::fs::remove_file(&source).unwrap();
            std::fs::create_dir(&source).unwrap();
        } else {
            let pages = fixture.root.path().join("target/pages");
            std::fs::create_dir_all(&pages).unwrap();
            std::fs::write(pages.join("Foo.md"), "- existing\n").unwrap();
        }
        let stacks = (
            fixture.executor.undo_stack_len(),
            fixture.executor.redo_stack_len(),
        );

        let command = fixture.move_command(keep_placeholder_page, &["Linked"]);
        assert!(!fixture.executor.execute(command).success);

        assert_eq!(
            stacks,
            (
                fixture.executor.undo_stack_len(),
                fixture.executor.redo_stack_len()
            )
        );
        // Undo still reaches the steps of the page which stayed.
        let before = fixture.texts("Foo");
        fixture.run(Command::Undo);
        assert_ne!(fixture.texts("Foo"), before);
    }
}

#[test]
fn a_page_moved_into_a_mounted_workspace_keeps_its_steps() {
    let mut fixture = Fixture::new();
    let target = fixture.root.path().join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::create_dir_all(fixture.workspace().join(".sinota")).unwrap();
    std::fs::write(
        fixture.workspace().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(&target)
        ),
    )
    .unwrap();
    fixture.insert("Foo", "gamma");

    let command = fixture.move_command(false, &[]);
    fixture.run(command);
    fixture.run(Command::Undo);

    assert_eq!(fixture.texts("Foo"), ["alpha", "beta", "gamma", "delta"]);
}

#[test]
fn a_redo_step_taken_on_a_deleted_page_stays() {
    let mut fixture = Fixture::new();
    fixture.insert("Other", "other");
    fixture.open("Foo");
    fixture.run(Command::Undo);
    fixture.run(Command::ConfirmDeletePage);

    fixture.run(Command::Redo);

    assert_eq!(fixture.texts("Other"), ["+other"]);
    fixture.assert_cursor_is_valid();
}

#[test]
fn an_undo_step_taken_on_a_deleted_page_stays() {
    let mut fixture = Fixture::new();
    fixture.insert("Other", "other");
    fixture.run(Command::SplitBlock);
    fixture.run(Command::Undo);
    fixture.open("Foo");
    fixture.run(Command::Redo);
    fixture.run(Command::ConfirmDeletePage);

    fixture.run(Command::Undo);
    assert_eq!(fixture.texts("Other"), ["+other"]);
    fixture.assert_cursor_is_valid();
    fixture.run(Command::Undo);
    assert_eq!(fixture.texts("Other"), ["other"]);
    fixture.assert_cursor_is_valid();
}

/// A fold step has no content delta, but it belongs to its page all the same.
#[test]
fn a_fold_step_taken_on_a_deleted_page_stays() {
    let mut fixture = Fixture::new();
    fixture.insert("Other", "other");
    fixture.run(Command::SplitBlock);
    fixture.run(Command::Indent);
    fixture.edit("Other", "+", 0);
    fixture.run(Command::CollapseBlock);
    let steps = fixture.executor.undo_stack_len();
    fixture.run(Command::Undo);
    fixture.open("Foo");
    fixture.run(Command::Redo);
    fixture.run(Command::ConfirmDeletePage);

    assert_eq!(fixture.executor.undo_stack_len(), steps);
    while fixture.executor.can_undo() {
        fixture.run(Command::Undo);
        fixture.assert_cursor_is_valid();
    }
    assert_eq!(fixture.texts("Other"), ["other"]);
}
