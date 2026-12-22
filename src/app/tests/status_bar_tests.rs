//! Tests for status bar hints and command list (build_status_bar_hints, build_command_list_entries, scrollbar)

use crate::app::entry_helpers::build_command_list_scrollbar_lines;
use crate::app::main_loop_helpers::{
    ActiveBlockContext, CommandListCapabilities, StatusHintContext, build_command_list_entries,
    build_command_list_entries_with_capabilities, build_status_bar_hints,
};
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::TaskStatus;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::command_list::CommandListEntryKind;
use crate::ui::keymap_config::KeymapConfig;
use crate::ui::tui::{KeyAction, Keymap};
use std::cell::RefCell;
use std::rc::Rc;

fn hint_context(mode: EditorMode, has_selection: bool, view_mode: ViewMode) -> StatusHintContext {
    StatusHintContext {
        mode,
        has_selection,
        view_mode,
        link_info: None,
        has_alert: false,
        active_block: None,
        in_table_editor: false,
        table_editor_editing: false,
    }
}

fn status_capabilities(
    context: &StatusHintContext,
    requirements: &[&'static str],
) -> CommandListCapabilities {
    requirements
        .iter()
        .fold(
            CommandListCapabilities::default(),
            |capabilities, requirement| capabilities.with_requirement(requirement),
        )
        .with_command_list_context(
            &context.mode,
            context.has_selection,
            &context.view_mode,
            &context.link_info,
            context.in_table_editor,
        )
}

#[test]
fn test_status_bar_hints_are_mode_specific() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["Ctrl+a"]

[commands.open_quick_open]
keys = ["Ctrl+e"]
when = { mode = ["edit"] }

[commands.open_journal_stream]
keys = ["Ctrl+s"]
when = { mode = ["select"] }
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let view = ViewMode::single_page(PageKey::from_name("test"));

    let edit_hints = build_status_bar_hints(
        &keymap,
        &hint_context(
            EditorMode::Edit {
                cursor: Cursor::new(BlockId::new(), 0),
                char_selection: None,
            },
            false,
            view.clone(),
        ),
        &CommandListCapabilities::default(),
    );
    let select_hints = build_status_bar_hints(
        &keymap,
        &hint_context(
            EditorMode::Select {
                selected_block: Some(BlockId::new()),
                multi_block_selection: None,
                table_row_selection: None,
            },
            true,
            view,
        ),
        &CommandListCapabilities::default(),
    );

    assert!(
        edit_hints.iter().any(|hint| hint.key == "Ctrl+e"),
        "Edit mode should include edit-only hint"
    );
    assert!(
        select_hints.iter().any(|hint| hint.key == "Ctrl+s"),
        "Select mode should include select-only hint"
    );
    assert!(
        !edit_hints.iter().any(|hint| hint.key == "Ctrl+s"),
        "Edit mode must not include select-only hints"
    );
}

#[test]
fn test_status_bar_hints_group_multiple_keys_of_same_command() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["Ctrl+p", "Space p"]
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let view = ViewMode::single_page(PageKey::from_name("test"));

    let hints = build_status_bar_hints(
        &keymap,
        &hint_context(
            EditorMode::Edit {
                cursor: Cursor::new(BlockId::new(), 0),
                char_selection: None,
            },
            false,
            view,
        ),
        &CommandListCapabilities::default(),
    );

    let quick_open_hints: Vec<_> = hints
        .iter()
        .filter(|hint| hint.key == "Ctrl+p / Space p")
        .collect();

    assert_eq!(quick_open_hints.len(), 1);
}

#[test]
fn test_status_bar_hints_deduplicate_help_command_across_multiple_keys() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));

    let hints = build_status_bar_hints(
        &keymap,
        &hint_context(
            EditorMode::Select {
                selected_block: Some(BlockId::new()),
                multi_block_selection: None,
                table_row_selection: None,
            },
            false,
            view,
        ),
        &CommandListCapabilities::default(),
    );

    let help_hints: Vec<_> = hints
        .iter()
        .filter(|hint| hint.label == "Commands")
        .collect();

    assert_eq!(help_hints.len(), 1);
    assert_eq!(help_hints[0].key, "F1 / ?");
}

