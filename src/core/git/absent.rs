//! Tracked files which cannot be read.
//!
//! libgit2 treats a folder which it cannot open like a missing one, so the files
//! in it look deleted. What it removes is kept only if something on the path of
//! the file really cannot be read (`spec/85-git-integration.md` §6.2). In a
//! folder which can be listed but not entered, libgit2 reports files as changed
//! to an unreadable type.

use git2::{FileMode, IndexEntryExtendedFlag, Status, StatusEntry};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::status::GitError;

/// Finds what cannot be read on the way to the files of a working directory.
pub(super) struct ReadFailures<'a> {
    workdir: &'a Path,
    /// Whether listing a folder failed, so that each is listed only once.
    listings: HashMap<PathBuf, bool>,
}

impl<'a> ReadFailures<'a> {
    pub(super) fn new(workdir: &'a Path) -> Self {
        Self {
            workdir,
            listings: HashMap::new(),
        }
    }

    /// Whether a folder above `path`, relative to the working directory, cannot
    /// be listed, or an entry on the way cannot be examined. A missing entry, or
    /// one of another kind, is no failure.
    fn on_the_way_to(&mut self, path: &[u8]) -> bool {
        let path = repository_path(path);
        let mut current = self.workdir.to_path_buf();
        let mut components = path.components().peekable();
        while let Some(component) = components.next() {
            if self.cannot_list(&current) {
                return true;
            }
            current.push(component);
            match fs::symlink_metadata(&current) {
                // A file or a link has taken the place of a folder.
                Ok(metadata) if components.peek().is_some() && !metadata.is_dir() => return false,
                Ok(_) => {}
                Err(error) => return !is_absence(&error),
            }
        }
        false
    }

    fn cannot_list(&mut self, folder: &Path) -> bool {
        if let Some(&failed) = self.listings.get(folder) {
            return failed;
        }
        let failed = fs::read_dir(folder).is_err_and(|error| !is_absence(&error));
        self.listings.insert(folder.to_path_buf(), failed);
        failed
    }
}

fn is_absence(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

#[cfg(unix)]
fn repository_path(path: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(path))
}

#[cfg(not(unix))]
fn repository_path(path: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(path).into_owned())
}

/// Whether `entry` comes from `git add -N` and its file cannot be read, so that
/// it would be committed as an empty one.
pub(super) fn is_unreadable_intent_to_add(
    failures: &mut ReadFailures<'_>,
    entry: &git2::IndexEntry,
) -> bool {
    IndexEntryExtendedFlag::from_bits_truncate(entry.flags_extended).is_intent_to_add()
        && failures.on_the_way_to(&entry.path)
}

/// `Index::add_all`, which keeps the entry of every file that cannot be read.
pub(super) fn add_all_keeping_unreadable(
    index: &mut git2::Index,
    workdir: &Path,
    pathspec: &str,
) -> Result<(), GitError> {
    let before: Vec<git2::IndexEntry> = index.iter().collect();
    let options = git2::IndexAddOption::DEFAULT;
    if index.add_all([pathspec].iter(), options, None).is_err() {
        // It stops at a file which it cannot examine. Only then are the files
        // looked at one by one, to leave such a file as it is.
        let mut skip = |path: &Path, _: &[u8]| {
            let examined = fs::symlink_metadata(workdir.join(path));
            i32::from(examined.is_err_and(|error| !is_absence(&error)))
        };
        index.add_all([pathspec].iter(), options, Some(&mut skip))?;
    }

    let after: HashSet<Vec<u8>> = index.iter().map(|entry| entry.path).collect();
    let mut failures = ReadFailures::new(workdir);
    for entry in before {
        if !after.contains(&entry.path) && failures.on_the_way_to(&entry.path) {
            index.add(&entry)?;
        }
    }
    Ok(())
}

/// Whether the only change which `entry` reports comes from a file which cannot
/// be read: a deletion, or the unreadable type.
pub(super) fn is_only_unreadable(failures: &mut ReadFailures<'_>, entry: &StatusEntry<'_>) -> bool {
    if entry.status() == Status::WT_TYPECHANGE {
        return entry
            .index_to_workdir()
            .is_some_and(|delta| delta.new_file().mode() == FileMode::Unreadable);
    }
    entry.status() == Status::WT_DELETED && failures.on_the_way_to(entry.path_bytes())
}

#[cfg(test)]
mod tests {
    use git2::Repository;

    use super::super::commands::{commit_all_changes, has_stashable_changes};
    use super::*;

    #[test]
    fn only_what_cannot_be_read_is_a_failure() {
        let folder = tempfile::TempDir::new().unwrap();
        fs::write(folder.path().join("a"), "").unwrap();
        let mut failures = ReadFailures::new(folder.path());

        for readable in ["a", "b", "a/b", "b/c"] {
            assert!(!failures.on_the_way_to(readable.as_bytes()), "{readable}");
        }
        // Another error than a missing file: no name can hold a NUL byte.
        assert!(failures.on_the_way_to(b"a\0b"));
    }

    /// Runs only where the file system ignores case.
    #[test]
    fn the_old_name_of_a_file_renamed_only_in_case_is_committed_as_deleted() {
        let folder = tempfile::TempDir::new().unwrap();
        let root = folder.path();
        let repo = Repository::init(root).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        config.set_bool("core.ignorecase", false).unwrap();
        fs::write(root.join("a.md"), "text").unwrap();
        if !root.join("A.MD").exists() {
            return;
        }
        assert!(commit_all_changes(repo.path(), root, "Add").unwrap());

        fs::rename(root.join("a.md"), root.join("A.md")).unwrap();

        assert!(has_stashable_changes(&repo, repo.path(), root).unwrap());
        assert!(commit_all_changes(repo.path(), root, "Rename").unwrap());
        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        let names: Vec<_> = tree.iter().map(|e| e.name_bytes().to_vec()).collect();
        assert_eq!(names, [b"A.md".to_vec()]);
    }
}
