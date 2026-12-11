use super::super::test_helpers::{set_cursor, set_selected_block};
use super::super::{Command, CommandExecutor, EditorMode, TemplateOutcome};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, Page, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::save_page;
use crate::core::reload::reload_page;
use crate::core::templates::discover_templates;
use chrono::{FixedOffset, TimeZone, Utc};
use std::cell::RefCell;
use std::rc::Rc;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 23, 12, 0, 0).unwrap()
}

fn fixture() -> (CommandExecutor, PageKey, crate::core::document::BlockId) {
    let mut document = Document::new();
    let page = PageKey::from_name("Notes");
    let mut page_model = Page::new("Notes".into());
    page_model.dirty = false;
    document.insert_page(page_model);
    let target = document.create_block_with_text("anchor");
    document.add_root_block_to_page(&page, target);
    let container = document.create_block_with_text("template:: Outline");
    document.add_root_block_to_page(&page, container);
    let root = document.create_block_with_text("Heading <% date %>");
    document.get_block_mut(&root).unwrap().collapsed = true;
    document.set_parent(&root, Some(container));
    let nested = document.create_block_with_text("body <% cursor %>");
    document.get_block_mut(&nested).unwrap().collapsed = true;
    document.set_parent(&nested, Some(root));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    (executor, page, target)
}

fn template_ref(executor: &CommandExecutor) -> crate::core::templates::TemplateReference {
    discover_templates(&executor.document)[0].reference.clone()
}

#[test]
fn applies_template_after_anchor_and_undo_redo_restores_same_snapshot() {
    let (mut executor, page, anchor) = fixture();
    let reference = template_ref(&executor);
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert!(result.success);
    assert_eq!(result.invalidations.affected_pages, vec![page.clone()]);
    assert!(executor.document.get_page(&page).unwrap().dirty);
    let inserted = executor
        .document
        .get_block(&anchor)
        .unwrap()
        .children
        .clone();
    // Root-level anchor receives sibling roots; they remain roots on the same page.
    assert!(inserted.is_empty());
    let page_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    assert_eq!(page_roots.len(), 3);
    let copied = page_roots[1];
    assert_eq!(
        executor.document.get_block(&copied).unwrap().text_content(),
        "Heading 2026-10-23"
    );
    assert_eq!(
        executor.document.get_block(&copied).unwrap().id_type,
        crate::core::document::BlockIdType::Temporary
    );
    assert!(!executor.document.get_block(&copied).unwrap().collapsed);
    let child = executor.document.get_block(&copied).unwrap().children[0];
    assert_eq!(
        executor.document.get_block(&child).unwrap().text_content(),
        "body "
    );
    assert_eq!(
        executor.document.get_block(&child).unwrap().id_type,
        crate::core::document::BlockIdType::Temporary
    );
    assert!(!executor.document.get_block(&child).unwrap().collapsed);
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&crate::core::commands::Invalidation::Viewport)
    );
    assert!(
        matches!(&executor.editor_mode, EditorMode::Edit { cursor, .. } if cursor.block_id == child && cursor.byte_offset == 5)
    );
    assert_eq!(executor.undo_stack_len(), 1);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        2
    );
    assert!(executor.execute(Command::Redo).success);
    let redone = executor.document.get_page(&page).unwrap().root_blocks[1];
    assert_eq!(redone, copied);
    assert_eq!(
        executor.document.get_block(&redone).unwrap().text_content(),
        "Heading 2026-10-23"
    );
}

#[test]
fn replaces_whitespace_only_temporary_leaf_but_keeps_permanent_id_anchor() {
    let (mut executor, page, anchor) = fixture();
    executor.document.get_block_mut(&anchor).unwrap().text =
        crate::core::text::TextBuffer::from_str("  \t");
    let reference = template_ref(&executor);
    assert!(
        executor
            .execute(Command::ApplyTemplate {
                template: reference
            })
            .success
    );
    assert!(
        !executor
            .document
            .get_page(&page)
            .unwrap()
            .root_blocks
            .contains(&anchor)
    );

    let (mut executor, page, anchor) = fixture();
    executor.document.promote_block_id(&anchor);
    executor.document.get_block_mut(&anchor).unwrap().text =
        crate::core::text::TextBuffer::from_str(" ");
    let reference = template_ref(&executor);
    assert!(
        executor
            .execute(Command::ApplyTemplate {
                template: reference
            })
            .success
    );
    let roots = &executor.document.get_page(&page).unwrap().root_blocks;
    assert_eq!(roots[0], anchor);
}