#[test]
fn pck13_status_bar_hints_use_effective_registry_labels_and_keys() {
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let mode = EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),
        char_selection: None,
    };
    let configured = Keymap::from_config(
        &toml::from_str(
            r#"
[commands.open_help]
keys = ["Ctrl+h"]
"#,
        )
        .expect("valid effective help binding"),
    );

    let configured_hints = build_status_bar_hints(
        &configured,
        &hint_context(mode.clone(), false, view.clone()),
        &CommandListCapabilities::default(),
    );
    let configured_help = configured_hints
        .iter()
        .find(|hint| hint.label == "Commands")
        .expect("registry-labelled help hint");
    assert_eq!(configured_help.key, "Ctrl+h");

    let disabled = Keymap::from_config(
        &toml::from_str(
            r#"
[commands.open_help]
disabled = true
"#,
        )
        .expect("valid disabled help binding"),
    );
    let fallback_hints = build_status_bar_hints(
        &disabled,
        &hint_context(mode, false, view),
        &CommandListCapabilities::default(),
    );
    let fallback_help = fallback_hints
        .iter()
        .find(|hint| hint.label == "Commands")
        .expect("fallback help hint");
    assert_eq!(
        format!("{}: {}", fallback_help.label, fallback_help.key),
        "Commands: F1"
    );
    assert_eq!(fallback_help.key, "F1");
    assert!(!fallback_hints.iter().any(|hint| hint.key == "?"));
}

#[test]
fn test_status_bar_alert_promotes_dismiss_hint_to_front() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let mut context = hint_context(
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        view,
    );
    context.has_alert = true;

    let hints = build_status_bar_hints(&keymap, &context, &CommandListCapabilities::default());
    assert!(!hints.is_empty(), "expected at least one hint");
    assert_eq!(hints[0].label, "Dismiss Alert");
    assert_eq!(hints[0].key, "Ctrl+k a");
}

#[test]
fn test_status_bar_prioritizes_cycle_task_status_for_task_blocks() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let mut context = hint_context(
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        view,
    );
    context.active_block = Some(ActiveBlockContext {
        task_status: Some(TaskStatus::Todo),
        is_fenced_code_block: false,
    });

    let hints = build_status_bar_hints(
        &keymap,
        &context,
        &status_capabilities(&context, &["cycle_task_status_target"]),
    );
    assert!(!hints.is_empty(), "expected hints");
    assert_eq!(hints[0].key, "Ctrl+t");
}

#[test]
fn test_status_bar_does_not_prioritize_cycle_task_status_for_plain_blocks() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let context = hint_context(
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        view,
    );

    let hints = build_status_bar_hints(
        &keymap,
        &context,
        &status_capabilities(&context, &["cycle_task_status_target"]),
    );
    let quick_open_index = hints
        .iter()
        .position(|hint| hint.label == "QuickOpen")
        .expect("search hint present");
    let cycle_index = hints
        .iter()
        .position(|hint| hint.label == "Cycle Task Status")
        .expect("cycle hint present");

    assert_ne!(cycle_index, 0);
    assert!(quick_open_index < cycle_index);
}

