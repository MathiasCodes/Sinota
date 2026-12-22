//! Tests for TUI keymap module.

use super::*;
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::ui::input::{NormalizedKeyCode, NormalizedModifiers};
use crate::ui::keymap_config::{KeymapConfig, KeymapStartupWarning};
use crate::ui::which_key::WhichKeyModel;
use crossterm::event::{KeyCode, KeyModifiers};

const HAS_SEL: bool = true;
const NO_SEL: bool = false;

// Helper to create Edit mode for tests
fn edit_mode() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),

        char_selection: None,
    }
}

fn edit_mode_with_selection() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 1),
        char_selection: Some(crate::core::commands::types::CharSelection { anchor_offset: 0 }),
    }
}

// Helper to create Select mode for tests
fn select_mode() -> EditorMode {
    EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    }
}

fn select_mode_with_selection() -> EditorMode {
    EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    }
}

// Helper to create SinglePage view mode for tests
fn single_page_view() -> ViewMode {
    use crate::core::document::PageKey;
    ViewMode::SinglePage(PageKey::from_name("test-page"))
}

// Helper to create JournalStream view mode for tests
fn journal_stream_view() -> ViewMode {
    use chrono::NaiveDate;
    ViewMode::journal_stream(NaiveDate::from_ymd_opt(2025, 12, 21).unwrap())
}

fn tasks_overview_view() -> ViewMode {
    ViewMode::tasks_overview("Tasks".to_string())
}

fn key(character: char) -> crossterm::event::KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE)
}

fn ctrl_key(character: char) -> crossterm::event::KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL)
}

