//! Content roots whose drive is disconnected (`spec/96-file-reload.md` §4.2).

use std::path::{Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, LoadedWorkspace, Page, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;

use super::page_file_path_for_page;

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
    let folder = match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            return is_workspace_disconnected(document, workspace_dir, config)
                .then(|| workspace_dir.to_path_buf());
        }
        PageOrigin::Mounted { mount_alias, .. } => {
            // The configuration is unreadable if it is on the same drive.
            let path = load_workspace_mounts_cached(workspace_dir)
                .ok()
                .and_then(|mounts| mounts.into_iter().find(|m| m.alias == *mount_alias))
                .map(|mount| mount.path);
            if let Some(folder) = gone_folder(document, Some(mount_alias), path.as_deref()) {
                return Some(folder);
            }
            let path = path?;
            // Missing, not listable or without any entry.
            let has_entry = std::fs::read_dir(&path)
                .is_ok_and(|mut entries| matches!(entries.next(), Some(Ok(_))));
            (!has_entry).then_some(path)?
        }
    };
    document
        .pages()
        .any(|other| other.file_signature.is_some() && same_root(&other.origin, &page.origin))
        .then_some(folder)
}

/// Whether the workspace itself is disconnected, by the rules of
/// [`disconnected_folder`].
pub fn is_workspace_disconnected(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> bool {
    if gone_folder(document, None, Some(workspace_dir)).is_some() {
        return true;
    }
    let known = document.pages().any(|page| {
        page.file_signature.is_some() && !matches!(page.origin, PageOrigin::Mounted { .. })
    });
    if !known {
        return false;
    }
    let exists = workspace_dir.join(&config.pages_directory).exists()
        || workspace_dir.join(&config.journal_directory).exists();
    if !exists {
        return true;
    }
    // Another start without the drive creates both in the folder left behind,
    // and a journal page. Files deleted in the loaded folder are deleted.
    let loaded = document
        .loaded_workspace
        .as_ref()
        .and_then(|workspace| workspace.folder_id);
    if loaded.is_none() || loaded == LoadedWorkspace::folder_id_of(workspace_dir) {
        return false;
    }
    let mut files = known_files(document, workspace_dir, config, false);
    if files.is_empty() {
        files = known_files(document, workspace_dir, config, true);
        // Perhaps this start was the one without the drive, which is back now.
        if files.len() < ENOUGH_JOURNALS {
            return false;
        }
    }
    !most_exist(&files, workspace_dir)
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

fn same_root(a: &PageOrigin, b: &PageOrigin) -> bool {
    match (a, b) {
        (
            PageOrigin::Mounted { mount_alias: a, .. },
            PageOrigin::Mounted { mount_alias: b, .. },
        ) => a == b,
        (PageOrigin::Mounted { .. }, _) | (_, PageOrigin::Mounted { .. }) => false,
        _ => true,
    }
}
