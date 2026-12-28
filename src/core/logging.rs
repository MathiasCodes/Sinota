// Public API for future features
#![allow(dead_code)]

use crate::core::document::BlockId;
use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

mod panic_entry;

pub use panic_entry::log_panic;

/// Log level for filtering log messages
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl LogLevel {
    /// Parse log level from string (case-insensitive)
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "error" => Some(LogLevel::Error),
            "warn" => Some(LogLevel::Warn),
            "info" => Some(LogLevel::Info),
            "debug" => Some(LogLevel::Debug),
            "trace" => Some(LogLevel::Trace),
            _ => None,
        }
    }
}

/// Holds the active log file path and writes entries to it.
///
/// The path can be replaced at runtime (e.g. on a workspace switch); later
/// entries are appended to the new path only.
pub(crate) struct LogTarget {
    path: RwLock<Option<PathBuf>>,
    /// Whether a write failure has already been reported.
    write_failed: AtomicBool,
}

impl LogTarget {
    pub(crate) const fn new() -> Self {
        Self {
            path: RwLock::new(None),
            write_failed: AtomicBool::new(false),
        }
    }

    /// Set or replace the active log path.
    pub(crate) fn set_path(&self, path: PathBuf) {
        let mut guard = self.path.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(path);
    }

    /// Replace the active log path and delete the file at the new path.
    ///
    /// Both steps happen while the write lock is held, so no entry can be
    /// appended to the new path before it has been reset.
    pub(crate) fn replace_and_reset(&self, path: PathBuf) {
        let mut guard = self.path.write().unwrap_or_else(|e| e.into_inner());
        let _ = fs::remove_file(&path);
        *guard = Some(path);
    }

    /// Stop writing entries: no log path is active afterwards.
    pub(crate) fn clear(&self) {
        let mut guard = self.path.write().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    /// Return the active log path, if any.
    pub(crate) fn path(&self) -> Option<PathBuf> {
        self.path.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Delete the file at the active log path; errors are ignored.
    pub(crate) fn delete_file(&self) {
        if let Some(path) = self.path() {
            let _ = fs::remove_file(path);
        }
    }

    /// Append one timestamped entry to the active log path.
    ///
    /// The folder of the log is never created here: it exists once the
    /// workspace is opened, and while it is missing (e.g. with a disconnected
    /// drive) entries are dropped without a message.
    ///
    /// Any other first failure in a session is reported once via `eprintln!`
    /// as a last resort; later failures are silent.
    pub(crate) fn append(&self, line: &str) {
        let Some(path) = self.path() else {
            return;
        };

        let ts = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let entry = format!("{} {}\n", ts, line);
        let res = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(entry.as_bytes()));
        if let Err(err) = res
            && !matches!(path.parent().map(Path::try_exists), Some(Ok(false)))
            && !self.write_failed.swap(true, Ordering::SeqCst)
        {
            eprintln!("Failed to write sinota.log: {}", err);
        }
    }
}

impl Default for LogTarget {
    fn default() -> Self {
        Self::new()
    }
}

static LOG_TARGET: LogTarget = LogTarget::new();
static LOG_LEVEL: AtomicU8 = AtomicU8::new(LogLevel::Warn as u8);

/// Set or replace the global log path.
///
/// A second call (e.g. on a runtime workspace switch) redirects all later
/// entries to the new path.
pub fn init_log_path(path: PathBuf) {
    LOG_TARGET.set_path(path);
}

/// Redirect the global log to `path` on a runtime workspace switch.
///
/// The file at `path` is deleted (fresh start, as on startup) atomically with
/// the path change; the previous log file is left untouched.
pub fn switch_log_path(path: PathBuf) {
    LOG_TARGET.replace_and_reset(path);
}

/// Stop file logging, as in startup selection before a workspace is chosen.
pub fn clear_log_path() {
    LOG_TARGET.clear();
}

/// Return whether a global log path is set, i.e. entries can be written.
pub(crate) fn has_log_path() -> bool {
    LOG_TARGET.path().is_some()
}

/// Initialize the global log level
pub fn init_log_level(level: LogLevel) {
    LOG_LEVEL.store(level as u8, Ordering::SeqCst);
}

/// Delete the log file at the current global log path if it exists
///
/// Called on startup to ensure a fresh log file; a workspace switch uses
/// `switch_log_path` instead.
/// Errors are silently ignored (e.g., if file doesn't exist).
pub fn delete_log_file() {
    LOG_TARGET.delete_file();
}

pub fn append_line(line: &str, level: LogLevel) {
    // Check if this log level should be written
    let current_level = LOG_LEVEL.load(Ordering::SeqCst);
    if (level as u8) > current_level {
        return;
    }

    LOG_TARGET.append(line);
}

/// Structured logging macro for consistent log format
///
/// Usage:
/// ```ignore
/// log_event!(LogLevel::Info, "EVENT_TYPE", "key1" => value1, "key2" => value2);
/// ```
///
/// Generates log line: "EVENT_TYPE key1=value1 key2=value2". Every value is
/// formatted with `escape_log_value`; event types and keys are written as is.
#[macro_export]
macro_rules! log_event {
    ($level:expr, $event_type:expr) => {
        $crate::core::logging::append_line(&format!("{}", $event_type), $level)
    };
    ($level:expr, $event_type:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let mut parts = vec![format!("{}", $event_type)];
        $(parts.push(format!(
            "{}={}",
            $key,
            $crate::core::logging::escape_log_value(&format!("{}", $value))
        ));)*
        $crate::core::logging::append_line(&parts.join(" "), $level);
    }};
}

