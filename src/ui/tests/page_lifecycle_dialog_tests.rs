use crate::core::document::Document;
use crate::core::document::PageKey;
use crate::core::move_to_workspace::RecursiveLinkedPageNode;
use crate::ui::page_lifecycle_dialog::{
    MovePageToWorkspaceDialogFocus, MovePageToWorkspaceDialogHint, MovePageToWorkspaceDialogState,
    RenameDialogHint, RenamePageDialogState, resolve_move_target_workspace_path,
};
use std::path::PathBuf;

#[test]
fn rename_dialog_prefills_name_and_disables_confirm_for_same_name() {
    let mut document = Document::new();
    let page = document.get_or_create_page("Alpha".to_string()).key.clone();

    let mut state = RenamePageDialogState::new();
    state.open(page, "Alpha".to_string(), &document);

    assert!(state.is_open());
    assert_eq!(state.input(), "Alpha");
    assert!(!state.can_confirm);
    assert!(state.hint.is_none());

    state.set_input("Alpha ".to_string(), &document);
    assert_eq!(state.confirm_name(), None);
}

#[test]
fn rename_dialog_confirms_a_change_of_case() {
    let mut document = Document::new();
    let page = document.get_or_create_page("Alpha".to_string()).key.clone();

    let mut state = RenamePageDialogState::new();
    state.open(page, "Alpha".to_string(), &document);
    state.set_input("ALPHA".to_string(), &document);

    assert_eq!(state.confirm_name(), Some("ALPHA".to_string()));
    assert!(state.hint.is_none());
}

#[test]
fn rename_dialog_marks_collision_and_disables_confirm() {
    let mut document = Document::new();
    let page = document.get_or_create_page("Alpha".to_string()).key.clone();
    let _ = document.get_or_create_page("Beta".to_string());

    let mut state = RenamePageDialogState::new();
    state.open(page, "Alpha".to_string(), &document);
    state.set_input("Beta".to_string(), &document);

    assert!(!state.can_confirm);
    assert_eq!(state.hint, Some(RenameDialogHint::KeyCollision));
}

#[test]
fn rename_dialog_marks_forbidden_char_and_disables_confirm() {
    let mut document = Document::new();
    let page = document.get_or_create_page("Alpha".to_string()).key.clone();

    let mut state = RenamePageDialogState::new();
    state.open(page, "Alpha".to_string(), &document);
    state.set_input("Bad?Name".to_string(), &document);

    assert!(!state.can_confirm);
    assert_eq!(
        state.hint,
        Some(RenameDialogHint::ForbiddenCharacter { character: '?' })
    );
}

#[test]
fn rename_dialog_marks_reserved_name_and_disables_confirm() {
    let mut document = Document::new();
    let page = document.get_or_create_page("Alpha".to_string()).key.clone();

    let mut state = RenamePageDialogState::new();
    state.open(page, "Alpha".to_string(), &document);
    state.set_input("nul.txt".to_string(), &document);

    assert!(!state.can_confirm);
    assert_eq!(
        state.hint,
        Some(RenameDialogHint::ReservedName {
            name: "nul".to_string()
        })
    );
}

#[test]
fn move_dialog_resolves_relative_workspace_path_from_current_workspace_parent() {
    let current_workspace = PathBuf::from("/home/user/Notizen/Privat");

    let resolved = resolve_move_target_workspace_path("Sensibel", &current_workspace)
        .expect("relative path should resolve");

    assert_eq!(resolved, PathBuf::from("/home/user/Notizen/Sensibel"));
}

#[test]
fn move_dialog_rejects_current_workspace_as_target() {
    let mut state = MovePageToWorkspaceDialogState::new();
    let current_workspace = PathBuf::from("/tmp/notizen/privat");

    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );
    for ch in "privat".chars() {
        state.insert_char(ch, "pages", "Arbeitsvertrag");
    }

    assert!(!state.can_confirm);
    assert_eq!(
        state.hint,
        Some(MovePageToWorkspaceDialogHint::SameWorkspace)
    );
}

#[test]
fn move_dialog_rejects_existing_destination_file() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
    std::fs::write(
        target_workspace.join("pages").join("Arbeitsvertrag.md"),
        "- existing",
    )
    .unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );
    for ch in "Sensibel".chars() {
        state.insert_char(ch, "pages", "Arbeitsvertrag");
    }

    assert!(!state.can_confirm);
    assert_eq!(
        state.hint,
        Some(MovePageToWorkspaceDialogHint::DestinationExists)
    );
}

#[test]
fn move_dialog_requires_explicit_confirmation_before_submitting_new_target() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(&current_workspace).unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );
    for ch in "Sensibel".chars() {
        state.insert_char(ch, "pages", "Arbeitsvertrag");
    }

    assert!(state.can_confirm);
    assert_eq!(
        state.hint,
        Some(MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation)
    );
    assert!(state.confirm_submission().is_none());
    assert!(!target_workspace.exists());
    assert_eq!(
        state.hint,
        Some(MovePageToWorkspaceDialogHint::NewTargetCreationConfirmed)
    );

    let submission = state.confirm_submission().expect("second confirm submits");
    assert_eq!(submission.target_workspace_path, target_workspace);
    assert!(submission.target_workspace_creation_confirmed);
}

