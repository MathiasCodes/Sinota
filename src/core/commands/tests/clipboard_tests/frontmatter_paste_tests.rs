//! Pasting on frontmatter lines (`spec/70-clipboard-integration.md` §5.2).

use super::*;
use crate::core::config::AppConfig;
use crate::core::document::{BlockId, PageKey};
use crate::core::persistence::{load_document, save_dirty_pages, save_page};
use crate::core::view_mode::ViewMode;

const PAGE: &str = "a:: 1\nb:: 2\n- body\n";

/// Page "Foo" loaded from disk, with the cursor on its content.
struct Fixture {
    workspace: tempfile::TempDir,
    executor: CommandExecutor,
    clipboard: Rc<RefCell<ClipboardState>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        clear_test_backend();
    }
}

impl Fixture {
    fn new(markdown: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
        std::fs::write(workspace.path().join("pages/Foo.md"), markdown).unwrap();

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Foo");
        let content = *document
            .get_page(&page)
            .unwrap()
            .root_blocks
            .last()
            .unwrap();
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(content, 0),
            index,
            1000,
        );
        executor.set_persistence_context(
            workspace.path().to_path_buf(),
            AppConfig::default().persistence,
        );
        executor.view_mode = ViewMode::single_page(page);

        let clipboard = Rc::new(RefCell::new(ClipboardState::default()));
        set_test_backend(Box::new(TestClipboard {
            state: Rc::clone(&clipboard),
        }));
        Fixture {
            workspace,
            executor,
            clipboard,
        }
    }

    fn run(&mut self, command: Command) {
        let name = format!("{command:?}");
        assert!(self.executor.execute(command).success, "{name}");
    }

    /// Select frontmatter line `line`, counted from 0.
    fn select_line(&mut self, line: usize) {
        self.run(Command::GoToPageProperty);
        self.run(Command::EnterSelectionMode);
        for _ in 0..line {
            self.run(Command::SelectNextBlock);
        }
    }

    fn paste_in_select_mode(&mut self, clip: &str) {
        self.clipboard.borrow_mut().text = Some(clip.to_string());
        self.run(Command::PasteBlocksFromClipboard);
    }

    fn save(&mut self) {
        let report = save_dirty_pages(
            &mut self.executor.document,
            self.workspace.path(),
            &AppConfig::default(),
        )
        .unwrap();
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.workspace.path().join("pages/Foo.md")).unwrap()
    }

    fn roots(&self) -> Vec<BlockId> {
        let page = self.executor.document.get_page(&PageKey::from_name("Foo"));
        page.unwrap().root_blocks.clone()
    }

    fn texts(&self) -> Vec<String> {
        self.roots()
            .iter()
            .map(|id| {
                let block = self.executor.document.get_block(id).unwrap();
                block.text_content().to_string()
            })
            .collect()
    }

    fn assert_no_frontmatter_children(&self) {
        for id in self.roots() {
            let block = self.executor.document.get_block(&id).unwrap();
            assert!(!block.is_property_block() || block.children.is_empty());
        }
    }
}

#[test]
fn plain_text_pasted_on_a_frontmatter_line_is_saved_with_later_typing() {
    for line in [0, 1] {
        let mut fixture = Fixture::new(PAGE);
        fixture.select_line(line);
        fixture.paste_in_select_mode("pasted");
        fixture.assert_no_frontmatter_children();
        assert_eq!(fixture.texts(), ["a:: 1", "b:: 2", "pasted", "body"]);
        fixture.save();
        assert_eq!(fixture.file(), "a:: 1\nb:: 2\n- pasted\n- body\n");

        for _ in line..2 {
            fixture.run(Command::SelectNextBlock);
        }
        fixture.run(Command::EnterEditFromSelection);
        fixture.run(Command::InsertText { text: "!".into() });
        fixture.save();
        assert_eq!(fixture.file(), "a:: 1\nb:: 2\n- pasted!\n- body\n");
    }
}

#[test]
fn blocks_go_behind_the_frontmatter_in_select_and_edit_mode() {
    let clip = "- one\n    - child\n- two";
    let expected = "a:: 1\nb:: 2\n- one\n    - child\n- two\n- body\n";
    for edit_mode in [false, true] {
        let mut fixture = Fixture::new(PAGE);
        if edit_mode {
            fixture.run(Command::GoToPageProperty);
            fixture.clipboard.borrow_mut().text = Some(clip.to_string());
            fixture.run(Command::PasteFromClipboard);
        } else {
            fixture.select_line(0);
            fixture.paste_in_select_mode(clip);
        }
        fixture.assert_no_frontmatter_children();
        assert_eq!(fixture.texts(), ["a:: 1", "b:: 2", "one", "two", "body"]);
        fixture.save();
        assert_eq!(fixture.file(), expected, "edit mode: {edit_mode}");
    }
}

