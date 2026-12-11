// .gitignore management for Sinota internal files
//
// Automatically ensures that Sinota internal files are excluded from Git to
// prevent race conditions during git add and avoid user-local UI-state churn.

use std::fs;
use std::io;
use std::path::Path;

use crate::core::logging::LogLevel;

/// Required .gitignore entries for Sinota internal files
const SINOTA_GITIGNORE_ENTRIES: &[&str] =
    &[".sinota/recovery/", ".sinota/log/", ".sinota/ui_state.toml"];

/// Header comment for Sinota entries
const SINOTA_GITIGNORE_HEADER: &str = "# Sinota internal files (auto-managed)";

/// Result of the ensure_gitignore operation
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitignoreResult {
    /// .gitignore was created with Sinota entries
    Created,
    /// .gitignore was updated with missing Sinota entries
    Updated { added_entries: Vec<String> },
    /// .gitignore already contains all required entries
    AlreadyComplete,
    /// Error occurred while processing .gitignore
    Error(String),
}

/// Ensure .gitignore contains required Sinota entries
///
/// Behavior:
/// 1. If .gitignore does not exist: Create it with Sinota entries
/// 2. If .gitignore exists: Append missing entries (preserving existing content)
///
/// # Arguments
/// * `workspace_dir` - Path to the workspace directory (Git repository root)
///
/// # Returns
/// * `GitignoreResult` indicating what action was taken
pub fn ensure_gitignore(workspace_dir: &Path) -> GitignoreResult {
    let gitignore_path = workspace_dir.join(".gitignore");

    if !gitignore_path.exists() {
        // Create new .gitignore with Sinota entries
        match create_gitignore(&gitignore_path) {
            Ok(()) => {
                crate::log_event!(
                    LogLevel::Info,
                    "GITIGNORE_CREATED",
                    "path" => gitignore_path.display()
                );
                GitignoreResult::Created
            }
            Err(e) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "GITIGNORE_CREATE_FAILED",
                    "path" => gitignore_path.display(),
                    "error" => e.to_string()
                );
                GitignoreResult::Error(e.to_string())
            }
        }
    } else {
        // Update existing .gitignore with missing entries
        match update_gitignore(&gitignore_path) {
            Ok(added) if added.is_empty() => GitignoreResult::AlreadyComplete,
            Ok(added) => {
                crate::log_event!(
                    LogLevel::Info,
                    "GITIGNORE_UPDATED",
                    "path" => gitignore_path.display(),
                    "added" => added.join(", ")
                );
                GitignoreResult::Updated {
                    added_entries: added,
                }
            }
            Err(e) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "GITIGNORE_UPDATE_FAILED",
                    "path" => gitignore_path.display(),
                    "error" => e.to_string()
                );
                GitignoreResult::Error(e.to_string())
            }
        }
    }
}

/// Create new .gitignore with Sinota entries
fn create_gitignore(path: &Path) -> io::Result<()> {
    let mut content = String::new();
    content.push_str(SINOTA_GITIGNORE_HEADER);
    content.push('\n');
    for entry in SINOTA_GITIGNORE_ENTRIES {
        content.push_str(entry);
        content.push('\n');
    }
    fs::write(path, content)
}

/// Update existing .gitignore with missing Sinota entries
///
/// Returns a list of entries that were added (empty if all present)
fn update_gitignore(path: &Path) -> io::Result<Vec<String>> {
    let content = fs::read_to_string(path)?;

    // Check which entries are missing
    let missing: Vec<&str> = SINOTA_GITIGNORE_ENTRIES
        .iter()
        .filter(|entry| !content.lines().any(|line| line.trim() == **entry))
        .copied()
        .collect();

    if missing.is_empty() {
        return Ok(Vec::new());
    }

    // Build append content
    let mut append = String::new();

    // Add blank line separator if content doesn't end with newline
    if !content.ends_with('\n') {
        append.push('\n');
    }
    append.push('\n'); // Blank line before Sinota section

    append.push_str(SINOTA_GITIGNORE_HEADER);
    append.push('\n');
    for entry in &missing {
        append.push_str(entry);
        append.push('\n');
    }

    // Append to file
    let new_content = format!("{}{}", content, append);
    fs::write(path, new_content)?;

    Ok(missing.iter().map(|s| s.to_string()).collect())
}