#[test]
fn pck6_effective_matcher_dispatches_default_direct_and_custom_variable_sequences() {
    let mut default_keymap = Keymap::from_config(&KeymapConfig::default());
    let mode = select_mode();
    let view = single_page_view();
    let context = KeymapContext::ordinary(&mode, &view);
    assert_eq!(
        default_keymap
            .map_with_full_context(&NormalizedKey::from_crossterm(ctrl_key('p')), &context,),
        KeyAction::OpenQuickOpen
    );

    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["x"]
when = { mode = ["select"] }

[commands.open_tasks_overview]
keys = ["g a b c"]
when = { mode = ["select"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(key('x'), select_mode(), NO_SEL, &single_page_view()),
        Some(Command::ToggleJournalStream)
    );
    for continuation in ['g', 'a', 'b'] {
        assert_eq!(
            keymap.map_key(
                key(continuation),
                select_mode(),
                NO_SEL,
                &single_page_view()
            ),
            None
        );
        assert!(keymap.has_pending());
    }
    assert_eq!(
        keymap.map_key(key('c'), select_mode(), NO_SEL, &single_page_view()),
        Some(Command::OpenTasksOverview)
    );
}

#[test]
fn pck6_invalid_continuation_and_first_escape_consume_pending_input() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g a", "x"]
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(key('x'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert!(
        !keymap.has_pending(),
        "invalid input consumes the whole sequence"
    );
    assert_eq!(
        keymap.map_key(key('x'), select_mode(), NO_SEL, &single_page_view()),
        Some(Command::ToggleJournalStream),
        "the invalid continuation was not replayed as a direct binding"
    );

    assert_eq!(
        keymap.map_key(key('g'), edit_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            edit_mode(),
            NO_SEL,
            &single_page_view(),
        ),
        None,
        "Esc cancels pending input before ordinary Edit-mode Esc behavior"
    );
    assert!(!keymap.has_pending());
}

#[test]
fn pck6_context_reevaluation_retains_valid_candidates_and_never_completes_new_ones() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g a b"]
when = { mode = ["select"], view = ["single", "journal"] }

[commands.open_help]
keys = ["g a"]
when = { mode = ["edit"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(key('a'), select_mode(), NO_SEL, &journal_stream_view()),
        None,
        "a valid candidate survives a view-context change"
    );
    assert!(keymap.has_pending());
    assert_eq!(
        keymap.map_key(key('b'), select_mode(), NO_SEL, &journal_stream_view()),
        Some(Command::ToggleJournalStream)
    );

    assert_eq!(
        keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(key('a'), edit_mode(), NO_SEL, &single_page_view()),
        None,
        "a context change cannot execute a newly complete prefix"
    );
    assert!(
        !keymap.has_pending(),
        "zero remaining candidates cancels pending input"
    );
}

#[test]
fn pck6_context_reevaluation_never_substitutes_a_disjoint_same_sequence_command() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g a"]
when = { mode = ["select"] }

[commands.open_tasks_overview]
keys = ["g a"]
when = { mode = ["edit"] }
"#,
    )
    .expect("valid disjoint keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert!(keymap.has_pending());
    assert_eq!(
        keymap.map_key(key('a'), edit_mode(), NO_SEL, &single_page_view()),
        None,
        "the Edit-only command was not a candidate when the sequence started"
    );
    assert!(
        !keymap.has_pending(),
        "no original candidate remains after the mode transition"
    );
}

#[test]
fn pck6_focused_input_owner_cancellation_does_not_restore_pending_state() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g a"]
when = { mode = ["select"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    for owner in ["dialog", "palette", "table editor", "view search"] {
        assert_eq!(
            keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
            None
        );
        assert!(keymap.has_pending(), "{owner} setup has pending input");
        keymap.clear_pending();
        assert!(!keymap.has_pending(), "{owner} cancels pending input");
        assert_eq!(
            keymap.map_key(key('a'), select_mode(), NO_SEL, &single_page_view()),
            None,
            "{owner} does not restore pending input after it closes"
        );
    }
}

#[test]
fn pck7_which_key_real_matcher_snapshot_preserves_effective_bindings_and_registry_ids() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.git_commit]
keys = ["g x a"]

[commands.git_pull_rebase]
keys = ["g x b"]

[commands.quit]
keys = ["g m a"]

[commands.open_quick_open]
keys = ["g m b"]

[commands.open_journal_stream]
keys = ["g d e f"]
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(key('g'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    let snapshot = keymap
        .effective_pending_snapshot(&|_| true)
        .expect("real matcher produces a pending snapshot");
    assert_eq!(snapshot.prefix().len(), 1);
    assert_eq!(
        snapshot
            .candidates()
            .iter()
            .filter(|candidate| candidate.next_key() == &NormalizedKey::char('x'))
            .map(|candidate| candidate.command_id())
            .collect::<Vec<_>>(),
        vec!["git_commit", "git_pull_rebase"],
        "duplicate next keys retain each effective original binding's registry ID"
    );

    let model = WhichKeyModel::from_snapshot(&snapshot, "en");
    assert_eq!(
        model
            .candidates()
            .iter()
            .find(|candidate| candidate.key == "x")
            .expect("shared Git descendant")
            .label,
        "Git"
    );
    assert_eq!(
        model
            .candidates()
            .iter()
            .find(|candidate| candidate.key == "m")
            .expect("mixed namespace descendant")
            .label,
        "Commands …"
    );

    assert_eq!(
        keymap.map_key(key('d'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(key('e'), select_mode(), NO_SEL, &single_page_view()),
        None
    );
    let deeper_snapshot = keymap
        .effective_pending_snapshot(&|_| true)
        .expect("deeper user-defined prefix remains matcher-owned");
    assert_eq!(deeper_snapshot.prefix().len(), 3);
    assert_eq!(
        deeper_snapshot.candidates()[0].command_id(),
        "open_journal_stream"
    );
    assert_eq!(
        WhichKeyModel::from_snapshot(&deeper_snapshot, "en").candidates()[0].key,
        "f"
    );
}

#[test]
fn test_available_bindings_respects_custom_none_override() {
    let config: KeymapConfig = toml::from_str(
        r#"
[commands.move_up]
disabled = true
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);

    let bindings = keymap.available_bindings(edit_mode(), NO_SEL, &single_page_view());

    assert!(
        !bindings
            .iter()
            .any(|b| b.action == KeyAction::Command(Command::MoveUp))
    );
}

#[test]
fn test_keymap_collects_startup_warning_for_conflicting_default_binding() {
    let config: KeymapConfig = toml::from_str(
        r#"
[commands.copy_code_block_to_clipboard]
keys = ["Ctrl+P"]
when = { mode = ["edit"] }
"#,
    )
    .expect("valid keymap config");
    let keymap = Keymap::from_config(&config);

    assert_eq!(keymap.startup_warnings().len(), 1);
    assert!(matches!(
        &keymap.startup_warnings()[0],
        KeymapStartupWarning::ConflictingCommandEntry { command_ids, .. }
        if command_ids.contains(&"copy_code_block_to_clipboard".to_string())
    ));
}

#[test]
fn test_custom_pending_info_reports_sequence_options() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g x"]
when = { mode = ["select"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
            select_mode(),
            NO_SEL,
            &single_page_view()
        ),
        None
    );

    let pending = keymap
        .get_pending_info(&single_page_view())
        .expect("pending info");
    assert_eq!(pending.key, "g");
    assert!(
        pending
            .available_keys
            .iter()
            .any(|(key, label)| key == "x" && !label.is_empty())
    );
}

#[test]
fn test_custom_pending_sequences_share_prefix() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["g x"]
when = { mode = ["select"] }

[commands.open_journal_stream]
keys = ["g j"]
when = { mode = ["select"], view = ["single"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
            select_mode(),
            NO_SEL,
            &single_page_view()
        ),
        None
    );

    let pending = keymap
        .get_pending_info(&single_page_view())
        .expect("pending info");
    assert_eq!(pending.key, "g");
    assert!(pending.available_keys.iter().any(|(key, _)| key == "x"));
    assert!(pending.available_keys.iter().any(|(key, _)| key == "j"));

    assert_eq!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE),
            select_mode(),
            NO_SEL,
            &single_page_view()
        ),
        Some(Command::ToggleJournalStream)
    );
}

