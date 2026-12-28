// Core module - Headless editor core
//
// This module contains the pure state management and command execution logic,
// independent of any UI framework.

pub mod app_metadata;
pub mod autocomplete;
pub mod backlinks;
pub mod cache;
pub mod clipboard;
pub mod code_block;
pub mod commands;
pub mod config;
pub mod cursor;
pub mod document;
#[cfg(test)]
pub(crate) mod env_test_support;
pub mod error;
pub mod file_watcher;
pub mod format;
pub mod git;
pub mod i18n;
pub mod index;
pub mod journal;
pub mod logging;
pub mod markdown;
pub mod mounts;
pub mod move_to_workspace;
pub mod navigation_history;
pub mod page_link_rewrite;
pub mod page_name_validation;
pub mod page_query;
pub mod page_stats;
pub mod perf;
#[cfg(all(test, unix))]
pub(crate) mod permission_test_support;
pub mod persistence;
pub mod query_block;
pub mod reload;
pub mod syntax;
pub mod templates;
pub mod text;
pub(crate) mod verbatim_path;
pub mod view_mode;
pub mod view_state;
pub mod workspace_format;
pub mod workspace_state;
pub mod workspace_ui_state;

#[cfg(test)]
mod tests;
