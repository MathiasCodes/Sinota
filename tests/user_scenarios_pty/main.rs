//! What a user would otherwise try by hand, with the real program in a
//! pseudo-terminal and changes from outside (`spec/100-ui-integration-testing.md`
//! §8.3).
#![cfg(any(target_os = "linux", windows))]

// Windows only runs the scenarios with a drive.
#[cfg_attr(windows, allow(dead_code))]
mod app;
#[cfg_attr(windows, path = "drive_windows.rs")]
mod drive;
mod drive_scenarios;
#[cfg(target_os = "linux")]
mod locked;
#[cfg(target_os = "linux")]
mod scenarios;
mod screen;

use std::time::Duration;

/// Longer than an autosave after one second, a retry of a conflict and a check
/// of the watcher.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// The seconds before an autosave if a test has to do something before it.
const LATE_AUTOSAVE: u32 = 10;
