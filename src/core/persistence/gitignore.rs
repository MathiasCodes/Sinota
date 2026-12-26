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
/// When `enabled` is `false` or no `.gitignore` is present, every call to
/// `is_ignored` returns `false` (no filtering).
#[derive(Clone)]
pub struct WorkspaceGitignore {
    enabled: bool,
    /// The rules, with former ones after [`widen`](Self::widen). `None` filters
    /// nothing.
    rules: Option<Vec<Gitignore>>,
    /// Content of the file the last rules were read from, if there was one.
    content: Option<Vec<u8>>,
}

impl WorkspaceGitignore {
    /// Build a filter for the given workspace root.
    ///
    /// Reads `.gitignore` from `workspace_dir`. Returns a no-op filter if
    /// `enabled` is `false`, the file is absent, or it cannot be parsed.
    pub fn load(workspace_dir: &Path, enabled: bool) -> Self {
        let content = enabled
            .then(|| std::fs::read(workspace_dir.join(".gitignore")).ok())
            .flatten();
        Self {
            enabled,
            rules: enabled
                .then(|| read_rules(workspace_dir))
                .flatten()
                .map(|rules| vec![rules]),
            content,
        }
    }

    /// Take in the `.gitignore` as it is now, but keep the former rules: from
    /// now on only what all of them exclude is ignored. Returns whether the
    /// file has changed.
    pub fn widen(&mut self, workspace_dir: &Path) -> bool {
        if !self.enabled {
            return false;
        }
        let content = std::fs::read(workspace_dir.join(".gitignore")).ok();
        if content == self.content {
            return false;
        }
        self.content = content;
        match (&mut self.rules, read_rules(workspace_dir)) {
            (Some(rules), Some(current)) => rules.push(current),
            (rules, _) => *rules = None,
        }
        true
    }

    /// Returns `true` if `path` matches an ignore pattern in the workspace
    /// `.gitignore`. Pass `is_dir = true` when checking a directory.
    pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
        self.rules.as_ref().is_some_and(|rules| {
            rules
                .iter()
                .all(|rules| rules.matched(path, is_dir).is_ignore())
        })
    }
}

/// The rules in the `.gitignore` of `workspace_dir`, if there are any.
fn read_rules(workspace_dir: &Path) -> Option<Gitignore> {
    let gitignore_path = workspace_dir.join(".gitignore");
    if !gitignore_path.exists() {
        return None;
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
        Ok(gitignore) => Some(gitignore),
        Err(err) => {
            crate::log_event!(
                LogLevel::Warn,
                "GITIGNORE_BUILD_FAILED",
                "path" => gitignore_path.display(),
                "error" => err.to_string()
            );
            None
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

    #[test]
    fn widening_ignores_only_what_all_rules_exclude() {
        let ws = make_workspace(Some("old.md\nboth.md\n"));
        let ignored = |filter: &WorkspaceGitignore| {
            ["old.md", "both.md", "new.md"]
                .into_iter()
                .filter(|name| filter.is_ignored(&ws.path().join(name), false))
                .collect::<Vec<_>>()
        };
        let mut filter = WorkspaceGitignore::load(ws.path(), true);

        // Written again with the same content.
        fs::write(ws.path().join(".gitignore"), "old.md\nboth.md\n").unwrap();
        assert!(!filter.widen(ws.path()));
        assert_eq!(ignored(&filter), ["old.md", "both.md"]);

        fs::write(ws.path().join(".gitignore"), "both.md\nnew.md\n").unwrap();
        assert!(filter.widen(ws.path()));
        assert!(!filter.widen(ws.path()));
        assert_eq!(ignored(&filter), ["both.md"]);

        fs::remove_file(ws.path().join(".gitignore")).unwrap();
        assert!(filter.widen(ws.path()));
        assert!(ignored(&filter).is_empty());

        // Nothing was excluded in between, so every file may belong to a page.
        fs::write(ws.path().join(".gitignore"), "both.md\n").unwrap();
        assert!(filter.widen(ws.path()));
        assert!(ignored(&filter).is_empty());
    }

    #[test]
    fn widening_a_new_or_disabled_filter() {
        let ws = make_workspace(None);
        let mut filter = WorkspaceGitignore::load(ws.path(), true);
        let mut disabled = WorkspaceGitignore::load(ws.path(), false);
        fs::write(ws.path().join(".gitignore"), "secret.md\n").unwrap();

        assert!(filter.widen(ws.path()));
        assert!(!filter.is_ignored(&ws.path().join("secret.md"), false));
        assert!(!disabled.widen(ws.path()));
    }
}
