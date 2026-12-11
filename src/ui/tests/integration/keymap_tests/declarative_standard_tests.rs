use super::*;
use crate::core::commands::types::{CharSelection, MultiBlockSelection};
use crate::core::document::BlockId;
use crate::ui::keymap_config::StandardBindingApplicability as A;
use crate::ui::tui::{KeymapContext, KeymapDialog, KeymapInputOwner};
use std::collections::{BTreeSet, HashSet};

fn fixture() -> toml::Value {
    toml::from_str(include_str!(
        "../../../tests/fixtures/command_registry.toml"
    ))
    .unwrap()
}

fn independent_key(token: &str, continuation: bool) -> NormalizedKey {
    let mut parts = token.split('+').collect::<Vec<_>>();
    let code = parts.pop().unwrap();
    let modifiers = NormalizedModifiers {
        ctrl: parts.contains(&"Ctrl"),
        alt: parts.contains(&"Alt"),
        shift: parts.contains(&"Shift"),
    };
    let named = match code {
        "Enter" => NormalizedKeyCode::Enter,
        "Backspace" => NormalizedKeyCode::Backspace,
        "Tab" => NormalizedKeyCode::Tab,
        "Esc" => NormalizedKeyCode::Escape,
        "Left" => NormalizedKeyCode::Left,
        "Right" => NormalizedKeyCode::Right,
        "Up" => NormalizedKeyCode::Up,
        "Down" => NormalizedKeyCode::Down,
        "Home" => NormalizedKeyCode::Home,
        "End" => NormalizedKeyCode::End,
        "PageUp" => NormalizedKeyCode::PageUp,
        "PageDown" => NormalizedKeyCode::PageDown,
        "Delete" => NormalizedKeyCode::Delete,
        "Insert" => NormalizedKeyCode::Insert,
        value if value.len() > 1 && value.starts_with('F') => {
            NormalizedKeyCode::F(value[1..].parse().unwrap())
        }
        "Space" => NormalizedKeyCode::Char(' '),
        value => {
            let mut character = value.chars().next().unwrap();
            if character.is_ascii_alphabetic() && (modifiers.ctrl || modifiers.alt || continuation)
            {
                character.make_ascii_lowercase();
            }
            NormalizedKeyCode::Char(character)
        }
    };
    NormalizedKey::new(named, modifiers)
}

fn independent_sequence(value: &str) -> Vec<NormalizedKey> {
    value
        .split_whitespace()
        .enumerate()
        .map(|(index, key)| independent_key(key, index > 0))
        .collect()
}

fn expected_applicability(value: &str) -> Vec<A> {
    if value.is_empty() {
        return Vec::new();
    }
    value
        .split(',')
        .map(|token| match token {
            "surface:ordinary" => A::SurfaceOrdinary,
            "mode:edit" => A::ModeEdit,
            "mode:select" => A::ModeSelect,
            "view:single" => A::ViewSingle,
            "view:block_excerpt" => A::ViewBlockExcerpt,
            "view:journal" => A::ViewJournal,
            "view:not_journal" => A::ViewNotJournal,
            "view:tasks_overview" => A::ViewTasksOverview,
            "selection:none" => A::SelectionNone,
            "selection:character" => A::SelectionCharacter,
            "selection:single" => A::SelectionSingle,
            "page_kind:normal" => A::PageKindNormal,
            "page_kind:journal" => A::PageKindJournal,
            "table_editor:inactive" => A::TableEditorInactive,
            "table_editor:active_navigation" => A::TableEditorActiveNavigation,
            "dialog:delete_confirmation" => A::DialogDeleteConfirmation,
            "requires:character_selection" => A::RequiresCharacterSelection,
            "requires:fenced_code_block" => A::RequiresFencedCodeBlock,
            "requires:multi_block_selection" => A::RequiresMultiBlockSelection,
            "input_owner:view_search" => A::InputOwnerViewSearch,
            "best_effort" => A::BestEffort,
            other => panic!("unexpected fixture applicability: {other}"),
        })
        .collect()
}

