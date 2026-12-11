use std::path::{Path, PathBuf};

use super::super::*;

#[test]
fn test_workspace_state_missing_file_returns_default() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("workspaces.toml");

    let state = workspace_state::WorkspaceState::load_from_path(&path);

    assert_eq!(state.version, 1);
    assert!(state.last_opened.is_none());
    assert!(state.recent.is_empty());
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_workspace_state_save_and_load_round_trip() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("workspaces.toml");

    let mut state = workspace_state::WorkspaceState::default();
    state.record_opened(Path::new("notes"));
    state.record_opened(Path::new("/tmp/sinota"));

    state.save_to_path(&path).unwrap();
    let loaded = workspace_state::WorkspaceState::load_from_path(&path);

    assert_eq!(loaded.version, 1);
    assert_eq!(loaded.last_opened, Some(PathBuf::from("/tmp/sinota")));
    assert_eq!(loaded.recent.len(), 2);
    assert_eq!(loaded.recent[0], PathBuf::from("/tmp/sinota"));

    let cwd = std::env::current_dir().unwrap();
    let expected_notes = cwd.join("notes");
    assert_eq!(loaded.recent[1], expected_notes);
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_workspace_state_recent_dedup_and_order() {
    let mut state = workspace_state::WorkspaceState {
        recent: vec![
            PathBuf::from("/tmp/alpha"),
            PathBuf::from("/tmp/beta"),
            PathBuf::from("/tmp/alpha"),
        ],
        ..Default::default()
    };

    state.record_opened(Path::new("/tmp/beta"));

    assert_eq!(state.recent.len(), 2);
    assert_eq!(state.recent[0], PathBuf::from("/tmp/beta"));
    assert_eq!(state.recent[1], PathBuf::from("/tmp/alpha"));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_workspace_state_remove_recent_removes_entry_without_promoting_last_opened() {
    let mut state = workspace_state::WorkspaceState {
        last_opened: Some(PathBuf::from("/tmp/alpha")),
        recent: vec![PathBuf::from("/tmp/alpha"), PathBuf::from("/tmp/beta")],
        ..Default::default()
    };

    let removed = state.remove_recent(Path::new("/tmp/alpha"));

    assert!(removed);
    assert_eq!(state.last_opened, None);
    assert_eq!(state.recent, vec![PathBuf::from("/tmp/beta")]);
}

#[test]
fn test_workspace_state_remove_recent_keeps_other_last_opened() {
    let mut state = workspace_state::WorkspaceState {
        last_opened: Some(PathBuf::from("/tmp/alpha")),
        recent: vec![PathBuf::from("/tmp/alpha"), PathBuf::from("/tmp/beta")],
        ..Default::default()
    };

    let removed = state.remove_recent(Path::new("/tmp/beta"));

    assert!(removed);
    assert_eq!(state.last_opened, Some(PathBuf::from("/tmp/alpha")));
    assert_eq!(state.recent, vec![PathBuf::from("/tmp/alpha")]);
}

#[test]
fn test_workspace_state_path_matches_config_directory() {
    let config_path = config::get_global_config_path();
    let state_path = workspace_state::get_workspace_state_path();

    assert_eq!(
        config_path.parent().map(|p| p.to_path_buf()),
        state_path.parent().map(|p| p.to_path_buf())
    );
    assert_eq!(state_path.file_name().unwrap(), "workspaces.toml");
}

#[test]
fn test_workspace_state_invalid_toml_returns_default() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("workspaces.toml");

    // Write invalid TOML
    std::fs::write(&path, "invalid toml content [[[").unwrap();

    let state = workspace_state::WorkspaceState::load_from_path(&path);

    assert_eq!(state.version, 1);
    assert!(state.last_opened.is_none());
    assert!(state.recent.is_empty());
}

#[test]
fn test_workspace_state_wrong_version_returns_default() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir.path().join("workspaces.toml");

    // Write state with wrong version
    let wrong_version = r#"
