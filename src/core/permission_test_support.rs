//! Folders which the user has no permission to read, for tests.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// A folder of another mode until it is dropped.
pub(crate) struct Unreadable(PathBuf);

impl Unreadable {
    fn set(folder: &Path, mode: u32) {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// `None` if the folder can be read all the same, as by root.
    pub(crate) fn new(folder: PathBuf) -> Option<Self> {
        Self::set(&folder, 0o000);
        let guard = Self(folder);
        fs::read_dir(&guard.0).is_err().then_some(guard)
    }

    /// A folder which can be entered, but not listed.
    pub(crate) fn not_listable(folder: PathBuf) -> Option<Self> {
        Self::set(&folder, 0o300);
        let guard = Self(folder);
        fs::read_dir(&guard.0).is_err().then_some(guard)
    }

    /// A folder which can be listed, but whose entries cannot be read.
    pub(crate) fn not_enterable(folder: PathBuf) -> Option<Self> {
        Self::set(&folder, 0o600);
        let guard = Self(folder);
        fs::metadata(guard.0.join(".")).is_err().then_some(guard)
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        Self::set(&self.0, 0o700);
    }
}
