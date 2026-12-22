use super::*;

#[test]
fn test_select_arrow_navigation() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // Up/Down should select previous/next block
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Up),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::SelectPrevBlock)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Down),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::SelectNextBlock)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::PageUp),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::SelectPageUp)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::PageDown),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::SelectPageDown)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::new(
                NormalizedKeyCode::Up,
                NormalizedModifiers {
                    ctrl: false,
                    shift: false,
                    alt: true,
                },
            ),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::MoveSelectionUp)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::new(
                NormalizedKeyCode::Down,
                NormalizedModifiers {
                    ctrl: false,
                    shift: false,
                    alt: true,
                },
            ),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::MoveSelectionDown)
    );

    // Left/Right control collapse state in Select mode
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::CollapseBlock)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Right),
            mode.clone(),
            false,
            &view
        ),
        KeyAction::Command(Command::ExpandBlock)
    );
    // TasksOverview folds the selected task source (spec 180 §3.5)
    let tasks_view = ViewMode::tasks_overview("Tasks".to_string());
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Left),
            mode.clone(),
            false,
            &tasks_view
        ),
        KeyAction::Command(Command::CollapseBlock)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Right),
            mode.clone(),
            false,
            &tasks_view
        ),
        KeyAction::Command(Command::ExpandBlock)
    );
}

// ============================================================================
// Select Mode Tests - Operations
// ============================================================================

#[test]
fn test_select_delete_operations() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // Delete removes the selected block; Backspace is intentionally unbound.
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::DeleteSelectionSubtree)
    );
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Backspace),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::None
    );

    let mode_without_selection = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Delete),
            mode_without_selection,
            false,
            &view
        ),
        KeyAction::None
    );
}

#[test]
fn test_select_mode_switches() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // Escape should clear selection
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Escape),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::ClearSelection)
    );

    // Enter should enter edit mode
    assert_eq!(
        keymap.map(
            &NormalizedKey::bare(NormalizedKeyCode::Enter),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::EnterEditFromSelection)
    );
}

#[test]
fn test_select_open_numbered_link_shortcuts() {
    let mut keymap = Keymap::arrow_first();
    let mode = select_mode();
    let view = single_page_view();

    // Alt+1 should open the first link slot
    assert_eq!(
        keymap.map(
            &NormalizedKey::new(
                NormalizedKeyCode::Char('1'),
                NormalizedModifiers {
                    ctrl: false,
                    shift: false,
                    alt: true,
                },
            ),
            mode.clone(),
            true,
            &view
        ),
        KeyAction::Command(Command::OpenLinkAtIndex { index: 0 })
    );

    // Alt+0 should open the tenth link slot
    assert_eq!(
        keymap.map(
            &NormalizedKey::new(
                NormalizedKeyCode::Char('0'),
                NormalizedModifiers {
                    ctrl: false,
                    shift: false,
                    alt: true,
                },
            ),
            mode,
            true,
            &view
        ),
        KeyAction::Command(Command::OpenLinkAtIndex { index: 9 })
    );
}

#[test]
fn test_keymap_toggle_block_collapse() {
    let mut keymap = Keymap::arrow_first();
    let view = single_page_view();
    let alt_dot = NormalizedKey::new(
        NormalizedKeyCode::Char('.'),
        NormalizedModifiers {
            ctrl: false,
            shift: false,
            alt: true,
        },
    );

    assert_eq!(
        keymap.map(&alt_dot, edit_mode(), false, &view),
        KeyAction::None
    );
    assert_eq!(
        keymap.map(&alt_dot, select_mode(), false, &view),
        KeyAction::None
    );
}

#[test]
fn test_keymap_cycle_task_status() {
    let mut keymap = Keymap::arrow_first();
    let view = single_page_view();
    let ctrl_t = NormalizedKey::new(NormalizedKeyCode::Char('t'), NormalizedModifiers::ctrl());

    assert_eq!(
        keymap.map(&ctrl_t, edit_mode(), false, &view),
        KeyAction::Command(Command::CycleTaskStatus)
    );
    assert_eq!(
        keymap.map(&ctrl_t, select_mode(), false, &view),
        KeyAction::Command(Command::CycleTaskStatus)
    );
}

#[test]
fn test_keymap_dismiss_alerts_global() {
    let mut keymap = Keymap::arrow_first();
    let ctrl_k = NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl());
    for (mode, view) in [
        (edit_mode(), single_page_view()),
        (select_mode(), journal_stream_view()),
    ] {
        assert_eq!(
            keymap.map(&ctrl_k, mode.clone(), false, &view),
            KeyAction::None
        );
        assert_eq!(
            keymap.map(&NormalizedKey::char('a'), mode, false, &view),
            KeyAction::Command(Command::DismissAlerts)
        );
    }
}