version = 999
last_opened = "/tmp/test"
recent = []
"#;
    std::fs::write(&path, wrong_version).unwrap();

    let state = workspace_state::WorkspaceState::load_from_path(&path);

    assert_eq!(state.version, 1);
    assert!(state.last_opened.is_none());
    assert!(state.recent.is_empty());
}

#[test]
fn test_workspace_state_save_creates_parent_directory() {
    let temp_dir = tempfile::tempdir().unwrap();
    let path = temp_dir
        .path()
        .join("nested")
        .join("dir")
        .join("workspaces.toml");

    let state = workspace_state::WorkspaceState::default();
    let result = state.save_to_path(&path);

    assert!(result.is_ok(), "Should create parent directories");
    assert!(path.exists(), "File should exist");
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_workspace_state_empty_recent_list() {
    let mut state = workspace_state::WorkspaceState::default();

    // Record first workspace
    state.record_opened(Path::new("/tmp/first"));

    assert_eq!(state.recent.len(), 1);
    assert_eq!(state.recent[0], PathBuf::from("/tmp/first"));
    assert_eq!(state.last_opened, Some(PathBuf::from("/tmp/first")));
}

#[test]
fn test_workspace_name_normal_path() {
    let path = Path::new("/home/user/my-workspace");
    let name = workspace_state::workspace_name(path);
    assert_eq!(name, "my-workspace");
}

#[test]
fn test_workspace_name_with_slashes() {
    let path = Path::new("/home/user/work/space");
    let name = workspace_state::workspace_name(path);
    // Slashes are removed
    assert_eq!(name, "space");
}

#[test]
fn test_workspace_name_empty_returns_default() {
    let path = Path::new("");
    let name = workspace_state::workspace_name(path);
    assert_eq!(name, "Sinota");
}

#[test]
fn test_resolve_workspace_dir_with_last_opened() {
    let state = workspace_state::WorkspaceState {
        last_opened: Some(PathBuf::from("/tmp/workspace")),
        ..Default::default()
    };

    let resolved = workspace_state::resolve_workspace_dir(&state);
    assert_eq!(resolved, PathBuf::from("/tmp/workspace"));
}

#[test]
fn test_resolve_workspace_dir_without_last_opened() {
    let state = workspace_state::WorkspaceState::default();

    let resolved = workspace_state::resolve_workspace_dir(&state);
    let default = workspace_state::default_workspace_dir();
    assert_eq!(resolved, default);
}

#[test]
fn test_default_workspace_dir_uses_home() {
    let default = workspace_state::default_workspace_dir();

    // Should contain "sinota" in the path
    assert!(default.to_string_lossy().contains("sinota"));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_normalize_workspace_path_absolute() {
    let path = Path::new("/tmp/workspace");
    let normalized = workspace_state::normalize_workspace_path(path);
    assert_eq!(normalized, PathBuf::from("/tmp/workspace"));
}

#[test]
fn test_normalize_workspace_path_relative() {
    let path = Path::new("workspace");
    let normalized = workspace_state::normalize_workspace_path(path);

    // Should be absolute after normalization
    assert!(normalized.is_absolute());
    assert!(normalized.to_string_lossy().ends_with("workspace"));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_normalize_workspace_path_with_parent_dir() {
    let path = Path::new("/tmp/foo/../workspace");
    let normalized = workspace_state::normalize_workspace_path(path);
    assert_eq!(normalized, PathBuf::from("/tmp/workspace"));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_normalize_workspace_path_with_current_dir() {
    let path = Path::new("/tmp/./workspace");
    let normalized = workspace_state::normalize_workspace_path(path);
    assert_eq!(normalized, PathBuf::from("/tmp/workspace"));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn test_normalize_workspace_path_expands_home_shorthand() {
    let home = std::env::var("HOME").expect("HOME should be set on unix-like systems");
    let normalized = workspace_state::normalize_workspace_path(Path::new("~/workspace"));
    assert_eq!(normalized, PathBuf::from(home).join("workspace"));
}
