//! `ToggleNumberedList` (`spec/194-numbered-lists.md` §5 and NL-8).

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, ListOwner, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::{load_document, save_page};
use crate::core::view_mode::{SinglePageCursorContext, ViewMode};
use std::cell::RefCell;
use std::rc::Rc;

fn page(document: &mut Document, name: &str) -> PageKey {
    document.get_or_create_page(name.to_string());
    PageKey::from_name(name)
}

fn root(document: &mut Document, page: &PageKey, text: &str) -> BlockId {
    let id = document.create_block_with_text(text);
    document.add_root_block_to_page(page, id);
    id
}

fn child(document: &mut Document, parent: BlockId, text: &str) -> BlockId {
    let id = document.create_block_with_text(text);
    document.set_parent(&id, Some(parent));
    id
}

fn frontmatter(document: &mut Document, page: &PageKey, line: &str) {
    document.add_property_block(page, line).expect("page");
}

fn executor(mut document: Document, page: &PageKey, block: BlockId) -> CommandExecutor {
    document.clear_all_dirty_flags();
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(block, 0), index, 1000);
    executor.view_mode = ViewMode::single_page(page.clone());
    select(&mut executor, block);
    executor
}

fn select(executor: &mut CommandExecutor, block: BlockId) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

fn select_many(executor: &mut CommandExecutor, blocks: &[BlockId]) {
    select(executor, blocks[0]);
    let mut mode = executor.editor_mode().clone();
    mode.set_multi_block_selection(blocks[0], blocks.to_vec());
    executor.set_editor_mode(mode);
}

fn toggle(executor: &mut CommandExecutor) {
    assert!(executor.execute(Command::ToggleNumberedList).success);
}

fn text(executor: &CommandExecutor, block: BlockId) -> String {
    executor.document.get_block(&block).unwrap().text_content()
}

fn root_texts(executor: &CommandExecutor, page: &PageKey) -> Vec<String> {
    executor
        .document
        .get_page(page)
        .unwrap()
        .root_blocks
        .iter()
        .map(|id| text(executor, *id))
        .collect()
}

fn is_dirty(executor: &CommandExecutor, page: &PageKey) -> bool {
    executor.document.get_page(page).unwrap().dirty
}

fn assert_no_op(executor: &mut CommandExecutor) {
    let generation = executor.document.workspace_generation();
    let result = executor.execute(Command::ToggleNumberedList);
    assert!(result.success);
    assert_eq!(executor.undo_stack_len(), 0);
    assert!(executor.document.pages().all(|page| !page.dirty));
    assert_eq!(executor.document.workspace_generation(), generation);
}

/// Block texts in document order after saving and reloading the page. A copy
/// is saved, so the next call does not expect the file of this one.
fn reloaded_texts(executor: &CommandExecutor, page: &PageKey) -> Vec<String> {
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = executor.document.clone();
    save_page(&mut document, page, workspace.path(), &config).unwrap();
    let loaded = load_document(workspace.path(), &config).unwrap();
    let mut pending = loaded.get_page(page).unwrap().root_blocks.clone();
    pending.reverse();
    let mut texts = Vec::new();
    while let Some(id) = pending.pop() {
        let block = loaded.get_block(&id).unwrap();
        texts.push(block.text_content());
        pending.extend(block.children.iter().rev());
    }
    texts
}

#[test]
fn child_block_toggles_its_parent_with_undo_redo_and_persistence() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let parent = root(&mut document, &key, "Liste");
    let item = child(&mut document, parent, "Milch");
    let mut executor = executor(document, &key, item);
    let owner = ListOwner::Block(parent);

    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste\nlist:: numbered");
    assert_eq!(
        executor.document.numbered_list_items(&owner),
        Some(&[item][..])
    );
    assert!(is_dirty(&executor, &key));
    assert_eq!(executor.editor_mode().selected_block(), Some(item));

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(text(&executor, parent), "Liste");
    assert_eq!(executor.document.numbered_list_items(&owner), None);
    assert_eq!(reloaded_texts(&executor, &key), ["Liste", "Milch"]);

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(text(&executor, parent), "Liste\nlist:: numbered");
    assert_eq!(
        reloaded_texts(&executor, &key),
        ["Liste\nlist:: numbered", "Milch"]
    );

    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste");
    assert_eq!(executor.undo_stack_len(), 2);
}

