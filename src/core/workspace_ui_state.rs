use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use toml::Value;

use crate::core::document::PageKey;
use crate::core::view_state::ViewTarget;

const WORKSPACE_UI_STATE_VERSION: u32 = 1;
const RECENT_TARGET_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceUiState {
    pub version: u32,
    #[serde(default)]
    pub quick_open_pinned_pages: Vec<PageKey>,
    #[serde(default)]
    pub quick_open_recent_targets: Vec<RecentTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecentTarget {
    Page {
        page_key: PageKey,
    },
    TasksOverview,
    NamespaceTarget {
        namespace_key: PageKey,
    },
    TagTarget {
        tag_key: String,
    },
    PropertyKeyTarget {
        property_key: String,
    },
    PropertyValueTarget {
        property_key: String,
        property_value: String,
    },
}

impl Default for WorkspaceUiState {
    fn default() -> Self {
        Self {
            version: WORKSPACE_UI_STATE_VERSION,
            quick_open_pinned_pages: Vec::new(),
            quick_open_recent_targets: Vec::new(),
        }
    }
}

impl WorkspaceUiState {
    pub fn load(workspace_dir: &Path) -> Self {
        Self::load_from_path(&get_workspace_ui_state_path(workspace_dir))
    }

    pub fn load_from_path(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }

        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(_) => return Self::default(),
        };

        let value: Value = match toml::from_str(&contents) {
            Ok(value) => value,
            Err(_) => return Self::default(),
        };

        let table = match value {
            Value::Table(table) => table,
            _ => return Self::default(),
        };

        let version = match table.get("version").and_then(Value::as_integer) {
            Some(version) if version == WORKSPACE_UI_STATE_VERSION as i64 => {
                WORKSPACE_UI_STATE_VERSION
            }
            _ => return Self::default(),
        };

        let mut state = WorkspaceUiState {
            version,
            quick_open_pinned_pages: parse_section_or_default(table.get("quick_open_pinned_pages")),
            quick_open_recent_targets: parse_section_or_default(
                table.get("quick_open_recent_targets"),
            ),
        };

        if state.version != WORKSPACE_UI_STATE_VERSION {
            return Self::default();
        }

        state.normalize();
        state
    }

    pub fn save(&self, workspace_dir: &Path) -> io::Result<()> {
        self.save_to_path(&get_workspace_ui_state_path(workspace_dir))
    }

    /// Write the state to `path`, whose folder is never created here.
    ///
    /// While that folder is missing (e.g. with a disconnected drive), nothing
    /// is written and no error is returned.
    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        let mut normalized = self.clone();
        normalized.normalize();
        let contents = toml::to_string_pretty(&normalized).map_err(io::Error::other)?;
        match fs::write(path, contents) {
            Err(_) if matches!(path.parent().map(Path::try_exists), Some(Ok(false))) => Ok(()),
            result => result,
        }
    }

    pub fn record_recent_target(&mut self, target: RecentTarget) {
        self.quick_open_recent_targets
            .retain(|existing| existing != &target);
        self.quick_open_recent_targets.insert(0, target);
        self.quick_open_recent_targets.truncate(RECENT_TARGET_LIMIT);
    }

    pub fn remove_recent_page_targets(&mut self, page_keys: &[PageKey]) -> bool {
        let original_len = self.quick_open_recent_targets.len();
        self.quick_open_recent_targets.retain(|target| {
            !matches!(
                target,
                RecentTarget::Page { page_key } if page_keys.contains(page_key)
            )
        });
        original_len != self.quick_open_recent_targets.len()
    }

    pub fn pin_page(&mut self, page_key: PageKey) {
        if page_key.is_journal() {
            return;
        }
        self.quick_open_pinned_pages
            .retain(|existing| existing != &page_key);
        self.quick_open_pinned_pages.insert(0, page_key);
        self.quick_open_pinned_pages.truncate(RECENT_TARGET_LIMIT);
    }

    pub fn unpin_page(&mut self, page_key: &PageKey) {
        self.quick_open_pinned_pages
            .retain(|existing| existing != page_key);
    }

    fn normalize(&mut self) {
        let mut deduped_pins = Vec::with_capacity(self.quick_open_pinned_pages.len());
        for page_key in self.quick_open_pinned_pages.drain(..) {
            if !page_key.is_journal() && !deduped_pins.contains(&page_key) {
                deduped_pins.push(page_key);
            }
        }
        deduped_pins.truncate(RECENT_TARGET_LIMIT);
        self.quick_open_pinned_pages = deduped_pins;

        let mut deduped = Vec::with_capacity(self.quick_open_recent_targets.len());
        for target in self.quick_open_recent_targets.drain(..) {
            if !deduped.contains(&target) {
                deduped.push(target);
            }
        }
        deduped.truncate(RECENT_TARGET_LIMIT);
        self.quick_open_recent_targets = deduped;
    }
}

impl RecentTarget {
    pub fn from_view_target(target: &ViewTarget) -> Option<Self> {
        match target {
            ViewTarget::SinglePage(page_key) if !page_key.is_journal() => Some(Self::Page {
                page_key: page_key.clone(),
            }),
            ViewTarget::TasksOverview => Some(Self::TasksOverview),
            ViewTarget::NamespaceTarget(namespace_key) => Some(Self::NamespaceTarget {
                namespace_key: namespace_key.clone(),
            }),
            ViewTarget::TagTarget(tag_key) => Some(Self::TagTarget {
                tag_key: tag_key.clone(),
            }),
            ViewTarget::PropertyKeyTarget(property_key) => Some(Self::PropertyKeyTarget {
                property_key: property_key.clone(),
            }),
            ViewTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => Some(Self::PropertyValueTarget {
                property_key: property_key.clone(),
                property_value: property_value.clone(),
            }),
            // BlockExcerpt is transient — never persisted as a recent target.
            ViewTarget::BlockExcerpt { .. }
            | ViewTarget::SinglePage(_)
            | ViewTarget::JournalStream => None,
        }
    }

    pub fn to_view_target(&self) -> ViewTarget {
        match self {
            RecentTarget::Page { page_key } => ViewTarget::SinglePage(page_key.clone()),
            RecentTarget::TasksOverview => ViewTarget::TasksOverview,
            RecentTarget::NamespaceTarget { namespace_key } => {
                ViewTarget::NamespaceTarget(namespace_key.clone())
            }
            RecentTarget::TagTarget { tag_key } => ViewTarget::TagTarget(tag_key.clone()),
            RecentTarget::PropertyKeyTarget { property_key } => {
                ViewTarget::PropertyKeyTarget(property_key.clone())
            }
            RecentTarget::PropertyValueTarget {
                property_key,
                property_value,
            } => ViewTarget::PropertyValueTarget {
                property_key: property_key.clone(),
                property_value: property_value.clone(),
            },
        }
    }
}

pub fn get_workspace_ui_state_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join(".sinota").join("ui_state.toml")
}

fn parse_section_or_default<T>(value: Option<&Value>) -> T
where
    T: serde::de::DeserializeOwned + Default,
{
    value
        .cloned()
        .and_then(|value| value.try_into().ok())
        .unwrap_or_default()
}