#[test]
fn test_pending_info_deduplicates_same_command_with_multiple_follow_keys() {
    let config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_help]
keys = ["g x", "g y"]
when = { mode = ["select"] }
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&config);

    assert_eq!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
            select_mode(),
            NO_SEL,
            &single_page_view()
        ),
        None
    );

    let pending = keymap
        .get_pending_info(&single_page_view())
        .expect("pending info");
    assert_eq!(pending.available_keys.len(), 1);
    assert_eq!(pending.available_keys[0].0, "x / y");
}

#[test]
fn test_keymap_arrow_keys() {
    let mut keymap = Keymap::arrow_first();

    let up = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(up, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveUp)
    );
    assert_eq!(
        keymap.map_key(up, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::SelectPrevBlock)
    );

    let down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(down, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveDown)
    );
    assert_eq!(
        keymap.map_key(down, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::SelectNextBlock)
    );

    let left = KeyEvent::new(KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(left, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveLeft)
    );
    assert_eq!(
        keymap.map_key(left, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CollapseBlock)
    );
    assert_eq!(
        keymap.map_key(left, select_mode(), HAS_SEL, &tasks_overview_view()),
        Some(Command::CollapseBlock)
    );

    let right = KeyEvent::new(KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(right, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveRight)
    );
    assert_eq!(
        keymap.map_key(right, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::ExpandBlock)
    );
    assert_eq!(
        keymap.map_key(right, select_mode(), HAS_SEL, &tasks_overview_view()),
        Some(Command::ExpandBlock)
    );
}

