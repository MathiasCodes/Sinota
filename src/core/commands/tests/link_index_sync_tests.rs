use crate::core::commands::{Command, CommandExecutor};
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, ViewMode};
use chrono::NaiveDate;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn link_index_updates_after_insert_text_in_single_page_mode() {
    let mut document = Document::new();
    let source_page = PageKey::from_name("source");
    let target_page = PageKey::from_name("target");

    document.get_or_create_page("source".to_string());
    document.get_or_create_page("target".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page, block_id);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);

    let cursor = Cursor::new(block_id, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::single_page(source_page);

    let result = executor.execute(Command::InsertText {
        text: "[[target]]".to_string(),
    });
    assert!(result.success);

    let backlinks = link_index.borrow().get_page_backlinks(&target_page);
    assert_eq!(backlinks, vec![block_id]);
}

#[test]
fn insert_text_hot_path_does_not_trigger_full_link_index_rebuild() {
    let mut document = Document::new();
    let source_page = PageKey::from_name("source");

    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page, block_id);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let rebuilds_before = link_index.borrow().rebuild_count();

    let cursor = Cursor::new(block_id, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::single_page(source_page);

    let result = executor.execute(Command::InsertText {
        text: "x".to_string(),
    });
    assert!(result.success);

    let rebuilds_after = link_index.borrow().rebuild_count();
    assert_eq!(
        rebuilds_after, rebuilds_before,
        "incremental edit path must not call rebuild_from_document"
    );
}

#[test]
fn link_index_removes_deleted_block_links_after_merge_at_block_start() {
    let mut document = Document::new();
    let source_page = PageKey::from_name("source");
    let target_page = PageKey::from_name("target");

    document.get_or_create_page("source".to_string());
    document.get_or_create_page("target".to_string());

    let first_block = document.create_block();
    document.add_root_block_to_page(&source_page, first_block);
    document
        .get_block_mut(&first_block)
        .expect("first block exists")
        .insert_text(0, "prefix ");

    let second_block = document.create_block();
    document.add_root_block_to_page(&source_page, second_block);
    document
        .get_block_mut(&second_block)
        .expect("second block exists")
        .insert_text(0, "[[target]]");

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target_page),
        vec![second_block]
    );

    let cursor = Cursor::new(second_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::single_page(source_page);

    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success);

    let backlinks = link_index.borrow().get_page_backlinks(&target_page);
    assert_eq!(backlinks, vec![first_block]);
    assert!(
        executor.document.get_block(&second_block).is_none(),
        "merged block should be deleted"
    );
}

#[test]
fn link_index_updates_after_insert_text_in_journal_stream_mode() {
    let mut document = Document::new();
    let date = NaiveDate::from_ymd_opt(2026, 2, 23).expect("valid date");
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal_key = PageKey::from_name(&journal_name);
    let target_page = PageKey::from_name("target");

    document.get_or_create_page(journal_name);
    document.get_or_create_page("target".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&journal_key, block_id);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);

    let cursor = Cursor::new(block_id, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: DateRange::single(date),
    };

    let result = executor.execute(Command::InsertText {
        text: "[[target]]".to_string(),
    });
    assert!(result.success);

    let backlinks = link_index.borrow().get_page_backlinks(&target_page);
    assert_eq!(backlinks, vec![block_id]);
}

#[test]
fn undo_triggers_full_rebuild_for_correctness_path() {
    let mut document = Document::new();
    let source_page = PageKey::from_name("source");

    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page, block_id);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let rebuilds_before = link_index.borrow().rebuild_count();

    let cursor = Cursor::new(block_id, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::single_page(source_page);

    let insert_result = executor.execute(Command::InsertText {
        text: "[[target]]".to_string(),
    });
    assert!(insert_result.success);

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let rebuilds_after = link_index.borrow().rebuild_count();
    assert_eq!(
        rebuilds_after,
        rebuilds_before + 1,
        "undo path should use full rebuild fallback"
    );
}

#[test]
fn configured_schemes_drive_executor_index_and_tag_suggestions_across_edits() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "[Meeting #weekly](onenote:x)");
    document.add_root_block_to_page(&page_key, block_id);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    let schemes = crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table;

    executor.set_link_schemes(schemes);
    assert!(link_index.borrow().tag_targets().is_empty());
    assert!(crate::core::autocomplete::tag_suggestions(&link_index.borrow(), "").is_empty());

    executor.editor_mode = crate::core::commands::EditorMode::Edit {
        cursor: Cursor::new(block_id, "[Meeting #weekly](onenote:x)".len()),
        char_selection: None,
    };
    assert!(
        executor
            .execute(Command::InsertText { text: "!".into() })
            .success
    );
    assert!(link_index.borrow().blocks_by_tag("weekly").is_empty());
    assert!(crate::core::autocomplete::tag_suggestions(&link_index.borrow(), "week").is_empty());

    assert!(
        executor
            .execute(Command::InsertText {
                text: " #weekly".into(),
            })
            .success
    );
    assert_eq!(link_index.borrow().blocks_by_tag("weekly"), vec![block_id]);
    let suggestions = crate::core::autocomplete::tag_suggestions(&link_index.borrow(), "week");
    assert_eq!(
        suggestions
            .iter()
            .map(|item| item.tag.as_str())
            .collect::<Vec<_>>(),
        vec!["weekly"]
    );
}

