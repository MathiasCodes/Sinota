use super::*;
use crate::ui::keymap_config::{
    KeymapConflictReason, KeymapConflictRelationship, KeymapStartupWarning,
};

#[test]
fn test_navigation_history_bindings() {
    let mut keymap = Keymap::arrow_first();
    let view = single_page_view();

    // History aliases apply in both modes; word movement remains Ctrl+Left/Right.
    let edit = edit_mode();
    let alt_left = NormalizedKey::new(NormalizedKeyCode::Left, NormalizedModifiers::alt());
    let alt_right = NormalizedKey::new(NormalizedKeyCode::Right, NormalizedModifiers::alt());

    assert_eq!(
        keymap.map(&alt_left, edit.clone(), false, &view),
        KeyAction::Command(Command::NavigateBack)
    );
    assert_eq!(
        keymap.map(&alt_right, edit.clone(), false, &view),
        KeyAction::Command(Command::NavigateForward)
    );

    // Test in Select mode
    let select = select_mode();
    assert_eq!(
        keymap.map(&alt_left, select.clone(), false, &view),
        KeyAction::Command(Command::NavigateBack)
    );
    assert_eq!(
        keymap.map(&alt_right, select.clone(), false, &view),
        KeyAction::Command(Command::NavigateForward)
    );
}

#[test]
fn split_view_lifecycle_commands_use_ctrl_k_bindings() {
    let mut keymap = Keymap::arrow_first();
    let view = single_page_view();
    let mode = select_mode();

    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());
    for (continuation, expected) in [
        (
            NormalizedKey::char('o'),
            Command::OpenCurrentTargetInReferencePane,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Tab),
            Command::FocusOtherPane,
        ),
        (NormalizedKey::char('c'), Command::CloseReferencePane),
        (
            NormalizedKey::bare(NormalizedKeyCode::Up),
            Command::ScrollReferencePaneUp,
        ),
        (
            NormalizedKey::bare(NormalizedKeyCode::Down),
            Command::ScrollReferencePaneDown,
        ),
    ] {
        assert_eq!(
            keymap.map(&ctrl_k, mode.clone(), false, &view),
            KeyAction::None
        );
        assert_eq!(
            keymap.map(&continuation, mode.clone(), false, &view),
            KeyAction::Command(expected)
        );
    }
    for digit in ['0', '1', '2', '3', '4', '5', '6'] {
        assert_eq!(
            keymap.map(
                &NormalizedKey::new(NormalizedKeyCode::Char(digit), NormalizedModifiers::ctrl()),
                mode.clone(),
                false,
                &view,
            ),
            KeyAction::None
        );
    }
}

#[test]
fn split_view_default_bindings_remain_overridable_and_disableable() {
    let mut overridden = keymap_from_toml(
        r#"
[commands.open_current_target_in_reference_pane]
keys = ["Ctrl+7"]

[commands.focus_other_pane]
disabled = true
"#,
    );
    let view = single_page_view();
    let ctrl_1 = NormalizedKey::new(NormalizedKeyCode::Char('1'), NormalizedModifiers::ctrl());
    let ctrl_2 = NormalizedKey::new(NormalizedKeyCode::Char('2'), NormalizedModifiers::ctrl());
    let ctrl_7 = NormalizedKey::new(NormalizedKeyCode::Char('7'), NormalizedModifiers::ctrl());

    assert_eq!(
        overridden.map(&ctrl_1, select_mode(), false, &view),
        KeyAction::None
    );
    assert_eq!(
        overridden.map(&ctrl_7, select_mode(), false, &view),
        KeyAction::Command(Command::OpenCurrentTargetInReferencePane)
    );
    assert_eq!(
        overridden.map(&ctrl_2, select_mode(), false, &view),
        KeyAction::None
    );
}

#[test]
fn split_view_default_bindings_reject_conflicting_custom_commands() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.move_down]
keys = ["Ctrl+K o"]
"#,
    );
    let view = single_page_view();
    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());

    assert_eq!(keymap.startup_warnings().len(), 1);
    assert_eq!(
        keymap.map(&ctrl_k, select_mode(), false, &view),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&NormalizedKey::char('o'), select_mode(), false, &view),
        KeyAction::Command(Command::OpenCurrentTargetInReferencePane)
    );
}