#[test]
fn test_keymap_text_insertion() {
    let mut keymap = Keymap::arrow_first();

    let char_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(char_a, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "a".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(char_a, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Space should insert text
    let space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(space, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: " ".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(space, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Unicode characters
    let unicode = KeyEvent::new(KeyCode::Char('ü'), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(unicode, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "ü".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(unicode, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // AltGr characters (Ctrl+Alt on German keyboards)
    // Square brackets [ ] require AltGr on German keyboards
    let bracket_open = KeyEvent::new(
        KeyCode::Char('['),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(
        keymap.map_key(bracket_open, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "[".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(bracket_open, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    let bracket_close = KeyEvent::new(
        KeyCode::Char(']'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(
        keymap.map_key(bracket_close, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "]".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(bracket_close, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Other AltGr characters: @ { } ~ etc.
    let at_sign = KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(
        keymap.map_key(at_sign, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "@".to_string()
        })
    );
}

#[test]
fn test_keymap_ctrl_combinations_not_inserted() {
    let mut keymap = Keymap::arrow_first();

    // Ctrl+A should NOT insert text (reserved for commands)
    let ctrl_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_a, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Alt+A should NOT insert text (reserved for commands)
    let alt_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT);
    assert_eq!(
        keymap.map_key(alt_a, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Ctrl+Shift+A produces the printable character 'A' and should still not insert text.
    let ctrl_shift_a = KeyEvent::new(
        KeyCode::Char('A'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    );
    assert_eq!(
        keymap.map_key(ctrl_shift_a, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Ctrl+Alt+Enter must not be interpreted as text input.
    let ctrl_alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL | KeyModifiers::ALT);
    assert_eq!(
        keymap.map_key(ctrl_alt_enter, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_keymap_enter_split() {
    let mut keymap = Keymap::arrow_first();

    // Plain Enter -> SplitBlock
    let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(enter, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::SplitBlock)
    );
    assert_eq!(
        keymap.map_key(enter, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::EnterEditFromSelection)
    );
}

#[test]
fn test_keymap_hard_line_break() {
    let mut keymap = Keymap::arrow_first();

    // Shift+Enter -> InsertText("\n") (hard line break)
    // Note: May not work on Windows Terminal (drops Shift modifier)
    let shift_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_enter, edit_mode(), true, &single_page_view()),
        Some(Command::InsertText {
            text: "\n".to_string()
        })
    );

    // Ctrl+J -> InsertText("\n") (Windows: Ctrl+Enter sends as Ctrl+J)
    let ctrl_j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_j, edit_mode(), true, &single_page_view()),
        Some(Command::InsertText {
            text: "\n".to_string()
        })
    );

    // Note: Alt+Enter is intercepted by Windows for fullscreen, so removed
}

#[test]
fn test_keymap_backspace() {
    let mut keymap = Keymap::arrow_first();

    let backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(backspace, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteBackward)
    );
    assert_eq!(
        keymap.map_key(
            backspace,
            select_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        None
    );
    assert_eq!(
        keymap.map_key(backspace, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    let delete = KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(delete, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteForward)
    );
    assert_eq!(
        keymap.map_key(
            delete,
            select_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::DeleteSelectionSubtree)
    );
    assert_eq!(
        keymap.map_key(delete, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    let ctrl_delete = KeyEvent::new(KeyCode::Delete, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_delete, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteWordForward)
    );

    let ctrl_backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_backspace, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteWordBackward)
    );

    let alt_backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::ALT);
    assert_eq!(
        keymap.map_key(alt_backspace, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteWordBackward)
    );

    // Some terminals send Ctrl+Backspace as char 0x08
    let ctrl_char_bs = KeyEvent::new(KeyCode::Char('\u{8}'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_char_bs, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteWordBackward)
    );

    // Some terminals send DEL (0x7f) for backspace
    let ctrl_del_char = KeyEvent::new(KeyCode::Char('\u{7f}'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_del_char, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteWordBackward)
    );

    let del_char = KeyEvent::new(KeyCode::Char('\u{7f}'), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(del_char, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DeleteBackward)
    );

    // Note: Ctrl+H workaround removed - it conflicts with historical Backspace
    // Users can configure it in keymap.toml if needed for Kitty compatibility
}

#[test]
fn test_keymap_indent_outdent() {
    let mut keymap = Keymap::arrow_first();

    // Tab -> Indent
    let tab = KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(tab, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Indent)
    );

    // Shift+Tab -> Outdent
    let shift_tab = KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_tab, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Outdent)
    );
}

#[test]
fn test_keymap_undo_redo() {
    let mut keymap = Keymap::arrow_first();

    // Ctrl+Z -> Undo
    let ctrl_z = KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_z, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Undo)
    );

    // Ctrl+Y -> Redo
    let ctrl_y = KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_y, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Redo)
    );

    // Ctrl+Shift+Z normalizes to Ctrl+Z and therefore remains Undo.
    let ctrl_shift_z = KeyEvent::new(
        KeyCode::Char('Z'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    );
    assert_eq!(
        keymap.map_key(ctrl_shift_z, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Undo)
    );
}

#[test]
fn test_keymap_clipboard_shortcuts() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    let ctrl_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL);
    let ctrl_v = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL);
    let ctrl_insert = KeyEvent::new(KeyCode::Insert, KeyModifiers::CONTROL);
    let alt_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::ALT);
    let alt_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT);
    let alt_v = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::ALT);

    assert_eq!(
        keymap.map_key(
            ctrl_c,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::CopySelection)
    );
    assert_eq!(
        keymap.map_key(
            ctrl_x,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::CutSelection)
    );
    assert_eq!(
        keymap.map_key(
            ctrl_v,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::PasteFromClipboard)
    );
    assert_eq!(
        keymap.map_key(
            ctrl_insert,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::CopySelection)
    );
    assert_eq!(
        keymap.map_key(
            alt_c,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::CopySelection)
    );
    assert_eq!(
        keymap.map_key(
            alt_x,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::CutSelection)
    );
    assert_eq!(
        keymap.map_key(
            alt_v,
            edit_mode_with_selection(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::PasteFromClipboard)
    );

    assert_eq!(
        keymap.map_key(ctrl_c, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CopyBlockSelection)
    );
    assert_eq!(
        keymap.map_key(ctrl_x, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CutBlockSelection)
    );
    assert_eq!(
        keymap.map_key(ctrl_v, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::PasteBlocksFromClipboard)
    );
    assert_eq!(
        keymap.map_key(ctrl_insert, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CopyBlockSelection)
    );
    assert_eq!(
        keymap.map_key(alt_c, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CopyBlockSelection)
    );
    assert_eq!(
        keymap.map_key(alt_x, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CutBlockSelection)
    );
    assert_eq!(
        keymap.map_key(alt_v, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::PasteBlocksFromClipboard)
    );
}

#[test]
fn test_keymap_quit() {
    let mut keymap = Keymap::arrow_first();

    // Ctrl+Q -> Quit (via KeyAction)
    let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key_action(ctrl_q, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::Quit
    );

    // map_key should return None for Quit
    assert_eq!(
        keymap.map_key(ctrl_q, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_keymap_quick_open() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_p = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert_eq!(
        keymap.map_key_action(ctrl_p, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::OpenQuickOpen
    );
    assert_eq!(
        keymap.map_key(ctrl_p, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_keymap_command_list() {
    let mut keymap = Keymap::arrow_first();
    let question = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::SHIFT);

    // ? opens command list in Select mode
    assert_eq!(
        keymap.map_key_action(question, select_mode(), NO_SEL, &single_page_view()),
        KeyAction::OpenCommandList
    );
    assert_eq!(
        keymap.map_key(question, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    // ? in Edit mode -> InsertText (allows typing ?)
    assert_eq!(
        keymap.map_key_action(question, edit_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::InsertText {
            text: "?".to_string()
        })
    );
    assert_eq!(
        keymap.map_key(question, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "?".to_string()
        })
    );
}

#[test]
fn test_keymap_toggle_block_collapse() {
    let mut keymap = Keymap::arrow_first();
    let alt_dot = KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT);

    assert_eq!(
        keymap.map_key(alt_dot, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(alt_dot, select_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_keymap_cycle_task_status() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_t = KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL);

    assert_eq!(
        keymap.map_key(ctrl_t, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CycleTaskStatus)
    );
    assert_eq!(
        keymap.map_key(ctrl_t, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CycleTaskStatus)
    );
}

#[test]
fn test_keymap_workspace_switcher() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
    let w = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE);

    assert_eq!(
        keymap.map_key_action(ctrl_k, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::None
    );
    assert_eq!(
        keymap.map_key_action(w, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::OpenWorkspaceSwitcher
    );
}

#[test]
fn test_keymap_c1_arrows_always_work() {
    // Acceptance test C1: Arrow keys work always
    let mut keymap = Keymap::arrow_first();

    // Arrow keys should map to movement commands regardless of context
    assert!(matches!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
            edit_mode(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::MoveUp)
    ));
    assert!(matches!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
            edit_mode(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::MoveDown)
    ));
    assert!(matches!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Left, KeyModifiers::NONE),
            edit_mode(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::MoveLeft)
    ));
    assert!(matches!(
        keymap.map_key(
            KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
            edit_mode(),
            HAS_SEL,
            &single_page_view()
        ),
        Some(Command::MoveRight)
    ));
}

#[test]
fn test_tui_app_creation() {
    let mut app = TuiApp::new();
    assert!(
        app.keymap_mut()
            .map_key(
                KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
                edit_mode(),
                HAS_SEL,
                &single_page_view()
            )
            .is_some()
    );
}

#[test]
fn test_key_action_variants() {
    let mut keymap = Keymap::arrow_first();

    // Command action
    let up = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
    assert!(matches!(
        keymap.map_key_action(up, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::Command(_)
    ));

    // Quit action
    let quit = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(matches!(
        keymap.map_key_action(quit, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::Quit
    ));

    // None action (unknown key)
    let f12 = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    assert!(matches!(
        keymap.map_key_action(f12, edit_mode(), HAS_SEL, &single_page_view()),
        KeyAction::None
    ));
}

#[test]
fn test_keymap_word_navigation_and_home_end() {
    let mut keymap = Keymap::arrow_first();

    // Ctrl+Left -> MoveWordLeft
    let ctrl_left = KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_left, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveWordLeft)
    );

    // Ctrl+Right -> MoveWordRight
    let ctrl_right = KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_right, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::MoveWordRight)
    );

    // Shift+Ctrl+Left -> ExtendSelectionWordLeft (Edit mode)
    let shift_ctrl_left = KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_ctrl_left, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::ExtendSelectionWordLeft)
    );
    // Shift+Ctrl+Left in Select mode -> None
    assert_eq!(
        keymap.map_key(shift_ctrl_left, select_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Shift+Ctrl+Right -> ExtendSelectionWordRight (Edit mode)
    let shift_ctrl_right =
        KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_ctrl_right, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::ExtendSelectionWordRight)
    );
    // Shift+Ctrl+Right in Select mode -> None
    assert_eq!(
        keymap.map_key(
            shift_ctrl_right,
            select_mode(),
            HAS_SEL,
            &single_page_view()
        ),
        None
    );

    // Alt+Left/Right are permanent history aliases in every ordinary mode.
    let alt_left = KeyEvent::new(KeyCode::Left, KeyModifiers::ALT);
    assert_eq!(
        keymap.map_key(alt_left, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::NavigateBack)
    );

    // Alt+Right -> MoveWordRight (Edit mode)
    let alt_right = KeyEvent::new(KeyCode::Right, KeyModifiers::ALT);
    assert_eq!(
        keymap.map_key(alt_right, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::NavigateForward)
    );

    // The former Alt+Shift word-selection aliases are retired.
    let alt_shift_left = KeyEvent::new(KeyCode::Left, KeyModifiers::ALT | KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(alt_shift_left, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Alt+Shift+Right -> ExtendSelectionWordRight (Edit mode)
    let alt_shift_right = KeyEvent::new(KeyCode::Right, KeyModifiers::ALT | KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(alt_shift_right, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );

    // Home/End keys
    let home = KeyEvent::new(KeyCode::Home, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(home, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::Home)
    );

    let end = KeyEvent::new(KeyCode::End, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(end, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::End)
    );

    let ctrl_home = KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_home, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DocumentHome)
    );

    let ctrl_end = KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_end, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::DocumentEnd)
    );

    let page_up = KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(page_up, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::SelectPageUp)
    );

    let page_down = KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(page_down, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::SelectPageDown)
    );
}