#[test]
fn allows_edit_character_selection_and_select_table_row_target() {
    let (mut executor, _, anchor) = fixture();
    let reference = template_ref(&executor);
    set_cursor(&mut executor, anchor, 0);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(crate::core::commands::types::CharSelection { anchor_offset: 0 });
    }
    let result = executor.execute(Command::ApplyTemplate {
        template: reference.clone(),
    });
    assert!(result.success);

    set_selected_block(&mut executor, Some(anchor));
    if let EditorMode::Select {
        table_row_selection,
        ..
    } = &mut executor.editor_mode
    {
        *table_row_selection = Some(crate::core::commands::types::TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 0,
            head_row_index: 0,
            source_page_key: None,
            source_block_id: None,
        });
    }
    let result = executor.execute(Command::ApplyTemplate {
        template: reference.clone(),
    });
    assert!(result.success);
    assert_eq!(executor.undo_stack_len(), 2);
}

#[test]
fn rejects_multi_block_selection_and_property_blocks_without_state_change() {
    let (mut executor, page, anchor) = fixture();
    let reference = template_ref(&executor);
    let other = executor.document.create_block_with_text("other");
    executor.document.add_root_block_to_page(&page, other);
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(anchor),
        multi_block_selection: Some(crate::core::commands::types::MultiBlockSelection {
            anchor_block_id: anchor,
            selected_block_ids: vec![anchor, other],
        }),
        table_row_selection: None,
    };
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let before_undo = executor.undo_stack_len();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference.clone(),
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::IneligibleActiveBlock)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.undo_stack_len(), before_undo);

    let property = executor.document.create_block_with_text("title:: value");
    executor
        .document
        .get_block_mut(&property)
        .unwrap()
        .block_type = crate::core::document::BlockType::Property;
    executor.document.add_root_block_to_page(&page, property);
    set_selected_block(&mut executor, Some(property));
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let before_undo = executor.undo_stack_len();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::IneligibleActiveBlock)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.undo_stack_len(), before_undo);
}

#[test]
fn journal_page_uses_its_date_in_single_page_and_stream_but_ordinary_page_uses_today() {
    for stream in [false, true] {
        let (mut executor, source_page, target) = fixture();
        let journal_name = "2020_04_05";
        let journal_key = PageKey::from_name(journal_name);
        executor
            .document
            .insert_page(Page::new(journal_name.into()));
        executor.document.remove_root_block(&target);
        executor
            .document
            .add_root_block_to_page(&journal_key, target);
        if stream {
            executor.view_mode = crate::core::view_mode::ViewMode::journal_stream(
                chrono::NaiveDate::from_ymd_opt(2020, 4, 5).unwrap(),
            );
        } else {
            executor.view_mode = crate::core::view_mode::ViewMode::single_page(journal_key.clone());
        }
        let result = executor.execute(Command::ApplyTemplate {
            template: template_ref(&executor),
        });
        assert!(result.success);
        let inserted = executor
            .document
            .get_page(&journal_key)
            .unwrap()
            .root_blocks[1];
        assert_eq!(
            executor
                .document
                .get_block(&inserted)
                .unwrap()
                .text_content(),
            "Heading 2020-04-05"
        );
        assert!(executor.document.get_page(&source_page).is_some());
    }

    let (mut executor, _, target) = fixture();
    let date_like_key = PageKey::from_name("2026_10_23");
    let mut ordinary = Page::new("2026_10_23".into());
    ordinary.origin = crate::core::document::PageOrigin::LocalNormal;
    executor.document.insert_page(ordinary);
    executor.document.remove_root_block(&target);
    executor
        .document
        .add_root_block_to_page(&date_like_key, target);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(date_like_key.clone());
    assert!(
        executor
            .execute(Command::ApplyTemplate {
                template: template_ref(&executor),
            })
            .success
    );
    let inserted = executor
        .document
        .get_page(&date_like_key)
        .unwrap()
        .root_blocks[1];
    assert_eq!(
        executor
            .document
            .get_block(&inserted)
            .unwrap()
            .text_content(),
        "Heading 2026-10-23"
    );
}

