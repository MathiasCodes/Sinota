use crate::app::main_loop_helpers::{
    CommandListCapabilities, build_command_list_entries,
    build_command_list_entries_with_capabilities,
};
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::command_list::CommandListEntryKind;
use crate::ui::keymap_config::{
    CommandListVisibility, ExecutableDescriptor, command_registry, command_registry_entry,
    parse_command_id,
};
use crate::ui::tui::{KeyAction, Keymap, key_action_from_registry_spec};
use std::cell::RefCell;
use std::rc::Rc;

fn edit_mode() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),
        char_selection: None,
    }
}

fn view() -> ViewMode {
    ViewMode::single_page(PageKey::from_name("registry-consumer-test"))
}

fn command_list_has_selected_source_entry(executor: &CommandExecutor) -> bool {
    build_command_list_entries_with_capabilities(
        &Keymap::from_config(
            &toml::from_str(
                r#"
[keymap]
disable_defaults = true
"#,
            )
            .expect("valid keymap config"),
        ),
        executor.editor_mode().clone(),
        executor.selected_block().is_some(),
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(executor),
    )
    .iter()
    .any(|row| {
        row.action
            == Some(KeyAction::Command(
                Command::OpenSelectedSourceInReferencePane,
            ))
    })
}

fn command_list_has_actionable_entry(executor: &CommandExecutor, command: Command) -> bool {
    build_command_list_entries_with_capabilities(
        &Keymap::from_config(
            &toml::from_str(
                r#"
[keymap]
disable_defaults = true
"#,
            )
            .expect("valid keymap config"),
        ),
        executor.editor_mode().clone(),
        executor.selected_block().is_some(),
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(executor),
    )
    .iter()
    .any(|row| row.action == Some(KeyAction::Command(command.clone())))
}

#[test]
fn command_registry_consumer_lookup_matches_registry_descriptors() {
    for entry in command_registry() {
        let parsed = parse_command_id(entry.id).expect("registered ID must parse");
        let expected = key_action_from_registry_spec(
            crate::ui::keymap_config::key_action_spec_from_registry_entry(entry, 0),
        );
        assert_eq!(
            key_action_from_registry_spec(parsed),
            expected,
            "{}",
            entry.id
        );
    }
}

#[test]
fn command_registry_consumer_effective_bindings_preserve_baseline() {
    let bindings = Keymap::arrow_first().available_bindings(edit_mode(), false, &view());
    for (keys, id) in [
        ("Up", "move_up"),
        ("F1", "open_help"),
        ("Ctrl+p", "open_quick_open"),
    ] {
        let action = key_action_from_registry_spec(
            crate::ui::keymap_config::key_action_spec_from_registry_entry(
                command_registry_entry(id).unwrap(),
                0,
            ),
        );
        assert!(
            bindings
                .iter()
                .any(|binding| binding.keys == keys && binding.action == action)
        );
    }
}

#[test]
fn command_registry_consumer_command_list_preserves_execution() {
    let entries = build_command_list_entries(
        &Keymap::arrow_first(),
        edit_mode(),
        false,
        &view(),
        &None,
        false,
    );
    let entry = command_registry_entry("open_config_file").unwrap();
    assert_eq!(
        entry.command_list_visibility,
        CommandListVisibility::Executable
    );
    assert!(matches!(
        entry.descriptor.materialize(0),
        ExecutableDescriptor::Core(Command::OpenConfigFile)
    ));
    assert!(entries.iter().any(|row| {
        matches!(row.kind, CommandListEntryKind::Binding)
            && row.action == Some(KeyAction::Command(Command::OpenConfigFile))
            && row.keys.is_empty()
    }));
}