#[test]
fn test_keymap_escape_edit_to_select() {
    let mut keymap = Keymap::arrow_first();
    let key_escape = NormalizedKey::bare(NormalizedKeyCode::Escape);

    // Escape in Edit mode -> EnterSelectionMode
    assert_eq!(
        keymap.map(&key_escape, edit_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::EnterSelectionMode)
    );
}

#[test]
fn test_keymap_copy_block_reference_select_mode() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
    let key_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE);
    let key_b = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE);

    assert_eq!(
        keymap.map_key(ctrl_k, select_mode(), HAS_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(key_b, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::CopyBlockReference)
    );

    // The former direct 'c' binding is retired.
    assert_eq!(
        keymap.map_key(key_c, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    // 'c' in Edit mode -> InsertText (not CopyBlockReference)
    assert_eq!(
        keymap.map_key(key_c, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "c".to_string()
        })
    );
}

#[test]
fn test_keymap_enter_variants() {
    let mut keymap = Keymap::arrow_first();

    // Plain Enter in Edit mode -> SplitBlock
    let plain_enter = NormalizedKey::bare(NormalizedKeyCode::Enter);
    assert_eq!(
        keymap.map(&plain_enter, edit_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::SplitBlock)
    );

    assert_eq!(
        keymap.map(&plain_enter, select_mode(), NO_SEL, &tasks_overview_view()),
        KeyAction::Command(Command::OpenTaskSourceFromSelection)
    );

    // Shift+Enter in Edit mode -> InsertText("\n")
    let shift_enter = NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift());
    assert_eq!(
        keymap.map(&shift_enter, edit_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::InsertText {
            text: "\n".to_string()
        })
    );

    // Note: Alt+Enter is intercepted by Windows for fullscreen, so not bound
    // Use Ctrl+J instead (Windows sends Ctrl+Enter as Ctrl+J)

    // Ctrl+J in Edit mode -> InsertText("\n") (Windows compatibility)
    let ctrl_j = NormalizedKey::new(NormalizedKeyCode::Char('j'), NormalizedModifiers::ctrl());
    assert_eq!(
        keymap.map(&ctrl_j, edit_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::InsertText {
            text: "\n".to_string()
        })
    );

    // Test with crossterm KeyEvent directly (simulates Windows behavior)
    let shift_enter_crossterm = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(
            shift_enter_crossterm,
            edit_mode(),
            NO_SEL,
            &single_page_view()
        ),
        Some(Command::InsertText {
            text: "\n".to_string()
        })
    );
}