#[test]
fn applying_template_while_cursor_is_in_its_source_uses_a_pre_mutation_snapshot() {
    let (mut executor, _, _) = fixture();
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    set_cursor(&mut executor, source_root, 0);
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert!(result.success);
    let source_children = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children
        .clone();
    assert_eq!(source_children.len(), 2);
    assert_eq!(
        executor
            .document
            .get_block(&source_children[1])
            .unwrap()
            .text_content(),
        "Heading 2026-10-23"
    );
}

#[test]
fn excerpt_root_receives_template_children_without_reparenting_the_excerpt_root() {
    let (mut executor, page, anchor) = fixture();
    let reference = template_ref(&executor);
    executor.view_mode = crate::core::view_mode::ViewMode::BlockExcerpt {
        source_page: page.clone(),
        root_block_id: anchor,
    };
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert!(result.success);
    let block = executor.document.get_block(&anchor).unwrap();
    assert_eq!(block.children.len(), 1);
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks[0],
        anchor
    );
    assert_eq!(
        executor
            .document
            .get_block(&block.children[0])
            .unwrap()
            .parent,
        Some(anchor)
    );
}

#[test]
fn date_placeholder_accepts_whitespace_before_colon_on_fixed_journal_date() {
    let (mut executor, _, target) = fixture();
    let journal = PageKey::from_name("2020_04_05");
    let mut journal_page = Page::new("2020_04_05".into());
    journal_page.origin = crate::core::document::PageOrigin::LocalJournal;
    executor.document.insert_page(journal_page);
    executor.document.remove_root_block(&target);
    executor.document.add_root_block_to_page(&journal, target);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(journal.clone());
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    executor.document.get_block_mut(&source_root).unwrap().text =
        crate::core::text::TextBuffer::from_str("date <% date :%d.%m.%Y %>");

    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert!(result.success);
    assert_eq!(result.template_outcome, None);
    let inserted = executor.document.get_page(&journal).unwrap().root_blocks[1];
    assert_eq!(
        executor
            .document
            .get_block(&inserted)
            .unwrap()
            .text_content(),
        "date 05.04.2020"
    );
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);
    let redone = executor.document.get_page(&journal).unwrap().root_blocks[1];
    assert_eq!(redone, inserted);
    assert_eq!(
        executor.document.get_block(&redone).unwrap().text_content(),
        "date 05.04.2020"
    );
}

#[test]
fn invalid_placeholders_stay_literal_and_report_one_warning() {
    for literal in [
        "<% today %>",
        "<% date:%Q %>",
        "<% cursor:bad %>",
        "<% unterminated",
    ] {
        let (mut executor, page, _) = fixture();
        let template = discover_templates(&executor.document)[0].clone();
        let source_root = executor
            .document
            .get_block(&template.container)
            .unwrap()
            .children[0];
        let text = format!("before {literal} after");
        executor.document.get_block_mut(&source_root).unwrap().text =
            crate::core::text::TextBuffer::from_str(&text);
        let result = executor.execute(Command::ApplyTemplate {
            template: template.reference,
        });
        assert_eq!(
            result.template_outcome,
            Some(TemplateOutcome::InvalidPlaceholder)
        );
        let inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
        assert_eq!(
            executor
                .document
                .get_block(&inserted)
                .unwrap()
                .text_content(),
            text
        );
        assert_eq!(executor.undo_stack_len(), 1);
    }
}

#[test]
fn removes_template_lines_outside_fences_and_adjusts_cursor_offset() {
    let (mut executor, page, _) = fixture();
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    executor.document.get_block_mut(&source_root).unwrap().text =
        crate::core::text::TextBuffer::from_str(
            "template:: nested\n```md\ntemplate:: fenced\n```\nprefix <% cursor %>suffix",
        );
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert!(result.success);
    let inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
    let text = executor
        .document
        .get_block(&inserted)
        .unwrap()
        .text_content();
    assert_eq!(text, "```md\ntemplate:: fenced\n```\nprefix suffix");
    assert!(matches!(
        &executor.editor_mode,
        EditorMode::Edit { cursor, .. }
            if cursor.block_id == inserted && cursor.byte_offset == "```md\ntemplate:: fenced\n```\nprefix ".len()
    ));
}

