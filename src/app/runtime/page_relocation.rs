//! Which other file a page continues with when its own file is moved outside
//! Sinota (`spec/95-persistence.md` §2.1).

use std::path::{Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, Page, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;
use crate::core::persistence::{
    disconnected_folder, is_local_page_path, page_file_path, page_file_path_for_page,
};

/// Origin and local path which `page` gets at `path`.
pub(crate) struct PageLocation {
    pub(crate) origin: PageOrigin,
    pub(crate) local_path: Option<PathBuf>,
}

/// The location of `page` at `path`, if that is a place scanned for it. A
/// mounted page stays in its mount.
pub(crate) fn location_at(
    workspace_dir: &Path,
    path: &Path,
    page: &Page,
    persistence: &PersistenceConfig,
) -> Option<PageLocation> {
    let mounted = |origin| PageLocation {
        origin,
        local_path: None,
    };
    match &page.origin {
        PageOrigin::Mounted { mount_alias, .. } => {
            resolve_import_origin_for_event_path(workspace_dir, path)
                .filter(|origin| {
                    matches!(origin, PageOrigin::Mounted { mount_alias: found, .. }
                        if found == mount_alias)
                })
                .map(mounted)
        }
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            if let Some(origin) = resolve_import_origin_for_event_path(workspace_dir, path) {
                return Some(mounted(origin));
            }
            is_local_page_path(path, workspace_dir, persistence).then(|| PageLocation {
                origin: page.origin.clone(),
                local_path: Some(
                    path.strip_prefix(workspace_dir)
                        .unwrap_or(path)
                        .to_path_buf(),
                ),
            })
        }
    }
}

/// The location at which `page` takes over the file at `path`: only once its
/// own file is gone. Before, the other file is a duplicate. A page which never
/// had a file has nothing that could have moved, and the files of a
/// disconnected drive are not gone.
pub(crate) fn takeover_location(
    document: &Document,
    workspace_dir: &Path,
    path: &Path,
    page: &Page,
    persistence: &PersistenceConfig,
) -> Option<PageLocation> {
    let own_path = page_file_path_for_page(page, workspace_dir, persistence, false).ok()?;
    if page.file_signature.is_none()
        || own_path.exists()
        || !path.is_file()
        || disconnected_folder(document, page, workspace_dir, persistence).is_some()
    {
        return None;
    }
    location_at(workspace_dir, path, page, persistence)
}

/// Another file of a page whose own file is gone: the duplicate seen earlier or
/// the file at the computed path.
pub(crate) fn other_file_of_page(
    document: &Document,
    workspace_dir: &Path,
    page: &Page,
    duplicate: Option<&PathBuf>,
    persistence: &PersistenceConfig,
) -> Option<PathBuf> {
    let computed = page_file_path(
        &page.key,
        &page.display_name,
        workspace_dir,
        persistence,
        false,
    )
    .ok();
    duplicate
        .cloned()
        .into_iter()
        .chain(computed)
        .find(|path| takeover_location(document, workspace_dir, path, page, persistence).is_some())
}

/// The mounted origin of a file, if it lies in a mount.
pub(crate) fn resolve_import_origin_for_event_path(
    workspace_dir: &Path,
    event_file_path: &Path,
) -> Option<PageOrigin> {
    // Cached: loading anew fails for all mounts while the folder of one is
    // missing.
    let mounts = load_workspace_mounts_cached(workspace_dir).ok()?;
    for mount in mounts {
        if event_file_path.starts_with(&mount.path) {
            let relative_path = event_file_path
                .strip_prefix(&mount.path)
                .ok()?
                .to_path_buf();
            return Some(PageOrigin::Mounted {
                mount_alias: mount.alias,
                relative_path,
            });
        }
    }
    None
}