// ============================================================================
// Keymap Configuration Tests (Initiative 46)
// ============================================================================

#[test]
fn test_keymap_config_override_single_key() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.move_down]
keys = ["F12"]
"#,
    );

    let view = single_page_view();
    let mode = edit_mode();
    let f12 = NormalizedKey::bare(NormalizedKeyCode::F(12));

    assert_eq!(
        keymap.map(&f12, mode, false, &view),
        KeyAction::Command(Command::MoveDown)
    );
}

#[test]
fn test_keymap_config_sequence_pending_and_action() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g j"]
when = { mode = ["select"], view = ["single"] }
"#,
    );

    let view = single_page_view();
    let mode = select_mode();

    assert_eq!(
        keymap.map(&NormalizedKey::char('g'), mode.clone(), false, &view),
        KeyAction::None
    );
    assert!(keymap.has_pending());

    let pending = keymap
        .get_pending_info(&view)
        .expect("Expected pending info");
    assert_eq!(pending.key, "g");
    assert_eq!(
        pending.available_keys,
        vec![("j".to_string(), pending.available_keys[0].1.clone())]
    );

    assert_eq!(
        keymap.map(&NormalizedKey::char('j'), mode, false, &view),
        KeyAction::Command(Command::ToggleJournalStream)
    );
    assert!(!keymap.has_pending());
}

#[test]
fn test_keymap_config_base_none_disables_defaults() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["F12"]
"#,
    );

    let view = single_page_view();
    let mode = edit_mode();

    // Default arrow bindings should be disabled.
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::None
    );

    let f12 = NormalizedKey::bare(NormalizedKeyCode::F(12));
    assert_eq!(
        keymap.map(&f12, mode, false, &view),
        KeyAction::OpenQuickOpen
    );
}

#[test]
fn test_keymap_config_replaces_default_keys_for_command() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.open_quick_open]
keys = ["F12"]
"#,
    );

    let view = single_page_view();
    let mode = edit_mode();
    let ctrl_p = NormalizedKey::new(NormalizedKeyCode::Char('p'), NormalizedModifiers::ctrl());
    let f12 = NormalizedKey::bare(NormalizedKeyCode::F(12));

    assert_eq!(
        keymap.map(&ctrl_p, mode.clone(), false, &view),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&f12, mode, false, &view),
        KeyAction::OpenQuickOpen
    );
}

#[test]
fn test_keymap_config_rejects_conflict_with_default_binding() {
    let mut keymap = keymap_from_toml(
        r#"
[commands.move_down]
keys = ["Ctrl+p"]
"#,
    );

    let view = single_page_view();
    let mode = edit_mode();
    let ctrl_p = NormalizedKey::new(NormalizedKeyCode::Char('p'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_p, mode, false, &view),
        KeyAction::OpenQuickOpen
    );
}

#[test]
fn test_keymap_config_allows_same_key_in_disjoint_contexts() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["Ctrl+k"]
when = { mode = ["edit"] }

[commands.open_journal_stream]
keys = ["Ctrl+k"]
when = { mode = ["select"] }
"#,
    );

    let view = single_page_view();
    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_k, edit_mode(), false, &view),
        KeyAction::OpenQuickOpen
    );
    assert_eq!(
        keymap.map(&ctrl_k, select_mode(), false, &view),
        KeyAction::Command(Command::ToggleJournalStream)
    );
}

#[test]
fn test_keymap_config_has_link_context_controls_matching() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.follow_link]
keys = ["f"]
when = { mode = ["edit"], has_link = true }
"#,
    );

    let view = single_page_view();
    let key_f = NormalizedKey::char('f');

    assert_eq!(
        keymap.map_with_link_context(&key_f, edit_mode(), false, &view, false),
        KeyAction::Command(Command::InsertText {
            text: "f".to_string()
        })
    );
    assert_eq!(
        keymap.map_with_link_context(&key_f, edit_mode(), false, &view, true),
        KeyAction::Command(Command::FollowLink)
    );
}