#[test]
fn pck13_command_list_aggregates_effective_keys_and_unbound_actions() {
    let keymap = Keymap::from_config(
        &toml::from_str(
            r#"
[commands.open_help]
keys = ["F12", "Ctrl+h"]

[commands.open_quick_open]
disabled = true
"#,
        )
        .expect("valid replacement and disabled bindings"),
    );
    let entries = build_command_list_entries(&keymap, edit_mode(), false, &view(), &None, false);

    let help_rows = entries
        .iter()
        .filter(|row| row.action == Some(KeyAction::OpenCommandList))
        .collect::<Vec<_>>();
    assert_eq!(help_rows.len(), 1);
    assert_eq!(help_rows[0].label, "Open command list");
    assert_eq!(help_rows[0].keys, "F12, Ctrl+h");
    assert!(
        !entries
            .iter()
            .any(|row| row.action == Some(KeyAction::OpenQuickOpen))
    );

    let unbound_rows = entries
        .iter()
        .filter(|row| row.action == Some(KeyAction::Command(Command::OpenConfigFile)))
        .collect::<Vec<_>>();
    assert_eq!(unbound_rows.len(), 1);
    assert_eq!(
        unbound_rows[0].label,
        "Open the effective global config.toml in an external editor"
    );
    assert!(unbound_rows[0].keys.is_empty());
}

#[test]
fn command_registry_consumer_unbound_entries_follow_live_availability() {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let link_info = Some(crate::ui::status_bar::LinkInfo {
        lines: vec!["[[target]]".to_string()],
        link_count: 1,
        keyboard_slots: 1,
    });

    let without_link =
        build_command_list_entries(&keymap, edit_mode(), false, &view(), &None, false);
    assert!(
        !without_link
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::FollowLink)) })
    );

    let with_link = build_command_list_entries_with_capabilities(
        &keymap,
        edit_mode(),
        false,
        &view(),
        &link_info,
        false,
        &CommandListCapabilities::default(),
    );
    assert!(with_link.iter().any(|row| {
        row.action == Some(KeyAction::Command(Command::FollowLink)) && row.keys.is_empty()
    }));

    let select_mode = EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let select_with_link =
        build_command_list_entries(&keymap, select_mode, true, &view(), &link_info, false);
    assert!(
        !select_with_link
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::FollowLink)) })
    );
}

#[test]
fn command_list_lists_code_copy_when_any_occurrence_is_in_the_active_block() {
    let keymap = Keymap::arrow_first();
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block = executor.editor_mode().cursor().unwrap().block_id;
    let text = "plain\n```rust\nlet value = 1;\n```\n";
    let code_offset = text.find("value").unwrap();
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, text);

    for (offset, expected_present) in [(code_offset, true), (0, true)] {
        executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, offset),
            char_selection: None,
        });
        let entries = build_command_list_entries_with_capabilities(
            &keymap,
            executor.editor_mode(),
            false,
            &executor.view_mode,
            &None,
            false,
            &CommandListCapabilities::from_executor(&executor),
        );

        assert_eq!(
            entries.iter().any(|entry| {
                entry.action == Some(KeyAction::Command(Command::CopyCodeBlockToClipboard))
            }),
            expected_present,
            "unexpected Copy Code Block row at offset {offset}"
        );
    }
}

