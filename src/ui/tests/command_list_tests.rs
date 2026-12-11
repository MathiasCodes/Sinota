use super::super::command_list::{CommandListEntry, CommandListState};
use crate::ui::tui::KeyAction;

fn pck13_entries() -> Vec<CommandListEntry> {
    vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        CommandListEntry::spacer(),
        CommandListEntry::section_header("Selection mode".to_string()),
        CommandListEntry::binding_action(
            "Delete".to_string(),
            "Delete".to_string(),
            KeyAction::Command(crate::core::commands::Command::DeleteSelectionSubtree),
        ),
        CommandListEntry::spacer(),
        CommandListEntry::section_header("Edit mode".to_string()),
        CommandListEntry::binding_action(
            "Workspace".to_string(),
            "Ctrl+E".to_string(),
            KeyAction::OpenWorkspaceSwitcher,
        ),
        CommandListEntry::spacer(),
        CommandListEntry::section_header("Visual mode".to_string()),
        CommandListEntry::binding_action("Quit".to_string(), "Ctrl+Q".to_string(), KeyAction::Quit),
    ]
}

#[test]
fn command_list_open_resets_state() {
    let mut state = CommandListState::new();
    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding("One".to_string(), "a".to_string()),
        CommandListEntry::binding("Two".to_string(), "b".to_string()),
    ];

    state.open(entries);
    state.set_viewport_height(1);
    state.scroll_by_lines(1);

    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding("Fresh".to_string(), "?".to_string()),
    ];
    state.open(entries);

    assert!(state.is_open());
    assert_eq!(state.entries().len(), 2);
    assert_eq!(state.scroll_offset(), 0);
    assert_eq!(state.selected_index(), Some(1));
}

#[test]
fn command_list_line_scrolling_clamps_at_bounds() {
    let mut state = CommandListState::new();
    let entries: Vec<CommandListEntry> = (0..5)
        .map(|i| CommandListEntry::binding(format!("Entry {}", i), format!("k{}", i)))
        .collect();

    state.open(entries);
    state.set_viewport_height(2);

    state.scroll_by_lines(3);
    assert_eq!(state.scroll_offset(), 3);

    state.scroll_by_lines(999);
    assert_eq!(state.scroll_offset(), 3);

    state.scroll_by_lines(-999);
    assert_eq!(state.scroll_offset(), 0);
}

#[test]
fn command_list_page_scrolling_and_home_end() {
    let mut state = CommandListState::new();
    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding("Open".to_string(), "Ctrl+P".to_string()),
        CommandListEntry::section_header("Selektionsmodus".to_string()),
        CommandListEntry::binding("Delete".to_string(), "Delete".to_string()),
    ];

    state.open(entries);
    state.set_viewport_height(2);
    assert_eq!(state.scroll_offset(), 0);

    state.page_down();
    assert_eq!(state.scroll_offset(), 1);

    state.go_end();
    assert_eq!(state.scroll_offset(), 2);

    state.page_up();
    assert_eq!(state.scroll_offset(), 1);

    state.go_home();
    assert_eq!(state.scroll_offset(), 0);
}

#[test]
fn command_list_layout_metrics_are_cached_on_open() {
    let mut state = CommandListState::new();
    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding_action(
            "Open command list".to_string(),
            "?".to_string(),
            KeyAction::OpenCommandList,
        ),
        CommandListEntry::spacer(),
        CommandListEntry::empty_section_hint("No bindings available".to_string()),
    ];

    state.open(entries);

    assert_eq!(state.max_key_len(), "?".chars().count());
    assert_eq!(
        state.content_width(),
        "No bindings available".chars().count()
    );
    assert_eq!(state.content_height(), 4);
}

