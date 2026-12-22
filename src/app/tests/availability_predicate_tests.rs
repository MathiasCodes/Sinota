use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::app::main_loop_helpers::{
    CommandListCapabilities, RegistryActionDispatchEvaluation,
    build_command_list_entries_with_capabilities, evaluate_registry_action_for_dispatch,
    live_command_capabilities, registry_command_available, registry_entry_available,
    registry_requirement_available,
};
use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::{PersistenceConfig, TasksConfig};
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::keymap_config::{command_registry, command_registry_entry};
use crate::ui::tui::{KeyAction, Keymap, KeymapDialog};

fn executor() -> CommandExecutor {
    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000)
}

#[test]
fn start_tracking_command_list_requires_a_valid_source_task_without_open_interval() {
    let mut executor = executor();
    let page = PageKey::from_name("default");
    let task = executor.document.create_block_with_text("TODO Draft");
    executor.document.add_root_block_to_page(&page, task);
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(task, 4),
        char_selection: None,
    });
    let keymap = Keymap::arrow_first();
    let action = Some(KeyAction::Command(
        crate::core::commands::Command::StartTaskTracking,
    ));
    assert!(
        start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );

    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO Draft\ntime:: malformed");
    assert!(
        !start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );

    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO Draft\ntime:: 2026-11-11T09:00:00+00:00");
    assert!(
        !start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );
}

#[test]
fn tracking_command_list_uses_selected_source_and_cockpit_row_state() {
    let mut executor = executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("DOING Draft\ntime:: 2020-01-01T09:00:00+00:00");
    executor.document.add_root_block_to_page(&page, task);
    executor.view_mode = ViewMode::single_page(page);
    let keymap = Keymap::arrow_first();
    let pause = Some(KeyAction::Command(
        crate::core::commands::Command::PauseTaskTracking,
    ));
    let finish = Some(KeyAction::Command(
        crate::core::commands::Command::FinishTaskTracking,
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let rows = start_tracking_entries(&executor, &keymap);
    assert!(rows.iter().any(|row| row.action == finish));
    assert!(rows.iter().any(|row| row.action == pause));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    let rows = start_tracking_entries(&executor, &keymap);
    assert!(!rows.iter().any(|row| row.action == finish));
    assert!(!rows.iter().any(|row| row.action == pause));

    assert!(
        executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let rows = start_tracking_entries(&executor, &keymap);
    assert!(rows.iter().any(|row| row.action == finish));
    assert!(rows.iter().any(|row| row.action == pause));
}

fn start_tracking_entries(
    executor: &CommandExecutor,
    keymap: &Keymap,
) -> Vec<crate::ui::command_list::CommandListEntry> {
    let mode = executor.editor_mode();
    build_command_list_entries_with_capabilities(
        keymap,
        mode.clone(),
        mode.selected_block().is_some(),
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(executor),
    )
}

#[test]
fn insert_template_requires_an_owned_editable_single_block_target() {
    let entry = command_registry_entry("insert_template").expect("template registry entry");
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.view_mode = ViewMode::single_page(PageKey::from_name("default"));
    let edit = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &edit)
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: Some(crate::core::commands::types::TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 0,
            head_row_index: 0,
            source_page_key: None,
            source_block_id: None,
        }),
    });
    let selected = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(
            &CommandListCapabilities::from_executor(&executor),
            &selected
        )
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: Some(crate::core::commands::types::MultiBlockSelection {
            anchor_block_id: block,
            selected_block_ids: vec![block],
        }),
        table_row_selection: None,
    });
    let multi = executor.editor_mode();
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &multi)
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    let none = executor.editor_mode();
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &none)
    ));
}

#[test]
fn insert_template_is_unavailable_for_backlink_rows() {
    let entry = command_registry_entry("insert_template").expect("template registry entry");
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.view_mode = ViewMode::single_page(PageKey::from_name("default"));
    executor
        .set_single_page_cursor_context(crate::core::view_mode::SinglePageCursorContext::Backlinks);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let selected = executor.editor_mode();
    assert!(!registry_entry_available(
        entry,
        &contextual(
            &CommandListCapabilities::from_executor(&executor),
            &selected
        )
    ));
}

fn contextual(
    capabilities: &CommandListCapabilities,
    mode: &EditorMode,
) -> CommandListCapabilities {
    capabilities.with_command_list_context(
        mode,
        mode.selected_block().is_some(),
        &ViewMode::single_page(PageKey::from_name("test")),
        &None,
        false,
    )
}

