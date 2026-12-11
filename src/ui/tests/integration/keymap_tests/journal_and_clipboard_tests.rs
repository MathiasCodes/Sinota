use super::*;

#[test]
fn test_journal_stream_navigation() {
    let mut keymap = Keymap::arrow_first();
    let mode = edit_mode();
    let view = journal_stream_view();

    // Arrow keys should still work for basic navigation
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
fn test_journal_stream_ctrl_k_j_jump_to_today() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = journal_stream_view();

    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());
    assert_eq!(
        keymap.map(&ctrl_k, mode.clone(), false, &view),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&NormalizedKey::char('j'), mode.clone(), false, &view),
        KeyAction::Command(Command::JumpToTodayAndEdit)
    );
}

#[test]
fn test_ctrl_k_e_opens_block_excerpt_from_single_page_and_journal_stream() {
    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());

    for (mode, has_selection, view) in [
        (edit_mode(), false, single_page_view()),
        (select_mode(), true, single_page_view()),
        (edit_mode(), false, journal_stream_view()),
        (select_mode(), true, journal_stream_view()),
    ] {
        let mut keymap = Keymap::arrow_first();
        assert_eq!(
            keymap.map(&ctrl_k, mode.clone(), has_selection, &view),
            KeyAction::None
        );
        assert_eq!(
            keymap.map(&NormalizedKey::char('e'), mode, has_selection, &view),
            KeyAction::Command(Command::OpenBlockExcerpt)
        );
    }
}

// ============================================================================
// Clipboard Tests (Edit Mode)
// ============================================================================

#[test]
fn test_edit_clipboard_operations() {
    let mut keymap = Keymap::arrow_first();
    let mode = EditorMode::Edit {
        cursor: Cursor::new(crate::core::document::BlockId::new(), 1),
        char_selection: Some(crate::core::commands::types::CharSelection { anchor_offset: 0 }),
    };
    let view = single_page_view();

    let ctrl_shift_c = NormalizedKey::new(
        NormalizedKeyCode::Char('c'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );
    let ctrl_shift_x = NormalizedKey::new(
        NormalizedKeyCode::Char('x'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );
    let ctrl_shift_v = NormalizedKey::new(
        NormalizedKeyCode::Char('v'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );

    assert_eq!(
        keymap.map(&ctrl_shift_c, mode.clone(), false, &view),
        KeyAction::Command(Command::CopySelection)
    );
    assert_eq!(
        keymap.map(&ctrl_shift_x, mode.clone(), false, &view),
        KeyAction::Command(Command::CutSelection)
    );
    assert_eq!(
        keymap.map(&ctrl_shift_v, mode.clone(), false, &view),
        KeyAction::Command(Command::PasteFromClipboard)
    );
}

// ============================================================================
// Clipboard Tests (Select Mode)
// ============================================================================

#[test]
fn test_select_clipboard_operations() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    let ctrl_shift_c = NormalizedKey::new(
        NormalizedKeyCode::Char('c'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );
    let ctrl_shift_x = NormalizedKey::new(
        NormalizedKeyCode::Char('x'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );
    let ctrl_shift_v = NormalizedKey::new(
        NormalizedKeyCode::Char('v'),
        NormalizedModifiers {
            ctrl: true,
            shift: true,
            alt: false,
        },
    );

    assert_eq!(
        keymap.map(&ctrl_shift_c, mode.clone(), true, &view),
        KeyAction::Command(Command::CopyBlockSelection)
    );
    assert_eq!(
        keymap.map(&ctrl_shift_x, mode.clone(), true, &view),
        KeyAction::Command(Command::CutBlockSelection)
    );
    assert_eq!(
        keymap.map(&ctrl_shift_v, mode.clone(), true, &view),
        KeyAction::Command(Command::PasteBlocksFromClipboard)
    );
}