fn action_identity(action: &KeyAction) -> String {
    match action {
        KeyAction::Command(Command::InsertText { text }) if text == "\n" => {
            "core:InsertText:newline".to_string()
        }
        KeyAction::Command(Command::OpenLinkAtIndex { index }) => {
            format!("core:OpenLinkAtIndex:{index}")
        }
        KeyAction::Command(Command::OpenTableEditor { available_width }) => {
            format!("core:OpenTableEditor:{available_width}")
        }
        KeyAction::Command(command) => {
            let name = format!("{command:?}");
            let prefix = if name.starts_with("Table") {
                "table"
            } else {
                "core"
            };
            format!("{prefix}:{name}")
        }
        KeyAction::OpenQuickOpen => "app:OpenQuickOpen".to_string(),
        KeyAction::OpenWorkspaceSwitcher => "app:OpenWorkspaceSwitcher".to_string(),
        KeyAction::OpenTemplatePicker => "app:OpenTemplatePicker".to_string(),
        KeyAction::OpenCommandList => "app:OpenHelp".to_string(),
        KeyAction::Quit => "app:Quit".to_string(),
        KeyAction::None => "none".to_string(),
    }
}

fn expected_action_identity(descriptor: &str) -> String {
    match descriptor {
        "resolver:OpenActive" => "core:OpenActionableTarget".to_string(),
        "resolver:OpenInReferencePane" => "core:OpenActionableTargetInReferencePane".to_string(),
        "table_open:current_wrap_width_u16" => "core:OpenTableEditor:0".to_string(),
        other => other.to_string(),
    }
}

fn context<'a>(mode: &'a EditorMode, view: &'a ViewMode) -> KeymapContext<'a> {
    KeymapContext::ordinary(mode, view)
}

fn select_none() -> EditorMode {
    EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    }
}

fn select_multi() -> EditorMode {
    let first = BlockId::new();
    let second = BlockId::new();
    EditorMode::Select {
        selected_block: Some(second),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: first,
            selected_block_ids: vec![first, second],
        }),
        table_row_selection: None,
    }
}

fn edit_character() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 1),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    }
}

fn dispatch(sequence: &str, mode: EditorMode, view: &ViewMode) -> KeyAction {
    let mut keymap = Keymap::arrow_first();
    let context = context(&mode, view);
    independent_sequence(sequence)
        .iter()
        .fold(KeyAction::None, |_, key| {
            keymap.map_with_full_context(key, &context)
        })
}

#[test]
fn pck12_registry_materializes_exact_standard_binding_multiset() {
    let root = fixture();
    assert_eq!(root["expected_command_count"].as_integer(), Some(133));
    let mut expected = Vec::new();
    for (id, row) in root["commands"].as_table().unwrap() {
        for (ordinal, sequence) in row["standard_sequences"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let (keys, applicability) = sequence.as_str().unwrap().split_once('|').unwrap();
            expected.push((
                id.clone(),
                ordinal,
                independent_sequence(keys),
                expected_action_identity(row["descriptor"].as_str().unwrap()),
                expected_applicability(applicability),
            ));
        }
    }
    let actual = Keymap::arrow_first().consumer_visible_builtin_bindings();
    assert_eq!(actual.len(), 147);
    assert_eq!(actual.len(), expected.len());
    for expected_row in expected {
        assert!(
            actual.iter().any(|row| row.command_id == expected_row.0
                && row.sequence_ordinal == expected_row.1
                && row.sequence == expected_row.2
                && action_identity(&row.action) == expected_row.3
                && row.applicability == expected_row.4),
            "missing fixture row: {expected_row:?}"
        );
    }
}

#[test]
fn pck12_registry_unbound_commands_materialize_no_default() {
    let root = fixture();
    let actual = Keymap::arrow_first().consumer_visible_builtin_bindings();
    let expected = root["commands"]
        .as_table()
        .unwrap()
        .iter()
        .filter_map(|(id, row)| {
            row["intentionally_unbound"]
                .as_bool()
                .unwrap()
                .then_some(id.as_str())
        })
        .collect::<HashSet<_>>();
    assert_eq!(expected.len(), 10);
    assert!(actual.iter().all(|row| !expected.contains(row.command_id)));
}

#[test]
fn pck12_direct_standard_matrix_matches_canonical_grammar() {
    let view = single_page_view();
    for (keys, mode, expected) in [
        ("Ctrl+P", edit_mode(), KeyAction::OpenQuickOpen),
        ("Ctrl+Q", select_mode(), KeyAction::Quit),
        (
            "Ctrl+T",
            select_mode(),
            KeyAction::Command(Command::CycleTaskStatus),
        ),
        (
            "Ctrl+O",
            edit_mode(),
            KeyAction::Command(Command::OpenActionableTarget),
        ),
        ("F1", edit_mode(), KeyAction::OpenCommandList),
    ] {
        assert_eq!(dispatch(keys, mode, &view), expected, "{keys}");
    }
}

