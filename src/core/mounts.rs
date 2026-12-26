use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;

use crate::core::config::expand_env_vars;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMount {
    pub alias: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MountConfigSignature {
    modified: Option<std::time::SystemTime>,
    size_bytes: u64,
}

#[derive(Debug, Clone)]
struct CachedMountsEntry {
    signature: MountConfigSignature,
    mounts: Vec<WorkspaceMount>,
}

fn mounts_cache() -> &'static Mutex<HashMap<PathBuf, CachedMountsEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedMountsEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountConfigError {
    ReadError {
        path: PathBuf,
        error: String,
    },
    ParseError {
        path: PathBuf,
        error: String,
    },
    InvalidAlias {
        alias: String,
    },
    MissingPath {
        alias: String,
    },
    PathDoesNotExist {
        alias: String,
        path: PathBuf,
    },
    PathNotDirectory {
        alias: String,
        path: PathBuf,
    },
    PathNotReadable {
        alias: String,
        path: PathBuf,
        error: String,
    },
    DuplicateCanonicalPath {
        alias_a: String,
        alias_b: String,
        path: PathBuf,
    },
    SelfMount {
        alias: String,
        path: PathBuf,
    },
}

impl std::fmt::Display for MountConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MountConfigError::ReadError { path, error } => {
                write!(f, "failed to read '{}': {}", path.display(), error)
            }
            MountConfigError::ParseError { path, error } => {
                write!(f, "failed to parse '{}': {}", path.display(), error)
            }
            MountConfigError::InvalidAlias { alias } => write!(
                f,
                "invalid mount alias '{}': only ASCII letters/digits, '_' and '-' are allowed",
                alias
            ),
            MountConfigError::MissingPath { alias } => {
                write!(f, "mount '{}' is missing a non-empty 'path'", alias)
            }
            MountConfigError::PathDoesNotExist { alias, path } => write!(
                f,
                "mount '{}' points to missing path '{}'",
                alias,
                path.display()
            ),
            MountConfigError::PathNotDirectory { alias, path } => write!(
                f,
                "mount '{}' points to non-directory '{}'",
                alias,
                path.display()
            ),
            MountConfigError::PathNotReadable { alias, path, error } => write!(
                f,
                "mount '{}' points to unreadable directory '{}': {}",
                alias,
                path.display(),
                error
            ),
            MountConfigError::DuplicateCanonicalPath {
                alias_a,
                alias_b,
                path,
            } => write!(
                f,
                "mounts '{}' and '{}' resolve to the same directory '{}'",
                alias_a,
                alias_b,
                path.display()
            ),
            MountConfigError::SelfMount { alias, path } => write!(
                f,
                "mount '{}' points to the active workspace root '{}'",
                alias,
                path.display()
            ),
        }
    }
}

impl std::error::Error for MountConfigError {}

#[derive(Debug, Deserialize)]
struct RawMountConfig {
    #[allow(dead_code)]
    version: Option<u32>,
    mounts: Option<toml::value::Table>,
}

pub fn load_workspace_mounts(
    workspace_dir: &Path,
) -> Result<Vec<WorkspaceMount>, MountConfigError> {
    let config_path = workspace_dir.join(".sinota").join("mounts.toml");
    if !config_path.exists() {
        return Ok(Vec::new());
    }

    let content =
        std::fs::read_to_string(&config_path).map_err(|error| MountConfigError::ReadError {
            path: config_path.clone(),
            error: error.to_string(),
        })?;

    load_workspace_mounts_from_content(workspace_dir, &config_path, &content)
}

pub fn load_workspace_mounts_cached(
    workspace_dir: &Path,
) -> Result<Vec<WorkspaceMount>, MountConfigError> {
    let workspace_key = std::fs::canonicalize(workspace_dir)
        .unwrap_or_else(|_| normalize_components(workspace_dir));
    let config_path = workspace_dir.join(".sinota").join("mounts.toml");
    let signature = mount_config_signature(&config_path);

    if let Some(entry) = mounts_cache()
        .lock()
        .expect("mount cache mutex poisoned")
        .get(&workspace_key)
        .cloned()
        && entry.signature == signature
    {
        return Ok(entry.mounts);
    }

    load_workspace_mounts_into_cache(workspace_dir)
}

/// [`load_workspace_mounts`], remembering the result for
/// [`load_workspace_mounts_cached`].
pub fn load_workspace_mounts_into_cache(
    workspace_dir: &Path,
) -> Result<Vec<WorkspaceMount>, MountConfigError> {
    let workspace_key = std::fs::canonicalize(workspace_dir)
        .unwrap_or_else(|_| normalize_components(workspace_dir));
    let config_path = workspace_dir.join(".sinota").join("mounts.toml");
    let signature = mount_config_signature(&config_path);
    let mounts = load_workspace_mounts(workspace_dir)?;
    mounts_cache()
        .lock()
        .expect("mount cache mutex poisoned")
        .insert(
            workspace_key,
            CachedMountsEntry {
                signature,
                mounts: mounts.clone(),
            },
        );
    Ok(mounts)
}

