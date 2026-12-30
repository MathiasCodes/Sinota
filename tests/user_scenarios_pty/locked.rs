//! Folders which cannot be read.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// A folder without permissions until it is dropped.
pub struct Locked(PathBuf);

impl Locked {
    /// `None` if the folder can be read all the same, as by root.
    pub fn new(folder: PathBuf) -> Option<Self> {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        let locked = Locked(folder);
        if fs::read_dir(&locked.0).is_ok() {
            eprintln!("skipped: permissions do not apply to this user");
            return None;
        }
        Some(locked)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}
