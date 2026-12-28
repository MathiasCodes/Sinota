//! Subfolders which loading leaves out because the user has no permission to
//! read them (`spec/95-persistence.md` §2.1).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::core::logging::LogLevel;

/// Whether `error` says that the user has no permission.
pub(super) fn is_missing_permission(error: &std::io::Error) -> bool {
    error.kind() == ErrorKind::PermissionDenied
}

/// The entries of `folder`. An error if it cannot be listed, or can be listed
/// but not entered.
pub(super) fn read_folder(folder: &Path) -> std::io::Result<std::fs::ReadDir> {
    let entries = std::fs::read_dir(folder)?;
    std::fs::metadata(folder.join("."))?;
    Ok(entries)
}

/// Log that loading leaves out the folder or entry at `path`.
pub(super) fn log_left_out(path: &Path) {
    crate::log_event!(
        LogLevel::Warn,
        "PERSISTENCE_SKIP_UNREADABLE",
        "path" => path.display()
    );
}

/// Leave out the folder or entry at `path` below the scanned `root`, and note it
/// in `unreadable` if the user has to know.
pub(super) fn leave_out(path: &Path, root: &Path, unreadable: &mut Vec<PathBuf>) {
    log_left_out(path);
    if !is_in_system_folder(path.strip_prefix(root).unwrap_or(path)) {
        unreadable.push(path.to_path_buf());
    }
}

/// Whether `path` is or lies in a folder of the operating system, in which no
/// pages lie.
pub(super) fn is_in_system_folder(path: &Path) -> bool {
    path.iter().any(|name| {
        name == "lost+found"
            || name.eq_ignore_ascii_case("System Volume Information")
            || name.eq_ignore_ascii_case("$RECYCLE.BIN")
    })
}

#[cfg(test)]
mod tests {
    use super::is_in_system_folder;
    use std::path::Path;

    #[test]
    fn system_folders_and_what_lies_in_them_are_known() {
        for path in [
            "lost+found",
            "sub/lost+found/deeper",
            "System Volume Information",
            "system volume information",
            "$Recycle.Bin/S-1-5",
        ] {
            assert!(is_in_system_folder(Path::new(path)), "{path}");
        }
        for path in ["Lost+Found", "lost+found2", "notes/recycle.bin"] {
            assert!(!is_in_system_folder(Path::new(path)), "{path}");
        }
    }
}