#[test]
fn status_bar_hints_do_not_infer_indexed_links_from_display_info() {
    let keymap = Keymap::arrow_first();
    let mode = EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut context = hint_context(
        mode,
        true,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    context.link_info = Some(crate::ui::status_bar::LinkInfo {
        lines: vec!["1. target".to_string()],
        link_count: 1,
        keyboard_slots: 0,
    });

    assert!(
        !build_status_bar_hints(&keymap, &context, &status_capabilities(&context, &[]))
            .iter()
            .any(|hint| hint.key.contains("Alt+1"))
    );

    assert!(
        !build_status_bar_hints(
            &keymap,
            &context,
            &status_capabilities(&context, &["indexed_link:1"])
        )
        .iter()
        .any(|hint| hint.key.contains("Alt+1"))
    );
}

#[test]
fn status_bar_indexed_link_hints_use_executor_source_capabilities() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block = executor.editor_mode().cursor().unwrap().block_id;
    executor.document.get_block_mut(&block).unwrap().text =
        crate::core::text::TextBuffer::from_str("[alice@example.com]([[Target]])");
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let link_info = crate::app::main_loop_helpers::detect_link_for_statusbar(&executor);
    let context = StatusHintContext {
        mode: executor.editor_mode(),
        has_selection: true,
        view_mode: executor.view_mode.clone(),
        link_info,
        has_alert: false,
        active_block: None,
        in_table_editor: false,
        table_editor_editing: false,
    };
    let capabilities = CommandListCapabilities::from_executor(&executor).with_command_list_context(
        &context.mode,
        context.has_selection,
        &context.view_mode,
        &context.link_info,
        false,
    );
    let hints = build_status_bar_hints(&Keymap::arrow_first(), &context, &capabilities);
    assert!(hints.iter().any(|hint| hint.key.contains("Alt+1")));
    assert!(!hints.iter().any(|hint| hint.key.contains("Alt+2")));
}

#[test]
fn status_bar_hints_filter_copy_code_block_through_registry_predicate() {
    let keymap = Keymap::arrow_first();
    let mut context = hint_context(
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    context.active_block = Some(ActiveBlockContext {
        task_status: None,
        is_fenced_code_block: true,
    });

    let copy_code_label = "Copy Code";
    assert!(
        build_status_bar_hints(
            &keymap,
            &context,
            &status_capabilities(&context, &["fenced_code_block"]),
        )
        .iter()
        .any(|hint| hint.label == copy_code_label)
    );

    context.active_block.as_mut().unwrap().is_fenced_code_block = false;
    assert!(
        !build_status_bar_hints(&keymap, &context, &status_capabilities(&context, &[]))
            .iter()
            .any(|hint| hint.label == copy_code_label)
    );
}

#[test]
fn test_status_bar_prioritizes_open_source_in_tasks_overview() {
    let keymap = Keymap::arrow_first();
    let mut context = hint_context(
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        ViewMode::tasks_overview("Tasks".to_string()),
    );
    context.active_block = Some(ActiveBlockContext {
        task_status: Some(TaskStatus::Doing),
        is_fenced_code_block: false,
    });

    let hints = build_status_bar_hints(
        &keymap,
        &context,
        &status_capabilities(&context, &["task_source", "cycle_task_status_target"]),
    );
    assert!(hints.len() >= 3, "expected multiple hints");
    assert_eq!(hints[0].key, "Enter");
    assert_eq!(hints[1].key, "Ctrl+t");
}

#[test]
fn test_status_bar_uses_table_editor_bindings_when_dialog_is_open() {
    let keymap = Keymap::arrow_first();
    let mut context = hint_context(
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    context.in_table_editor = true;

    let hints = build_status_bar_hints(&keymap, &context, &status_capabilities(&context, &[]));

    assert!(
        hints
            .iter()
            .any(|hint| hint.label == "Edit Cell" && hint.key == "Enter")
    );
    assert!(
        hints
            .iter()
            .any(|hint| hint.label == "Save Table" && hint.key == "Esc")
    );
    assert!(
        !hints.iter().any(|hint| hint.label == "Commands"),
        "global hints that are not valid inside the table editor should be hidden"
    );
}

#[test]
fn test_status_bar_shows_only_confirm_and_cancel_while_table_cell_is_editing() {
    let keymap = Keymap::arrow_first();
    let mut context = hint_context(
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    context.in_table_editor = true;
    context.table_editor_editing = true;

    let hints = build_status_bar_hints(&keymap, &context, &CommandListCapabilities::default());

    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].label, "Confirm");
    assert_eq!(hints[0].key, "Enter");
    assert_eq!(hints[1].label, "Cancel");
    assert_eq!(hints[1].key, "Esc");
}

#[test]
fn pck13_command_list_groups_global_and_active_mode_commands() {
    let keymap = Keymap::from_config(
        &toml::from_str(
            r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["F1"]

[commands.open_quick_open]
keys = ["F12"]
when = { mode = ["edit", "select"] }

[commands.quit]
keys = ["Ctrl+q"]
when = { mode = ["visual"] }
"#,
        )
        .expect("valid mode-restricted bindings"),
    );
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let edit_entries = build_command_list_entries(
        &keymap,
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        &view,
        &None,
        false,
    );
    let visual_cursor = Cursor::new(BlockId::new(), 0);
    let visual_entries = build_command_list_entries(
        &keymap,
        EditorMode::Visual {
            anchor: visual_cursor.clone(),
            head: visual_cursor,
        },
        true,
        &view,
        &None,
        false,
    );

    let section_titles: Vec<String> = edit_entries
        .iter()
        .filter_map(|entry| {
            if matches!(entry.kind, CommandListEntryKind::SectionHeader) {
                Some(entry.label.clone())
            } else {
                None
            }
        })
        .collect();

    assert_eq!(
        section_titles,
        vec![
            "Global".to_string(),
            "Selection mode".to_string(),
            "Edit mode".to_string(),
            "Visual mode".to_string(),
        ]
    );

    let section_for = |entries: &[crate::ui::command_list::CommandListEntry],
                       action: &KeyAction| {
        let row = entries
            .iter()
            .position(|entry| entry.action.as_ref() == Some(action))
            .expect("command row should be present");
        entries[..row]
            .iter()
            .rev()
            .find(|entry| matches!(entry.kind, CommandListEntryKind::SectionHeader))
            .map(|entry| entry.label.clone())
            .expect("command row should follow a section")
    };
    assert_eq!(
        section_for(&edit_entries, &KeyAction::OpenCommandList),
        "Global"
    );
    assert_eq!(
        section_for(&edit_entries, &KeyAction::OpenQuickOpen),
        "Edit mode"
    );
    assert_eq!(
        section_for(&visual_entries, &KeyAction::OpenCommandList),
        "Global"
    );
    assert_eq!(
        section_for(&visual_entries, &KeyAction::Quit),
        "Visual mode"
    );
}

#[test]
fn test_command_list_groups_multiple_keys_of_same_command_into_one_row() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["Ctrl+p", "Space p"]
when = { mode = ["edit"] }
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let view = ViewMode::single_page(PageKey::from_name("test"));

    let entries = build_command_list_entries(
        &keymap,
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        &view,
        &None,
        false,
    );
    let quick_open_rows: Vec<_> = entries
        .iter()
        .filter(|entry| {
            matches!(entry.kind, CommandListEntryKind::Binding)
                && entry.label == "Open page search palette"
        })
        .collect();

    assert_eq!(quick_open_rows.len(), 1);
    assert_eq!(quick_open_rows[0].keys, "Ctrl+p, Space p");
}