#[test]
fn edit_mode_keeps_the_cursor_at_the_same_character() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let parent = root(&mut document, &key, "Liste");
    let item = child(&mut document, parent, "Milch");
    let mut executor = executor(document, &key, item);
    let mode = EditorMode::Edit {
        cursor: Cursor::new(item, 3),
        char_selection: None,
    };
    executor.set_editor_mode(mode.clone());

    toggle(&mut executor);
    assert_eq!(executor.editor_mode(), mode);
    assert_eq!(text(&executor, item), "Milch");
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(executor.editor_mode(), mode);
}

#[test]
fn root_block_toggles_the_frontmatter_with_undo_redo_and_persistence() {
    for existing in [None, Some("title:: Keep")] {
        let mut document = Document::new();
        let key = page(&mut document, "Shopping");
        if let Some(line) = existing {
            frontmatter(&mut document, &key, line);
        }
        let item = root(&mut document, &key, "Milch");
        let mut executor = executor(document, &key, item);
        let before = root_texts(&executor, &key);
        let mut numbered: Vec<String> = existing.map(str::to_string).into_iter().collect();
        numbered.extend(["list:: numbered".to_string(), "Milch".to_string()]);

        toggle(&mut executor);
        assert_eq!(root_texts(&executor, &key), numbered);
        assert_eq!(
            executor
                .document
                .numbered_list_items(&ListOwner::Page(key.clone())),
            Some(&[item][..])
        );
        assert!(is_dirty(&executor, &key));

        assert!(executor.execute(Command::Undo).success);
        assert_eq!(root_texts(&executor, &key), before);
        assert_eq!(reloaded_texts(&executor, &key), before);
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(root_texts(&executor, &key), numbered);
        assert_eq!(reloaded_texts(&executor, &key), numbered);

        toggle(&mut executor);
        assert_eq!(root_texts(&executor, &key), before);
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(root_texts(&executor, &key), numbered);
    }
}

#[test]
fn journal_day_page_is_numbered_from_the_journal_stream() {
    let mut document = Document::new();
    let key = page(&mut document, "2026_12_22");
    let item = root(&mut document, &key, "Milch");
    let mut executor = executor(document, &key, item);
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));
    select(&mut executor, item);

    toggle(&mut executor);
    assert_eq!(root_texts(&executor, &key), ["list:: numbered", "Milch"]);
    assert!(is_dirty(&executor, &key));
    assert_eq!(
        reloaded_texts(&executor, &key),
        ["list:: numbered", "Milch"]
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor, &key), ["Milch"]);
}

#[test]
fn other_values_stay_and_every_numbering_line_is_removed() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    frontmatter(&mut document, &key, "list:: numbered");
    frontmatter(&mut document, &key, "title:: Keep");
    frontmatter(&mut document, &key, "LIST:: Numbered");
    let parent = root(
        &mut document,
        &key,
        "Liste\nlist:: numbered\nnote\nlist:: numbered",
    );
    let item = child(&mut document, parent, "Milch");
    let other = root(&mut document, &key, "Andere\nlist:: other");
    let other_item = child(&mut document, other, "Brot");
    let mut executor = executor(document, &key, item);

    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste\nnote");

    select(&mut executor, other_item);
    toggle(&mut executor);
    assert_eq!(
        text(&executor, other),
        "Andere\nlist:: other\nlist:: numbered"
    );
    toggle(&mut executor);
    assert_eq!(text(&executor, other), "Andere\nlist:: other");

    let before = root_texts(&executor, &key);
    select(&mut executor, parent);
    toggle(&mut executor);
    assert_eq!(
        root_texts(&executor, &key),
        ["title:: Keep", "Liste\nnote", "Andere\nlist:: other"]
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor, &key), before);
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(root_texts(&executor, &key).len(), 3);
}