#[test]
fn command_registry_consumer_unbound_requirements_are_all_conservative() {
    let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let link_info = Some(crate::ui::status_bar::LinkInfo {
        lines: vec!["[[target]]".to_string()],
        link_count: 1,
        keyboard_slots: 1,
    });
    let select_mode = EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let without_capabilities = build_command_list_entries(
        &keymap,
        select_mode.clone(),
        true,
        &view(),
        &link_info,
        false,
    );
    assert!(
        !without_capabilities
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::ToggleBlockCollapse)) })
    );
    assert!(!without_capabilities.iter().any(|row| {
        row.action
            == Some(KeyAction::Command(
                Command::OpenSelectedSourceInReferencePane,
            ))
    }));

    let collapsible = CommandListCapabilities::default().with_requirement("collapsible_block");
    let with_collapsible = build_command_list_entries_with_capabilities(
        &keymap,
        select_mode.clone(),
        true,
        &view(),
        &link_info,
        false,
        &collapsible,
    );
    assert!(
        with_collapsible
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::ToggleBlockCollapse)) })
    );

    let selected_source =
        CommandListCapabilities::default().with_requirement("pane_capable_selected_source");
    let with_selected_source = build_command_list_entries_with_capabilities(
        &keymap,
        select_mode,
        true,
        &view(),
        &link_info,
        false,
        &selected_source,
    );
    assert!(with_selected_source.iter().any(|row| {
        row.action
            == Some(KeyAction::Command(
                Command::OpenSelectedSourceInReferencePane,
            ))
    }));

    let external_link = build_command_list_entries_with_capabilities(
        &keymap,
        edit_mode(),
        false,
        &view(),
        &link_info,
        false,
        &CommandListCapabilities::default(),
    );
    assert!(
        !external_link.iter().any(|row| {
            row.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
        })
    );

    let pane_capable_link =
        CommandListCapabilities::default().with_requirement("pane_capable_link_under_cursor");
    let with_pane_capable_link = build_command_list_entries_with_capabilities(
        &keymap,
        edit_mode(),
        false,
        &view(),
        &link_info,
        false,
        &pane_capable_link,
    );
    assert!(
        with_pane_capable_link.iter().any(|row| {
            row.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
        })
    );
}

#[test]
fn command_registry_consumer_derives_live_link_and_collapse_capabilities() {
    let keymap = Keymap::from_config(
        &toml::from_str(
            r#"
[keymap]
disable_defaults = true
"#,
        )
        .expect("valid keymap config"),
    );
    let page = PageKey::from_name("capabilities");
    let mut document = Document::new();
    document.get_or_create_page("capabilities".to_string());
    let leaf = document.create_block_with_text("https://example.com");
    let parent = document.create_block_with_text("[[internal]]");
    let child = document.create_block();
    document.add_root_block_to_page(&page, leaf);
    document.add_root_block_to_page(&page, parent);
    assert!(document.set_parent(&child, Some(parent)));

    let mut executor = crate::core::commands::CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(leaf, 8),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    let external_link_info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor);
    let external_entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        false,
        &executor.view_mode,
        &external_link_info,
        false,
        &CommandListCapabilities::from_executor(&executor),
    );
    assert!(
        !external_entries.iter().any(|row| {
            row.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
        })
    );

    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(parent, 3),
        char_selection: None,
    });
    let internal_link_info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor);
    let internal_entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        false,
        &executor.view_mode,
        &internal_link_info,
        false,
        &CommandListCapabilities::from_executor(&executor),
    );
    assert!(
        internal_entries.iter().any(|row| {
            row.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
        })
    );

    executor.set_editor_mode_for_test(EditorMode::Select {
        selected_block: Some(leaf),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let leaf_entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        true,
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(&executor),
    );
    assert!(
        !leaf_entries
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::ToggleBlockCollapse)) })
    );

    executor.set_editor_mode_for_test(EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let parent_entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        true,
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(&executor),
    );
    assert!(
        parent_entries
            .iter()
            .any(|row| { row.action == Some(KeyAction::Command(Command::ToggleBlockCollapse)) })
    );
    assert!(!parent_entries.iter().any(|row| {
        row.action
            == Some(KeyAction::Command(
                Command::OpenSelectedSourceInReferencePane,
            ))
    }));

    executor.view_mode = ViewMode::BlockExcerpt {
        source_page: page,
        root_block_id: parent,
    };
    let source_entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        true,
        &executor.view_mode,
        &None,
        false,
        &CommandListCapabilities::from_executor(&executor),
    );
    assert!(source_entries.iter().any(|row| {
        row.action
            == Some(KeyAction::Command(
                Command::OpenSelectedSourceInReferencePane,
            ))
    }));
}

