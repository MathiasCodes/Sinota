use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::core::config::{expand_env_vars, get_global_config_path};

const WORKSPACE_STATE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceState {
    pub version: u32,
    pub last_opened: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            version: WORKSPACE_STATE_VERSION,
            last_opened: None,
            recent: Vec::new(),
        }
    }
}

impl WorkspaceState {
    pub fn load_from_path(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }

        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(_) => return Self::default(),
        };

        let mut state: WorkspaceState = match toml::from_str(&contents) {
            Ok(state) => state,
            Err(_) => return Self::default(),
        };

        if state.version != WORKSPACE_STATE_VERSION {
            return Self::default();
        }

        state.normalize();
        state
    }

    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut normalized = self.clone();
        normalized.normalize();

        let contents = toml::to_string_pretty(&normalized).map_err(io::Error::other)?;
        fs::write(path, contents)
    }

    pub fn record_opened(&mut self, path: &Path) {
        let normalized = normalize_path(path);
        self.last_opened = Some(normalized.clone());

        let mut recent = Vec::with_capacity(self.recent.len() + 1);
        let mut seen = HashSet::new();

        seen.insert(normalized.clone());
        recent.push(normalized);

        for entry in self.recent.drain(..) {
            let normalized_entry = normalize_path(&entry);
            if seen.insert(normalized_entry.clone()) {
                recent.push(normalized_entry);
            }
        }

        self.recent = recent;
    }

    pub fn remove_recent(&mut self, path: &Path) -> bool {
        let normalized = normalize_path(path);
        let previous_len = self.recent.len();
        self.recent
            .retain(|entry| normalize_path(entry) != normalized);

        if self.last_opened.as_ref() == Some(&normalized) {
            self.last_opened = None;
        }

        previous_len != self.recent.len()
    }

    fn normalize(&mut self) {
        self.last_opened = self.last_opened.as_ref().map(|path| normalize_path(path));
        self.recent = normalize_recent_list(std::mem::take(&mut self.recent));
    }
}

pub fn get_workspace_state_path() -> PathBuf {
    let config_path = get_global_config_path();
    match config_path.parent() {
        Some(parent) => parent.join("workspaces.toml"),
        None => PathBuf::from("workspaces.toml"),
    }
}

pub fn default_workspace_dir() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join("sinota");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(userprofile) = std::env::var("USERPROFILE") {
            return PathBuf::from(userprofile).join("sinota");
        }
    }

    PathBuf::from("./sinota")
}

pub fn workspace_name(workspace_dir: &Path) -> String {
    let name = workspace_dir
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let sanitized = name.replace(['/', '\\'], "");
    if sanitized.is_empty() {
        "Sinota".to_string()
    } else {
        sanitized
    }
}

pub fn resolve_workspace_dir(state: &WorkspaceState) -> PathBuf {
    state
        .last_opened
        .clone()
        .unwrap_or_else(default_workspace_dir)
}

pub fn normalize_workspace_path(path: &Path) -> PathBuf {
    normalize_path(path)
}

fn normalize_recent_list(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();

    for path in paths {
        let normalized = normalize_path(&path);
        if seen.insert(normalized.clone()) {
            result.push(normalized);
        }
    }

    result
}

fn normalize_path(path: &Path) -> PathBuf {
    let expanded = expand_env_vars(&path.to_string_lossy());
    let expanded = expand_home_shorthand(&expanded);
    let mut resolved = PathBuf::from(expanded);

    if resolved.is_relative()
        && let Ok(cwd) = std::env::current_dir()
    {
        resolved = cwd.join(resolved);
    }

    normalize_components(resolved)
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

fn normalize_components(path: PathBuf) -> PathBuf {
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
