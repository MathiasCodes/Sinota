// Unit tests for .gitignore management

use std::fs;

use tempfile::TempDir;

use super::gitignore::{GitignoreResult, ensure_gitignore};

fn create_temp_workspace() -> TempDir {
    TempDir::new().expect("Failed to create temp directory")
}

#[test]
fn test_ensure_gitignore_creates_new_file() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Ensure file doesn't exist
    assert!(!gitignore_path.exists());

    // Run ensure_gitignore
    let result = ensure_gitignore(workspace.path());

    // Verify result
    assert_eq!(result, GitignoreResult::Created);

    // Verify file was created with correct content
    assert!(gitignore_path.exists());
    let content = fs::read_to_string(&gitignore_path).unwrap();
    assert!(content.contains("# Sinota internal files (auto-managed)"));
    assert!(content.contains(".sinota/recovery/"));
    assert!(content.contains(".sinota/log/"));
    assert!(content.contains(".sinota/ui_state.toml"));
}

#[test]
fn test_ensure_gitignore_updates_existing_file_without_entries() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Create existing .gitignore with other content
    fs::write(&gitignore_path, "*.log\nnode_modules/\n").unwrap();

    // Run ensure_gitignore
    let result = ensure_gitignore(workspace.path());

    // Verify result
    match result {
        GitignoreResult::Updated { added_entries } => {
            assert!(added_entries.contains(&".sinota/recovery/".to_string()));
            assert!(added_entries.contains(&".sinota/log/".to_string()));
            assert!(added_entries.contains(&".sinota/ui_state.toml".to_string()));
        }
        _ => panic!("Expected Updated result, got {:?}", result),
    }

    // Verify content
    let content = fs::read_to_string(&gitignore_path).unwrap();
    // Original content preserved
    assert!(content.contains("*.log"));
    assert!(content.contains("node_modules/"));
    // New entries added
    assert!(content.contains(".sinota/recovery/"));
    assert!(content.contains(".sinota/log/"));
    assert!(content.contains(".sinota/ui_state.toml"));
    assert!(content.contains("# Sinota internal files (auto-managed)"));
}

#[test]
fn test_ensure_gitignore_already_complete() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Create .gitignore with Sinota entries already present
    fs::write(
        &gitignore_path,
        "*.log\n.sinota/recovery/\n.sinota/log/\n.sinota/ui_state.toml\n",
    )
    .unwrap();

    // Run ensure_gitignore
    let result = ensure_gitignore(workspace.path());

    // Verify result
    assert_eq!(result, GitignoreResult::AlreadyComplete);

    // Verify content unchanged (no duplicate entries)
    let content = fs::read_to_string(&gitignore_path).unwrap();
    assert_eq!(content.matches(".sinota/recovery/").count(), 1);
    assert_eq!(content.matches(".sinota/log/").count(), 1);
    assert_eq!(content.matches(".sinota/ui_state.toml").count(), 1);
}

#[test]
fn test_ensure_gitignore_adds_only_missing_entries() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Create .gitignore with partial Sinota entries
    fs::write(&gitignore_path, "*.log\n.sinota/recovery/\n").unwrap();

    // Run ensure_gitignore
    let result = ensure_gitignore(workspace.path());

    // Verify result - log/ and ui_state.toml were added
    match result {
        GitignoreResult::Updated { added_entries } => {
            assert!(!added_entries.contains(&".sinota/recovery/".to_string()));
            assert!(added_entries.contains(&".sinota/log/".to_string()));
            assert!(added_entries.contains(&".sinota/ui_state.toml".to_string()));
            assert_eq!(added_entries.len(), 2);
        }
        _ => panic!("Expected Updated result, got {:?}", result),
    }

    // Verify content
    let content = fs::read_to_string(&gitignore_path).unwrap();
    assert_eq!(content.matches(".sinota/recovery/").count(), 1);
    assert!(content.contains(".sinota/log/"));
    assert!(content.contains(".sinota/ui_state.toml"));
}

#[test]
fn test_ensure_gitignore_handles_file_without_trailing_newline() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Create .gitignore without trailing newline
    fs::write(&gitignore_path, "*.log").unwrap();

    // Run ensure_gitignore
    let result = ensure_gitignore(workspace.path());

    // Verify it updated
    assert!(matches!(result, GitignoreResult::Updated { .. }));

    // Verify content is properly formatted with newlines
    let content = fs::read_to_string(&gitignore_path).unwrap();
    assert!(content.contains("*.log\n"));
    assert!(content.contains(".sinota/recovery/"));
}

#[test]
fn test_ensure_gitignore_preserves_existing_formatting() {
    let workspace = create_temp_workspace();
    let gitignore_path = workspace.path().join(".gitignore");

    // Create .gitignore with specific formatting
    let original = "# Project ignores\n*.log\n\n# Build outputs\ntarget/\n";
    fs::write(&gitignore_path, original).unwrap();

    // Run ensure_gitignore
    let _ = ensure_gitignore(workspace.path());

    // Verify original content is preserved
    let content = fs::read_to_string(&gitignore_path).unwrap();
    assert!(content.starts_with(original));
}