#[test]
fn test_keymap_config_table_editor_context_controls_matching() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.table_move_cursor_up]
keys = ["Up"]
when = { table_editor = "active" }
"#,
    );

    let view = single_page_view();
    let up = NormalizedKey::new(NormalizedKeyCode::Up, NormalizedModifiers::none());
    let mode = select_mode();
    let ordinary = crate::ui::tui::KeymapContext::ordinary(&mode, &view);
    let mut table = ordinary.clone();
    table.in_table_editor = true;

    assert_eq!(
        keymap.map_with_full_context(&up, &ordinary),
        KeyAction::None
    );
    assert_eq!(
        keymap.map_with_full_context(&up, &table),
        KeyAction::Command(Command::TableMoveCursorUp)
    );
}

#[test]
fn test_default_table_editor_bindings_only_apply_while_dialog_is_active() {
    let mut keymap = Keymap::arrow_first();
    let view = single_page_view();
    let up = NormalizedKey::new(NormalizedKeyCode::Up, NormalizedModifiers::none());
    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());
    let s = NormalizedKey::char('s');
    let mode = select_mode();
    let ordinary = crate::ui::tui::KeymapContext::ordinary(&mode, &view);
    let mut table = ordinary.clone();
    table.in_table_editor = true;

    assert_eq!(
        keymap.map_with_full_context(&up, &ordinary),
        KeyAction::Command(Command::SelectPrevBlock)
    );
    assert_eq!(
        keymap.map_with_full_context(&up, &table),
        KeyAction::Command(Command::TableMoveCursorUp)
    );
    assert_eq!(
        keymap.map_with_full_context(&ctrl_k, &ordinary),
        KeyAction::None
    );
    assert_eq!(
        keymap.map_with_full_context(&s, &ordinary),
        KeyAction::Command(Command::OpenTableEditor { available_width: 0 })
    );
    assert_eq!(
        keymap.map_with_full_context(&ctrl_k, &table),
        KeyAction::None
    );
    assert!(!keymap.has_pending());
}

#[test]
fn test_keymap_config_matches_uppercase_character_without_explicit_shift_modifier() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.redo]
keys = ["Ctrl+Z"]
"#,
    );

    let view = single_page_view();
    let ctrl_shift_z = NormalizedKey::new(
        NormalizedKeyCode::Char('Z'),
        NormalizedModifiers::ctrl_shift(),
    );

    assert_eq!(
        keymap.map(&ctrl_shift_z, edit_mode(), false, &view),
        KeyAction::Command(Command::Redo)
    );
}

#[test]
fn test_keymap_config_matches_altgr_style_printable_character_literal() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["€"]
when = { mode = ["select"] }
"#,
    );

    let view = single_page_view();
    let euro = NormalizedKey::new(
        NormalizedKeyCode::Char('€'),
        NormalizedModifiers {
            ctrl: true,
            alt: true,
            shift: false,
        },
    );

    assert_eq!(
        keymap.map(&euro, select_mode(), false, &view),
        KeyAction::OpenCommandList
    );
}

#[test]
fn test_keymap_config_rejects_overlapping_strict_prefix_entries() {
    let mut keymap = keymap_from_toml(
        r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["g"]
when = { mode = ["select"] }

[commands.open_journal_stream]
keys = ["g j"]
when = { mode = ["select"], view = ["single"] }
"#,
    );

    let view = single_page_view();
    let mode = select_mode();

    let warnings = keymap.startup_warnings();
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().all(|warning| matches!(
        warning,
        KeymapStartupWarning::ConflictingCommandEntry {
            command_ids,
            normalized_sequence,
            relationship: KeymapConflictRelationship::StrictPrefix,
            overlapping_context,
            reason: KeymapConflictReason::UserConflictSet,
        } if command_ids.iter().any(|id| id == "open_help")
            && command_ids.iter().any(|id| id == "open_journal_stream")
            && normalized_sequence == "g"
            && overlapping_context.contains("mode=select")
    )));
    assert_eq!(
        keymap.map(&NormalizedKey::char('g'), mode.clone(), false, &view),
        KeyAction::None
    );
    assert!(!keymap.has_pending());
    assert_eq!(
        keymap.map(&NormalizedKey::char('j'), mode, false, &view),
        KeyAction::None
    );
    assert!(!keymap.has_pending());
}