#[test]
fn availability_predicate_page_property_source_block_requires_a_source() {
    let entry = command_registry_entry("goto_page_property").unwrap();
    let mut executor = executor();
    let edit = executor.editor_mode();
    let block = edit.cursor().unwrap().block_id;

    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &edit)
    ));

    executor.set_editor_mode(EditorMode::Visual {
        anchor: Cursor::new(block, 0),
        head: Cursor::new(block, 0),
    });
    let visual = executor.editor_mode();
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &visual)
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    let select = executor.editor_mode();
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &select)
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let selected = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(
            &CommandListCapabilities::from_executor(&executor),
            &selected
        )
    ));
}

#[test]
fn availability_predicate_select_link_scope_requires_scope_and_source() {
    let entry = command_registry_entry("open_first_link").unwrap();
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "[[target]]");
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mode = executor.editor_mode();

    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));

    let without_scope =
        CommandListCapabilities::default().with_requirement("keyboard_addressable_link");
    assert!(!registry_entry_available(
        entry,
        &contextual(&without_scope, &mode)
    ));
}

#[test]
fn select_link_slots_follow_source_links_not_displayed_markdown_labels() {
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.document.get_block_mut(&block).unwrap().text = crate::core::text::TextBuffer::from_str(
        "[alice@example.com bob@example.net tel:123]([[Target]])",
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let link_info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor)
        .expect("selected source link");
    assert_eq!(
        link_info.lines,
        vec!["1. alice@example.com bob@example.net tel:123"]
    );
    assert_eq!(link_info.link_count, 1);

    let mode = executor.editor_mode();
    let capabilities = CommandListCapabilities::from_executor(&executor);
    let command_list = build_command_list_entries_with_capabilities(
        &Keymap::arrow_first(),
        mode.clone(),
        true,
        &executor.view_mode,
        &Some(link_info.clone()),
        false,
        &capabilities,
    );
    let offered = |index| {
        command_list.iter().any(|entry| {
            entry.action
                == Some(KeyAction::Command(
                    crate::core::commands::Command::OpenLinkAtIndex { index },
                ))
        })
    };
    assert!(offered(0), "the real indexed source action is offered");
    for index in 1..10 {
        assert!(
            !offered(index),
            "unexpected Command List slot {}",
            index + 1
        );
    }

    let page_search = crate::ui::page_search::PageSearchState::default();
    let action = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index: 0 });
    assert!(matches!(
        evaluate_registry_action_for_dispatch(&action, &executor, false, &page_search),
        RegistryActionDispatchEvaluation::Permitted(_)
    ));
    for index in 1..10 {
        let action = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index });
        assert!(
            matches!(
                evaluate_registry_action_for_dispatch(&action, &executor, false, &page_search),
                RegistryActionDispatchEvaluation::Rejected(_)
            ),
            "slot {} must not be dispatchable",
            index + 1
        );
    }

    let result = executor.execute(crate::core::commands::Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Target"))
    );
}

