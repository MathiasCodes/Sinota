//! File events which were dropped as their folder counted as disconnected. No
//! other event may follow once it no longer does, for example if a replaced
//! workspace is filled little by little (`spec/96-file-reload.md` §4.2), so
//! that folder is then scanned.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the folders are looked at again, which asks the file system.
const CHECK_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(crate) struct SkippedEvents {
    /// The disconnected folders, each with the file of a dropped event.
    folders: HashMap<PathBuf, PathBuf>,
    check_at: Option<Instant>,
}

impl SkippedEvents {
    /// An event for `file` was dropped as `folder` is disconnected.
    pub(crate) fn note(&mut self, folder: PathBuf, file: &Path) {
        self.folders.insert(folder, file.to_path_buf());
        self.check_at
            .get_or_insert_with(|| Instant::now() + CHECK_INTERVAL);
    }

    /// The folders which are no longer disconnected by `is_disconnected` for
    /// their file. They are forgotten. Nothing is asked while no event was
    /// dropped.
    pub(crate) fn take_connected(
        &mut self,
        is_disconnected: impl Fn(&Path) -> bool,
    ) -> Vec<PathBuf> {
        let now = Instant::now();
        if self.check_at.is_none_or(|check_at| now < check_at) {
            return Vec::new();
        }
        let connected: Vec<PathBuf> = self
            .folders
            .iter()
            .filter(|(_, file)| !is_disconnected(file))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in &connected {
            self.folders.remove(folder);
        }
        self.check_at = (!self.folders.is_empty()).then(|| now + CHECK_INTERVAL);
        connected
    }

    /// Let the next look happen at once.
    #[cfg(test)]
    pub(crate) fn check_now(&mut self) {
        self.check_at = self.check_at.map(|_| Instant::now());
    }
}