#[test]
fn pck13_command_list_filter_preserves_four_section_structure() {
    let mut state = CommandListState::new();
    state.open(pck13_entries());
    state.select_next();
    state.select_next();
    assert_eq!(
        state.selected_action(),
        Some(KeyAction::OpenWorkspaceSwitcher)
    );

    state.set_filter_query("ctrl+e".to_string());

    let headers = state
        .visible_entries()
        .iter()
        .filter(|entry| {
            matches!(
                entry.kind,
                super::super::command_list::CommandListEntryKind::SectionHeader
            )
        })
        .map(|entry| entry.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        headers,
        ["Global", "Selection mode", "Edit mode", "Visual mode"]
    );
    assert_eq!(
        state
            .visible_entries()
            .iter()
            .filter(|entry| matches!(
                entry.kind,
                super::super::command_list::CommandListEntryKind::Spacer
            ))
            .count(),
        3
    );
    assert_eq!(
        state.selected_action(),
        Some(KeyAction::OpenWorkspaceSwitcher)
    );
    assert!(!state.showing_no_results());
}

#[test]
fn pck13_command_list_no_results_preserves_sections_and_no_selection() {
    let mut state = CommandListState::new();
    state.open(pck13_entries());
    state.set_filter_query("no such command".to_string());

    assert!(state.has_active_filter());
    assert_eq!(state.visible_entries().len(), 7);
    assert_eq!(
        state
            .visible_entries()
            .iter()
            .filter(|entry| matches!(
                entry.kind,
                super::super::command_list::CommandListEntryKind::SectionHeader
            ))
            .count(),
        4
    );
    assert!(state.showing_no_results());
    assert_eq!(state.selected_index(), None);
    assert_eq!(state.content_height(), 8);

    state.clear_filter();
    assert_eq!(state.visible_entries(), pck13_entries());
    assert_eq!(state.selected_action(), Some(KeyAction::OpenQuickOpen));
}

#[test]
fn command_list_dialog_metrics_stay_stable_while_filtering() {
    let mut state = CommandListState::new();
    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        CommandListEntry::spacer(),
        CommandListEntry::section_header("Selection".to_string()),
        CommandListEntry::binding_action(
            "Delete".to_string(),
            "Delete".to_string(),
            KeyAction::Command(crate::core::commands::Command::DeleteSelectionSubtree),
        ),
    ];

    state.open(entries);
    let dialog_width = state.dialog_content_width();
    let dialog_height = state.dialog_content_height();

    state.insert_filter_char('q');

    assert_eq!(state.dialog_content_width(), dialog_width);
    assert_eq!(state.dialog_content_height(), dialog_height);
    assert!(state.content_height() < state.dialog_content_height());
}

#[test]
fn command_list_clear_filter_restores_unfiltered_entries() {
    let mut state = CommandListState::new();
    let entries = vec![
        CommandListEntry::section_header("Global".to_string()),
        CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        CommandListEntry::binding_action(
            "Workspace".to_string(),
            "Alt+O".to_string(),
            KeyAction::OpenWorkspaceSwitcher,
        ),
    ];

    state.open(entries);
    state.insert_filter_char('q');
    assert_eq!(state.visible_entries().len(), 2);

    state.clear_filter();

    assert_eq!(state.filter_query(), "");
    assert_eq!(state.visible_entries().len(), 3);
    assert_eq!(state.selected_action(), Some(KeyAction::OpenQuickOpen));
}

#[test]
fn command_list_filter_cursor_supports_mid_string_editing() {
    let mut state = CommandListState::new();
    state.open(vec![CommandListEntry::binding_action(
        "Quick Open".to_string(),
        "Ctrl+P".to_string(),
        KeyAction::OpenQuickOpen,
    )]);

    state.set_filter_query("qick".to_string());
    state.move_filter_home();
    state.move_filter_right();
    state.insert_filter_char('u');

    assert_eq!(state.filter_query(), "quick");
    assert_eq!(state.filter_cursor(), 2);

    state.move_filter_home();
    state.delete_filter_char();
    assert_eq!(state.filter_query(), "uick");
    assert_eq!(state.filter_cursor(), 0);

    state.move_filter_end();
    state.backspace_filter_char();
    assert_eq!(state.filter_query(), "uic");
    assert_eq!(state.filter_cursor(), 3);
}