/// Format a log value following the logfmt rules of spec 90 section 2.1.2.
///
/// A non-empty value without space, `=`, `"`, `\` or control characters is
/// returned bare. Any other value is enclosed in double quotes; inside them
/// `"`, `\`, newline, carriage return and tab are written as `\"`, `\\`,
/// `\n`, `\r` and `\t`, other control characters as `\u{XX}` (hexadecimal).
pub fn escape_log_value(value: &str) -> String {
    let needs_quotes = value.is_empty()
        || value
            .chars()
            .any(|c| matches!(c, ' ' | '=' | '"' | '\\') || c.is_control());
    if !needs_quotes {
        return value.to_string();
    }

    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:02x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn log_render_error(block_id: BlockId, revision: u64, reason: &str) {
    log_event!(LogLevel::Error, "RENDER_ERROR", "block" => format!("{:?}", block_id), "rev" => revision, "reason" => reason);
}

/// Log navigation errors when blocks are missing during traversal.
///
/// `context` names the function and relation of the lookup (for example
/// `next_block_in_page.parent`); `action` states what navigation did.
pub fn log_navigation_error(block_id: BlockId, context: &str, action: &str) {
    log_event!(LogLevel::Warn, "NAVIGATION_ERROR", "block" => format!("{:?}", block_id), "context" => context, "action" => action);
}

/// Log data integrity errors (e.g., circular references)
pub fn log_data_integrity_error(message: &str) {
    log_event!(LogLevel::Error, "DATA_INTEGRITY_ERROR", "message" => message);
}

/// Log command execution start
pub fn log_command_start(command_name: &str) {
    log_event!(LogLevel::Debug, "CMD_START", "command" => command_name);
}

/// Log command execution completion
pub fn log_command_end(command_name: &str, success: bool, invalidation_count: usize) {
    log_event!(
        LogLevel::Debug,
        "CMD_END",
        "command" => command_name,
        "success" => success,
        "invalidations" => invalidation_count
    );
}

/// Log slow command execution (> 50ms)
pub fn log_slow_command(command_name: &str, duration_ms: u128) {
    log_event!(
        LogLevel::Warn,
        "SLOW_CMD",
        "command" => command_name,
        "duration_ms" => duration_ms
    );
}

/// Log rendering phase start
pub fn log_render_start(mode: &str, focus_block: &str) {
    log_event!(LogLevel::Trace, "RENDER_START", "mode" => mode, "focus" => focus_block);
}

/// Log rendering phase end
pub fn log_render_end(block_count: usize) {
    log_event!(LogLevel::Trace, "RENDER_END", "blocks" => block_count);
}

/// Log neighborhood collection start
pub fn log_neighborhood_start(focus_block: &str) {
    log_event!(LogLevel::Trace, "NEIGHBORHOOD_START", "focus" => focus_block);
}

/// Log neighborhood collection end
pub fn log_neighborhood_end(block_count: usize) {
    log_event!(LogLevel::Trace, "NEIGHBORHOOD_END", "blocks" => block_count);
}

/// Log DFS traversal start
pub fn log_dfs_start(root_block: &str) {
    log_event!(LogLevel::Trace, "DFS_START", "root" => root_block);
}

/// Log DFS traversal end
pub fn log_dfs_end(block_count: usize) {
    log_event!(LogLevel::Trace, "DFS_END", "blocks" => block_count);
}

/// Log parent chain walk start
pub fn log_parent_walk_start(start_block: &str) {
    log_event!(LogLevel::Trace, "PARENT_WALK_START", "start" => start_block);
}

/// Log parent chain walk end
pub fn log_parent_walk_end(depth: usize, found_root: bool) {
    log_event!(LogLevel::Trace, "PARENT_WALK_END", "depth" => depth, "found_root" => found_root);
}

/// Shared global log setup for tests.
///
/// Every test that asserts entries in the global log must use this setup, so
/// that all of them write to the same file instead of redirecting the global
/// path under each other.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::sync::{Mutex, Once};
    use tempfile::TempDir;

    static INIT: Once = Once::new();
    static TEST_LOG_DIR: Mutex<Option<TempDir>> = Mutex::new(None);

    /// Initialize test logging once for all tests and return the log path.
    pub(crate) fn init_test_logging() -> PathBuf {
        INIT.call_once(|| {
            let temp_dir = TempDir::new().unwrap();
            let log_path = temp_dir.path().join("test.log");
            init_log_path(log_path.clone());
            init_log_level(LogLevel::Trace); // Enable all log levels for tests
            *TEST_LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(temp_dir);
        });

        let guard = TEST_LOG_DIR.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().unwrap().path().join("test.log")
    }

    /// Read the log file contents; a missing file reads as empty.
    pub(crate) fn read_log(path: &PathBuf) -> String {
        fs::read_to_string(path).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{init_test_logging, read_log};
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_log_event_macro_no_params() {
        let log_path = init_test_logging();

        log_event!(LogLevel::Info, "TEST_EVENT_NO_PARAMS");

        let content = read_log(&log_path);
        assert!(content.contains("TEST_EVENT_NO_PARAMS"));
    }

    #[test]
    fn test_log_event_macro_single_param() {
        let log_path = init_test_logging();

        log_event!(LogLevel::Info, "TEST_EVENT_SINGLE", "key" => "value");

        let content = read_log(&log_path);
        assert!(content.contains("TEST_EVENT_SINGLE"));
        assert!(content.contains("key=value"));
    }

    #[test]
    fn test_log_event_macro_multiple_params() {
        let log_path = init_test_logging();

        log_event!(LogLevel::Info, "TEST_EVENT_MULTI", "key1" => "value1", "key2" => 42, "key3" => "value3");

        let content = read_log(&log_path);
        assert!(content.contains("TEST_EVENT_MULTI"));
        assert!(content.contains("key1=value1"));
        assert!(content.contains("key2=42"));
        assert!(content.contains("key3=value3"));
    }

    #[test]
    fn test_log_render_error_format() {
        let log_path = init_test_logging();

        let block_id = BlockId::new();
        log_render_error(block_id, 5, "test reason");

        let content = read_log(&log_path);
        assert!(content.contains("RENDER_ERROR"));
        assert!(content.contains("block="));
        assert!(content.contains("rev=5"));
        assert!(content.contains("reason=\"test reason\""));
    }

    #[test]
    fn test_log_navigation_error_format() {
        let log_path = init_test_logging();

        let block_id = BlockId::new();
        log_navigation_error(block_id, "test context", "no_target");

        let content = read_log(&log_path);
        assert!(content.contains("NAVIGATION_ERROR"));
        assert!(content.contains("block="));
        assert!(content.contains("context=\"test context\""));
        assert!(content.contains("action=no_target"));
    }

    #[test]
    fn test_log_data_integrity_error_format() {
        let log_path = init_test_logging();

        log_data_integrity_error("Circular reference detected");

        let content = read_log(&log_path);
        assert!(content.contains("DATA_INTEGRITY_ERROR"));
        assert!(content.contains("message=\"Circular reference detected\""));
    }

    /// Asserts every non-empty, non-continuation line carries an ISO timestamp.
    /// Lines starting with whitespace continue the preceding `PANIC` entry.
    fn assert_timestamped_entries(content: &str) {
        for line in content.lines() {
            if line.is_empty() || line.starts_with(char::is_whitespace) {
                continue;
            }
            assert!(line.contains('T'), "missing timestamp: {line}"); // ISO timestamp contains 'T'
            assert!(line.contains('Z'), "missing UTC marker: {line}");
        }
    }

    #[test]
    fn test_log_format_check_accepts_panic_continuation_lines() {
        assert_timestamped_entries(
            "2026-01-01T00:00:00.000Z PANIC message=boom\n   0: frame\n\tat src/x.rs:1\n",
        );
    }

    #[test]
    fn test_log_format_consistency() {
        let log_path = init_test_logging();

        let block_id = BlockId::new();
        log_render_error(block_id, 1, "error1");
        log_navigation_error(block_id, "context1", "no_target");
        log_data_integrity_error("message1");

        let content = read_log(&log_path);

        // Check that all event types are present
        assert!(content.contains("RENDER_ERROR"));
        assert!(content.contains("NAVIGATION_ERROR"));
        assert!(content.contains("DATA_INTEGRITY_ERROR"));

        // All lines should have timestamp prefix (ISO 8601 format)
        assert_timestamped_entries(&content);

        // Check key=value format for each event type
        assert!(content.contains("block="));
        assert!(content.contains("rev="));
        assert!(content.contains("reason="));
        assert!(content.contains("context="));
        assert!(content.contains("action="));
        assert!(content.contains("message="));
    }

    #[test]
    fn test_log_target_reinit_redirects_entries_and_keeps_old_file() {
        let temp_dir = TempDir::new().unwrap();
        let old_path = temp_dir.path().join("old").join("sinota.log");
        let new_path = temp_dir.path().join("new").join("sinota.log");
        fs::create_dir_all(old_path.parent().unwrap()).unwrap();
        fs::create_dir_all(new_path.parent().unwrap()).unwrap();
        let target = LogTarget::new();

        target.set_path(old_path.clone());
        target.append("BEFORE_SWITCH");

        target.set_path(new_path.clone());
        target.append("AFTER_SWITCH");

        assert_eq!(target.path(), Some(new_path.clone()));
        let old_content = read_log(&old_path);
        let new_content = read_log(&new_path);
        assert!(old_content.contains("BEFORE_SWITCH"));
        assert!(!old_content.contains("AFTER_SWITCH"));
        assert!(new_content.contains("AFTER_SWITCH"));
        assert!(!new_content.contains("BEFORE_SWITCH"));
    }

    #[test]
    fn test_log_target_replace_and_reset_deletes_only_target_log() {
        let temp_dir = TempDir::new().unwrap();
        let old_path = temp_dir.path().join("ws_a").join("sinota.log");
        let new_path = temp_dir.path().join("ws_b").join("sinota.log");
        fs::create_dir_all(old_path.parent().unwrap()).unwrap();
        fs::create_dir_all(new_path.parent().unwrap()).unwrap();
        fs::write(&new_path, "STALE_ENTRY\n").unwrap();
        let target = LogTarget::new();

        target.set_path(old_path.clone());
        target.delete_file();
        target.append("WORKSPACE_A_ENTRY");

        // Runtime workspace switch: replace the path and reset the target file.
        target.replace_and_reset(new_path.clone());
        target.append("WORKSPACE_B_ENTRY");

        let old_content = read_log(&old_path);
        let new_content = read_log(&new_path);
        assert!(old_content.contains("WORKSPACE_A_ENTRY"));
        assert!(!old_content.contains("WORKSPACE_B_ENTRY"));
        assert!(!new_content.contains("STALE_ENTRY"));
        assert!(new_content.contains("WORKSPACE_B_ENTRY"));
        assert!(!new_content.contains("WORKSPACE_A_ENTRY"));
    }

    #[test]
    fn test_log_target_drops_entries_while_log_folder_is_missing() {
        let workspace = TempDir::new().unwrap();
        let log_dir = workspace.path().join(".sinota").join("log");
        let log_path = log_dir.join("sinota.log");
        let target = LogTarget::new();
        target.set_path(log_path.clone());

        target.append("WHILE_DISCONNECTED");

        assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
        assert!(!target.write_failed.load(Ordering::SeqCst));

        fs::create_dir_all(&log_dir).unwrap();
        target.append("AFTER_RECONNECT");

        let content = read_log(&log_path);
        assert!(content.contains("AFTER_RECONNECT"));
        assert!(!content.contains("WHILE_DISCONNECTED"));
    }

    #[test]
    fn test_log_target_records_other_write_failures() {
        let temp_dir = TempDir::new().unwrap();
        let target = LogTarget::new();
        // A directory cannot be opened as the log file.
        target.set_path(temp_dir.path().to_path_buf());

        target.append("ENTRY");

        assert!(target.write_failed.load(Ordering::SeqCst));
    }
}

#[cfg(test)]
#[path = "logging_escape_tests.rs"]
mod escape_tests;