fn mount_config_signature(config_path: &Path) -> MountConfigSignature {
    match std::fs::metadata(config_path) {
        Ok(metadata) => MountConfigSignature {
            modified: metadata.modified().ok(),
            size_bytes: metadata.len(),
        },
        Err(_) => MountConfigSignature {
            modified: None,
            size_bytes: 0,
        },
    }
}

#[cfg(test)]
pub(crate) fn path_to_toml_string_for_tests(path: &Path) -> String {
    toml::Value::String(path.to_string_lossy().into_owned()).to_string()
}

fn load_workspace_mounts_from_content(
    workspace_dir: &Path,
    config_path: &Path,
    content: &str,
) -> Result<Vec<WorkspaceMount>, MountConfigError> {
    let raw: RawMountConfig =
        toml::from_str(content).map_err(|error| MountConfigError::ParseError {
            path: config_path.to_path_buf(),
            error: error.to_string(),
        })?;

    let workspace_canonical = std::fs::canonicalize(workspace_dir)
        .unwrap_or_else(|_| normalize_components(workspace_dir));

    let Some(mounts_table) = raw.mounts else {
        return Ok(Vec::new());
    };

    let mut result = Vec::new();
    let mut seen_paths: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_aliases = HashSet::new();

    for (alias, value) in mounts_table {
        validate_alias(&alias)?;
        if !seen_aliases.insert(alias.clone()) {
            return Err(MountConfigError::InvalidAlias { alias });
        }

        let path_value = value
            .get("path")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| MountConfigError::MissingPath {
                alias: alias.clone(),
            })?;

        if path_value.trim().is_empty() {
            return Err(MountConfigError::MissingPath { alias });
        }

        let resolved_path = resolve_mount_path(path_value, workspace_dir);
        if !resolved_path.exists() {
            return Err(MountConfigError::PathDoesNotExist {
                alias,
                path: resolved_path,
            });
        }
        if !resolved_path.is_dir() {
            return Err(MountConfigError::PathNotDirectory {
                alias,
                path: resolved_path,
            });
        }
        if let Err(error) = std::fs::read_dir(&resolved_path) {
            return Err(MountConfigError::PathNotReadable {
                alias,
                path: resolved_path,
                error: error.to_string(),
            });
        }

        let canonical_path = std::fs::canonicalize(&resolved_path)
            .unwrap_or_else(|_| normalize_components(&resolved_path));
        if canonical_path == workspace_canonical {
            return Err(MountConfigError::SelfMount {
                alias,
                path: canonical_path,
            });
        }

        if let Some((existing_alias, existing_path)) = seen_paths
            .iter()
            .find(|(_, existing_path)| *existing_path == canonical_path)
        {
            return Err(MountConfigError::DuplicateCanonicalPath {
                alias_a: existing_alias.clone(),
                alias_b: alias,
                path: existing_path.clone(),
            });
        }

        seen_paths.push((alias.clone(), canonical_path.clone()));
        result.push(WorkspaceMount {
            alias,
            path: canonical_path,
        });
    }

    result.sort_by(|a, b| a.alias.cmp(&b.alias));
    Ok(result)
}

fn validate_alias(alias: &str) -> Result<(), MountConfigError> {
    if alias.is_empty() {
        return Err(MountConfigError::InvalidAlias {
            alias: alias.to_string(),
        });
    }
    if alias
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        Ok(())
    } else {
        Err(MountConfigError::InvalidAlias {
            alias: alias.to_string(),
        })
    }
}

fn resolve_mount_path(path: &str, workspace_dir: &Path) -> PathBuf {
    let expanded_env = expand_env_vars(path);
    let expanded_home = expand_home_shorthand(&expanded_env);
    let path = PathBuf::from(expanded_home);

    if path.is_absolute() {
        normalize_components(&path)
    } else {
        normalize_components(&workspace_dir.join(path))
    }
}

fn expand_home_shorthand(path_str: &str) -> String {
    #[cfg(not(target_os = "windows"))]
    {
        if path_str == "~" {
            if let Ok(home) = std::env::var("HOME") {
                return home;
            }
        } else if let Some(suffix) = path_str.strip_prefix("~/")
            && let Ok(home) = std::env::var("HOME")
        {
            return PathBuf::from(home)
                .join(suffix)
                .to_string_lossy()
                .into_owned();
        }
    }

    path_str.to_string()
}

