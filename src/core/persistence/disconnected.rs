//! Content roots whose drive is disconnected (`spec/96-file-reload.md` §4.2).

use std::path::{Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, Page, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;

/// The folder of the content root of `page`, if that root is disconnected.
///
/// An unmounted drive leaves an empty folder or none. It only counts while
/// `document` holds a page with a known file there: a new mount or workspace
/// can be written to.
pub fn disconnected_folder(
    document: &Document,
    page: &Page,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> Option<PathBuf> {
    let folder = match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            let exists = workspace_dir.join(&config.pages_directory).exists()
                || workspace_dir.join(&config.journal_directory).exists();
            (!exists).then(|| workspace_dir.to_path_buf())?
        }
        PageOrigin::Mounted { mount_alias, .. } => {
            let mounts = load_workspace_mounts_cached(workspace_dir).ok()?;
            let mount = mounts.into_iter().find(|m| m.alias == *mount_alias)?;
            // Missing, not listable or without any entry.
            let has_entry = std::fs::read_dir(&mount.path)
                .is_ok_and(|mut entries| matches!(entries.next(), Some(Ok(_))));
            (!has_entry).then_some(mount.path)?
        }
    };
    document
        .pages()
        .any(|other| other.file_signature.is_some() && same_root(&other.origin, &page.origin))
        .then_some(folder)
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