#[test]
fn pck12_ctrl_k_layer_matrix_matches_canonical_grammar() {
    let view = single_page_view();
    assert_eq!(
        dispatch("Ctrl+K i", edit_mode(), &view),
        KeyAction::OpenTemplatePicker
    );
    assert_eq!(
        dispatch("Ctrl+K i", select_mode(), &view),
        KeyAction::OpenTemplatePicker
    );
    for (keys, expected) in [
        ("Ctrl+K p", Command::GoToPageProperty),
        ("Ctrl+K t", Command::OpenTasksOverview),
        ("Ctrl+K z s", Command::StartTaskTracking),
        ("Ctrl+K z p", Command::PauseTaskTracking),
        ("Ctrl+K z e", Command::FinishTaskTracking),
        ("Ctrl+K e", Command::OpenBlockExcerpt),
        ("Ctrl+K a", Command::DismissAlerts),
        ("Ctrl+K g c", Command::GitCommit),
        ("Ctrl+K g p", Command::GitPullRebase),
        ("Ctrl+K g f", Command::GitFetch),
    ] {
        assert_eq!(
            dispatch(keys, select_mode(), &view),
            KeyAction::Command(expected),
            "{keys}"
        );
    }
    for index in 0..10 {
        let digit = if index == 9 {
            '0'
        } else {
            char::from(b'1' + index as u8)
        };
        assert_eq!(
            dispatch(&format!("Ctrl+K {digit}"), select_mode(), &view),
            KeyAction::Command(Command::OpenLinkAtIndex { index })
        );
    }
}

#[test]
fn pck12_permanent_alias_matrix_matches_canonical_grammar() {
    let view = single_page_view();
    for index in 0..10 {
        let digit = if index == 9 {
            '0'
        } else {
            char::from(b'1' + index as u8)
        };
        assert_eq!(
            dispatch(&format!("Alt+{digit}"), select_mode(), &view),
            KeyAction::Command(Command::OpenLinkAtIndex { index })
        );
    }
    assert_eq!(
        dispatch("Alt+Left", select_mode(), &view),
        KeyAction::Command(Command::NavigateBack)
    );
    assert_eq!(
        dispatch("Ctrl+Insert", edit_character(), &view),
        KeyAction::Command(Command::CopySelection)
    );
    for (keys, mode, expected) in [
        ("Alt+C", edit_character(), Command::CopySelection),
        ("Alt+X", edit_character(), Command::CutSelection),
        ("Alt+V", edit_mode(), Command::PasteFromClipboard),
        ("Alt+C", select_mode(), Command::CopyBlockSelection),
        ("Alt+X", select_multi(), Command::CutBlockSelection),
        ("Alt+V", select_mode(), Command::PasteBlocksFromClipboard),
    ] {
        assert_eq!(
            dispatch(keys, mode, &view),
            KeyAction::Command(expected),
            "{keys}"
        );
    }
}

#[test]
fn pck12_retired_binding_matrix_dispatches_nothing() {
    let view = single_page_view();
    for keys in [
        "Alt+J", "Alt+F", "Alt+T", "Alt+D", "Alt+.", "Alt+O", "Ctrl+1", "t",
    ] {
        assert_eq!(
            dispatch(keys, select_mode(), &view),
            KeyAction::None,
            "{keys}"
        );
    }
    assert_ne!(
        dispatch("Ctrl+Shift+Z", edit_mode(), &view),
        KeyAction::Command(Command::Redo)
    );
}

