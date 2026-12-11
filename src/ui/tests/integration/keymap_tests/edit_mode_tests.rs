use super::*;

#[test]
fn test_edit_arrow_keys() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    // Arrow keys should map to navigation commands
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::MoveLeft)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Right),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::MoveRight)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Up),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::MoveUp)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Down),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::MoveDown)
    );
}

#[test]
fn test_edit_home_end() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Home),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::Home)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::End),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::End)
    );
}

#[test]
fn test_edit_ctrl_home_end() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_home = NormalizedKey::new(NormalizedKeyCode::Home, NormalizedModifiers::ctrl());
    let ctrl_end = NormalizedKey::new(NormalizedKeyCode::End, NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_home, mode.clone(), false, &view),
        KeyAction::Command(Command::DocumentHome)
    );
    assert_eq!(
        keymap.map(&ctrl_end, mode.clone(), false, &view),
        KeyAction::Command(Command::DocumentEnd)
    );
}

#[test]
fn test_edit_word_navigation() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_left = NormalizedKey::new(NormalizedKeyCode::Left, NormalizedModifiers::ctrl());
    let ctrl_right = NormalizedKey::new(NormalizedKeyCode::Right, NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_left, mode.clone(), false, &view),
        KeyAction::Command(Command::MoveWordLeft)
    );
    assert_eq!(
        keymap.map(&ctrl_right, mode.clone(), false, &view),
        KeyAction::Command(Command::MoveWordRight)
    );
}

// ============================================================================
// Edit Mode Tests - Editing
// ============================================================================

#[test]
fn test_edit_backspace_delete() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Backspace),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::DeleteBackward)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::DeleteForward)
    );
}

#[test]
fn test_edit_ctrl_backspace_delete() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_backspace =
        NormalizedKey::new(NormalizedKeyCode::Backspace, NormalizedModifiers::ctrl());
    let alt_backspace =
        NormalizedKey::new(NormalizedKeyCode::Backspace, NormalizedModifiers::alt());
    let ctrl_delete = NormalizedKey::new(NormalizedKeyCode::Delete, NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_backspace, mode.clone(), false, &view),
        KeyAction::Command(Command::DeleteWordBackward)
    );
    assert_eq!(
        keymap.map(&alt_backspace, mode.clone(), false, &view),
        KeyAction::Command(Command::DeleteWordBackward)
    );
    assert_eq!(
        keymap.map(&ctrl_delete, mode.clone(), false, &view),
        KeyAction::Command(Command::DeleteWordForward)
    );
}

#[test]
fn test_edit_enter_variants() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    // Plain Enter -> SplitBlock
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::SplitBlock)
    );

    // Shift+Enter -> InsertText("\n")
    let shift_enter = NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift());
    assert_eq!(
        keymap.map(&shift_enter, mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: "\n".to_string()
        })
    );
}

#[test]
fn test_edit_ctrl_j_hard_line_break() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_j = NormalizedKey::new(NormalizedKeyCode::Char('j'), NormalizedModifiers::ctrl());

    // Ctrl+J in Edit mode -> Hard Line Break (Windows: Ctrl+Enter sends as Ctrl+J)
    assert_eq!(
        keymap.map(&ctrl_j, mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: "\n".to_string()
        })
    );
}

#[test]
fn test_edit_ctrl_k_j_journal_toggle() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let single_view = single_page_view();
    let journal_view = journal_stream_view();

    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());
    let j = NormalizedKey::char('j');

    assert_eq!(
        keymap.map(&ctrl_k, mode.clone(), false, &single_view),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&j, mode.clone(), false, &single_view),
        KeyAction::Command(Command::ToggleJournalStream)
    );

    let mut keymap2 = Keymap::arrow_first();
    assert_eq!(
        keymap2.map(&ctrl_k, mode.clone(), false, &journal_view),
        KeyAction::None
    );
    assert_eq!(
        keymap2.map(&j, mode.clone(), false, &journal_view),
        KeyAction::Command(Command::JumpToTodayAndEdit)
    );
}

#[test]
fn test_edit_alt_e_is_unbound_by_default() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();
    let alt_e = NormalizedKey::new(NormalizedKeyCode::Char('e'), NormalizedModifiers::alt());

    assert_eq!(keymap.map(&alt_e, mode, false, &view), KeyAction::None);
}

#[test]
fn test_edit_text_insertion() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    // Regular characters should insert text
    assert_eq!(
        keymap.map(&NormalizedKey::char('a'), mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: "a".to_string()
        })
    );
    assert_eq!(
        keymap.map(&NormalizedKey::char('Z'), mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: "Z".to_string()
        })
    );
    assert_eq!(
        keymap.map(&NormalizedKey::char('1'), mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: "1".to_string()
        })
    );
    assert_eq!(
        keymap.map(&NormalizedKey::char(' '), mode.clone(), false, &view),
        KeyAction::Command(Command::InsertText {
            text: " ".to_string()
        })
    );
}

// ============================================================================
// Edit Mode Tests - Block Operations
// ============================================================================

#[test]
fn test_edit_indent_outdent() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Tab),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::Indent)
    );

    let shift_tab = NormalizedKey::new(NormalizedKeyCode::Tab, NormalizedModifiers::shift());
    assert_eq!(
        keymap.map(&shift_tab, mode.clone(), false, &view),
        KeyAction::Command(Command::Outdent)
    );
}

// ============================================================================
// Edit Mode Tests - Mode Switches
// ============================================================================

#[test]
fn test_edit_escape_to_select() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::EnterSelectionMode)
    );
}

#[test]
fn test_edit_ctrl_p_quick_open() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_p = NormalizedKey::new(NormalizedKeyCode::Char('p'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_p, mode.clone(), false, &view),
        KeyAction::OpenQuickOpen
    );
}

#[test]
fn test_edit_ctrl_q_quit() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_q = NormalizedKey::new(NormalizedKeyCode::Char('q'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_q, mode.clone(), false, &view),
        KeyAction::Quit
    );
}

#[test]
fn test_search_and_page_lifecycle_dialog_bindings() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    assert_eq!(
        keymap.map(
            &NormalizedKey::new(NormalizedKeyCode::Char('f'), NormalizedModifiers::ctrl()),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::OpenPageSearch)
    );
    for key in [
        NormalizedKey::bare(NormalizedKeyCode::F(3)),
        NormalizedKey::new(NormalizedKeyCode::F(3), NormalizedModifiers::shift()),
        NormalizedKey::bare(NormalizedKeyCode::F(5)),
        NormalizedKey::bare(NormalizedKeyCode::F(4)),
    ] {
        assert_eq!(
            keymap.map(&key, mode.clone(), false, &view),
            KeyAction::None
        );
    }
}

#[test]
fn test_edit_undo_redo() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let ctrl_z = NormalizedKey::new(NormalizedKeyCode::Char('z'), NormalizedModifiers::ctrl());
    let ctrl_y = NormalizedKey::new(NormalizedKeyCode::Char('y'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_z, mode.clone(), false, &view),
        KeyAction::Command(Command::Undo)
    );
    assert_eq!(
        keymap.map(&ctrl_y, mode.clone(), false, &view),
        KeyAction::Command(Command::Redo)
    );
}