#[test]
fn test_keymap_escape_select_clear() {
    let mut keymap = Keymap::arrow_first();
    let key_escape = NormalizedKey::bare(NormalizedKeyCode::Escape);

    // Escape in Select mode -> ClearSelection
    assert_eq!(
        keymap.map(&key_escape, select_mode(), HAS_SEL, &single_page_view()),
        KeyAction::Command(Command::ClearSelection)
    );
    assert_eq!(
        keymap.map(&key_escape, select_mode(), NO_SEL, &single_page_view()),
        KeyAction::Command(Command::ClearSelection)
    );
}

#[test]
fn test_keymap_open_link_at_index_select_mode() {
    let mut keymap = Keymap::arrow_first();
    let alt_1 = KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT);
    let alt_0 = KeyEvent::new(KeyCode::Char('0'), KeyModifiers::ALT);

    // Alt+1 in Select mode with selection -> OpenLinkAtIndex(0)
    assert_eq!(
        keymap.map_key(alt_1, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::OpenLinkAtIndex { index: 0 })
    );

    // Alt+0 in Select mode with selection -> OpenLinkAtIndex(9)
    assert_eq!(
        keymap.map_key(alt_0, select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::OpenLinkAtIndex { index: 9 })
    );

    // Permanent numbered-link aliases remain mode-scoped.
    assert_eq!(
        keymap.map_key(alt_1, select_mode(), NO_SEL, &single_page_view()),
        Some(Command::OpenLinkAtIndex { index: 0 })
    );

    // 'o' in Edit mode -> InsertText
    let key_o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(key_o, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "o".to_string()
        })
    );
}