#[test]
fn test_command_list_deduplicates_help_command_across_multiple_keys_and_modes() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));

    let entries = build_command_list_entries(
        &keymap,
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        false,
        &view,
        &None,
        false,
    );
    let help_rows: Vec<_> = entries
        .iter()
        .filter(|entry| {
            matches!(entry.kind, CommandListEntryKind::Binding)
                && entry.label == "Open command list"
        })
        .collect();

    assert_eq!(help_rows.len(), 1);
    assert_eq!(help_rows[0].keys, "F1, ?");
}

#[test]
fn test_command_list_lists_default_split_view_bindings_and_gates_reference_link() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let edit_mode = EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),
        char_selection: None,
    };
    let link_info = Some(crate::ui::status_bar::LinkInfo {
        lines: vec!["[[target]]".to_string()],
        link_count: 1,
        keyboard_slots: 1,
    });

    let base_capabilities = CommandListCapabilities::default()
        .with_requirement("pane_capable_active_target")
        .with_requirement("split_pane_open")
        .with_requirement("reference_pane_open");
    let without_link = build_command_list_entries_with_capabilities(
        &keymap,
        edit_mode.clone(),
        false,
        &view,
        &None,
        false,
        &base_capabilities,
    );
    let capabilities =
        CommandListCapabilities::default().with_requirement("pane_capable_link_under_cursor");
    let with_link = build_command_list_entries_with_capabilities(
        &keymap,
        edit_mode,
        false,
        &view,
        &link_info,
        false,
        &capabilities,
    );

    for (action, key) in [
        (Command::OpenCurrentTargetInReferencePane, "Ctrl+k o"),
        (Command::FocusOtherPane, "Ctrl+k Tab"),
        (Command::CloseReferencePane, "Ctrl+k c"),
        (Command::ScrollReferencePaneUp, "Ctrl+k Up"),
        (Command::ScrollReferencePaneDown, "Ctrl+k Down"),
    ] {
        assert!(
            without_link.iter().any(|entry| {
                entry.action == Some(KeyAction::Command(action.clone())) && entry.keys == key
            }),
            "missing {action:?} with {key}; available: {:?}",
            without_link
                .iter()
                .filter(|entry| entry.action == Some(KeyAction::Command(action.clone())))
                .map(|entry| entry.keys.as_str())
                .collect::<Vec<_>>()
        );
    }
    assert!(!without_link.iter().any(|entry| {
        entry.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
    }));
    assert!(with_link.iter().any(|entry| {
        entry.action == Some(KeyAction::Command(Command::FollowLinkInReferencePane))
            && entry.keys.is_empty()
    }));
}