#[test]
fn indexed_link_capabilities_keep_source_order_and_table_row_scope() {
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.document.get_block_mut(&block).unwrap().text = crate::core::text::TextBuffer::from_str(
        "[alice@example.com tel:123]([[First]]) and [[Second]]",
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor)
        .expect("multi-link context");
    assert_eq!(
        info.lines,
        vec!["1. alice@example.com tel:123", "2. Second"]
    );
    let mode = executor.editor_mode();
    let capabilities = CommandListCapabilities::from_executor(&executor);
    let command_list = build_command_list_entries_with_capabilities(
        &Keymap::arrow_first(),
        mode,
        true,
        &executor.view_mode,
        &Some(info.clone()),
        false,
        &capabilities,
    );
    for index in 0..2 {
        assert!(
            command_list.iter().any(|entry| {
                entry.action
                    == Some(KeyAction::Command(
                        crate::core::commands::Command::OpenLinkAtIndex { index },
                    ))
            }),
            "missing Command List slot {}",
            index + 1
        );
    }
    assert!(!command_list.iter().any(|entry| {
        entry.action
            == Some(KeyAction::Command(
                crate::core::commands::Command::OpenLinkAtIndex { index: 2 },
            ))
    }));
    let page_search = crate::ui::page_search::PageSearchState::default();
    for index in 0..2 {
        let action = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index });
        assert!(matches!(
            evaluate_registry_action_for_dispatch(&action, &executor, false, &page_search),
            RegistryActionDispatchEvaluation::Permitted(_)
        ));
    }
    let action = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index: 2 });
    assert!(matches!(
        evaluate_registry_action_for_dispatch(&action, &executor, false, &page_search),
        RegistryActionDispatchEvaluation::Rejected(_)
    ));
    let result = executor.execute(crate::core::commands::Command::OpenLinkAtIndex { index: 1 });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Second"))
    );

    executor.view_mode = ViewMode::single_page(PageKey::from_name("test"));
    executor.document.get_block_mut(&block).unwrap().text = crate::core::text::TextBuffer::from_str(
        "| Name | Link |\n| --- | --- |\n| One | [[Row One]] |\n| Two | [[Row Two]] |",
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: Some(crate::core::commands::types::TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 1,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        }),
    });
    let info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor)
        .expect("table-row link context");
    assert_eq!(info.lines, vec!["1. Row Two"]);
    assert_eq!(info.link_count, 1);
    let first = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index: 0 });
    let second = KeyAction::Command(crate::core::commands::Command::OpenLinkAtIndex { index: 1 });
    assert!(matches!(
        evaluate_registry_action_for_dispatch(&first, &executor, false, &page_search),
        RegistryActionDispatchEvaluation::Permitted(_)
    ));
    assert!(matches!(
        evaluate_registry_action_for_dispatch(&second, &executor, false, &page_search),
        RegistryActionDispatchEvaluation::Rejected(_)
    ));
    let result = executor.execute(crate::core::commands::Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Row Two"))
    );
}

#[test]
fn availability_predicate_tasks_feature_requires_enabled_configuration() {
    let entry = command_registry_entry("open_tasks_overview").unwrap();
    let mut executor = executor();
    let mode = executor.editor_mode();

    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));

    executor.set_tasks_config(TasksConfig {
        enabled: false,
        page_title: "Tasks".to_string(),
    });
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));
}

#[test]
fn availability_predicate_deletable_page_requires_workspace_and_non_default_page() {
    let mut executor = executor();
    assert!(!registry_requirement_available(
        "deletable_current_page",
        &CommandListCapabilities::from_executor(&executor)
    ));

    let page = PageKey::from_name("deletable");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let block = executor.document.create_block_with_text("content");
    executor.document.add_root_block_to_page(&page, block);
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    executor.set_persistence_context(PathBuf::from("workspace"), PersistenceConfig::default());

    assert!(registry_requirement_available(
        "deletable_current_page",
        &CommandListCapabilities::from_executor(&executor)
    ));
}

#[test]
fn availability_predicate_code_copy_requires_a_code_occurrence_in_edit_mode() {
    let entry = command_registry_entry("copy_code_block_to_clipboard").unwrap();
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    let text = "plain\n```rust\nlet value = 1;\n```\n";
    let offset = text.find("value").unwrap();
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, text);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, offset),
        char_selection: None,
    });
    let mode = executor.editor_mode();

    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));

    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    let mode = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));
}

#[test]
fn command_list_keeps_code_copy_available_for_inline_edit_and_single_select() {
    let entry = command_registry_entry("copy_code_block_to_clipboard").unwrap();
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.document.get_block_mut(&block).unwrap().text =
        crate::core::text::TextBuffer::from_str("outside `inline` code");
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    let mode = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mode = executor.editor_mode();
    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));
}

#[test]
fn availability_predicate_valid_first_pipe_table_requires_parsable_selected_table() {
    let entry = command_registry_entry("open_table_editor").unwrap();
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "| Name |\n| --- |\n| Value |");
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mode = executor.editor_mode();

    assert!(registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));

    let text = executor
        .document
        .get_block(&block)
        .unwrap()
        .text
        .len_bytes();
    let block = executor.document.get_block_mut(&block).unwrap();
    block.text.delete(0, text);
    block.text.insert(0, "not a table");
    assert!(!registry_entry_available(
        entry,
        &contextual(&CommandListCapabilities::from_executor(&executor), &mode)
    ));
}

#[test]
fn pck18b_command_id_without_registry_entry_is_not_filtered() {
    assert!(registry_command_available(
        "built-in:test-only-action",
        &CommandListCapabilities::default()
    ));
}