#[test]
fn test_keymap_ctrl_j_hard_line_break() {
    let mut keymap = Keymap::arrow_first();

    // Ctrl+J -> Hard Line Break (Edit mode)
    // This works on Windows where Ctrl+Enter is sent as Ctrl+J
    let ctrl_j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(
        keymap.map_key(ctrl_j, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "\n".to_string()
        })
    );

    // Ctrl+J in Select mode -> None (only works in Edit mode)
    let mut keymap2 = Keymap::arrow_first();
    assert_eq!(
        keymap2.map_key(ctrl_j, select_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_keymap_ctrl_k_journal_and_tasks_commands() {
    let mut keymap = Keymap::arrow_first();

    let ctrl_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
    let j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE);
    assert_eq!(
        keymap.map_key(ctrl_k, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap.map_key(j, edit_mode(), HAS_SEL, &single_page_view()),
        Some(Command::ToggleJournalStream)
    );

    let mut keymap2 = Keymap::arrow_first();
    assert_eq!(
        keymap2.map_key(ctrl_k, edit_mode(), HAS_SEL, &journal_stream_view()),
        None
    );
    assert_eq!(
        keymap2.map_key(j, edit_mode(), HAS_SEL, &journal_stream_view()),
        Some(Command::JumpToTodayAndEdit)
    );

    let mut keymap3 = Keymap::arrow_first();
    assert_eq!(
        keymap3.map_key(ctrl_k, select_mode(), HAS_SEL, &single_page_view()),
        None
    );
    assert_eq!(
        keymap3.map_key(key('t'), select_mode(), HAS_SEL, &single_page_view()),
        Some(Command::OpenTasksOverview)
    );
}

#[test]
fn test_keymap_alt_e_is_unbound_by_default() {
    let mut keymap = Keymap::arrow_first();
    let alt_e = KeyEvent::new(KeyCode::Char('e'), KeyModifiers::ALT);

    assert_eq!(
        keymap.map_key(alt_e, edit_mode(), HAS_SEL, &single_page_view()),
        None
    );
}

#[test]
fn test_default_keymap_has_no_pending_multi_key_sequence_for_g() {
    let mut keymap = Keymap::arrow_first();
    let g = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE);

    assert_eq!(
        keymap.map_key(g, select_mode(), NO_SEL, &single_page_view()),
        None
    );
    assert!(!keymap.has_pending());

    let mut keymap2 = Keymap::arrow_first();
    assert_eq!(
        keymap2.map_key(g, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::InsertText {
            text: "g".to_string()
        })
    );
    assert!(!keymap2.has_pending());
}

#[test]
fn test_keymap_shift_arrow_character_selection() {
    let mut keymap = Keymap::arrow_first();

    // Shift+Left in Edit mode -> ExtendSelectionLeft
    let shift_left = KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_left, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendSelectionLeft)
    );
    // Shift+Left in Select mode -> None
    assert_eq!(
        keymap.map_key(shift_left, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    // Shift+Right in Edit mode -> ExtendSelectionRight
    let shift_right = KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_right, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendSelectionRight)
    );
    // Shift+Right in Select mode -> None
    assert_eq!(
        keymap.map_key(shift_right, select_mode(), NO_SEL, &single_page_view()),
        None
    );

    // Shift+Up in Edit mode -> ExtendSelectionUp
    let shift_up = KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_up, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendSelectionUp)
    );
    // Shift+Up in Select mode -> ExtendBlockSelectionUp
    assert_eq!(
        keymap.map_key(shift_up, select_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendBlockSelectionUp)
    );

    // Shift+Down in Edit mode -> ExtendSelectionDown
    let shift_down = KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT);
    assert_eq!(
        keymap.map_key(shift_down, edit_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendSelectionDown)
    );
    // Shift+Down in Select mode -> ExtendBlockSelectionDown
    assert_eq!(
        keymap.map_key(shift_down, select_mode(), NO_SEL, &single_page_view()),
        Some(Command::ExtendBlockSelectionDown)
    );
}