#[test]
fn undo_and_redo_of_a_paste_on_frontmatter() {
    let cases = [
        ("plain", false, vec!["a:: 1", "b:: 2", "plain", "body"]),
        (
            "- one\n- two",
            false,
            vec!["a:: 1", "b:: 2", "one", "two", "body"],
        ),
        ("- one", true, vec!["a:: 1", "b:: 2", "one", "body"]),
    ];
    for (clip, edit_mode, expected) in cases {
        let mut fixture = Fixture::new(PAGE);
        if edit_mode {
            fixture.run(Command::GoToPageProperty);
        } else {
            fixture.select_line(0);
        }
        let roots = fixture.roots();
        let mode = fixture.executor.editor_mode();
        if edit_mode {
            fixture.clipboard.borrow_mut().text = Some(clip.to_string());
            fixture.run(Command::PasteFromClipboard);
        } else {
            fixture.paste_in_select_mode(clip);
        }
        assert_eq!(fixture.texts(), expected, "{clip}");

        fixture.run(Command::Undo);
        assert_eq!(fixture.roots(), roots, "{clip}");
        assert_eq!(fixture.executor.editor_mode(), mode, "{clip}");
        fixture.run(Command::Redo);
        assert_eq!(fixture.texts(), expected, "{clip}");
        fixture.assert_no_frontmatter_children();
    }
}

#[test]
fn an_empty_frontmatter_line_is_replaced() {
    for (clip, edit_mode) in [("new", false), ("- new", false), ("- new", true)] {
        // A page without frontmatter gets an empty line from the command.
        let mut fixture = Fixture::new("- body\n");
        fixture.run(Command::GoToPageProperty);
        let line = fixture.roots()[0];
        let before = fixture.roots();
        fixture.clipboard.borrow_mut().text = Some(clip.to_string());
        if edit_mode {
            fixture.run(Command::PasteFromClipboard);
        } else {
            fixture.run(Command::EnterSelectionMode);
            fixture.run(Command::PasteBlocksFromClipboard);
        }
        assert_eq!(fixture.texts(), ["new", "body"], "{clip} {edit_mode}");
        assert!(fixture.executor.document.get_block(&line).is_none());
        fixture.save();
        assert_eq!(fixture.file(), "- new\n- body\n");

        fixture.run(Command::Undo);
        assert_eq!(fixture.roots(), before);
        fixture.run(Command::Redo);
        assert_eq!(fixture.texts(), ["new", "body"]);
    }
}

#[test]
fn an_empty_line_between_frontmatter_lines_is_replaced() {
    for (clip, edit_mode) in [("new", false), ("- new", false), ("- new", true)] {
        let mut fixture = Fixture::new(PAGE);
        fixture.run(Command::GoToPageProperty);
        // Enter at the end of the first line adds an empty one.
        fixture.run(Command::End);
        fixture.run(Command::SplitBlock);
        assert_eq!(fixture.texts(), ["a:: 1", "", "b:: 2", "body"]);
        if edit_mode {
            fixture.clipboard.borrow_mut().text = Some(clip.to_string());
            fixture.run(Command::PasteFromClipboard);
        } else {
            fixture.run(Command::EnterSelectionMode);
            fixture.paste_in_select_mode(clip);
        }
        assert_eq!(
            fixture.texts(),
            ["a:: 1", "b:: 2", "new", "body"],
            "{clip} {edit_mode}"
        );
    }
}

#[test]
fn a_selection_beginning_with_a_frontmatter_line_is_replaced() {
    let cases = [
        // Both frontmatter lines: the new blocks come first on the page.
        (PAGE, 0, vec!["new", "body"]),
        // The last line and the content behind it.
        (PAGE, 1, vec!["a:: 1", "new"]),
        // Lines before a remaining one: the new blocks come behind that one.
        (
            "a:: 1\nb:: 2\nc:: 3\n- body\n",
            0,
            vec!["c:: 3", "new", "body"],
        ),
    ];
    for (markdown, first, expected) in cases {
        for clip in ["new", "- new"] {
            let mut fixture = Fixture::new(markdown);
            fixture.select_line(first);
            fixture.run(Command::ExtendBlockSelectionDown);
            let before = fixture.roots();
            let mode = fixture.executor.editor_mode();
            fixture.paste_in_select_mode(clip);
            assert_eq!(fixture.texts(), expected, "{first} {clip}");

            fixture.run(Command::Undo);
            assert_eq!(fixture.roots(), before);
            assert_eq!(fixture.executor.editor_mode(), mode);
            fixture.run(Command::Redo);
            assert_eq!(fixture.texts(), expected);
        }
    }
}

#[test]
fn text_typed_into_a_block_moved_out_of_the_frontmatter_is_saved() {
    let mut fixture = Fixture::new(PAGE);
    let page = PageKey::from_name("Foo");
    let line = fixture.roots()[0];
    let child = fixture.executor.document.create_block_with_text("moved");
    fixture.executor.document.set_parent(&child, Some(line));
    save_page(
        &mut fixture.executor.document,
        &page,
        fixture.workspace.path(),
        &AppConfig::default(),
    )
    .unwrap();

    set_cursor(&mut fixture.executor, child, 5);
    fixture.run(Command::InsertText { text: "!".into() });
    fixture.save();
    assert_eq!(fixture.file(), "a:: 1\nb:: 2\n- moved!\n- body\n");
}