#[test]
fn first_cursor_across_descendants_wins_and_link_index_sees_inserted_links() {
    let (mut executor, page, _) = fixture();
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    let child = executor.document.get_block(&source_root).unwrap().children[0];
    executor.document.get_block_mut(&source_root).unwrap().text =
        crate::core::text::TextBuffer::from_str("root <% cursor %> [[Alice]]");
    executor.document.get_block_mut(&child).unwrap().text =
        crate::core::text::TextBuffer::from_str("descendant <% cursor %>");
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert!(result.success);
    let inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
    assert!(matches!(
        &executor.editor_mode,
        EditorMode::Edit { cursor, .. } if cursor.block_id == inserted && cursor.byte_offset == 5
    ));
    assert!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&PageKey::from_name("Alice"))
            .contains(&inserted)
    );
}

#[test]
fn undo_restores_replaced_whitespace_leaf_id_and_exact_text() {
    let (mut executor, page, anchor) = fixture();
    let original_text = " \t\n  ";
    executor.document.get_block_mut(&anchor).unwrap().text =
        crate::core::text::TextBuffer::from_str(original_text);
    let reference = template_ref(&executor);
    assert!(
        executor
            .execute(Command::ApplyTemplate {
                template: reference
            })
            .success
    );
    assert!(
        !executor
            .document
            .get_page(&page)
            .unwrap()
            .root_blocks
            .contains(&anchor)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks[0],
        anchor
    );
    assert_eq!(
        executor.document.get_block(&anchor).unwrap().text_content(),
        original_text
    );
    assert_eq!(executor.undo_stack_len(), 0);
}

#[test]
fn noneditable_view_rejects_command_without_changing_document_or_history() {
    let (mut executor, page, anchor) = fixture();
    let reference = template_ref(&executor);
    executor.view_mode = crate::core::view_mode::ViewMode::TasksOverview {
        page_title: "Tasks".to_string(),
    };
    let roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let block_count = executor.document.blocks().count();
    let undo_count = executor.undo_stack_len();
    let editor_mode = executor.editor_mode.clone();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::IneligibleActiveBlock)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        roots
    );
    assert_eq!(executor.document.blocks().count(), block_count);
    assert_eq!(executor.undo_stack_len(), undo_count);
    assert_eq!(executor.editor_mode, editor_mode);
    assert!(executor.document.get_block(&anchor).is_some());
}

#[test]
fn unresolved_reference_and_empty_template_leave_all_state_and_history_unchanged() {
    let (mut executor, page, anchor) = fixture();
    let mut reference = template_ref(&executor);
    reference.name = "removed template".to_string();
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let before_mode = executor.editor_mode.clone();
    let before_undo = executor.undo_stack_len();
    let before_rebuilds = executor.link_index.borrow().rebuild_count();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::UnresolvedReference)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.editor_mode, before_mode);
    assert_eq!(executor.undo_stack_len(), before_undo);
    assert_eq!(
        executor.link_index.borrow().rebuild_count(),
        before_rebuilds
    );
    assert!(!executor.document.get_page(&page).unwrap().dirty);
    assert!(executor.document.get_block(&anchor).is_some());

    let template = discover_templates(&executor.document)[0].clone();
    executor
        .document
        .get_block_mut(&template.container)
        .unwrap()
        .children
        .clear();
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let before_mode = executor.editor_mode.clone();
    let before_undo = executor.undo_stack_len();
    let before_rebuilds = executor.link_index.borrow().rebuild_count();
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::EmptyTemplate)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.editor_mode, before_mode);
    assert_eq!(executor.undo_stack_len(), before_undo);
    assert_eq!(
        executor.link_index.borrow().rebuild_count(),
        before_rebuilds
    );
    assert!(!executor.document.get_page(&page).unwrap().dirty);
}