#[test]
fn test_command_list_only_lists_commands_executable_in_current_mode() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["Ctrl+p"]

[commands.follow_link]
keys = ["F2"]
when = { mode = ["edit"], has_link = true }

[commands.delete_selection_subtree]
keys = ["Delete"]
when = { mode = ["select"], selection = ["some"] }
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let link_info = Some(crate::ui::status_bar::LinkInfo {
        lines: vec!["https://example.com".to_string()],
        link_count: 1,
        keyboard_slots: 1,
    });

    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        &view,
        &link_info,
        false,
        &CommandListCapabilities::default().with_requirement("selected_real_block"),
    );
    assert!(entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Open page search palette"
    }));
    assert!(entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Delete selected block and all children"
    }));
    assert!(!entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Follow link under cursor (page link, block ref, or HTTP link)"
    }));
}

#[test]
fn test_command_list_includes_unbound_open_config_file_command() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let entries = build_command_list_entries(
        &keymap,
        EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        },
        false,
        &view,
        &None,
        false,
    );
    let open_config_rows: Vec<_> = entries
        .iter()
        .filter(|entry| {
            matches!(entry.kind, CommandListEntryKind::Binding)
                && entry.label == "Open the effective global config.toml in an external editor"
        })
        .collect();

    assert_eq!(open_config_rows.len(), 1);
    assert_eq!(open_config_rows[0].keys, "");
}

#[test]
fn test_command_list_uses_table_editor_context_when_dialog_is_open() {
    let keymap = Keymap::arrow_first();
    let view = ViewMode::single_page(PageKey::from_name("test"));
    let entries = build_command_list_entries(
        &keymap,
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        false,
        &view,
        &None,
        true,
    );
    assert!(entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Edit the active table cell"
    }));
    assert!(entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Save the edited table and close the dialog"
    }));
    assert!(!entries.iter().any(|entry| {
        matches!(entry.kind, CommandListEntryKind::Binding)
            && entry.label == "Open page search palette"
    }));
}

#[test]
fn test_command_list_scrollbar_thumb_reaches_bottom_at_end() {
    let lines = build_command_list_scrollbar_lines(100, 20, 80, 12);
    let track: Vec<&str> = lines[1..lines.len() - 1]
        .iter()
        .map(|line| line.spans[0].content.as_ref())
        .collect();

    let thumb_positions: Vec<usize> = track
        .iter()
        .enumerate()
        .filter_map(|(idx, cell)| if *cell == "█" { Some(idx) } else { None })
        .collect();

    assert!(!thumb_positions.is_empty());
    assert_eq!(thumb_positions.last().copied(), Some(track.len() - 1));
}

