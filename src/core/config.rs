// Public API for future features
#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod color_parsing;
mod io;
mod link_schemes;
mod schema;
mod theme;

pub use link_schemes::*;
pub use schema::*;
pub use theme::*;

/// Custom deserializer for ratatui Color type.
/// Supports RGB array format: [r, g, b] -> Color::Rgb(r, g, b)
mod color_serde {
    use ratatui::style::Color;
    use serde::Deserializer;
    use serde::de::{self, Visitor};
    use std::fmt;

    struct ColorVisitor;

    impl<'de> Visitor<'de> for ColorVisitor {
        type Value = Color;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("an RGB color array [r, g, b] with values 0-255")
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: de::SeqAccess<'de>,
        {
            let r = seq
                .next_element()?
                .ok_or_else(|| de::Error::invalid_length(0, &self))?;
            let g = seq
                .next_element()?
                .ok_or_else(|| de::Error::invalid_length(1, &self))?;
            let b = seq
                .next_element()?
                .ok_or_else(|| de::Error::invalid_length(2, &self))?;
            Ok(Color::Rgb(r, g, b))
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Color, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_seq(ColorVisitor)
    }

    pub fn serialize<S>(color: &Color, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match color {
            Color::Rgb(r, g, b) => {
                use serde::ser::SerializeSeq;
                let mut seq = serializer.serialize_seq(Some(3))?;
                seq.serialize_element(r)?;
                seq.serialize_element(g)?;
                seq.serialize_element(b)?;
                seq.end()
            }
            _ => Err(serde::ser::Error::custom(
                "Only RGB colors are supported in config files",
            )),
        }
    }
}

/// Custom deserializer for Option<Color>.
mod option_color_serde {
    use ratatui::style::Color;
    use serde::Deserializer;
    use serde::de::{self, Visitor};
    use std::fmt;

    struct OptionColorVisitor;

    impl<'de> Visitor<'de> for OptionColorVisitor {
        type Value = Option<Color>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("null or an RGB color array [r, g, b]")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Ok(None)
        }

        fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
        where
            D: Deserializer<'de>,
        {
            super::color_serde::deserialize(deserializer).map(Some)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Ok(None)
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Color>, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_option(OptionColorVisitor)
    }

    pub fn serialize<S>(color: &Option<Color>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match color {
            Some(c) => super::color_serde::serialize(c, serializer),
            None => serializer.serialize_none(),
        }
    }
}

/// Top-level application configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub visual: VisualConfig,
    #[serde(default)]
    pub editor: EditorConfig,
    #[serde(default)]
    pub reload: ReloadConfig,
    #[serde(default)]
    pub theme: ThemeSelectionConfig,
    #[serde(default)]
    pub persistence: PersistenceConfig,
    #[serde(default)]
    pub git: GitConfig,
    #[serde(default)]
    pub locale: LocaleConfig,
    #[serde(default)]
    pub tasks: TasksConfig,
    #[serde(default)]
    pub links: LinksConfig,
}

#[derive(Debug, Clone)]
pub struct ConfigLoadReport {
    pub path: PathBuf,
    pub status: ConfigLoadStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigLoadStatus {
    Loaded,
    Missing,
    ReadError,
    ParseError,
}

impl AppConfig {
    pub fn load() -> Self {
        Self::load_with_report().0
    }

    pub fn load_with_report() -> (Self, ConfigLoadReport) {
        io::load_with_report_impl()
    }

    pub fn load_from_path(path: &Path) -> Self {
        Self::load_from_path_with_report(path).0
    }

    pub fn load_from_path_with_report(path: &Path) -> (Self, ConfigLoadReport) {
        io::load_from_path_with_report_impl(path)
    }

    /// Resolve `[links.schemes]` into the effective scheme table, store it in
    /// `visual.link_schemes` for the renderer, and return the ignored keys.
    pub fn resolve_link_schemes(&mut self) -> Vec<String> {
        let resolution = self.links.resolve_schemes();
        self.visual.link_schemes = resolution.table;
        resolution.ignored_keys
    }

    #[allow(dead_code)]
    pub fn merge(&self, _other: &Self) -> Self {
        unimplemented!("Config merging will be implemented in a future version")
    }
}

/// Get the path to the global configuration file.
pub fn get_global_config_path() -> PathBuf {
    io::get_global_config_path_impl()
}

/// Get the Sinota configuration directory.
pub fn get_config_dir() -> PathBuf {
    io::get_config_dir_impl()
}

/// Get the Sinota directory for state on this computer, if there is one.
pub fn get_state_dir() -> Option<PathBuf> {
    io::state_dir_from(|name| std::env::var_os(name))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePathResolution {
    pub path: PathBuf,
    pub file_name: String,
    pub invalid_value: Option<String>,
}

/// Resolve the effective theme configuration path from the active config.
pub fn resolve_theme_config_path(config: &AppConfig) -> ThemePathResolution {
    io::resolve_theme_config_path_impl(&config.theme.file)
}

/// Get the path to the effective theme configuration file.
pub fn get_theme_config_path(config: &AppConfig) -> PathBuf {
    resolve_theme_config_path(config).path
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeFileSettingStatus {
    Loaded,
    Missing,
    ReadError,
    ParseError,
}

#[derive(Debug, Clone)]
pub struct ThemeFileSettingReport {
    pub path: PathBuf,
    pub status: ThemeFileSettingStatus,
    pub error_message: Option<String>,
}

/// Load only `theme.file` from config.toml for runtime theme switching.
pub fn load_theme_file_setting_from_config_path(path: &Path) -> (String, ThemeFileSettingReport) {
    io::load_theme_file_setting_from_config_path_impl(path)
}

/// Expand environment variables in a path string.
pub(crate) fn expand_env_vars(path_str: &str) -> String {
    io::expand_env_vars_impl(path_str)
}

/// Get the path to the workspace-specific configuration file.
pub fn get_workspace_config_path(workspace_dir: &Path) -> PathBuf {
    io::get_workspace_config_path_impl(workspace_dir)
}

#[cfg(test)]
mod link_scheme_tests;
#[cfg(test)]
mod tests;
