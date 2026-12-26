//! Which other file a page continues with when its own file is moved outside
//! Sinota (`spec/95-persistence.md` §2.1).

use std::path::{Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, Page, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;
use crate::core::persistence::{
    PagePlaces, disconnected_folder, page_file_path, page_file_path_for_page,
};

/// Origin and local path which `page` gets at `path`.
pub(crate) struct PageLocation {
    pub(crate) origin: PageOrigin,
    pub(crate) local_path: Option<PathBuf>,
}

/// The location of `page` at `path`, if that is a place scanned for pages. It
/// may move between the mounts and the workspace.
pub(crate) fn location_at(
    places: &PagePlaces,
    workspace_dir: &Path,
    path: &Path,
    page: &Page,
) -> Option<PageLocation> {
    let found = places.page_origin(path)?;
    // A page which stays local keeps its kind; its name is what it was.
    let origin = match (&page.origin, found) {
        (PageOrigin::Mounted { .. }, found) => found,
        (_, found @ PageOrigin::Mounted { .. }) => found,
        (local, _) => local.clone(),
    };
    let local_path = (!matches!(origin, PageOrigin::Mounted { .. })).then(|| {
        path.strip_prefix(workspace_dir)
            .unwrap_or(path)
            .to_path_buf()
    });
    Some(PageLocation { origin, local_path })
}

/// The places scanned for pages as they are now.
pub(crate) fn page_places(workspace_dir: &Path, persistence: &PersistenceConfig) -> PagePlaces {
    // Cached: loading anew fails for all mounts while the folder of one is
    // missing.
    let mounts = load_workspace_mounts_cached(workspace_dir).unwrap_or_default();
    PagePlaces::new(workspace_dir, &mounts, persistence)
}

/// Whether two paths differ only in case and name the same file, as after a
/// renaming in case on a file system which ignores it.
pub(crate) fn differs_in_case_only(a: &Path, b: &Path) -> bool {
    a != b
        && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        && matches!(
            (a.canonicalize(), b.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        )
}

/// Whether the file system spells `path` as it is given, from the first part in
/// which `other` differs.
fn is_spelled_as_on_disk(path: &Path, other: &Path) -> bool {
    let same = path
        .components()
        .zip(other.components())
        .take_while(|(a, b)| a == b)
        .count();
    let tail: PathBuf = path.components().skip(same).collect();
    path.canonicalize()
        .is_ok_and(|canonical| canonical.ends_with(tail))
}

/// The location at which `page` takes over the file at `path`: only once its
/// own file is gone, or was renamed in case. Before, the other file is a
/// duplicate. A page which never had a file has nothing that could have moved,
/// and the files of a disconnected drive are not gone.
pub(crate) fn takeover_location(
    places: &PagePlaces,
    document: &Document,
    workspace_dir: &Path,
    path: &Path,
    page: &Page,
    persistence: &PersistenceConfig,
) -> Option<PageLocation> {
    let own_path = page_file_path_for_page(page, workspace_dir, persistence, false).ok()?;
    let renamed_in_case =
        differs_in_case_only(&own_path, path) && is_spelled_as_on_disk(path, &own_path);
    if page.file_signature.is_none()
        || (own_path.exists() && !renamed_in_case)
        || !path.is_file()
        || disconnected_folder(document, page, workspace_dir, persistence).is_some()
    {
        return None;
    }
    location_at(places, workspace_dir, path, page)
}

/// Another file of a page whose own file is gone: the duplicate seen earlier or
/// the file at the computed path.
pub(crate) fn other_file_of_page(
    places: &PagePlaces,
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
    duplicate.cloned().into_iter().chain(computed).find(|path| {
        takeover_location(places, document, workspace_dir, path, page, persistence).is_some()
    })
}