#[test]
fn indent_under_template_updates_backlinks_and_undo_redo_restore_membership() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let source = document.create_block_with_text("[[Alice]] #Meeting");
    document.add_root_block_to_page(&page, template);
    document.add_root_block_to_page(&page, source);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);

    assert!(executor.execute(Command::Indent).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
    assert_eq!(link_index.borrow().blocks_by_tag("meeting"), vec![source]);

    assert!(executor.execute(Command::Redo).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
}

#[test]
fn template_line_addition_and_emptying_refresh_descendant_index_membership() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let container = document.create_block_with_text("Container");
    let source = document.create_block_with_text("[[Alice]]");
    document.add_root_block_to_page(&page, container);
    document.set_parent(&source, Some(container));

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(container, "Container".len()),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);

    assert!(
        executor
            .execute(Command::InsertText {
                text: "\ntemplate:: Weekly".into()
            })
            .success
    );
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    for _ in 0.."Weekly".len() {
        assert!(executor.execute(Command::DeleteBackward).success);
    }
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
}

#[test]
fn removing_non_empty_template_line_restores_descendant_backlinks() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let container = document.create_block_with_text("Container\ntemplate:: Weekly");
    let source = document.create_block_with_text("[[Alice]]");
    document.add_root_block_to_page(&page, container);
    document.set_parent(&source, Some(container));

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(container, "Container\ntemplate:: Weekly".len()),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);

    for _ in 0.."\ntemplate:: Weekly".len() {
        assert!(executor.execute(Command::DeleteBackward).success);
    }
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
}

#[test]
fn smart_quote_breaking_fence_around_template_line_unindexes_descendants() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    // The template line sits inside a fence, so the block is no template.
    let container = document.create_block_with_text("```\ntemplate:: foo\n```");
    let source = document.create_block_with_text("[[Alice]]");
    document.add_root_block_to_page(&page, container);
    document.set_parent(&source, Some(container));

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(container, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.set_smart_quotes(crate::core::config::SmartQuotes::De);
    executor.view_mode = ViewMode::single_page(page);

    // Typing `"` breaks the fence (two undo steps); the block becomes a
    // template and its children leave the index.
    assert!(
        executor
            .execute(Command::InsertText {
                text: "\"".to_string()
            })
            .success
    );
    assert_eq!(
        executor
            .document
            .get_block(&container)
            .unwrap()
            .text_content(),
        "„“```\ntemplate:: foo\n```"
    );
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
}

#[test]
fn outdent_from_template_subtree_restores_descendant_backlinks() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let container = document.create_block_with_text("template:: Weekly");
    let source = document.create_block_with_text("[[Alice]]");
    document.add_root_block_to_page(&page, container);
    document.set_parent(&source, Some(container));

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);

    assert!(executor.execute(Command::Outdent).success);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
}

#[test]
fn move_selection_down_into_template_updates_reverse_index_across_undo_redo() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let parent = document.create_block_with_text("Parent");
    let template = document.create_block_with_text("template:: Weekly");
    let source = document.create_block_with_text("[[Alice]] #Meeting");
    document.add_root_block_to_page(&page, parent);
    document.add_root_block_to_page(&page, template);
    document.set_parent(&source, Some(parent));
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    executor.editor_mode = crate::core::commands::EditorMode::Select {
        selected_block: Some(source),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
    assert_eq!(link_index.borrow().blocks_by_tag("meeting"), vec![source]);
    assert!(executor.execute(Command::MoveSelectionDown).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        link_index.borrow().get_page_backlinks(&target),
        vec![source]
    );
    assert_eq!(link_index.borrow().blocks_by_tag("meeting"), vec![source]);
    assert!(executor.execute(Command::Redo).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
}

#[test]
fn deleting_template_subtree_keeps_links_excluded_across_undo_redo() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let child = document.create_block_with_text("[[Alice]] #Meeting");
    document.add_root_block_to_page(&page, template);
    document.set_parent(&child, Some(template));
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(template, 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    executor.editor_mode = crate::core::commands::EditorMode::Select {
        selected_block: Some(template),
        multi_block_selection: None,
        table_row_selection: None,
    };

    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    assert!(executor.execute(Command::DeleteSelectionSubtree).success);
    assert!(executor.document.get_block(&template).is_none());
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.document.get_block(&child).is_some());
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&child).is_none());
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
}