#[test]
fn move_dialog_existing_target_submits_without_creation_confirmation_hint() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(&current_workspace).unwrap();
    std::fs::create_dir_all(&target_workspace).unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );
    for ch in "Sensibel".chars() {
        state.insert_char(ch, "pages", "Arbeitsvertrag");
    }

    assert!(state.can_confirm);
    assert!(state.hint.is_none());
    let submission = state
        .confirm_submission()
        .expect("existing target submits immediately");
    assert_eq!(submission.target_workspace_path, target_workspace);
    assert!(submission.target_workspace_creation_confirmed);
}

#[test]
fn move_dialog_prefills_last_confirmed_target_and_replaces_it_on_first_typing() {
    let mut state = MovePageToWorkspaceDialogState::new();
    let current_workspace = PathBuf::from("/tmp/notizen/privat");

    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace.clone(),
        "pages",
        &[],
    );
    for ch in "Sensibel".chars() {
        state.insert_char(ch, "pages", "Arbeitsvertrag");
    }
    state.remember_confirmed_target();
    state.close();

    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );
    assert_eq!(state.input(), "Sensibel");

    state.insert_char('A', "pages", "Arbeitsvertrag");
    assert_eq!(state.input(), "A");
}

#[test]
fn move_dialog_focus_moves_with_arrow_navigation_and_space_toggles_placeholder_flag() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[],
    );

    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::PathInput);
    assert!(!state.keep_placeholder_page);

    state.move_focus_down();
    assert_eq!(
        state.focus,
        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
    );

    state.toggle_keep_placeholder_page();
    assert!(state.keep_placeholder_page);
}

#[test]
fn move_dialog_reopens_with_last_placeholder_choice() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[],
    );

    state.move_focus_down();
    state.toggle_keep_placeholder_page();
    state.close();

    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[],
    );

    assert!(state.keep_placeholder_page);
    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::PathInput);
}

#[test]
fn move_dialog_path_input_supports_cursor_aware_editing() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[],
    );

    state.insert_char('A', "pages", "Arbeitsvertrag");
    state.insert_char('C', "pages", "Arbeitsvertrag");
    state.move_input_left();
    state.insert_char('B', "pages", "Arbeitsvertrag");
    assert_eq!(state.input(), "ABC");
    assert_eq!(state.input_cursor(), 2);

    state.move_input_home();
    state.delete("pages", "Arbeitsvertrag");
    assert_eq!(state.input(), "BC");

    state.move_input_end();
    state.backspace("pages", "Arbeitsvertrag");
    assert_eq!(state.input(), "B");
}

#[test]
fn move_dialog_arrow_navigation_traverses_entire_dialog() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[node("Alpha", vec![node("Beta", vec![])])],
    );

    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::PathInput);

    state.move_focus_down();
    assert_eq!(
        state.focus,
        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
    );

    state.move_focus_down();
    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::LinkedPageTree);
    assert_eq!(state.active_linked_page_row(), Some(0));

    state.move_focus_down();
    assert_eq!(state.active_linked_page_row(), Some(1));

    state.move_focus_up();
    assert_eq!(state.active_linked_page_row(), Some(0));
    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::LinkedPageTree);

    state.move_focus_up();
    assert_eq!(
        state.focus,
        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
    );

    state.move_focus_up();
    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::PathInput);
}

#[test]
fn move_dialog_autocomplete_resolves_relative_workspace_sibling_paths() {
    let temp_dir = tempfile::tempdir().unwrap();
    let current_workspace = temp_dir.path().join("Privat");
    let sibling_workspace = temp_dir.path().join("Sensibel");
    std::fs::create_dir_all(&current_workspace).unwrap();
    std::fs::create_dir_all(&sibling_workspace).unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[],
    );

    state.insert_char('S', "pages", "Arbeitsvertrag");
    state.autocomplete_path("pages", "Arbeitsvertrag");

    assert_eq!(
        state.input(),
        format!("Sensibel{}", std::path::MAIN_SEPARATOR)
    );
}

#[test]
fn move_dialog_initializes_linked_page_rows_as_selected() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[node("Alpha", vec![node("Beta", vec![])])],
    );

    assert_eq!(state.active_linked_page_row(), Some(0));
    assert_eq!(state.linked_page_scroll_offset(), 0);
    assert_eq!(
        state.selected_linked_page_keys(),
        vec![PageKey::from_name("Alpha"), PageKey::from_name("Beta")]
    );
    assert_eq!(state.linked_page_rows()[0].depth, 0);
    assert_eq!(state.linked_page_rows()[1].depth, 1);
}

#[test]
fn move_dialog_can_toggle_active_linked_page_selection() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[node("Alpha", vec![])],
    );

    state.move_focus_down();
    state.move_focus_down();
    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::LinkedPageTree);

    state.toggle_active_linked_page_selection();

    assert!(state.selected_linked_page_keys().is_empty());
    assert!(!state.linked_page_rows()[0].selected);
}

