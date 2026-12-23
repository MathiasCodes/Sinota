//! Undo of a block merge restores the merged block exactly
//! (`spec/30-text-buffer.md` §8 B4).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, BlockIdType, BlockType, Document, PageKey};
use crate::core::format::resolve_block_refs_in_text;
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, save_page};
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

const ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

/// Page "Target" on disk, opened for editing, and page "Source", whose only
/// block references the block with [`ID`].
pub(super) struct Fixture {
    pub(super) workspace: tempfile::TempDir,
    pub(super) executor: CommandExecutor,
    pub(super) page: PageKey,
}

#[derive(Debug, PartialEq)]
pub(super) struct BlockState {
    pub(super) id: BlockId,
    pub(super) id_type: BlockIdType,
    pub(super) block_type: BlockType,
    pub(super) collapsed: bool,
    pub(super) parent: Option<BlockId>,
    pub(super) children: Vec<BlockId>,
    pub(super) text: String,
}

impl Fixture {
    pub(super) fn new(target: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(pages.join("Target.md"), target).unwrap();
        std::fs::write(pages.join("Source.md"), format!("- See (({ID}))\n")).unwrap();

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Target");
        let first = document.get_page(&page).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        executor.view_mode = ViewMode::single_page(page.clone());
        Fixture {
            workspace,
            executor,
            page,
        }
    }

    pub(super) fn block(&self, text: &str) -> BlockId {
        self.executor
            .document
            .blocks_for_page(&self.page)
            .into_iter()
            .find(|block| block.text_content() == text)
            .unwrap_or_else(|| panic!("no block {text:?}"))
            .id
    }

    pub(super) fn edit(&mut self, block: BlockId, byte_offset: usize) {
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, byte_offset),
            char_selection: None,
        });
    }

    pub(super) fn run(&mut self, command: Command) {
        let result = self.executor.execute(command.clone());
        assert!(result.success, "{command:?} failed");
    }

    /// Every block of the page in document order.
    pub(super) fn state(&self) -> Vec<BlockState> {
        self.state_of(&self.page)
    }

    pub(super) fn state_of(&self, page: &PageKey) -> Vec<BlockState> {
        let document = &self.executor.document;
        let mut pending = document.get_page(page).unwrap().root_blocks.clone();
        pending.reverse();
        let mut state = Vec::new();
        while let Some(id) = pending.pop() {
            let block = document.get_block(&id).unwrap();
            pending.extend(block.children.iter().rev());
            state.push(BlockState {
                id,
                id_type: block.id_type,
                block_type: block.block_type.clone(),
                collapsed: block.collapsed,
                parent: block.parent,
                children: block.children.clone(),
                text: block.text_content(),
            });
        }
        state
    }

    /// Save the page and return its Markdown.
    pub(super) fn save(&mut self) -> String {
        let document = &mut self.executor.document;
        document.mark_page_dirty(&self.page);
        save_page(
            document,
            &self.page,
            self.workspace.path(),
            &AppConfig::default(),
        )
        .unwrap();
        std::fs::read_to_string(self.workspace.path().join("pages/Target.md")).unwrap()
    }

    /// The referencing block as displayed after a restart.
    fn reference_after_restart(&self) -> String {
        let document = load_document(self.workspace.path(), &AppConfig::default()).unwrap();
        displayed_reference(&document)
    }
}

fn displayed_reference(document: &Document) -> String {
    let source = document.get_page(&PageKey::from_name("Source")).unwrap();
    let text = document
        .get_block(&source.root_blocks[0])
        .unwrap()
        .text_content();
    resolve_block_refs_in_text(&text, |id| {
        document.get_block(id).map(|block| block.text_content())
    })
    .0
}

/// Merge, Undo, Redo and Undo with a save after each step. The block with
/// [`ID`] is the one that is merged into its neighbour.
fn assert_round_trip(target: &str, command: Command, cursor_block: &str, at_end: bool) {
    let mut fixture = Fixture::new(target);
    let cursor_block_id = fixture.block(cursor_block);
    fixture.edit(cursor_block_id, if at_end { cursor_block.len() } else { 0 });
    let cursor = fixture.executor.editor_mode().cursor().cloned();

    let before = fixture.state();
    let saved_before = fixture.save();
    let merged_block = BlockId::from_str(ID).unwrap();
    assert!(saved_before.contains(&format!("id:: {ID}")));
    assert!(saved_before.contains("collapsed:: true"));
    assert_eq!(fixture.reference_after_restart(), "See merged");

    fixture.run(command);
    let merged = fixture.state();
    assert!(fixture.executor.document.get_block(&merged_block).is_none());
    let saved_merged = fixture.save();
    assert!(!saved_merged.contains(ID));

    for _ in 0..2 {
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), before);
        assert_eq!(fixture.executor.editor_mode().cursor().cloned(), cursor);
        assert!(
            fixture
                .executor
                .document
                .permanent_block_ids()
                .contains(&merged_block)
        );
        assert_eq!(fixture.save(), saved_before);
        assert_eq!(fixture.reference_after_restart(), "See merged");

        fixture.run(Command::Redo);
        assert_eq!(fixture.state(), merged);
        assert_eq!(fixture.save(), saved_merged);
    }
}