#[test]
fn unchanged_template_reference_resolves_after_file_backed_reload() {
    let (mut executor, page, old_anchor) = fixture();
    let reference = template_ref(&executor);
    let old_container = discover_templates(&executor.document)[0].container;
    let config = AppConfig::default();
    let workspace = std::env::temp_dir().join(format!(
        "sinota_template_reload_{}_{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap()
    ));
    std::fs::create_dir_all(&workspace).unwrap();
    save_page(&mut executor.document, &page, &workspace, &config).unwrap();
    let report = reload_page(&mut executor.document, &page, &workspace, None, &config).unwrap();
    assert!(report.blocks_added > 0);
    assert!(executor.document.get_block(&old_container).is_none());
    assert!(executor.document.get_block(&old_anchor).is_none());
    let new_template = discover_templates(&executor.document)[0].clone();
    assert_eq!(new_template.reference, reference);
    let new_anchor = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .iter()
        .copied()
        .find(|id| executor.document.get_block(id).unwrap().text_content() == "anchor")
        .unwrap();
    set_cursor(&mut executor, new_anchor, 0);
    executor.rebuild_link_index();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert!(result.success);
    let roots = &executor.document.get_page(&page).unwrap().root_blocks;
    let anchor_index = roots.iter().position(|id| *id == new_anchor).unwrap();
    let inserted = roots[anchor_index + 1];
    assert_eq!(
        executor
            .document
            .get_block(&inserted)
            .unwrap()
            .text_content(),
        "Heading 2026-10-23"
    );
    std::fs::remove_dir_all(workspace).unwrap();
}

#[test]
fn without_cursor_placeholder_selects_first_inserted_root_and_reveals_viewport() {
    let (mut executor, page, anchor) = fixture();
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    let child = executor.document.get_block(&source_root).unwrap().children[0];
    executor.document.get_block_mut(&source_root).unwrap().text =
        crate::core::text::TextBuffer::from_str("Heading <% date %>");
    executor.document.get_block_mut(&child).unwrap().text =
        crate::core::text::TextBuffer::from_str("body");
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    let first_inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(selected),
            ..
        } if selected == first_inserted
    ));
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&crate::core::commands::Invalidation::Viewport)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks[0],
        anchor
    );
}

#[test]
fn date_format_and_non_template_property_text_are_preserved_correctly() {
    let (mut executor, page, _) = fixture();
    let template = discover_templates(&executor.document)[0].clone();
    let source_root = executor
        .document
        .get_block(&template.container)
        .unwrap()
        .children[0];
    executor.document.get_block_mut(&source_root).unwrap().text =
        crate::core::text::TextBuffer::from_str(
            "custom:: preserved\ntemplate:: remove me\ndate <% date:%Y/%m/%d %>",
        );
    let result = executor.execute(Command::ApplyTemplate {
        template: template.reference,
    });
    assert!(result.success);
    let inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
    assert_eq!(
        executor
            .document
            .get_block(&inserted)
            .unwrap()
            .text_content(),
        "custom:: preserved\ndate 2026/10/23"
    );
}

#[test]
fn malformed_placeholder_prefix_does_not_consume_a_later_valid_placeholder() {
    for (text, expected) in [
        ("<% broken <% date %>", "<% broken 2026-10-23"),
        ("<% broken <% cursor %>", "<% broken "),
    ] {
        let (mut executor, page, _) = fixture();
        let template = discover_templates(&executor.document)[0].clone();
        let source_root = executor
            .document
            .get_block(&template.container)
            .unwrap()
            .children[0];
        executor.document.get_block_mut(&source_root).unwrap().text =
            crate::core::text::TextBuffer::from_str(text);
        let result = executor.execute(Command::ApplyTemplate {
            template: template.reference,
        });
        assert_eq!(
            result.template_outcome,
            Some(TemplateOutcome::InvalidPlaceholder)
        );
        let inserted = executor.document.get_page(&page).unwrap().root_blocks[1];
        assert_eq!(
            executor
                .document
                .get_block(&inserted)
                .unwrap()
                .text_content(),
            expected
        );
        if text.contains("cursor") {
            assert!(
                matches!(&executor.editor_mode, EditorMode::Edit { cursor, .. }
                if cursor.block_id == inserted && cursor.byte_offset == expected.len())
            );
        }
        assert_eq!(executor.undo_stack_len(), 1);
    }
}