#[test]
fn move_dialog_bulk_linked_page_commands_update_all_rows() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[
            node("Alpha", vec![node("Beta", vec![])]),
            node("Gamma", vec![]),
        ],
    );

    state.deselect_all_linked_pages();
    assert!(state.selected_linked_page_keys().is_empty());

    state.select_all_linked_pages();
    assert_eq!(
        state.selected_linked_page_keys(),
        vec![
            PageKey::from_name("Alpha"),
            PageKey::from_name("Beta"),
            PageKey::from_name("Gamma")
        ]
    );
}

#[test]
fn move_dialog_linked_page_navigation_stops_at_tree_bounds() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[node("Alpha", vec![]), node("Beta", vec![])],
    );

    state.move_active_linked_page_selection(-1);
    assert_eq!(state.active_linked_page_row(), Some(0));

    state.move_active_linked_page_selection(1);
    state.move_active_linked_page_selection(1);
    assert_eq!(state.active_linked_page_row(), Some(1));
}

#[test]
fn move_dialog_reports_scroll_offset_that_keeps_active_row_visible() {
    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        PathBuf::from("/tmp/notizen/privat"),
        "pages",
        &[node(
            "Alpha",
            vec![
                node("Beta", vec![]),
                node("Gamma", vec![]),
                node("Delta", vec![]),
            ],
        )],
    );

    state.move_active_linked_page_selection(3);

    assert_eq!(state.active_linked_page_row(), Some(3));
    assert_eq!(state.effective_linked_page_scroll_offset(2), 2);
    assert_eq!(state.effective_linked_page_scroll_offset(3), 1);
}

#[test]
fn move_dialog_linked_page_destination_collision_rows_are_visible_unavailable_and_excluded() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
    std::fs::write(target_workspace.join("pages").join("Beta.md"), "- existing").unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[node("Alpha", vec![node("Beta", vec![])])],
    );
    state.set_input(
        target_workspace.to_string_lossy().into_owned(),
        "pages",
        "Arbeitsvertrag",
    );

    let rows = state.linked_page_rows();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].selected);
    assert!(rows[0].available);
    assert!(!rows[0].destination_collision);
    assert!(!rows[1].selected);
    assert!(!rows[1].available);
    assert!(rows[1].destination_collision);
    assert_eq!(
        state.selected_linked_page_keys(),
        vec![PageKey::from_name("Alpha")]
    );
}

#[test]
fn move_dialog_cannot_toggle_linked_page_collision_row() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
    std::fs::write(
        target_workspace.join("pages").join("Alpha.md"),
        "- existing",
    )
    .unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[node("Alpha", vec![])],
    );
    state.set_input(
        target_workspace.to_string_lossy().into_owned(),
        "pages",
        "Arbeitsvertrag",
    );
    state.move_focus_down();
    state.move_focus_down();

    state.toggle_active_linked_page_selection();

    assert_eq!(state.focus, MovePageToWorkspaceDialogFocus::LinkedPageTree);
    assert!(!state.linked_page_rows()[0].selected);
    assert!(state.selected_linked_page_keys().is_empty());
}

#[test]
fn move_dialog_select_all_leaves_linked_page_collision_rows_unchecked() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
    std::fs::write(target_workspace.join("pages").join("Beta.md"), "- existing").unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[node("Alpha", vec![node("Beta", vec![])])],
    );
    state.set_input(
        target_workspace.to_string_lossy().into_owned(),
        "pages",
        "Arbeitsvertrag",
    );

    state.deselect_all_linked_pages();
    state.select_all_linked_pages();

    assert!(state.linked_page_rows()[0].selected);
    assert!(!state.linked_page_rows()[1].selected);
    assert_eq!(
        state.selected_linked_page_keys(),
        vec![PageKey::from_name("Alpha")]
    );
}

#[test]
fn move_dialog_submission_excludes_unavailable_linked_page_collision_rows() {
    let temp = tempfile::tempdir().unwrap();
    let current_workspace = temp.path().join("Privat");
    let target_workspace = temp.path().join("Sensibel");
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
    std::fs::write(target_workspace.join("pages").join("Beta.md"), "- existing").unwrap();

    let mut state = MovePageToWorkspaceDialogState::new();
    state.open(
        "Arbeitsvertrag".to_string(),
        current_workspace,
        "pages",
        &[node("Alpha", vec![node("Beta", vec![])])],
    );
    state.set_input(
        target_workspace.to_string_lossy().into_owned(),
        "pages",
        "Arbeitsvertrag",
    );

    let submission = state
        .confirm_submission()
        .expect("existing target can submit immediately");

    assert_eq!(
        submission.linked_page_keys,
        vec![PageKey::from_name("Alpha")]
    );
}

fn node(name: &str, children: Vec<RecursiveLinkedPageNode>) -> RecursiveLinkedPageNode {
    RecursiveLinkedPageNode {
        page_key: PageKey::from_name(name),
        display_name: name.to_string(),
        children,
    }
}