#[test]
fn test_command_list_scrollbar_thumb_reaches_bottom_when_last_row_becomes_visible() {
    let lines = build_command_list_scrollbar_lines(100, 20, 79, 12);

    assert_eq!(lines[0].to_string(), "↑");
    assert_eq!(lines[11].to_string(), "↓");

    let track: Vec<String> = lines[1..11].iter().map(ToString::to_string).collect();
    let last_thumb_row = track
        .iter()
        .rposition(|line| line == "█")
        .expect("thumb row present");

    assert_eq!(last_thumb_row, track.len() - 1);
}

#[test]
fn test_command_list_scrollbar_thumb_scales_with_viewport_ratio() {
    let lines = build_command_list_scrollbar_lines(100, 25, 0, 14);
    let track: Vec<&str> = lines[1..lines.len() - 1]
        .iter()
        .map(|line| line.spans[0].content.as_ref())
        .collect();
    let thumb_len = track.iter().filter(|cell| **cell == "█").count();

    // Track length is 12 (14 minus two arrow rows). With 25% viewport ratio,
    // thumb should occupy ceil(12 * 0.25) = 3 cells.
    assert_eq!(thumb_len, 3);
}

#[test]
fn pck18c_status_bar_hides_open_table_editor_without_parsable_table() {
    let context = hint_context(
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    let capabilities = CommandListCapabilities::default().with_command_list_context(
        &context.mode,
        context.has_selection,
        &context.view_mode,
        &context.link_info,
        context.in_table_editor,
    );

    assert!(
        !build_status_bar_hints(&Keymap::arrow_first(), &context, &capabilities)
            .iter()
            .any(|hint| hint.label == "Open Table Editor")
    );
}

#[test]
fn pck18c_status_bar_agrees_with_command_list_for_the_same_context() {
    let context = hint_context(
        EditorMode::Select {
            selected_block: Some(BlockId::new()),
            multi_block_selection: None,
            table_row_selection: None,
        },
        true,
        ViewMode::single_page(PageKey::from_name("test")),
    );
    let capabilities = CommandListCapabilities::default()
        .with_requirement("valid_first_pipe_table")
        .with_command_list_context(
            &context.mode,
            context.has_selection,
            &context.view_mode,
            &context.link_info,
            context.in_table_editor,
        );
    let keymap = Keymap::arrow_first();
    let hints = build_status_bar_hints(&keymap, &context, &capabilities);
    let entries = build_command_list_entries_with_capabilities(
        &keymap,
        context.mode.clone(),
        context.has_selection,
        &context.view_mode,
        &context.link_info,
        context.in_table_editor,
        &capabilities,
    );

    assert!(hints.iter().any(|hint| hint.label == "Open Table Editor"));
    assert!(entries.iter().any(|entry| {
        entry.action
            == Some(KeyAction::Command(Command::OpenTableEditor {
                available_width: 0,
            }))
    }));
}

#[test]
fn pck18c_status_bar_view_search_omits_unavailable_fallback_and_keeps_match_navigation() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let mut search = crate::ui::page_search::PageSearchState::default();
    assert!(search.open(&mut executor));
    let context = hint_context(executor.editor_mode(), false, executor.view_mode.clone());
    let zero_matches = CommandListCapabilities::default()
        .with_command_list_context(
            &context.mode,
            context.has_selection,
            &context.view_mode,
            &context.link_info,
            context.in_table_editor,
        )
        .with_view_search(&search);
    let zero_hints = build_status_bar_hints(&Keymap::arrow_first(), &context, &zero_matches);
    assert!(!zero_hints.iter().any(|hint| hint.label == "Commands"));
    assert!(!zero_hints.iter().any(|hint| hint.key == "F3"));

    let block = executor.active_block_id().expect("default active block");
    executor
        .document
        .get_block_mut(&block)
        .expect("default block")
        .insert_text(0, "needle");
    assert!(search.insert_char('n', &mut executor));
    let with_match = zero_matches.with_view_search(&search);
    let match_hints = build_status_bar_hints(&Keymap::arrow_first(), &context, &with_match);
    assert!(!match_hints.iter().any(|hint| hint.label == "Commands"));
    assert!(match_hints.iter().any(|hint| hint.key == "F3"));
}