fn root_blocks() -> String {
    format!(
        "- before\n- merged\n  id:: {ID}\n  collapsed:: true\n    - one\n    - two\n        - deep\n- after\n"
    )
}

fn nested_blocks() -> String {
    format!(
        "- parent\n    - before\n    - merged\n      id:: {ID}\n      collapsed:: true\n        - one\n        - two\n    - after\n"
    )
}

fn first_child() -> String {
    format!(
        "- parent\n    - merged\n      id:: {ID}\n      collapsed:: true\n        - one\n        - two\n    - after\n"
    )
}

#[test]
fn undo_of_backspace_merge_restores_the_block() {
    for target in [root_blocks(), nested_blocks(), first_child()] {
        assert_round_trip(&target, Command::DeleteBackward, "merged", false);
    }
}

#[test]
fn undo_of_delete_merge_restores_the_block() {
    for (target, cursor_block) in [
        (root_blocks(), "before"),
        (nested_blocks(), "before"),
        (first_child(), "parent"),
    ] {
        assert_round_trip(&target, Command::DeleteForward, cursor_block, true);
    }
}

#[test]
fn undo_of_word_backspace_merge_restores_the_block() {
    for target in [root_blocks(), nested_blocks()] {
        assert_round_trip(&target, Command::DeleteWordBackward, "merged", false);
    }
}

#[test]
fn undo_of_word_delete_merge_restores_the_block() {
    for target in [root_blocks(), nested_blocks()] {
        assert_round_trip(&target, Command::DeleteWordForward, "before", true);
    }
}

#[test]
fn undo_keeps_a_temporary_id_temporary() {
    let mut fixture = Fixture::new("- before\n- merged\n");
    let merged = fixture.block("merged");
    fixture.edit(merged, 0);
    let before = fixture.state();

    fixture.run(Command::DeleteBackward);
    fixture.run(Command::Undo);

    assert_eq!(fixture.state(), before);
    assert_eq!(fixture.save(), "- before\n- merged\n");
}

/// Copying a reference makes the ID permanent without an undo step, so the
/// redone merge must not go back to the ID kind from before the first merge.
#[test]
fn undo_after_redo_keeps_an_id_made_permanent_in_between() {
    let mut fixture = Fixture::new("- before\n- merged\n");
    let merged = fixture.block("merged");
    fixture.edit(merged, 0);

    fixture.run(Command::DeleteBackward);
    fixture.run(Command::Undo);
    fixture.run(Command::CopyBlockReference);
    let promoted = fixture.state();
    assert_eq!(promoted[1].id_type, BlockIdType::Permanent);

    fixture.run(Command::Redo);
    fixture.run(Command::Undo);

    assert_eq!(fixture.state(), promoted);
    assert!(fixture.save().contains(&format!("id:: {merged}")));
}

#[test]
fn undo_of_property_merge_restores_a_property_block() {
    for command in [Command::MergeWithPrevious, Command::DeleteBackward] {
        let mut fixture = Fixture::new("alias:: other\nstatus:: active\n\n- content\n");
        let status = fixture.block("status:: active");
        fixture.edit(status, 0);
        let before = fixture.state();
        let saved_before = fixture.save();
        assert_eq!(before[1].block_type, BlockType::Property);

        fixture.run(command);
        let merged = fixture.state();
        for _ in 0..2 {
            fixture.run(Command::Undo);
            assert_eq!(fixture.state(), before);
            assert_eq!(fixture.save(), saved_before);

            fixture.run(Command::Redo);
            assert_eq!(fixture.state(), merged);
        }
    }
}

/// Current behaviour, not a requirement: the reference text stays as written
/// and resolves to nothing while the block is merged.
#[test]
fn reference_to_a_merged_block_is_unresolved_until_undo() {
    let mut fixture = Fixture::new(&root_blocks());
    let merged = fixture.block("merged");
    let source = fixture
        .executor
        .document
        .get_page(&PageKey::from_name("Source"))
        .unwrap()
        .root_blocks[0];
    fixture.edit(merged, 0);

    fixture.run(Command::DeleteBackward);
    assert_eq!(
        displayed_reference(&fixture.executor.document),
        "See [Block not found]"
    );
    let source_text = fixture
        .executor
        .document
        .get_block(&source)
        .unwrap()
        .text_content();
    assert_eq!(source_text, format!("See (({ID}))"));
    fixture.save();
    assert_eq!(fixture.reference_after_restart(), "See [Block not found]");

    fixture.run(Command::Undo);
    assert_eq!(
        displayed_reference(&fixture.executor.document),
        "See merged"
    );
    let index = fixture.executor.link_index.borrow();
    assert_eq!(index.get_block_backlinks(&merged), vec![source]);
}
