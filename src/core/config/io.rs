use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{
    AppConfig, ConfigLoadReport, ConfigLoadStatus, ThemeConfig, ThemeFileSettingReport,
    ThemeFileSettingStatus, ThemeLoadReport, ThemeLoadStatus, ThemePathResolution,
};
use serde::Deserialize;

pub(super) fn load_with_report_impl() -> (AppConfig, ConfigLoadReport) {
    let path = get_global_config_path_impl();
    load_from_path_with_report_impl(&path)
}

pub(super) fn load_from_path_with_report_impl(path: &Path) -> (AppConfig, ConfigLoadReport) {
    if !path.exists() {
        return (
            AppConfig::default(),
            ConfigLoadReport {
                path: path.to_path_buf(),
                status: ConfigLoadStatus::Missing,
                error_message: None,
            },
        );
    }

    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            let error_msg = format!("{}", e);
            eprintln!(
                "Warning: Failed to read config file '{}': {}",
                path.display(),
                e
            );
            eprintln!("Using default configuration.");
            return (
                AppConfig::default(),
                ConfigLoadReport {
                    path: path.to_path_buf(),
                    status: ConfigLoadStatus::ReadError,
                    error_message: Some(error_msg),
                },
            );
        }
    };

    match toml::from_str(&contents) {
        Ok(config) => (
            config,
            ConfigLoadReport {
                path: path.to_path_buf(),
                status: ConfigLoadStatus::Loaded,
                error_message: None,
            },
        ),
        Err(e) => {
            let error_msg = format!("{}", e);
            (
                AppConfig::default(),
                ConfigLoadReport {
                    path: path.to_path_buf(),
                    status: ConfigLoadStatus::ParseError,
                    error_message: Some(error_msg),
                },
            )
        }
    }
}

pub(super) fn get_global_config_path_impl() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg_config) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg_config).join("sinota").join("config.toml");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("sinota")
                .join("config.toml");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("sinota").join("config.toml");
        }
    }

    PathBuf::from("./config.toml")
}

pub(super) fn load_theme_from_path_with_report_impl(path: &Path) -> (ThemeConfig, ThemeLoadReport) {
    if !path.exists() {
        return (
            ThemeConfig::default(),
            ThemeLoadReport {
                path: path.to_path_buf(),
                status: ThemeLoadStatus::Missing,
                error_message: None,
            },
        );
    }

    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return (
                ThemeConfig::default(),
                ThemeLoadReport {
                    path: path.to_path_buf(),
                    status: ThemeLoadStatus::ReadError,
                    error_message: Some(format!("{}", e)),
                },
            );
        }
    };

    match toml::from_str(&contents) {
        Ok(theme) => (
            theme,
            ThemeLoadReport {
                path: path.to_path_buf(),
                status: ThemeLoadStatus::Loaded,
                error_message: None,
            },
        ),
        Err(e) => (
            ThemeConfig::default(),
            ThemeLoadReport {
                path: path.to_path_buf(),
                status: ThemeLoadStatus::ParseError,
                error_message: Some(format!("{}", e)),
            },
        ),
    }
}

pub(super) fn get_config_dir_impl() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg_config) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg_config).join("sinota");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config").join("sinota");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("sinota");
        }
    }

    PathBuf::from(".")
}

/// The directory for state on this computer. Relative ones do not count, as
/// they could lie on a removable drive.
pub(super) fn state_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |name| {
        variable(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    #[cfg(not(target_os = "windows"))]
    let base = absolute("XDG_STATE_HOME").or_else(|| Some(absolute("HOME")?.join(".local/state")));
    #[cfg(target_os = "windows")]
    let base = absolute("LOCALAPPDATA");
    Some(base?.join("sinota"))
}

fn validate_theme_file_name(file_name: &str) -> Option<String> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
        || file_name.contains(':')
    {
        return None;
    }

    Some(file_name.to_string())
}

pub(super) fn resolve_theme_config_path_impl(theme_file_name: &str) -> ThemePathResolution {
    let invalid_value = if validate_theme_file_name(theme_file_name).is_some() {
        None
    } else {
        Some(theme_file_name.to_string())
    };
    let file_name =
        validate_theme_file_name(theme_file_name).unwrap_or_else(|| "theme.toml".to_string());

    ThemePathResolution {
        path: get_config_dir_impl().join(&file_name),
        file_name,
        invalid_value,
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ThemeFileConfigSection {
    file: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ThemeFileConfigRoot {
    theme: ThemeFileConfigSection,
}

pub(super) fn load_theme_file_setting_from_config_path_impl(
    path: &Path,
) -> (String, ThemeFileSettingReport) {
    if !path.exists() {
        return (
            "theme.toml".to_string(),
            ThemeFileSettingReport {
                path: path.to_path_buf(),
                status: ThemeFileSettingStatus::Missing,
                error_message: None,
            },
        );
    }

    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return (
                "theme.toml".to_string(),
                ThemeFileSettingReport {
                    path: path.to_path_buf(),
                    status: ThemeFileSettingStatus::ReadError,
                    error_message: Some(e.to_string()),
                },
            );
        }
    };

    match toml::from_str::<ThemeFileConfigRoot>(&contents) {
        Ok(config) => {
            let file_name = if config.theme.file.is_empty() {
                "theme.toml".to_string()
            } else {
                config.theme.file
            };
            (
                file_name,
                ThemeFileSettingReport {
                    path: path.to_path_buf(),
                    status: ThemeFileSettingStatus::Loaded,
                    error_message: None,
                },
            )
        }
        Err(e) => (
            "theme.toml".to_string(),
            ThemeFileSettingReport {
                path: path.to_path_buf(),
                status: ThemeFileSettingStatus::ParseError,
                error_message: Some(e.to_string()),
            },
        ),
    }
}

pub(super) fn expand_env_vars_impl(path_str: &str) -> String {
    let mut result = String::new();
    let mut chars = path_str.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '$' {
            if chars.peek() == Some(&'{') {
                chars.next();
                let mut var_name = String::new();

                while let Some(&c) = chars.peek() {
                    if c == '}' {
                        chars.next();
                        break;
                    }
                    var_name.push(chars.next().unwrap());
                }

                if let Ok(value) = std::env::var(&var_name) {
                    result.push_str(&value);
                } else {
                    result.push_str("${");
                    result.push_str(&var_name);
                    result.push('}');
                }
            } else {
                let mut var_name = String::new();

                while let Some(&c) = chars.peek() {
                    if c.is_alphanumeric() || c == '_' {
                        var_name.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }

                if !var_name.is_empty() {
                    if let Ok(value) = std::env::var(&var_name) {
                        result.push_str(&value);
                    } else {
                        result.push('$');
                        result.push_str(&var_name);
                    }
                } else {
                    result.push('$');
                }
            }
        } else if ch == '%' {
            let mut var_name = String::new();

            while let Some(&c) = chars.peek() {
                if c == '%' {
                    chars.next();
                    break;
                }
                var_name.push(chars.next().unwrap());
            }

            if !var_name.is_empty() {
                if let Ok(value) = std::env::var(&var_name) {
                    result.push_str(&value);
                } else {
                    result.push('%');
                    result.push_str(&var_name);
                    result.push('%');
                }
            } else {
                result.push('%');
            }
        } else {
            result.push(ch);
        }
    }

    result
}

pub(super) fn get_workspace_config_path_impl(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join(".sinota").join("config.toml")
}
