//! Workspace format marker (`spec/97-workspace-management.md` §2.6).
//!
//! `.sinota/workspace.toml` records the data format version of a workspace.
//! Sinota supports exactly [`SUPPORTED_FORMAT_VERSION`]; there is no migration.

use std::io;
use std::path::{Path, PathBuf};

use crate::core::logging::LogLevel;

pub const SUPPORTED_FORMAT_VERSION: i64 = 1;

/// Result of classifying a workspace's format marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkerState {
    /// No marker file: an existing or new v1 workspace.
    Missing,
    /// `format_version = 1`.
    Supported,
    /// An integer greater than the supported version.
    Newer(i64),
    /// I/O error other than not-found, invalid TOML, missing key, wrong type
    /// or a value below 1. Holds a human-readable detail.
    Unreadable(String),
}

/// A workspace that must not be opened because of its format marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatRefusal {
    workspace: PathBuf,
    state: MarkerState,
}

impl FormatRefusal {
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn state(&self) -> &MarkerState {
        &self.state
    }

    /// Localised refusal message naming the workspace path, the found value
    /// or read error, and the supported version.
    pub fn message(&self) -> String {
        let path = self.workspace.display().to_string();
        let supported = SUPPORTED_FORMAT_VERSION;
        match &self.state {
            MarkerState::Newer(found) => rust_i18n::t!(
                "workspace_format.refused_newer",
                path = path,
                found = found,
                supported = supported
            )
            .to_string(),
            MarkerState::Unreadable(detail) => rust_i18n::t!(
                "workspace_format.refused_unreadable",
                path = path,
                error = detail,
                supported = supported
            )
            .to_string(),
            MarkerState::Missing | MarkerState::Supported => String::new(),
        }
    }
}

impl std::fmt::Display for FormatRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl std::error::Error for FormatRefusal {}

impl MarkerState {
    /// Returns the refusal for this state, or `None` when the workspace may
    /// be opened.
    pub fn refusal(self, workspace: &Path) -> Option<FormatRefusal> {
        match self {
            Self::Missing | Self::Supported => None,
            state @ (Self::Newer(_) | Self::Unreadable(_)) => Some(FormatRefusal {
                workspace: workspace.to_path_buf(),
                state,
            }),
        }
    }
}

pub fn marker_path(workspace: &Path) -> PathBuf {
    workspace.join(".sinota").join("workspace.toml")
}

/// Classifies marker file content.
pub fn classify_marker_text(text: &str) -> MarkerState {
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(error) => return MarkerState::Unreadable(format!("invalid TOML: {error}")),
    };
    match table.get("format_version") {
        None => MarkerState::Unreadable("format_version is missing".to_string()),
        Some(toml::Value::Integer(version)) => match *version {
            SUPPORTED_FORMAT_VERSION => MarkerState::Supported,
            version if version > SUPPORTED_FORMAT_VERSION => MarkerState::Newer(version),
            version => MarkerState::Unreadable(format!("format_version = {version} is below 1")),
        },
        Some(_) => MarkerState::Unreadable("format_version is not an integer".to_string()),
    }
}

/// Reads and classifies the marker of `workspace`. Never writes.
pub fn classify_marker(workspace: &Path) -> MarkerState {
    match std::fs::read_to_string(marker_path(workspace)) {
        Ok(text) => classify_marker_text(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => MarkerState::Missing,
        Err(error) => MarkerState::Unreadable(error.to_string()),
    }
}

/// Convenience: classify and return the refusal, if any.
pub fn check_marker(workspace: &Path) -> Option<FormatRefusal> {
    classify_marker(workspace).refusal(workspace)
}

/// Runs after the startup Git batch: classifies the marker again (Git may have
/// changed it), refuses a newer or unreadable one, and adds a missing one with
/// the staged write. A failed write is logged and does not block opening.
pub fn ensure_marker_after_startup_git(workspace: &Path) -> Result<(), FormatRefusal> {
    ensure_marker_with(workspace, |path, payload| {
        crate::core::persistence::write_markdown_file_atomically(path, payload)
    })
}

/// Test helper: every file under `root` (relative path to bytes), directories
/// as empty entries, so tests can assert that nothing was created or changed.
#[cfg(test)]
pub(crate) fn snapshot_tree(root: &Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut std::collections::BTreeMap<PathBuf, Option<Vec<u8>>>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            if path.is_dir() {
                out.insert(relative, None);
                walk(root, &path, out);
            } else {
                out.insert(relative, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, root, &mut out);
    out
}

pub(crate) fn ensure_marker_with<W>(workspace: &Path, write: W) -> Result<(), FormatRefusal>
where
    W: FnOnce(&Path, &[u8]) -> io::Result<()>,
{
    match classify_marker(workspace) {
        MarkerState::Supported => Ok(()),
        MarkerState::Missing => {
            let payload = format!("format_version = {SUPPORTED_FORMAT_VERSION}\n");
            if let Err(error) = write(&marker_path(workspace), payload.as_bytes()) {
                crate::log_event!(
                    LogLevel::Warn,
                    "WORKSPACE_MARKER_WRITE_FAILED",
                    "workspace" => workspace.display(),
                    "error" => error.to_string()
                );
            }
            Ok(())
        }
        state => Err(state
            .refusal(workspace)
            .expect("newer or unreadable state refuses")),
    }
}
