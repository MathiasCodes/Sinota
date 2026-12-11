// Gitignore-aware file filter for workspace file discovery (Initiative 143).
//
// `WorkspaceGitignore` wraps the `ignore` crate's `Gitignore` type and provides
// a simple `is_ignored(path, is_dir) -> bool` interface. When disabled, or when
// no `.gitignore` file exists at the workspace root, it is a no-op.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::Path;

use crate::core::logging::LogLevel;

/// Filter for workspace files based on the workspace-root `.gitignore`.
///
/// Built once per workspace load/switch, reused for both the initial scan
/// and the live file-watcher background thread.
///
/// When `enabled` is `false` or no `.gitignore` is present, every call to
/// `is_ignored` returns `false` (no filtering).
#[derive(Clone)]
pub struct WorkspaceGitignore {
    inner: Option<Gitignore>,
}

impl WorkspaceGitignore {
    /// Build a filter for the given workspace root.
    ///
    /// Reads `.gitignore` from `workspace_dir`. Returns a no-op filter if
    /// `enabled` is `false`, the file is absent, or it cannot be parsed.
    pub fn load(workspace_dir: &Path, enabled: bool) -> Self {
        if !enabled {
            return Self { inner: None };
        }

        let gitignore_path = workspace_dir.join(".gitignore");
        if !gitignore_path.exists() {
            return Self { inner: None };
        }

        let mut builder = GitignoreBuilder::new(workspace_dir);
        if let Some(err) = builder.add(&gitignore_path) {
            crate::log_event!(
                LogLevel::Warn,
                "GITIGNORE_PARSE_WARN",
                "path" => gitignore_path.display(),
                "error" => err.to_string()
            );
        }

        match builder.build() {
            Ok(gitignore) => Self {
                inner: Some(gitignore),
            },
            Err(err) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "GITIGNORE_BUILD_FAILED",
                    "path" => gitignore_path.display(),
                    "error" => err.to_string()
                );
                Self { inner: None }
            }
        }
    }

    /// Returns `true` if `path` matches an ignore pattern in the workspace
    /// `.gitignore`. Pass `is_dir = true` when checking a directory.
    pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
        match &self.inner {
            None => false,
            Some(gitignore) => gitignore.matched(path, is_dir).is_ignore(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn make_workspace(gitignore_content: Option<&str>) -> TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        if let Some(content) = gitignore_content {
            fs::write(dir.path().join(".gitignore"), content).expect("write .gitignore");
        }
        dir
    }

    #[test]
    fn no_op_when_disabled() {
        let ws = make_workspace(Some("secret.md\n"));
        let filter = WorkspaceGitignore::load(ws.path(), false);
        assert!(!filter.is_ignored(&ws.path().join("secret.md"), false));
    }

    #[test]
    fn no_op_when_gitignore_absent() {
        let ws = make_workspace(None);
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(!filter.is_ignored(&ws.path().join("anything.md"), false));
    }

    #[test]
    fn ignores_matching_file() {
        let ws = make_workspace(Some("secret.md\n"));
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(filter.is_ignored(&ws.path().join("secret.md"), false));
    }

    #[test]
    fn passes_non_matching_file() {
        let ws = make_workspace(Some("secret.md\n"));
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(!filter.is_ignored(&ws.path().join("public.md"), false));
    }

    #[test]
    fn ignores_matching_directory() {
        let ws = make_workspace(Some("build/\n"));
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(filter.is_ignored(&ws.path().join("build"), true));
    }

    #[test]
    fn passes_non_matching_directory() {
        let ws = make_workspace(Some("build/\n"));
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(!filter.is_ignored(&ws.path().join("src"), true));
    }

    #[test]
    fn glob_pattern_matches_extension() {
        let ws = make_workspace(Some("*.tmp\n"));
        let filter = WorkspaceGitignore::load(ws.path(), true);
        assert!(filter.is_ignored(&ws.path().join("draft.tmp"), false));
        assert!(!filter.is_ignored(&ws.path().join("draft.md"), false));
    }
}
