//! A cursor or character selection must never act on text it was not taken
//! from (`spec/20-editor-interaction.md` §2.3.3, §2.4 and §11.1).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

/// Pages "Foo" (shown first) and "Other", loaded from disk.
struct Fixture {
    _workspace: tempfile::TempDir,
    executor: CommandExecutor,
}

impl Fixture {
    fn new(markdown: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(pages.join("Foo.md"), markdown).unwrap();
        std::fs::write(pages.join("Other.md"), "- other page text\n").unwrap();

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Foo");
        let first = document.get_page(&page).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        executor.workspace_dir = Some(workspace.path().to_path_buf());
        executor.view_mode = ViewMode::single_page(page);
        Fixture {
            _workspace: workspace,
            executor,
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

    fn text(&self, block_id: BlockId) -> String {
        self.executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content()
    }

    /// Change the text of a block outside any command.
    fn replace_text(&mut self, block_id: BlockId, text: &str) {
        let block = self.executor.document.get_block_mut(&block_id).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, text);
    }

    fn run(&mut self, command: Command) {
        let result = self.executor.execute(command.clone());
        assert!(result.success, "{command:?} failed");
    }

    fn place(&mut self, block_id: BlockId, byte_offset: usize) {
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block_id, byte_offset),
            char_selection: None,
        });
    }

    /// Select `selected`, which must occur in the block, from left to right.
    fn select(&mut self, block_id: BlockId, selected: &str) {
        let text = self.text(block_id);
        let start = text.find(selected).unwrap();
        self.place(block_id, start);
        for _ in selected.chars() {
            self.run(Command::ExtendSelectionRight);
        }
        assert_eq!(self.selected_text().as_deref(), Some(selected));
    }

    fn rename(&mut self, new_name: &str) {
        self.run(Command::ConfirmRenamePage {
            new_name: new_name.to_string(),
        });
    }

    fn open(&mut self, name: &str) {
        self.run(Command::OpenPageByName {
            query: name.to_string(),
        });
    }

    fn cursor(&self) -> (BlockId, usize) {
        let mode = self.executor.editor_mode();
        let cursor = mode.cursor().expect("Edit mode");
        (cursor.block_id, cursor.byte_offset)
    }

    fn has_selection(&self) -> bool {
        self.executor.editor_mode().has_char_selection()
    }

    /// Text between anchor and cursor; panics on an invalid offset.
    fn selected_text(&self) -> Option<String> {
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = self.executor.editor_mode()
        else {
            return None;
        };
        let anchor = char_selection.as_ref()?.anchor_offset;
        let text = self.text(cursor.block_id);
        let (start, end) = (
            anchor.min(cursor.byte_offset),
            anchor.max(cursor.byte_offset),
        );
        Some(text[start..end].to_string())
    }
}

#[test]
fn back_does_not_restore_a_selection_over_changed_text() {
    let mut fixture = Fixture::new("- alpha beta\n");
    let block = fixture.block("alpha beta");
    fixture.select(block, "beta");
    fixture.open("Other");
    fixture.replace_text(block, "gamma delta");

    fixture.run(Command::NavigateBack);

    assert_eq!(fixture.cursor(), (block, 10));
    assert!(!fixture.has_selection());
}

#[test]
fn back_to_a_shorter_text_puts_the_cursor_at_the_block_start() {
    let mut fixture = Fixture::new("- alpha beta\n");
    let block = fixture.block("alpha beta");
    fixture.select(block, "beta");
    fixture.open("Other");
    fixture.replace_text(block, "ab");

    fixture.run(Command::NavigateBack);
    assert_eq!(fixture.cursor(), (block, 0));
    assert!(!fixture.has_selection());

    fixture.run(Command::MoveLeft);
}

#[test]
fn back_moves_a_cursor_inside_a_grapheme_to_its_start() {
    let mut fixture = Fixture::new("- abcd\n");
    let block = fixture.block("abcd");
    fixture.place(block, 2);
    fixture.open("Other");
    // Offset 2 is now between a letter and its combining mark.
    fixture.replace_text(block, "ae\u{301}z");

    fixture.run(Command::NavigateBack);

    assert_eq!(fixture.cursor(), (block, 1));
}

/// Store an Edit view of a page at offset 4, change the text while another
/// page is open and return through the view-state store.
fn reopen_page_with_changed_text(changed: &str) -> (usize, usize) {
    let mut fixture = Fixture::new("- abcdef\n");
    let block = fixture.block("abcdef");
    fixture.place(block, 4);
    // The application stores the view before it leaves it.
    fixture.executor.save_current_view_state(0);
    fixture.open("Other");
    fixture.replace_text(block, changed);

    fixture.open("Foo");

    let (cursor_block, offset) = fixture.cursor();
    assert_eq!(cursor_block, block);
    (offset, fixture.text(block).len())
}

#[test]
fn reopened_page_with_a_shorter_text_puts_the_cursor_at_the_block_start() {
    assert_eq!(reopen_page_with_changed_text("ab"), (0, 2));
}