#[test]
fn pck12_selection_kinds_route_contextual_clipboard_commands() {
    let view = single_page_view();
    assert_eq!(
        dispatch("Ctrl+C", edit_character(), &view),
        KeyAction::Command(Command::CopySelection)
    );
    assert_eq!(
        dispatch("Ctrl+C", select_mode(), &view),
        KeyAction::Command(Command::CopyBlockSelection)
    );
    assert_eq!(
        dispatch("Ctrl+X", select_multi(), &view),
        KeyAction::Command(Command::CutBlockSelection)
    );
    for mode in [edit_mode(), select_mode()] {
        let mut fenced = context(&mode, &view);
        fenced.active_block_is_fenced = true;
        let mut keymap = Keymap::arrow_first();
        let code_copy = independent_sequence("Ctrl+K k")
            .iter()
            .fold(KeyAction::None, |_, key| {
                keymap.map_with_full_context(key, &fenced)
            });
        assert_eq!(
            code_copy,
            KeyAction::Command(Command::CopyCodeBlockToClipboard)
        );
        assert_ne!(
            dispatch("Ctrl+C", mode, &view),
            KeyAction::Command(Command::CopyCodeBlockToClipboard)
        );
    }
}

#[test]
fn pck12_select_delete_and_backspace_match_standard() {
    let view = single_page_view();
    assert_eq!(
        dispatch("Delete", select_mode(), &view),
        KeyAction::Command(Command::DeleteSelectionSubtree)
    );
    assert_eq!(
        dispatch("Delete", select_multi(), &view),
        KeyAction::Command(Command::DeleteMultiBlockSelection)
    );
    assert_eq!(dispatch("Backspace", select_mode(), &view), KeyAction::None);
}

#[test]
fn pck12_all_default_consumers_share_effective_registry_map() {
    let mode = select_mode();
    let view = single_page_view();
    let context = context(&mode, &view);
    let key = independent_key("Ctrl+P", false);
    let mut keymap = Keymap::arrow_first();
    assert_eq!(
        keymap.map_direct_with_full_context(&key, &context),
        KeyAction::OpenQuickOpen
    );
    assert_eq!(
        keymap.map_with_full_context(&key, &context),
        KeyAction::OpenQuickOpen
    );
    assert!(
        keymap
            .available_bindings_with_full_context(&context)
            .iter()
            .any(|binding| binding.action == KeyAction::OpenQuickOpen)
    );
}

#[test]
fn pck12_table_editor_local_bindings_remain_unchanged() {
    let mode = select_mode();
    let view = single_page_view();
    let mut context = context(&mode, &view);
    context.in_table_editor = true;
    assert_eq!(
        Keymap::arrow_first()
            .map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::Up), &context),
        KeyAction::Command(Command::TableMoveCursorUp)
    );
}

#[test]
fn pck12_focused_input_owners_never_enter_ctrl_k_layer() {
    let mode = edit_mode();
    let view = single_page_view();
    let mut context = context(&mode, &view);
    context.input_owner = KeymapInputOwner::ViewSearch;
    let mut keymap = Keymap::arrow_first();
    assert_eq!(
        keymap.map_with_full_context(&independent_key("Ctrl+K", false), &context),
        KeyAction::None
    );
    assert!(!keymap.has_pending());
}

#[test]
fn pck12_view_search_uses_effective_registry_match_bindings() {
    let mode = edit_mode();
    let view = single_page_view();
    let mut context = context(&mode, &view);
    context.input_owner = KeymapInputOwner::ViewSearch;
    assert_eq!(
        Keymap::arrow_first()
            .map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::F(3)), &context),
        KeyAction::Command(Command::FindNextMatch)
    );
}

#[test]
fn pck12_delete_confirmation_uses_effective_registry_binding() {
    let mode = edit_mode();
    let view = single_page_view();
    let mut context = context(&mode, &view);
    context.dialog = KeymapDialog::DeleteConfirmation;
    assert_eq!(
        Keymap::arrow_first()
            .map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::Enter), &context),
        KeyAction::Command(Command::ConfirmDeletePage)
    );
}

#[test]
fn pck12_owner_local_defaults_respect_replacement_and_disabling() {
    let config = keymap_from_toml(
        r#"
[commands.find_next_match]
keys = ["F4"]

[commands.confirm_delete_page]
disabled = true
"#,
    );
    let mode = edit_mode();
    let view = single_page_view();
    let mut search = context(&mode, &view);
    search.input_owner = KeymapInputOwner::ViewSearch;
    assert_eq!(
        config.map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::F(3)), &search),
        KeyAction::None
    );
    assert_eq!(
        config.map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::F(4)), &search),
        KeyAction::Command(Command::FindNextMatch)
    );
    let mut dialog = context(&mode, &view);
    dialog.dialog = KeymapDialog::DeleteConfirmation;
    assert_eq!(
        config
            .map_direct_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::Enter), &dialog),
        KeyAction::None
    );
}