fn normalize_components(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                normalized.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_os = "windows"))]
    use crate::core::env_test_support::EnvGuard;
    use std::thread;
    use std::time::Duration;

    fn write_mounts(workspace: &Path, content: &str) {
        let config_path = workspace.join(".sinota").join("mounts.toml");
        std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        std::fs::write(config_path, content).unwrap();
    }

    #[test]
    fn missing_mount_file_means_no_mounts() {
        let workspace = tempfile::tempdir().unwrap();
        let mounts = load_workspace_mounts(workspace.path()).unwrap();
        assert!(mounts.is_empty());
    }

    #[test]
    fn test_path_to_toml_string_escapes_backslashes_and_quotes() {
        let path = Path::new(r#"C:\Users\Test "quoted"\Mount"#);

        let encoded = path_to_toml_string_for_tests(path);
        let parsed: toml::Value = toml::from_str(&format!("path = {encoded}")).unwrap();
        let expected = path.to_string_lossy();

        assert_eq!(parsed["path"].as_str(), Some(expected.as_ref()));
    }

    #[test]
    fn valid_aliases_and_relative_path_are_loaded() {
        let workspace = tempfile::tempdir().unwrap();
        let rel_target = workspace.path().join("shared");
        std::fs::create_dir_all(&rel_target).unwrap();
        write_mounts(
            workspace.path(),
            r#"
version = 1

[mounts.kb_1-team]
path = "shared"
"#,
        );

        let mounts = load_workspace_mounts(workspace.path()).unwrap();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].alias, "kb_1-team");
        assert_eq!(mounts[0].path, std::fs::canonicalize(rel_target).unwrap());
    }

    #[test]
    fn invalid_alias_is_rejected() {
        let workspace = tempfile::tempdir().unwrap();
        let target = workspace.path().join("shared");
        std::fs::create_dir_all(&target).unwrap();
        write_mounts(
            workspace.path(),
            r#"
[mounts."bad alias"]
path = "shared"
"#,
        );

        let error = load_workspace_mounts(workspace.path()).unwrap_err();
        assert!(matches!(error, MountConfigError::InvalidAlias { .. }));
    }

    #[test]
    fn missing_path_is_rejected() {
        let workspace = tempfile::tempdir().unwrap();
        write_mounts(
            workspace.path(),
            r#"
[mounts.kb]
label = "x"
"#,
        );

        let error = load_workspace_mounts(workspace.path()).unwrap_err();
        assert!(matches!(error, MountConfigError::MissingPath { .. }));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn home_shorthand_is_resolved() {
        let workspace = tempfile::tempdir().unwrap();
        let fake_home = tempfile::tempdir().unwrap();
        let home_target = fake_home.path().join("mounted");
        std::fs::create_dir_all(&home_target).unwrap();

        let _env_guard = EnvGuard::set([("HOME", fake_home.path())]);
        write_mounts(
            workspace.path(),
            r#"
[mounts.kb]
path = "~/mounted"
"#,
        );

        let mounts = load_workspace_mounts(workspace.path()).unwrap();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].path, std::fs::canonicalize(home_target).unwrap());
    }

    #[test]
    fn duplicate_canonical_paths_are_rejected() {
        let workspace = tempfile::tempdir().unwrap();
        let shared = workspace.path().join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        write_mounts(
            workspace.path(),
            r#"
[mounts.kb]
path = "shared"

[mounts.team]
path = "./shared"
"#,
        );

        let error = load_workspace_mounts(workspace.path()).unwrap_err();
        assert!(matches!(
            error,
            MountConfigError::DuplicateCanonicalPath { .. }
        ));
    }

    #[test]
    fn self_mount_is_rejected() {
        let workspace = tempfile::tempdir().unwrap();
        write_mounts(
            workspace.path(),
            r#"
[mounts.selfref]
path = "."
"#,
        );

        let error = load_workspace_mounts(workspace.path()).unwrap_err();
        assert!(matches!(error, MountConfigError::SelfMount { .. }));
    }

    #[test]
    fn cached_mounts_reload_after_config_change() {
        let workspace = tempfile::tempdir().unwrap();
        let a = workspace.path().join("a");
        let b = workspace.path().join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();

        write_mounts(
            workspace.path(),
            r#"
[mounts.kb]
path = "a"
"#,
        );

        let first = load_workspace_mounts_cached(workspace.path()).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].alias, "kb");
        assert_eq!(first[0].path, std::fs::canonicalize(&a).unwrap());

        // Ensure metadata timestamp can advance on fast filesystems.
        thread::sleep(Duration::from_millis(5));
        write_mounts(
            workspace.path(),
            r#"
[mounts.team]
path = "b"
"#,
        );

        let second = load_workspace_mounts_cached(workspace.path()).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].alias, "team");
        assert_eq!(second[0].path, std::fs::canonicalize(&b).unwrap());
    }

    #[test]
    fn cached_mounts_are_isolated_per_workspace() {
        let ws_a = tempfile::tempdir().unwrap();
        let ws_b = tempfile::tempdir().unwrap();
        let target_a = ws_a.path().join("shared_a");
        let target_b = ws_b.path().join("shared_b");
        std::fs::create_dir_all(&target_a).unwrap();
        std::fs::create_dir_all(&target_b).unwrap();

        write_mounts(
            ws_a.path(),
            r#"
[mounts.a]
path = "shared_a"
"#,
        );
        write_mounts(
            ws_b.path(),
            r#"
[mounts.b]
path = "shared_b"
"#,
        );

        let mounts_a = load_workspace_mounts_cached(ws_a.path()).unwrap();
        let mounts_b = load_workspace_mounts_cached(ws_b.path()).unwrap();

        assert_eq!(mounts_a.len(), 1);
        assert_eq!(mounts_b.len(), 1);
        assert_eq!(mounts_a[0].alias, "a");
        assert_eq!(mounts_b[0].alias, "b");
        assert_ne!(mounts_a[0].path, mounts_b[0].path);
    }
}