#[test]
fn rejects_backlink_rows_and_excerpt_blocks_outside_the_excerpt_root_without_mutation() {
    let (mut executor, page, anchor) = fixture();
    let source_page = PageKey::from_name("Backlink Source");
    executor
        .document
        .insert_page(Page::new("Backlink Source".into()));
    let backlink = executor.document.create_block_with_text("[[Notes]]");
    executor
        .document
        .add_root_block_to_page(&source_page, backlink);
    let reference = template_ref(&executor);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    executor
        .set_single_page_cursor_context(crate::core::view_mode::SinglePageCursorContext::Backlinks);
    set_selected_block(&mut executor, Some(backlink));
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let history = executor.undo_stack_len();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference.clone(),
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::IneligibleActiveBlock)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.undo_stack_len(), history);

    let outside_root = executor.document.create_block_with_text("outside");
    executor
        .document
        .add_root_block_to_page(&page, outside_root);
    executor.view_mode = crate::core::view_mode::ViewMode::BlockExcerpt {
        source_page: page.clone(),
        root_block_id: anchor,
    };
    set_selected_block(&mut executor, Some(outside_root));
    let before_roots = executor
        .document
        .get_page(&page)
        .unwrap()
        .root_blocks
        .clone();
    let before_count = executor.document.blocks().count();
    let history = executor.undo_stack_len();
    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert_eq!(
        result.template_outcome,
        Some(TemplateOutcome::IneligibleActiveBlock)
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks,
        before_roots
    );
    assert_eq!(executor.document.blocks().count(), before_count);
    assert_eq!(executor.undo_stack_len(), history);
}

#[test]
fn undo_redo_undo_replaced_sole_journal_root_restores_exact_root_without_placeholder() {
    let (mut executor, source_page, target) = fixture();
    let reference = template_ref(&executor);
    let journal = PageKey::from_name("2026_10_23");
    let mut journal_page = Page::new("2026_10_23".into());
    journal_page.origin = crate::core::document::PageOrigin::LocalJournal;
    executor.document.insert_page(journal_page);
    executor.document.remove_root_block(&target);
    executor.document.add_root_block_to_page(&journal, target);
    executor.document.get_block_mut(&target).unwrap().text =
        crate::core::text::TextBuffer::from_str(" \t\n ");
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(journal.clone());
    let original_text = " \t\n ";
    assert!(
        executor
            .execute(Command::ApplyTemplate {
                template: reference
            })
            .success
    );
    assert!(
        !executor
            .document
            .get_page(&journal)
            .unwrap()
            .root_blocks
            .contains(&target)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_page(&journal).unwrap().root_blocks,
        vec![target]
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        original_text
    );
    assert!(executor.execute(Command::Redo).success);
    assert!(
        !executor
            .document
            .get_page(&journal)
            .unwrap()
            .root_blocks
            .contains(&target)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_page(&journal).unwrap().root_blocks,
        vec![target]
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        original_text
    );
    assert!(executor.document.get_page(&source_page).is_some());
}

#[test]
fn excerpt_descendant_inserts_after_its_subtree_in_one_transaction_without_leaving_view() {
    let (mut executor, page, excerpt_root) = fixture();
    let reference = template_ref(&executor);
    let selected = executor.document.create_block_with_text("selected");
    let nested = executor.document.create_block_with_text("nested");
    let following = executor.document.create_block_with_text("following");
    executor.document.set_parent(&selected, Some(excerpt_root));
    executor.document.set_parent(&nested, Some(selected));
    executor.document.set_parent(&following, Some(excerpt_root));
    let excerpt = crate::core::view_mode::ViewMode::BlockExcerpt {
        source_page: page.clone(),
        root_block_id: excerpt_root,
    };
    executor.view_mode = excerpt.clone();
    set_selected_block(&mut executor, Some(selected));

    let result = executor.execute(Command::ApplyTemplate {
        template: reference,
    });
    assert!(result.success);
    assert_eq!(executor.view_mode, excerpt);
    assert_eq!(executor.undo_stack_len(), 1);
    let roots = &executor.document.get_block(&excerpt_root).unwrap().children;
    assert_eq!(roots.len(), 3);
    assert_eq!(roots[0], selected);
    assert_eq!(roots[2], following);
    assert_eq!(
        executor.document.get_block(&selected).unwrap().children,
        vec![nested]
    );
    let inserted = roots[1];
    assert_eq!(
        executor.document.get_block(&inserted).unwrap().parent,
        Some(excerpt_root)
    );
    assert_eq!(
        executor
            .document
            .get_block(&inserted)
            .unwrap()
            .text_content(),
        "Heading 2026-10-23"
    );
}