#[test]
fn pck18b_which_key_capabilities_carry_every_command_list_dimension() {
    let mut executor = executor();
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "[[target]]");
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mode = executor.editor_mode();
    let link_info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor);

    let expected = CommandListCapabilities::from_executor(&executor).with_command_list_context(
        &mode,
        mode.selected_block().is_some(),
        &executor.view_mode,
        &link_info,
        false,
    );
    let actual = live_command_capabilities(
        &executor,
        &link_info,
        false,
        &crate::ui::page_search::PageSearchState::default(),
    );
    for entry in command_registry() {
        assert_eq!(
            registry_entry_available(entry, &actual),
            registry_entry_available(entry, &expected),
            "{} availability differs from the Command List capability path",
            entry.id
        );
    }
}

#[test]
fn pck18c_view_search_ownership_makes_find_match_commands_available() {
    let mut executor = executor();
    let block = executor.active_block_id().expect("default active block");
    executor
        .document
        .get_block_mut(&block)
        .expect("default block")
        .insert_text(0, "needle");
    let mut search = crate::ui::page_search::PageSearchState::default();
    assert!(search.open(&mut executor));
    assert!(search.insert_char('n', &mut executor));
    let mode = executor.editor_mode();
    let capabilities = contextual(&CommandListCapabilities::from_executor(&executor), &mode)
        .with_view_search(&search);

    assert!(registry_entry_available(
        command_registry_entry("find_next_match").expect("find-next registry entry"),
        &capabilities
    ));
    assert!(registry_entry_available(
        command_registry_entry("find_previous_match").expect("find-previous registry entry"),
        &capabilities
    ));
}

#[test]
fn pck18c_ordinary_entries_are_unavailable_while_view_search_owns_input() {
    let mut executor = executor();
    let mut search = crate::ui::page_search::PageSearchState::default();
    assert!(search.open(&mut executor));
    let mode = executor.editor_mode();
    let capabilities = contextual(&CommandListCapabilities::from_executor(&executor), &mode)
        .with_view_search(&search);

    assert!(!registry_entry_available(
        command_registry_entry("open_help").expect("open-help registry entry"),
        &capabilities
    ));
}

#[test]
fn pck18c_active_search_match_requires_at_least_one_match() {
    let mut executor = executor();
    let mut search = crate::ui::page_search::PageSearchState::default();
    assert!(search.open(&mut executor));
    let mode = executor.editor_mode();
    let without_match = contextual(&CommandListCapabilities::from_executor(&executor), &mode)
        .with_view_search(&search);
    assert!(!registry_requirement_available(
        "active_search_match",
        &without_match
    ));

    let block = executor.active_block_id().expect("default active block");
    executor
        .document
        .get_block_mut(&block)
        .expect("default block")
        .insert_text(0, "needle");
    assert!(search.insert_char('n', &mut executor));
    let mode = executor.editor_mode();
    let with_match = contextual(&CommandListCapabilities::from_executor(&executor), &mode)
        .with_view_search(&search);
    assert!(registry_requirement_available(
        "active_search_match",
        &with_match
    ));
}

#[test]
fn pck18d_dialog_capability_matches_only_live_dialog() {
    let executor = executor();
    let mode = executor.editor_mode();
    let delete_entry = command_registry_entry("confirm_delete_page").expect("delete entry");
    let move_entry = command_registry_entry("move_page_to_workspace_select_all_linked_pages")
        .expect("move entry");
    const UNKNOWN_DIALOG_AVAILABILITY: &[crate::ui::keymap_config::RegistryToken] = &[
        crate::ui::keymap_config::RegistryToken::new(
            crate::ui::keymap_config::RegistryDimension::Dialog,
            "unknown_dialog",
        ),
        crate::ui::keymap_config::RegistryToken::new(
            crate::ui::keymap_config::RegistryDimension::Requires,
            "deletable_current_page",
        ),
    ];
    let unknown_dialog_entry = crate::ui::keymap_config::CommandRegistryEntry {
        id: "test_only_unknown_dialog",
        availability: UNKNOWN_DIALOG_AVAILABILITY,
        ..*delete_entry
    };
    let base = contextual(
        &CommandListCapabilities::default().with_requirement("deletable_current_page"),
        &mode,
    );

    assert!(!registry_entry_available(delete_entry, &base));
    assert!(!registry_entry_available(move_entry, &base));
    assert!(registry_entry_available(
        delete_entry,
        &base.with_dialog(KeymapDialog::DeleteConfirmation)
    ));
    assert!(!registry_entry_available(
        &unknown_dialog_entry,
        &base.with_dialog(KeymapDialog::DeleteConfirmation)
    ));
    assert!(!registry_entry_available(
        move_entry,
        &base.with_dialog(KeymapDialog::DeleteConfirmation)
    ));
    assert!(registry_entry_available(
        move_entry,
        &base.with_dialog(KeymapDialog::MovePageToWorkspace)
    ));
    assert!(!registry_entry_available(
        delete_entry,
        &base.with_dialog(KeymapDialog::MovePageToWorkspace)
    ));
}