#[test]
fn reopened_page_moves_a_cursor_inside_a_grapheme_to_its_start() {
    // Offset 4 is now between a letter and its combining mark.
    assert_eq!(reopen_page_with_changed_text("abce\u{301}f").0, 3);
}

/// As above, with a block of today's journal in the Journal Stream.
fn reopen_stream_with_changed_text(changed: &str) -> (usize, usize) {
    let mut fixture = Fixture::new("- page text\n");
    fixture.run(Command::ToggleJournalStream);
    let block = fixture.cursor().0;
    fixture.replace_text(block, "abcdef");
    fixture.place(block, 4);
    fixture.executor.save_current_view_state(0);
    fixture.open("Other");
    fixture.replace_text(block, changed);

    fixture.run(Command::ToggleJournalStream);

    let (cursor_block, offset) = fixture.cursor();
    assert_eq!(cursor_block, block);
    (offset, fixture.text(block).len())
}

#[test]
fn reopened_stream_with_a_shorter_text_puts_the_cursor_at_the_block_start() {
    assert_eq!(reopen_stream_with_changed_text("ab"), (0, 2));
}

#[test]
fn reopened_stream_moves_a_cursor_inside_a_grapheme_to_its_start() {
    assert_eq!(reopen_stream_with_changed_text("abce\u{301}f").0, 3);
}

#[test]
fn forward_does_not_restore_a_selection_over_changed_text() {
    let mut fixture = Fixture::new("- alpha beta\n");
    fixture.open("Other");
    let block = fixture.block("other page text");
    fixture.select(block, "page");
    fixture.run(Command::NavigateBack);
    fixture.replace_text(block, "completely different");

    fixture.run(Command::NavigateForward);

    assert_eq!(fixture.cursor(), (block, 10));
    assert!(!fixture.has_selection());
}

#[test]
fn return_from_page_properties_does_not_restore_a_selection() {
    let mut fixture = Fixture::new("- alpha beta\n");
    let block = fixture.block("alpha beta");
    fixture.select(block, "beta");
    fixture.run(Command::GoToPageProperty);
    fixture.replace_text(block, "gamma delta");

    fixture.run(Command::GoToPageProperty);

    assert_eq!(fixture.cursor(), (block, 10));
    assert!(!fixture.has_selection());
}

#[test]
fn undo_after_a_rename_drops_the_selection_in_a_rewritten_block() {
    let mut fixture = Fixture::new("- first\n- [[Foo]] word\n");
    let block = fixture.block("[[Foo]] word");
    fixture.select(block, "word");
    fixture.run(Command::Indent);
    fixture.rename("B");

    fixture.run(Command::Undo);
    assert!(!fixture.has_selection());
    fixture.run(Command::CopySelection);

    fixture.run(Command::Redo);
    assert!(!fixture.has_selection());
}

#[test]
fn redo_after_a_rename_drops_the_selection_in_a_rewritten_block() {
    let mut fixture = Fixture::new("- first\n- [[Foo]] word\n");
    let block = fixture.block("[[Foo]] word");
    fixture.place(block, 0);
    fixture.run(Command::Indent);
    // Redo restores the mode in which Undo ran.
    fixture.select(block, "word");
    fixture.run(Command::Undo);
    fixture.rename("B");

    fixture.run(Command::Redo);

    assert!(!fixture.has_selection());
}

#[test]
fn undo_after_a_rename_keeps_the_selection_of_a_step_on_another_block() {
    let mut fixture = Fixture::new("- first\n- second word\n- [[Foo]]\n");
    let block = fixture.block("second word");
    fixture.select(block, "word");
    fixture.run(Command::Indent);
    fixture.rename("Bar");

    fixture.run(Command::Undo);

    assert_eq!(fixture.selected_text().as_deref(), Some("word"));
}

#[test]
fn undo_of_an_ordinary_edit_restores_the_selection() {
    let mut fixture = Fixture::new("- first\n- second word\n");
    let block = fixture.block("second word");
    fixture.select(block, "word");
    fixture.run(Command::DeleteSelection);

    fixture.run(Command::Undo);

    assert_eq!(fixture.selected_text().as_deref(), Some("word"));
}

#[test]
fn table_edit_drops_the_selection_and_undo_restores_it() {
    let original = "| Name |\n| --- |\n| Bartholomew |\nafter the table";
    let mut fixture = Fixture::new("- placeholder\n");
    let block = fixture.block("placeholder");
    fixture.replace_text(block, original);
    fixture.select(block, "table");

    let table_end = original.find("\nafter").unwrap();
    fixture.run(Command::ConfirmTableEdit {
        block_id: block,
        byte_range: 0..table_end,
        new_table_markdown: "| N |\n| --- |\n| B |".to_string(),
    });
    assert!(!fixture.has_selection());
    assert!(fixture.cursor().1 <= fixture.text(block).len());
    fixture.run(Command::CopySelection);

    fixture.run(Command::Undo);
    assert_eq!(fixture.text(block), original);
    assert_eq!(fixture.selected_text().as_deref(), Some("table"));
}