#[test]
fn unclosed_fence_and_empty_owner_text_round_trip() {
    for (original, numbered) in [
        (
            "Code\n```rust\nlet a = 1;",
            "Code\nlist:: numbered\n```rust\nlet a = 1;",
        ),
        (
            "Code\n```\nlist:: numbered",
            "Code\nlist:: numbered\n```\nlist:: numbered",
        ),
        ("", "\nlist:: numbered"),
    ] {
        let mut document = Document::new();
        let key = page(&mut document, "Shopping");
        let parent = root(&mut document, &key, original);
        let item = child(&mut document, parent, "Milch");
        let mut executor = executor(document, &key, item);

        toggle(&mut executor);
        assert_eq!(text(&executor, parent), numbered);
        assert!(
            executor
                .document
                .numbered_list_items(&ListOwner::Block(parent))
                .is_some()
        );
        // Behind an unclosed fence the child is read back as part of the
        // parent, with or without the numbering line.
        assert!(reloaded_texts(&executor, &key)[0].starts_with(numbered));
        toggle(&mut executor);
        assert_eq!(text(&executor, parent), original);
    }
}

#[test]
fn fence_opened_in_the_first_line_leaves_no_position_for_the_line() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let parent = root(&mut document, &key, "```\ncode");
    let item = child(&mut document, parent, "Milch");
    let mut executor = executor(document, &key, item);
    assert_no_op(&mut executor);
}

#[test]
fn several_owners_change_in_one_transaction_and_only_their_pages_become_dirty() {
    let mut document = Document::new();
    let first_day = page(&mut document, "2026_12_22");
    let second_day = page(&mut document, "2026_12_21");
    let third_day = page(&mut document, "2026_12_20");
    let parent = root(&mut document, &first_day, "Liste");
    let item = child(&mut document, parent, "Milch");
    let loose = root(&mut document, &second_day, "Brot");
    let numbered = root(&mut document, &third_day, "Schon\nlist:: numbered");
    let numbered_item = child(&mut document, numbered, "Ei");
    let mut executor = executor(document, &first_day, item);
    assert!(executor.execute(Command::ToggleJournalStream).success);

    // The anchor's owner is already numbered, so it stays untouched.
    select_many(&mut executor, &[item, loose, numbered_item]);
    toggle(&mut executor);
    assert_eq!(executor.undo_stack_len(), 1);
    select_many(&mut executor, &[numbered_item, item]);
    executor.document.clear_all_dirty_flags();
    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste");
    assert_eq!(text(&executor, numbered), "Schon");
    assert!(!is_dirty(&executor, &second_day));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(text(&executor, parent), "Liste\nlist:: numbered");
    assert_eq!(text(&executor, numbered), "Schon\nlist:: numbered");

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(text(&executor, parent), "Liste");
    assert_eq!(root_texts(&executor, &second_day), ["Brot"]);
    assert_eq!(text(&executor, numbered), "Schon\nlist:: numbered");

    executor.document.clear_all_dirty_flags();
    select_many(&mut executor, &[item, loose, numbered_item]);
    assert!(executor.execute(Command::ToggleNumberedList).success);
    assert!(is_dirty(&executor, &first_day));
    assert!(is_dirty(&executor, &second_day));
    assert!(!is_dirty(&executor, &third_day));
}

#[test]
fn unchanged_anchor_page_stays_clean() {
    let mut document = Document::new();
    let first_day = page(&mut document, "2026_12_22");
    let second_day = page(&mut document, "2026_12_21");
    let numbered = root(&mut document, &first_day, "Schon\nlist:: numbered");
    let numbered_item = child(&mut document, numbered, "Ei");
    let plain = root(&mut document, &second_day, "Liste\nlist:: other");
    let plain_item = child(&mut document, plain, "Brot");
    let mut executor = executor(document, &first_day, numbered_item);
    assert!(executor.execute(Command::ToggleJournalStream).success);
    // Switching on, decided by the first block; the anchor's owner has it.
    select_many(&mut executor, &[plain_item, numbered_item]);
    let mut mode = executor.editor_mode().clone();
    if let EditorMode::Select { selected_block, .. } = &mut mode {
        *selected_block = Some(numbered_item);
    }
    executor.set_editor_mode(mode);
    executor.document.clear_all_dirty_flags();

    toggle(&mut executor);
    assert!(is_dirty(&executor, &second_day));
    assert!(!is_dirty(&executor, &first_day));
}

#[test]
fn excerpt_root_is_a_no_op_and_its_children_toggle_it() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let parent = root(&mut document, &key, "Liste");
    let item = child(&mut document, parent, "Milch");
    let mut executor = executor(document, &key, parent);
    assert!(executor.execute(Command::OpenBlockExcerpt).success);
    select(&mut executor, parent);
    assert_no_op(&mut executor);

    select(&mut executor, item);
    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste\nlist:: numbered");
}

