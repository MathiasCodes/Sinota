//! Content roots whose drive is disconnected (`spec/96-file-reload.md` §4.2).

use std::path::{Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, LoadedWorkspace, Page, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;
use crate::core::verbatim_path::strip_verbatim_prefix;

use super::{NotedMountPoint, page_file_path_for_page};

#[cfg(test)]
#[path = "disconnected_tests.rs"]
mod tests;

/// The folder of the content root of `page`, if that root is disconnected.
///
/// It is if the mount point noted for it is gone. Otherwise an unmounted drive
/// leaves an empty folder or none. That only counts while `document` holds a
/// page with a known file there: a new mount or workspace can be written to.
pub fn disconnected_folder(
    document: &Document,
    page: &Page,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> Option<PathBuf> {
    match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            is_workspace_disconnected(document, workspace_dir, config)
                .then(|| workspace_dir.to_path_buf())
        }
        PageOrigin::Mounted { mount_alias, .. } => {
            disconnected_mount_folder(document, workspace_dir, mount_alias)
        }
    }
}

/// The folder of the disconnected mount or workspace which `target` is or lies
/// in, or the gone mount point above it. Nothing may be created or written
/// there. `target` need not exist.
///
/// The path of the workspace itself is accepted if a drive is mounted there
/// which holds another folder than the one loaded.
pub fn disconnected_folder_around(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
    target: &Path,
) -> Option<PathBuf> {
    folder_around(document, workspace_dir, config, target, |path| {
        NotedMountPoint::of(None, path).is_some()
    })
}

/// [`disconnected_folder_around`], where `is_on_drive` tells whether a path
/// lies on a mount point of the system.
fn folder_around(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
    target: &Path,
    is_on_drive: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let target = ResolvedPath::of(target);
    let holds_target = |folder: &Path| target.lies_in(&ResolvedPath::of(folder), IGNORE_CASE);
    let workspace = || {
        if !holds_target(workspace_dir) {
            return None;
        }
        let accepted = match workspace_disconnection(document, workspace_dir, config)? {
            Disconnection::OtherFolder => {
                target.is_same(&ResolvedPath::of(workspace_dir), IGNORE_CASE)
                    && is_on_drive(workspace_dir)
            }
            Disconnection::MountPointGone | Disconnection::DirectoriesMissing => false,
        };
        (!accepted).then(|| workspace_dir.to_path_buf())
    };
    // The configuration is unreadable if it is on a disconnected drive.
    let mounts = load_workspace_mounts_cached(workspace_dir).unwrap_or_default();
    mounts
        .iter()
        .filter(|mount| holds_target(&mount.path))
        .find_map(|mount| disconnected_mount_folder(document, workspace_dir, &mount.alias))
        .or_else(workspace)
        .or_else(|| gone_mount_point_around(document, holds_target))
}

/// The noted folder which holds the target, or else the noted mount point, if
/// the target lies below a mount point which is gone. This does not need the
/// configuration of the mounts.
fn gone_mount_point_around(
    document: &Document,
    holds_target: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let gone: Vec<_> = document
        .loaded_workspace
        .as_ref()?
        .mount_points
        .iter()
        .filter(|noted| holds_target(&noted.mount_point) && noted.is_gone())
        .collect();
    gone.iter()
        .find(|noted| holds_target(&noted.folder))
        .map(|noted| noted.folder.clone())
        .or_else(|| gone.first().map(|noted| noted.mount_point.clone()))
}

/// Whether the file system takes names in different case for the same.
const IGNORE_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// How many symbolic links to missing folders are followed.
const MAX_LINKS: usize = 40;

/// A path to compare with others.
#[derive(Debug)]
struct ResolvedPath {
    path: PathBuf,
    /// How many of its first components exist.
    existing: usize,
}

impl ResolvedPath {
    /// `path` with its links resolved. For a missing path, the nearest existing
    /// parent folder is resolved and the rest appended. A link to a missing
    /// folder is followed.
    fn of(path: &Path) -> Self {
        let (mut path, missing) = resolve_path(path, 0);
        // A missing drive letter cannot be resolved and has no verbatim prefix.
        if cfg!(windows) {
            path = PathBuf::from(strip_verbatim_prefix(&path.to_string_lossy()));
        }
        let existing = path.components().count().saturating_sub(missing);
        Self { path, existing }
    }

    /// Whether this is `folder` or lies in it. With `ignore_case`, components
    /// which are missing on either side match in any case.
    fn lies_in(&self, folder: &Self, ignore_case: bool) -> bool {
        let lower = |name: &std::ffi::OsStr| name.to_string_lossy().to_lowercase();
        let mut own = self.path.components();
        folder
            .path
            .components()
            .enumerate()
            .all(|(index, expected)| {
                own.next().is_some_and(|component| {
                    component == expected
                        || (ignore_case
                            && (index >= self.existing || index >= folder.existing)
                            && lower(component.as_os_str()) == lower(expected.as_os_str()))
                })
            })
    }

    fn is_same(&self, other: &Self, ignore_case: bool) -> bool {
        self.path.components().count() == other.path.components().count()
            && self.lies_in(other, ignore_case)
    }
}