#[test]
fn delete_after_a_rename_does_not_delete_unselected_text() {
    let mut fixture = Fixture::new("- [[Foo]] one two\n");
    let block = fixture.block("[[Foo]] one two");
    fixture.select(block, "one");
    fixture.rename("Longer name");
    assert!(!fixture.has_selection());

    fixture.run(Command::DeleteBackward);

    assert_eq!(fixture.text(block), "[[Longer name]] on two");
}

#[test]
fn copy_after_a_rename_to_a_much_shorter_name() {
    let mut fixture = Fixture::new("- [[Foo]][[Foo]][[Foo]] x\n");
    let block = fixture.block("[[Foo]][[Foo]][[Foo]] x");
    fixture.select(block, "x");
    fixture.rename("B");

    fixture.run(Command::CopySelection);

    assert!(!fixture.has_selection());
    assert_eq!(fixture.cursor(), (block, fixture.text(block).len()));
}

#[test]
fn move_after_a_rename_with_umlauts_behind_a_link() {
    let mut fixture = Fixture::new("- [[Foo]] \u{e4}\u{f6}\u{fc}\n");
    let block = fixture.block("[[Foo]] \u{e4}\u{f6}\u{fc}");
    let end = fixture.text(block).len();
    fixture.place(block, end - 2);
    fixture.rename("Fo");

    fixture.run(Command::MoveLeft);

    let text = fixture.text(block);
    assert_eq!(fixture.cursor(), (block, text.find('\u{f6}').unwrap()));
}

#[test]
fn an_offset_inside_a_character_is_corrected_before_a_command() {
    let mut fixture = Fixture::new("- abc\n");
    let block = fixture.block("abc");
    fixture.select(block, "bc");
    fixture.replace_text(block, "\u{e4}\u{f6}");

    fixture.run(Command::CopySelection);

    assert_eq!(fixture.cursor(), (block, 2));
    assert!(!fixture.has_selection());
}

/// Type `typed` in front of `existing`, one command per character.
fn assert_typing_keeps_the_order(typed: &str, existing: &str) {
    let mut fixture = Fixture::new("- placeholder\n");
    let block = fixture.block("placeholder");
    fixture.replace_text(block, existing);
    fixture.place(block, 0);

    for character in typed.chars() {
        fixture.run(Command::InsertText {
            text: character.to_string(),
        });
    }

    assert_eq!(fixture.text(block), format!("{typed}{existing}"));
    assert_eq!(fixture.cursor(), (block, typed.len()));
}

#[test]
fn typing_a_flag_before_another_flag() {
    assert_typing_keeps_the_order("\u{1F1EB}\u{1F1F7}", "\u{1F1E9}\u{1F1EA}");
}

#[test]
fn typing_a_joined_emoji_before_another_emoji() {
    assert_typing_keeps_the_order("\u{1F469}\u{200D}\u{1F52C}", "\u{1F44D}");
}

#[test]
fn typing_before_a_combining_mark() {
    assert_typing_keeps_the_order("abc", "\u{301}z");
}

/// Cursor before and inside a link, behind it, behind two links and behind a
/// link with a label.
#[test]
fn rename_keeps_the_cursor_at_its_place_in_the_text() {
    const TEXT: &str = "\u{fc} [[Foo]] \u{e4} [[Foo]] \u{f6} [Label]([[Foo]]) end";
    let cases = [
        // (marker before the rename, bytes into it, marker after the rename)
        (" [[", 0, Some(" [["), 0),
        (" \u{e4} ", 1, Some(" \u{e4} "), 1),
        (" \u{f6} ", 1, Some(" \u{f6} "), 1),
        (" end", 1, Some(" end"), 1),
        // Inside the first link: behind it.
        ("Foo]] \u{e4}", 1, None, 0),
    ];

    for new_name in ["A much longer n\u{e4}me", "\u{d6}"] {
        for (marker, delta, new_marker, new_delta) in cases {
            let mut fixture = Fixture::new(&format!("- {TEXT}\n"));
            let block = fixture.block(TEXT);
            fixture.place(block, TEXT.find(marker).unwrap() + delta);

            fixture.rename(new_name);

            let text = fixture.text(block);
            let expected = match new_marker {
                Some(marker) => text.find(marker).unwrap() + new_delta,
                None => text.find(" \u{e4} ").unwrap(),
            };
            assert_eq!(
                fixture.cursor(),
                (block, expected),
                "{new_name}: {marker:?}"
            );
        }
    }
}

#[test]
fn rename_keeps_the_selection_of_a_block_without_links() {
    let mut fixture = Fixture::new("- [[Foo]]\n- plain words\n");
    let block = fixture.block("plain words");
    fixture.select(block, "words");

    fixture.rename("Bar");

    assert_eq!(fixture.selected_text().as_deref(), Some("words"));
}