#[test]
fn command_registry_consumer_lists_selected_page_and_block_query_result_sources() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();
    let host = PageKey::from_name("query host");
    let source = PageKey::from_name("query source");
    document.get_or_create_page("query host".to_string());
    document.get_or_create_page("query source".to_string());
    let page_query =
        document.create_block_with_text("{{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}");
    let block_query = document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.tags HAS \"query\"\nSELECT block.link\nVIEW TABLE\n}}",
    );
    document.add_root_block_to_page(&host, page_query);
    document.add_root_block_to_page(&host, block_query);
    let source_block = document.create_block_with_text("source #query");
    document.add_root_block_to_page(&source, source_block);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(page_query, 0),
        Rc::clone(&link_index),
        1000,
    );

    for query_block in [page_query, block_query] {
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(query_block),
            multi_block_selection: None,
            table_row_selection: None,
        });
        assert!(executor.execute(Command::SelectNextBlock).success);
        assert!(command_list_has_selected_source_entry(&executor));
    }

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(page_query),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::SelectNextBlock).success);
    let query = executor
        .document
        .get_block_mut(&page_query)
        .expect("query block");
    let query_length = query.text.len_bytes();
    query.text.delete(0, query_length);
    query.text.insert(
        0,
        "{{query\nFROM pages\nWHERE page.properties.status IS \"missing\"\nSELECT page.link\nVIEW TABLE\n}}",
    );
    assert!(!command_list_has_selected_source_entry(&executor));
}

#[test]
fn command_registry_consumer_lists_only_resolved_property_selected_sources() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let source = PageKey::from_name("property source");
    executor
        .document
        .get_or_create_page("property source".to_string());
    executor
        .document
        .add_property_block(&source, "status:: Open");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status".to_string(),
            })
            .success
    );
    assert_eq!(executor.property_browse_row_position(), Some(0));
    assert!(command_list_has_selected_source_entry(&executor));

    executor.view_mode = ViewMode::PropertyKeyTarget {
        property_key: "absent".to_string(),
    };
    assert!(!command_list_has_selected_source_entry(&executor));

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "property:status/open".to_string(),
            })
            .success
    );
    assert_eq!(executor.property_browse_row_position(), Some(0));
    assert!(command_list_has_selected_source_entry(&executor));

    executor.view_mode = ViewMode::PropertyValueTarget {
        property_key: "status".to_string(),
        property_value: "absent".to_string(),
    };
    assert!(!command_list_has_selected_source_entry(&executor));
}

#[test]
fn pck11d_command_list_tracks_only_valid_property_rows() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let source = PageKey::from_name("property source");
    executor
        .document
        .get_or_create_page("property source".to_string());
    executor
        .document
        .add_property_block(&source, "status:: Open");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    for query in ["property:status", "property:status/open"] {
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: query.to_string(),
                })
                .success
        );
        for command in [
            Command::OpenActionableTarget,
            Command::OpenActionableTargetInReferencePane,
        ] {
            assert!(command_list_has_actionable_entry(&executor, command));
        }
    }

    executor.document.remove_page(&source);
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        assert!(!command_list_has_actionable_entry(&executor, command));
    }

    executor.view_mode = ViewMode::PropertyKeyTarget {
        property_key: "absent".to_string(),
    };
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        assert!(!command_list_has_actionable_entry(&executor, command));
    }
}

#[test]
fn pck11e_command_list_tracks_only_valid_namespace_tag_rows() {
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&index), 1000);
    let child = PageKey::from_name("Area/Child");
    executor
        .document
        .get_or_create_page("Area/Child".to_string());
    let block = executor.document.create_block_with_text("tagged #focus");
    executor.document.add_root_block_to_page(&child, block);
    index.borrow_mut().rebuild_from_document(&executor.document);

    for query in ["Area", "tag:focus"] {
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: query.into()
                })
                .success
        );
        for command in [
            Command::OpenActionableTarget,
            Command::OpenActionableTargetInReferencePane,
        ] {
            assert!(command_list_has_actionable_entry(&executor, command));
        }
    }
    executor.document.remove_page(&child);
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        assert!(!command_list_has_actionable_entry(&executor, command));
    }
}