#[test]
fn pck12_custom_override_replaces_registry_defaults_by_context() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.open_quick_open]
keys = ["F12"]
when = { mode = ["select"] }
"#,
    );
    let view = single_page_view();
    assert_eq!(
        keymap.map(
            &independent_key("Ctrl+P", false),
            select_mode(),
            true,
            &view
        ),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&independent_key("F12", false), select_mode(), true, &view),
        KeyAction::OpenQuickOpen
    );
    assert_eq!(
        keymap.map(&independent_key("Ctrl+P", false), edit_mode(), false, &view),
        KeyAction::OpenQuickOpen
    );
}

#[test]
fn tracking_command_custom_binding_replaces_default_sequence() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.start_task_tracking]
keys = ["F12"]
"#,
    );
    let view = single_page_view();
    assert_eq!(
        independent_sequence("Ctrl+K z s")
            .iter()
            .fold(KeyAction::None, |_, key| {
                keymap.map(key, edit_mode(), false, &view)
            }),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&independent_key("F12", false), edit_mode(), false, &view),
        KeyAction::Command(Command::StartTaskTracking)
    );
}

#[test]
fn tracking_command_conflict_keeps_builtin_pause_binding() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.start_task_tracking]
keys = ["Ctrl+K z p"]
"#,
    );
    assert_eq!(keymap.startup_warnings().len(), 1);
    let view = single_page_view();
    let mode = edit_mode();
    let key_context = context(&mode, &view);
    let action = independent_sequence("Ctrl+K z p")
        .iter()
        .fold(KeyAction::None, |_, key| {
            keymap.map_with_full_context(key, &key_context)
        });
    assert_eq!(action, KeyAction::Command(Command::PauseTaskTracking));
}

#[test]
fn pck12_disable_defaults_removes_registry_defaults() {
    let mut keymap = keymap_from_toml("[keymap]\ndisable_defaults = true\n");
    assert_eq!(
        keymap.map(
            &independent_key("Ctrl+P", false),
            edit_mode(),
            false,
            &single_page_view()
        ),
        KeyAction::None
    );
    assert!(keymap.consumer_visible_builtin_bindings().is_empty());
}

#[test]
fn pck12_conflict_rejection_and_default_restoration_survive_cutover() {
    let view = single_page_view();
    for (keys, custom_condition, warning_count) in [
        ("r", "inactive", 0),
        ("r", "active", 1),
        ("r x", "inactive", 0),
        ("r x", "active", 1),
    ] {
        let mut keymap = keymap_from_toml(&format!(
            r#"
[commands.move_down]
keys = ["{keys}"]
when = {{ mode = ["edit"], table_editor = "{custom_condition}" }}
"#
        ));
        assert_eq!(
            keymap.startup_warnings().len(),
            warning_count,
            "{keys} {custom_condition}"
        );
        if custom_condition == "inactive" {
            let mode = edit_mode();
            let context = context(&mode, &view);
            let actual = independent_sequence(keys)
                .iter()
                .fold(KeyAction::None, |_, key| {
                    keymap.map_with_full_context(key, &context)
                });
            assert_eq!(actual, KeyAction::Command(Command::MoveDown), "{keys}");
        } else {
            let mode = edit_mode();
            let mut table = context(&mode, &view);
            table.in_table_editor = true;
            assert_eq!(
                keymap.map_direct_with_full_context(&independent_key("r", false), &table),
                KeyAction::Command(Command::TableInsertRowBelow),
                "{keys}"
            );
        }
    }
}

#[test]
fn pck12_pending_candidates_retain_registry_binding_identity() {
    let mode = select_mode();
    let view = single_page_view();
    let context = context(&mode, &view);
    let mut keymap = Keymap::arrow_first();
    assert_eq!(
        keymap.map_with_full_context(&independent_key("Ctrl+K", false), &context),
        KeyAction::None
    );
    let snapshot = keymap.effective_pending_snapshot(&|_| true).unwrap();
    let ids = snapshot
        .candidates()
        .iter()
        .map(|candidate| candidate.command_id())
        .collect::<BTreeSet<_>>();
    assert!(ids.contains("open_tasks_overview"));
    assert!(ids.contains("git_commit"));
    assert!(ids.contains("open_link_1"));
}
