//! `PANIC` log entry written from the panic hook (spec 41 Requirement 5).
//!
//! The entry is one `PANIC` line with the message and source location,
//! followed by the backtrace as indented continuation lines. Everything here
//! runs inside the panic hook, possibly while the terminal is in raw mode, so
//! it must not panic and must not write to stdout or stderr.

use super::{LogLevel, append_line, escape_log_value, has_log_path};
use std::any::Any;
use std::backtrace::Backtrace;
use std::panic::{Location, PanicHookInfo};

/// Prefix of every backtrace continuation line in the log.
const CONTINUATION_INDENT: &str = "  ";

/// Message used when the panic payload is neither `&str` nor `String`.
const UNKNOWN_PAYLOAD: &str = "unknown panic payload";

/// Log a panic with message, location and a forced backtrace at error level.
///
/// The backtrace is captured independent of `RUST_BACKTRACE`. A failure to
/// write the log is handled by `append_line` and never propagates. Without a
/// log path (panic before `init_log_path`, key-debug mode) nothing is
/// captured, so terminal restoration is not delayed.
pub fn log_panic(info: &PanicHookInfo<'_>) {
    if !has_log_path() {
        return;
    }
    let backtrace = Backtrace::force_capture().to_string();
    let entry = format_panic_entry(info.payload(), info.location(), &backtrace);
    append_line(&entry, LogLevel::Error);
}

/// Return the panic message carried by `payload`.
pub(crate) fn panic_payload_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        UNKNOWN_PAYLOAD
    }
}

/// Format the complete `PANIC` entry without timestamp and trailing newline.
///
/// The first line is `PANIC message=<msg>` plus `location=<file>:<line>:<col>`
/// when a location is known; both values are logfmt-escaped. Each non-empty
/// line of `backtrace` follows as a continuation line starting with
/// whitespace.
pub(crate) fn format_panic_entry(
    payload: &(dyn Any + Send),
    location: Option<&Location<'_>>,
    backtrace: &str,
) -> String {
    let mut entry = format!(
        "PANIC message={}",
        escape_log_value(panic_payload_message(payload))
    );
    if let Some(loc) = location {
        let loc = format!("{}:{}:{}", loc.file(), loc.line(), loc.column());
        entry.push_str(" location=");
        entry.push_str(&escape_log_value(&loc));
    }
    for line in backtrace.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        entry.push('\n');
        entry.push_str(CONTINUATION_INDENT);
        entry.push_str(line);
    }
    entry
}

#[cfg(test)]
#[path = "panic_entry_tests.rs"]
mod tests;