#[test]
fn cycle_task_status_command_list_offers_plain_blocks_only_with_a_target() {
    let mut executor = executor();
    let page = PageKey::from_name("default");
    let plain = executor.document.create_block_with_text("Write docs");
    executor.document.add_root_block_to_page(&page, plain);
    executor.view_mode = ViewMode::single_page(page);
    let keymap = Keymap::arrow_first();
    let action = Some(KeyAction::Command(
        crate::core::commands::Command::CycleTaskStatus,
    ));

    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(plain, 0),
        char_selection: None,
    });
    assert!(
        start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(plain),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(
        start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );

    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(
        !start_tracking_entries(&executor, &keymap)
            .iter()
            .any(|row| row.action == action)
    );
}

#[test]
fn availability_predicate_collapse_commands_follow_selected_cockpit_task() {
    let mut executor = executor();
    let page = PageKey::from_name("default");
    let parent = executor.document.create_block_with_text("TODO parent");
    let leaf = executor.document.create_block_with_text("TODO leaf");
    let child = executor.document.create_block_with_text("child");
    executor.document.add_root_block_to_page(&page, parent);
    executor.document.add_root_block_to_page(&page, leaf);
    executor.document.set_parent(&child, Some(parent));
    assert!(
        executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    let available = |executor: &CommandExecutor, id: &str| {
        let mode = executor.editor_mode().clone();
        let capabilities = CommandListCapabilities::from_executor(executor)
            .with_command_list_context(
                &mode,
                mode.selected_block().is_some(),
                &executor.view_mode,
                &None,
                false,
            );
        registry_entry_available(command_registry_entry(id).unwrap(), &capabilities)
    };
    let select = |executor: &mut CommandExecutor, block| {
        executor.set_editor_mode(EditorMode::Select {
            selected_block: block,
            multi_block_selection: None,
            table_row_selection: None,
        });
    };

    select(&mut executor, Some(parent));
    assert!(available(&executor, "collapse_block"));
    assert!(!available(&executor, "expand_block"));
    assert!(
        executor
            .execute(crate::core::commands::Command::CollapseBlock)
            .success
    );
    assert!(available(&executor, "expand_block"));
    select(&mut executor, Some(leaf));
    assert!(!available(&executor, "collapse_block"));
    assert!(!available(&executor, "expand_block"));
    select(&mut executor, None);
    assert!(!available(&executor, "collapse_block"));
    assert!(!available(&executor, "expand_block"));
}

#[test]
fn expand_is_offered_only_for_collapsed_blocks_with_children() {
    let expand_available = |executor: &CommandExecutor| {
        let capabilities = live_command_capabilities(
            executor,
            &None,
            false,
            &crate::ui::page_search::PageSearchState::default(),
        );
        registry_requirement_available("collapsed_block", &capabilities)
    };
    let mut executor = executor();
    let page = PageKey::from_name("default");
    let leaf = executor
        .document
        .create_block_with_text("TODO leaf\ncollapsed:: true");
    let parent = executor.document.create_block_with_text("TODO parent");
    let child = executor.document.create_block_with_text("child");
    executor.document.add_root_block_to_page(&page, leaf);
    executor.document.add_root_block_to_page(&page, parent);
    executor.document.set_parent(&child, Some(parent));
    executor.document.get_block_mut(&leaf).unwrap().collapsed = true;
    let select = |block| EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };

    // Ordinary page.
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(select(leaf));
    assert!(!expand_available(&executor));
    executor.document.get_block_mut(&parent).unwrap().collapsed = true;
    executor.set_editor_mode(select(parent));
    assert!(expand_available(&executor));

    // Cockpit: a collapsed leaf task has nothing to expand.
    executor.document.get_block_mut(&parent).unwrap().collapsed = false;
    assert!(
        executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    executor.set_editor_mode(select(leaf));
    assert!(!expand_available(&executor));
    executor.document.get_block_mut(&parent).unwrap().collapsed = true;
    executor.set_editor_mode(select(parent));
    assert!(expand_available(&executor));
}
