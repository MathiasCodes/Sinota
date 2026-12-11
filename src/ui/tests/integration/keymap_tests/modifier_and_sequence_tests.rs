use super::*;

#[test]
fn test_ctrl_combinations_not_inserted() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    // Ctrl+A through Ctrl+Z should not insert text (except specific bindings)
    let ctrl_a = NormalizedKey::new(NormalizedKeyCode::Char('a'), NormalizedModifiers::ctrl());
    let ctrl_b = NormalizedKey::new(NormalizedKeyCode::Char('b'), NormalizedModifiers::ctrl());

    // These should either map to commands or None, but never InsertText
    let action_a = keymap.map(&ctrl_a, mode.clone(), false, &view);
    let action_b = keymap.map(&ctrl_b, mode.clone(), false, &view);

    assert_ne!(
        action_a,
        KeyAction::Command(Command::InsertText {
            text: "a".to_string()
        })
    );
    assert_ne!(
        action_b,
        KeyAction::Command(Command::InsertText {
            text: "b".to_string()
        })
    );
}

#[test]
fn test_shift_arrow_character_selection() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    let shift_left = NormalizedKey::new(NormalizedKeyCode::Left, NormalizedModifiers::shift());
    let shift_right = NormalizedKey::new(NormalizedKeyCode::Right, NormalizedModifiers::shift());

    assert_eq!(
        keymap.map(&shift_left, mode.clone(), false, &view),
        KeyAction::Command(Command::ExtendSelectionLeft)
    );
    assert_eq!(
        keymap.map(&shift_right, mode.clone(), false, &view),
        KeyAction::Command(Command::ExtendSelectionRight)
    );
}

#[test]
fn test_alt_combinations() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = single_page_view();

    // Alt combinations should generally not insert text
    let alt_a = NormalizedKey::new(NormalizedKeyCode::Char('a'), NormalizedModifiers::alt());

    let action = keymap.map(&alt_a, mode.clone(), false, &view);
    assert_ne!(
        action,
        KeyAction::Command(Command::InsertText {
            text: "a".to_string()
        })
    );
}

// ============================================================================
// Multi-Key Sequence Tests
// ============================================================================

#[test]
fn test_multi_key_sequence_pending_state() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // First 'g' should return None and set pending state
    assert_eq!(
        keymap.map(&NormalizedKey::char('g'), mode.clone(), false, &view),
        KeyAction::None
    );

    // Invalid second key should clear pending state and do nothing in Select mode
    assert_eq!(
        keymap.map(&NormalizedKey::char('x'), mode.clone(), false, &view),
        KeyAction::None
    );
}

#[test]
fn test_multi_key_sequence_timeout() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // First 'g'
    assert_eq!(
        keymap.map(&NormalizedKey::char('g'), mode.clone(), false, &view),
        KeyAction::None
    );

    // Any non-g/j key should clear pending and do nothing in Select mode
    assert_eq!(
        keymap.map(&NormalizedKey::char('a'), mode.clone(), false, &view),
        KeyAction::None
    );
}