#[test]
fn split_before_template_line_refreshes_descendants_across_merge_undo_redo() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("target");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("target".to_string());
    let template = document.create_block_with_text("Title\ntemplate:: Weekly");
    let child = document.create_block_with_text("[[target]] #Meeting");
    document.add_root_block_to_page(&page, template);
    document.set_parent(&child, Some(template));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(template, "Title\n".len()),
        Rc::clone(&index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    assert!(executor.execute(Command::SplitBlock).success);
    assert_eq!(index.borrow().get_page_backlinks(&target), vec![child]);
    let split_block = executor
        .document
        .get_page(&PageKey::from_name("source"))
        .unwrap()
        .root_blocks
        .iter()
        .copied()
        .find(|id| *id != template)
        .unwrap();
    executor.editor_mode = crate::core::commands::EditorMode::Edit {
        cursor: Cursor::new(split_block, 0),
        char_selection: None,
    };
    assert!(executor.execute(Command::DeleteBackward).success);
    assert!(executor.document.get_block(&split_block).is_none());
    assert_eq!(
        index.borrow().get_page_backlinks(&target),
        if crate::core::templates::is_in_template_subtree(&executor.document, child) {
            vec![]
        } else {
            vec![child]
        }
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(index.borrow().get_page_backlinks(&target), vec![child]);
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        index.borrow().get_page_backlinks(&target),
        if crate::core::templates::is_in_template_subtree(&executor.document, child) {
            vec![]
        } else {
            vec![child]
        }
    );
}

#[test]
fn enter_on_empty_child_refreshes_moved_sibling_grandchild() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("target");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("target".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let empty_child = document.create_block();
    let sibling = document.create_block_with_text("Sibling");
    let grandchild = document.create_block_with_text("[[target]] #Meeting");
    document.add_root_block_to_page(&page, template);
    document.set_parent(&empty_child, Some(template));
    document.set_parent(&sibling, Some(template));
    document.set_parent(&grandchild, Some(sibling));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(empty_child, 0),
        Rc::clone(&index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    assert!(executor.execute(Command::SplitBlock).success);
    assert_eq!(index.borrow().get_page_backlinks(&target), vec![grandchild]);
    assert_eq!(index.borrow().blocks_by_tag("meeting"), vec![grandchild]);
}

/// Backspace and Delete on a character selection record a `DeleteSelection`
/// step, not one of their own command.
#[test]
fn deleting_a_selection_which_changes_the_template_status_updates_descendants() {
    for command in [
        Command::DeleteBackward,
        Command::DeleteForward,
        Command::DeleteWordBackward,
        Command::DeleteWordForward,
        Command::DeleteSelection,
    ] {
        // Removing the whole line removes the status, removing `x` adds it.
        for (text, start, end) in [
            ("template:: Weekly", 0, "template:: Weekly".len()),
            ("templatex:: Weekly", 8, 9),
        ] {
            let case = format!("{command:?} on {text:?}");
            let mut document = Document::new();
            let page = PageKey::from_name("source");
            let target = PageKey::from_name("target");
            document.get_or_create_page("source".to_string());
            document.get_or_create_page("target".to_string());
            let parent = document.create_block_with_text(text);
            let child = document.create_block();
            let grandchild = document.create_block_with_text("[[target]] #Meeting");
            document.add_root_block_to_page(&page, parent);
            document.set_parent(&child, Some(parent));
            document.set_parent(&grandchild, Some(child));
            let index = Rc::new(RefCell::new(LinkIndex::new()));
            index.borrow_mut().rebuild_from_document(&document);
            let mut executor = CommandExecutor::with_document_and_cursor(
                document,
                Cursor::new(parent, 0),
                Rc::clone(&index),
                1000,
            );
            executor.view_mode = ViewMode::single_page(page);
            executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
                cursor: Cursor::new(parent, end),
                char_selection: Some(crate::core::commands::types::CharSelection {
                    anchor_offset: start,
                }),
            });

            for step in [command.clone(), Command::Undo, Command::Redo] {
                assert!(executor.execute(step.clone()).success, "{case}");
                let mut rebuilt = LinkIndex::new();
                rebuilt.rebuild_from_document(&executor.document);
                let index = index.borrow();
                assert_eq!(
                    index.get_page_backlinks(&target),
                    rebuilt.get_page_backlinks(&target),
                    "{step:?} after {case}"
                );
                assert_eq!(
                    index.blocks_by_tag("meeting"),
                    rebuilt.blocks_by_tag("meeting"),
                    "{step:?} after {case}"
                );
            }
        }
    }
}

#[test]
fn template_name_edit_does_not_reparse_descendant_links() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let child = document.create_block_with_text("[[target]] #Meeting");
    document.add_root_block_to_page(&page, template);
    document.set_parent(&child, Some(template));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(template, "template:: Weekly".len()),
        Rc::clone(&index),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page);
    crate::core::index::reset_link_parse_count();
    assert!(
        executor
            .execute(Command::InsertText { text: "X".into() })
            .success
    );
    assert_eq!(crate::core::index::link_parse_count(), 1);
}