#[test]
fn pck10_registry_resolvers_materialize_to_core_commands() {
    assert!(matches!(
        command_registry_entry("open_actionable_target")
            .unwrap()
            .descriptor
            .materialize(80),
        ExecutableDescriptor::Core(Command::OpenActionableTarget)
    ));
    assert!(matches!(
        command_registry_entry("open_actionable_target_in_reference_pane")
            .unwrap()
            .descriptor
            .materialize(80),
        ExecutableDescriptor::Core(Command::OpenActionableTargetInReferencePane)
    ));
}

#[test]
fn pck10_command_list_capability_tracks_non_no_target_resolution() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let without_target = CommandListCapabilities::from_executor(&executor);
    let keymap = Keymap::arrow_first();
    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode(),
        false,
        &executor.view_mode,
        &None,
        false,
        &without_target,
    );
    assert!(
        !entries
            .iter()
            .any(|entry| entry.action == Some(KeyAction::Command(Command::OpenActionableTarget)))
    );

    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "[[Target]]");
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 3),
        char_selection: None,
    });
    let with_target = CommandListCapabilities::from_executor(&executor);
    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode(),
        false,
        &executor.view_mode,
        &None,
        false,
        &with_target,
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.action == Some(KeyAction::Command(Command::OpenActionableTarget)))
    );
}

#[test]
fn tasks_overview_command_list_offers_due_priority_and_projection_toggles_only_there() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = PageKey::from_name("cockpit-command-list");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let task = executor.document.create_block_with_text("TODO task");
    executor.document.add_root_block_to_page(&page, task);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let keymap = Keymap::arrow_first();
    let capabilities = CommandListCapabilities::from_executor(&executor);
    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        true,
        &executor.view_mode,
        &None,
        false,
        &capabilities,
    );
    let cockpit_entries = entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.action.as_ref(),
                Some(KeyAction::Command(
                    Command::OpenTaskDueDialog
                        | Command::OpenTaskPriorityDialog
                        | Command::ToggleTasksOverviewGrouping
                        | Command::ToggleTasksOverviewCompleted
                ))
            )
        })
        .map(|entry| (entry.action.as_ref().unwrap().clone(), entry.keys.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        cockpit_entries,
        vec![
            (KeyAction::Command(Command::OpenTaskDueDialog), "d"),
            (KeyAction::Command(Command::OpenTaskPriorityDialog), "p"),
            (
                KeyAction::Command(Command::ToggleTasksOverviewCompleted),
                "c"
            ),
            (
                KeyAction::Command(Command::ToggleTasksOverviewGrouping),
                "g"
            ),
        ]
    );

    executor.view_mode = ViewMode::single_page(page);
    let capabilities = CommandListCapabilities::from_executor(&executor);
    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        executor.editor_mode().clone(),
        true,
        &executor.view_mode,
        &None,
        false,
        &capabilities,
    );
    assert!(entries.iter().all(|entry| {
        !matches!(
            entry.action.as_ref(),
            Some(KeyAction::Command(
                Command::OpenTaskDueDialog
                    | Command::OpenTaskPriorityDialog
                    | Command::ToggleTasksOverviewGrouping
                    | Command::ToggleTasksOverviewCompleted
            ))
        )
    }));
}

#[test]
fn pck10_command_list_external_active_visible_reference_hidden_for_bound_and_unbound() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "https://example.com");
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 8),
        char_selection: None,
    });
    let capabilities = CommandListCapabilities::from_executor(&executor);

    let unbound =
        Keymap::from_config(&toml::from_str("[keymap]\ndisable_defaults = true\n").unwrap());
    for keymap in [Keymap::arrow_first(), unbound] {
        let entries = build_command_list_entries_with_capabilities(
            &keymap,
            executor.editor_mode(),
            false,
            &executor.view_mode,
            &None,
            false,
            &capabilities,
        );
        assert!(
            entries.iter().any(
                |entry| entry.action == Some(KeyAction::Command(Command::OpenActionableTarget))
            )
        );
        assert!(!entries.iter().any(|entry| entry.action
            == Some(KeyAction::Command(
                Command::OpenActionableTargetInReferencePane
            ))));
    }
}