#[test]
fn excerpt_selection_ignores_the_root_and_blocks_outside_the_excerpt() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let parent = root(&mut document, &key, "Liste");
    let item = child(&mut document, parent, "Milch");
    let sibling = root(&mut document, &key, "Daneben");
    let mut executor = executor(document, &key, parent);
    assert!(executor.execute(Command::OpenBlockExcerpt).success);

    select_many(&mut executor, &[parent, sibling]);
    assert_no_op(&mut executor);

    select_many(&mut executor, &[parent, item, sibling]);
    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste\nlist:: numbered");
    assert_eq!(root_texts(&executor, &key).len(), 2);

    select_many(&mut executor, &[parent, item]);
    toggle(&mut executor);
    assert_eq!(text(&executor, parent), "Liste");
}

#[test]
fn edit_mode_on_a_root_block_keeps_the_cursor_behind_the_new_line() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    let item = root(&mut document, &key, "Milch");
    let mut executor = executor(document, &key, item);
    let mode = EditorMode::Edit {
        cursor: Cursor::new(item, 3),
        char_selection: None,
    };
    executor.set_editor_mode(mode.clone());

    toggle(&mut executor);
    assert_eq!(root_texts(&executor, &key), ["list:: numbered", "Milch"]);
    assert_eq!(executor.editor_mode(), mode);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor, &key), ["Milch"]);
    assert_eq!(executor.editor_mode(), mode);
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(root_texts(&executor, &key), ["list:: numbered", "Milch"]);
    assert_eq!(executor.editor_mode(), mode);
}

fn rename(executor: &mut CommandExecutor, name: &str) -> PageKey {
    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: name.to_string(),
    });
    assert!(result.success);
    PageKey::from_name(name)
}

/// Every block is a root block of `page` and every root ID has its block.
fn assert_roots_match_blocks(executor: &CommandExecutor, page: &PageKey) {
    let roots = &executor.document.get_page(page).unwrap().root_blocks;
    assert!(
        roots
            .iter()
            .all(|id| executor.document.get_block(id).is_some())
    );
    assert_eq!(executor.document.blocks().count(), roots.len());
}

#[test]
fn undo_after_a_page_rename_restores_the_frontmatter_line() {
    for start_numbered in [false, true] {
        let before: &[&str] = if start_numbered {
            &["list:: numbered", "Milch"]
        } else {
            &["Milch"]
        };
        let mut document = Document::new();
        let key = page(&mut document, "Shopping");
        if start_numbered {
            frontmatter(&mut document, &key, "list:: numbered");
        }
        let item = root(&mut document, &key, "Milch");
        let mut executor = executor(document, &key, item);
        toggle(&mut executor);
        let renamed = rename(&mut executor, "Groceries");
        executor.document.clear_all_dirty_flags();

        assert!(executor.execute(Command::Undo).success);
        assert_eq!(root_texts(&executor, &renamed), before);
        assert_roots_match_blocks(&executor, &renamed);
        assert!(is_dirty(&executor, &renamed));

        assert!(executor.execute(Command::Redo).success);
        assert_roots_match_blocks(&executor, &renamed);
    }
}

#[test]
fn unavailable_on_frontmatter_backlinks_and_cockpit() {
    let mut document = Document::new();
    let key = page(&mut document, "Shopping");
    frontmatter(&mut document, &key, "title:: Keep");
    let item = root(&mut document, &key, "TODO Milch");
    let property = document.get_page(&key).unwrap().root_blocks[0];
    let other = page(&mut document, "Other");
    let backlink = root(&mut document, &other, "[[Shopping]]");

    let mut frontmatter_line = executor(document.clone(), &key, property);
    assert_no_op(&mut frontmatter_line);
    select_many(&mut frontmatter_line, &[item, property]);
    assert_no_op(&mut frontmatter_line);

    let mut backlinks = executor(document.clone(), &key, backlink);
    backlinks.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    assert_no_op(&mut backlinks);

    let mut cockpit = executor(document, &key, item);
    assert!(cockpit.execute(Command::OpenTasksOverview).success);
    select(&mut cockpit, item);
    assert_no_op(&mut cockpit);
}