/// The resolved `path` and how many of its last components are missing.
fn resolve_path(path: &Path, links: usize) -> (PathBuf, usize) {
    if let Ok(resolved) = path.canonicalize() {
        return (resolved, 0);
    }
    let Some(parent) = path.parent() else {
        return (path.to_path_buf(), path.components().count());
    };
    if links < MAX_LINKS
        && let Ok(link_target) = std::fs::read_link(path)
    {
        return resolve_path(&parent.join(link_target), links + 1);
    }
    let (mut resolved, mut missing) = resolve_path(parent, links);
    match path.file_name() {
        Some(name) => {
            resolved.push(name);
            missing += 1;
        }
        // The path ends in `..`.
        None => {
            resolved.pop();
            missing = missing.saturating_sub(1);
        }
    }
    (resolved, missing)
}

/// The folder of the mount `alias`, if that mount is disconnected, by the rules
/// of [`disconnected_folder`].
fn disconnected_mount_folder(
    document: &Document,
    workspace_dir: &Path,
    alias: &str,
) -> Option<PathBuf> {
    // The configuration is unreadable if it is on the same drive.
    let path = load_workspace_mounts_cached(workspace_dir)
        .ok()
        .and_then(|mounts| mounts.into_iter().find(|m| m.alias == alias))
        .map(|mount| mount.path);
    if let Some(folder) = gone_folder(document, Some(alias), path.as_deref()) {
        return Some(folder);
    }
    let path = path?;
    // Missing, not listable or without any entry.
    let has_entry =
        std::fs::read_dir(&path).is_ok_and(|mut entries| matches!(entries.next(), Some(Ok(_))));
    if has_entry {
        return None;
    }
    document
        .pages()
        .any(|page| {
            page.file_signature.is_some()
                && matches!(&page.origin, PageOrigin::Mounted { mount_alias, .. }
                    if mount_alias == alias)
        })
        .then_some(path)
}

/// Whether the workspace itself is disconnected, by the rules of
/// [`disconnected_folder`].
pub fn is_workspace_disconnected(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> bool {
    workspace_disconnection(document, workspace_dir, config).is_some()
}

/// Why the workspace counts as disconnected.
enum Disconnection {
    MountPointGone,
    DirectoriesMissing,
    /// Another folder is at its path, which holds too few of the loaded files.
    OtherFolder,
}

fn workspace_disconnection(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> Option<Disconnection> {
    if gone_folder(document, None, Some(workspace_dir)).is_some() {
        return Some(Disconnection::MountPointGone);
    }
    let known = document.pages().any(|page| {
        page.file_signature.is_some() && !matches!(page.origin, PageOrigin::Mounted { .. })
    });
    if !known {
        return None;
    }
    let exists = workspace_dir.join(&config.pages_directory).exists()
        || workspace_dir.join(&config.journal_directory).exists();
    if !exists {
        return Some(Disconnection::DirectoriesMissing);
    }
    // Another start without the drive creates both in the folder left behind,
    // and a journal page. Files deleted in the loaded folder are deleted.
    let loaded = document
        .loaded_workspace
        .as_ref()
        .and_then(|workspace| workspace.folder_id);
    if loaded.is_none() || loaded == LoadedWorkspace::folder_id_of(workspace_dir) {
        return None;
    }
    let mut files = known_files(document, workspace_dir, config, false);
    if files.is_empty() {
        files = known_files(document, workspace_dir, config, true);
        // Perhaps this start was the one without the drive, which is back now.
        if files.len() < ENOUGH_JOURNALS {
            return None;
        }
    }
    (!most_exist(&files, workspace_dir)).then_some(Disconnection::OtherFolder)
}

/// The noted folder of the workspace or of the mount `alias`, if its mount point
/// is gone. A mount which is at another `path` by now was not noted, nor was a
/// workspace whose `path` leads to a folder outside that mount point.
fn gone_folder(document: &Document, alias: Option<&str>, path: Option<&Path>) -> Option<PathBuf> {
    let noted = document
        .loaded_workspace
        .as_ref()?
        .mount_points
        .iter()
        .find(|noted| noted.alias.as_deref() == alias)?;
    let applies = match alias {
        Some(_) => path.is_none_or(|path| path == noted.folder),
        // Unresolved, for example as the folder is missing, it still applies.
        None => path
            .and_then(|path| path.canonicalize().ok())
            .is_none_or(|resolved| resolved.starts_with(&noted.mount_point)),
    };
    (applies && noted.is_gone()).then(|| noted.folder.clone())
}

/// How many journals a workspace without other pages must have to be recognised.
const ENOUGH_JOURNALS: usize = 3;

/// How many files are enough to recognise a workspace.
const KNOWN_FILES: usize = 50;

/// Some files of loaded journals or of other loaded pages of the workspace,
/// relative to it.
pub(super) fn known_files(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
    journals: bool,
) -> Vec<PathBuf> {
    document
        .pages()
        .filter(|page| page.file_signature.is_some())
        .filter(|page| match page.origin {
            PageOrigin::LocalNormal => !journals,
            PageOrigin::LocalJournal => journals,
            PageOrigin::Mounted { .. } => false,
        })
        .filter_map(|page| page_file_path_for_page(page, workspace_dir, config, false).ok())
        .filter_map(|file| Some(file.strip_prefix(workspace_dir).ok()?.to_path_buf()))
        .take(KNOWN_FILES)
        .collect()
}

/// Whether at least half of `files` exist. Some may have been deleted or
/// renamed on another computer.
pub(super) fn most_exist(files: &[PathBuf], workspace_dir: &Path) -> bool {
    let there = files
        .iter()
        .filter(|file| workspace_dir.join(file).is_file())
        .count();
    there * 2 >= files.len()
}