#[test]
fn numbered_list_toggle_is_listed_without_key_and_can_be_bound() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = PageKey::from_name("numbered-list-toggle");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let property = executor
        .document
        .add_property_block(&page, "title:: x")
        .unwrap();
    let block = executor.document.create_block_with_text("item");
    executor.document.add_root_block_to_page(&page, block);
    executor.view_mode = ViewMode::single_page(page);
    let keys = |keymap: &Keymap, executor: &CommandExecutor| {
        build_command_list_entries_with_capabilities(
            keymap,
            executor.editor_mode().clone(),
            executor.selected_block().is_some(),
            &executor.view_mode,
            &None,
            false,
            &CommandListCapabilities::from_executor(executor),
        )
        .into_iter()
        .find(|row| row.action == Some(KeyAction::Command(Command::ToggleNumberedList)))
        .map(|row| row.keys)
    };
    let unbound = Keymap::arrow_first();
    let bound = Keymap::from_config(
        &toml::from_str("[commands.toggle_numbered_list]\nkeys = [\"F9\"]\n")
            .expect("valid keymap config"),
    );

    for mode in [
        EditorMode::Edit {
            cursor: Cursor::new(block, 0),
            char_selection: None,
        },
        EditorMode::Select {
            selected_block: Some(block),
            multi_block_selection: None,
            table_row_selection: None,
        },
    ] {
        executor.set_editor_mode(mode);
        assert_eq!(keys(&unbound, &executor), Some(String::new()));
        assert_eq!(keys(&bound, &executor), Some("F9".to_string()));
    }

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(property),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert_eq!(keys(&unbound, &executor), None);

    for (locale, label) in [
        ("en", "Toggle Numbered List"),
        ("de", "Nummerierte Liste umschalten"),
    ] {
        assert_eq!(
            rust_i18n::t!("commands.short.toggle_numbered_list", locale = locale),
            label
        );
    }
}

#[test]
fn tasks_overview_command_list_offers_collapse_commands_only_for_foldable_selected_task() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = PageKey::from_name("cockpit-collapse-list");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let parent = executor.document.create_block_with_text("TODO parent");
    let leaf = executor.document.create_block_with_text("TODO leaf");
    executor.document.add_root_block_to_page(&page, parent);
    executor.document.add_root_block_to_page(&page, leaf);
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(parent));
    assert!(executor.execute(Command::OpenTasksOverview).success);
    let keymap = Keymap::arrow_first();
    let offered = |executor: &CommandExecutor| {
        let capabilities = CommandListCapabilities::from_executor(executor);
        let entries = build_command_list_entries_with_capabilities(
            &keymap,
            executor.editor_mode().clone(),
            executor.editor_mode().selected_block().is_some(),
            &executor.view_mode,
            &None,
            false,
            &capabilities,
        );
        [
            Command::ToggleBlockCollapse,
            Command::CollapseBlock,
            Command::ExpandBlock,
        ]
        .map(|command| {
            entries
                .iter()
                .any(|entry| entry.action == Some(KeyAction::Command(command.clone())))
        })
    };
    let select = |executor: &mut CommandExecutor, block| {
        executor.set_editor_mode(EditorMode::Select {
            selected_block: block,
            multi_block_selection: None,
            table_row_selection: None,
        });
    };

    select(&mut executor, Some(parent));
    assert_eq!(offered(&executor), [true, true, false]);
    assert!(executor.execute(Command::CollapseBlock).success);
    assert_eq!(offered(&executor), [true, true, true]);
    select(&mut executor, Some(leaf));
    assert_eq!(offered(&executor), [false, false, false]);
    select(&mut executor, None);
    assert_eq!(offered(&executor), [false, false, false]);
    // A stale selection that is no projected task row offers nothing.
    select(&mut executor, Some(child));
    assert_eq!(offered(&executor), [false, false, false]);
}
