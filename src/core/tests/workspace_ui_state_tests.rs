use std::path::Path;

use super::super::workspace_ui_state::{
    RecentTarget, WorkspaceUiState, get_workspace_ui_state_path,
};
use crate::core::document::PageKey;
use crate::core::view_state::ViewTarget;

#[test]
fn test_workspace_ui_state_missing_file_returns_default() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("ui_state.toml");

    let state = WorkspaceUiState::load_from_path(&path);

    assert_eq!(state.version, 1);
    assert!(state.quick_open_pinned_pages.is_empty());
    assert!(state.quick_open_recent_targets.is_empty());
}

#[test]
fn test_workspace_ui_state_round_trip_quick_open_state() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("ui_state.toml");
    let mut state = WorkspaceUiState::default();
    state.pin_page(PageKey::from_name("Alpha"));
    state.record_recent_target(RecentTarget::TasksOverview);
    state.record_recent_target(RecentTarget::TagTarget {
        tag_key: "meeting".to_string(),
    });

    state.save_to_path(&path).unwrap();
    let loaded = WorkspaceUiState::load_from_path(&path);

    assert_eq!(
        loaded.quick_open_pinned_pages,
        state.quick_open_pinned_pages
    );
    assert_eq!(
        loaded.quick_open_recent_targets,
        state.quick_open_recent_targets
    );
}

#[test]
fn test_workspace_ui_state_save_skips_missing_folder_until_it_is_back() {
    let workspace = tempfile::tempdir().unwrap();
    let mut state = WorkspaceUiState::default();
    state.record_recent_target(RecentTarget::TasksOverview);

    state.save(workspace.path()).unwrap();

    assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 0);

    std::fs::create_dir(workspace.path().join(".sinota")).unwrap();
    state.save(workspace.path()).unwrap();

    assert_eq!(WorkspaceUiState::load(workspace.path()), state);
}

#[test]
fn test_workspace_ui_state_save_reports_other_failures() {
    let temp_dir = tempfile::tempdir().unwrap();

    // A directory cannot be written as the state file.
    let result = WorkspaceUiState::default().save_to_path(temp_dir.path());

    assert!(result.is_err());
}

#[test]
fn test_workspace_ui_state_normalizes_duplicate_pins() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("ui_state.toml");
    std::fs::write(
        &path,
        r#"
version = 1
quick_open_pinned_pages = ["Alpha", "Alpha"]
"#,
    )
    .unwrap();

    let loaded = WorkspaceUiState::load_from_path(&path);

    assert_eq!(
        loaded.quick_open_pinned_pages,
        vec![PageKey::from_canonical("Alpha".to_string())]
    );
}

#[test]
fn test_workspace_ui_state_preserves_pins_when_recent_targets_section_is_invalid() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("ui_state.toml");
    std::fs::write(
        &path,
        r#"
version = 1
quick_open_pinned_pages = ["Alpha", "Beta"]

[[quick_open_recent_targets]]
kind = "page"
"#,
    )
    .unwrap();

    let loaded = WorkspaceUiState::load_from_path(&path);

    assert_eq!(
        loaded.quick_open_pinned_pages,
        vec![
            PageKey::from_canonical("Alpha".to_string()),
            PageKey::from_canonical("Beta".to_string()),
        ]
    );
    assert!(loaded.quick_open_recent_targets.is_empty());
}

#[test]
fn test_workspace_ui_state_preserves_recent_targets_when_pins_section_is_invalid() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("ui_state.toml");
    std::fs::write(
        &path,
        r#"
version = 1
quick_open_pinned_pages = ["Alpha", 3]

[[quick_open_recent_targets]]
kind = "tasks_overview"
"#,
    )
    .unwrap();

    let loaded = WorkspaceUiState::load_from_path(&path);

    assert!(loaded.quick_open_pinned_pages.is_empty());
    assert_eq!(
        loaded.quick_open_recent_targets,
        vec![RecentTarget::TasksOverview]
    );
}

#[test]
fn test_workspace_ui_state_pin_page_ignores_journals() {
    let mut state = WorkspaceUiState::default();
    state.pin_page(PageKey::from_name("2026_03_30"));
    assert!(state.quick_open_pinned_pages.is_empty());
}

#[test]
fn test_recent_target_from_view_target_excludes_journals() {
    let journal = ViewTarget::JournalStream;
    assert!(RecentTarget::from_view_target(&journal).is_none());

    let page = ViewTarget::SinglePage(PageKey::from_name("Project"));
    assert_eq!(
        RecentTarget::from_view_target(&page),
        Some(RecentTarget::Page {
            page_key: PageKey::from_name("Project")
        })
    );
}

#[test]
fn test_workspace_ui_state_path_is_under_workspace_dot_sinota() {
    let path = get_workspace_ui_state_path(Path::new("/tmp/example"));
    assert_eq!(path, Path::new("/tmp/example/.sinota/ui_state.toml"));
}

#[test]
fn test_workspace_ui_state_removes_recent_page_targets_by_key() {
    let mut state = WorkspaceUiState::default();
    state.record_recent_target(RecentTarget::TasksOverview);
    state.record_recent_target(RecentTarget::Page {
        page_key: PageKey::from_name("Beta"),
    });
    state.record_recent_target(RecentTarget::Page {
        page_key: PageKey::from_name("Alpha"),
    });

    let changed = state
        .remove_recent_page_targets(&[PageKey::from_name("Alpha"), PageKey::from_name("Gamma")]);

    assert!(changed);
    assert_eq!(
        state.quick_open_recent_targets,
        vec![
            RecentTarget::Page {
                page_key: PageKey::from_name("Beta"),
            },
            RecentTarget::TasksOverview,
        ]
    );
}
