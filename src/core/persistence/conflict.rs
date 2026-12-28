//! Save-conflict detection (spec/96-file-reload.md section 4.3).
//!
//! A conflict exists when a page's file changed or disappeared on disk since
//! the agreed base: the last on-disk signature Sinota loaded or wrote.

use std::path::Path;

use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, FileSignature, Page, PageKey};

use super::{PageFile, SavedContent, file_signature_from_path, page_file_path_for_page, pathing};

/// How a page's file diverged from the agreed base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveConflictKind {
    /// The file content (size or content hash) changed on disk.
    Modified,
    /// The file was removed from disk.
    Deleted,
    /// The file exists but its state cannot be read. The page is not written
    /// and the check is retried later; no conflict copy is made.
    Unreadable,
}

/// A page whose destructive write was skipped because of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveConflict {
    pub page_key: PageKey,
    pub kind: SaveConflictKind,
}

/// Make the file of an unsaved page its base if it holds exactly what a save would
/// write. A saved page is reloaded instead, as its name can have changed too.
pub fn adopt_written_file(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) {
    let Some(page) = document.get_page(page_key) else {
        return;
    };
    let base = page.file_signature;
    if base.is_some() && !page.dirty {
        return;
    }
    // A file in the folder which a disconnected drive leaves behind is not that
    // of the page.
    if super::disconnected_folder(document, page, workspace_dir, config).is_some() {
        return;
    }
    let Ok(path) = page_file_path_for_page(page, workspace_dir, config, false) else {
        return;
    };
    let content = PageFile::from_page_in_document(page, document).to_file_content();
    // One signature is both compared and kept: a file replaced after a
    // separate comparison would become the base and be overwritten.
    let Some(found) = file_signature_from_path(&path).filter(|found| {
        found.size_bytes == content.len() as u64
            && found.content_hash == pathing::content_hash(content.as_bytes())
    }) else {
        return;
    };
    // A running autosave recognises its page by the base, including the time.
    if base.is_some_and(|base| {
        base.size_bytes == found.size_bytes && base.content_hash == found.content_hash
    }) {
        return;
    }
    if let Some(page) = document.get_page_mut(page_key) {
        page.mtime = Some(found.modified);
        page.file_signature = Some(found);
    }
}

/// Make the file of a recovered page its base if it holds what a save of Sinota
/// was writing. Returns whether it does.
pub(super) fn adopt_saved_content(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &PersistenceConfig,
    saved: SavedContent,
) -> bool {
    let Some(page) = document.get_page(page_key) else {
        return false;
    };
    let Ok(path) = page_file_path_for_page(page, workspace_dir, config, false) else {
        return false;
    };
    let Some(found) = file_signature_from_path(&path).filter(|found| {
        found.size_bytes == saved.size_bytes && found.content_hash == saved.content_hash
    }) else {
        return false;
    };
    if let Some(page) = document.get_page_mut(page_key) {
        page.mtime = Some(found.modified);
        page.file_signature = Some(found);
    }
    true
}

/// Whether the page was never saved and no block of it has text. Its file, if
/// there is one, is loaded without a conflict copy.
pub fn is_new_page_without_text(document: &Document, page_key: &PageKey) -> bool {
    document
        .get_page(page_key)
        .is_some_and(|page| page.file_signature.is_none())
        && document
            .blocks_for_page(page_key)
            .iter()
            .all(|block| block.text_content().trim().is_empty())
}

/// Whether a failed read means that there is no file at `path`, rather than one
/// whose state cannot be read.
fn holds_no_file(path: &Path, error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{InvalidFilename, NotADirectory, NotFound};

    // A folder in the way or a name the file system rejects makes the write
    // fail, which is reported as such.
    matches!(error.kind(), NotFound | NotADirectory | InvalidFilename) || path.is_dir()
}

/// Compare the file at `path` with the agreed `base` signature.
///
/// Only content counts (size and content hash); a changed modification time
/// alone is not a change. `own_signatures` are further disk states known to
/// be written by Sinota itself; they never count as a change. Without a base
/// every other existing file is a change, and a missing one is no conflict. An
/// unreadable file fails closed as `Unreadable`.
pub fn detect_disk_conflict(
    path: &Path,
    base: Option<FileSignature>,
    own_signatures: &[FileSignature],
) -> Option<SaveConflictKind> {
    read_unchanged_file(path, base, own_signatures).err()
}

/// Read the file at `path` if it is no conflict by [`detect_disk_conflict`]. The
/// bytes are the compared ones, for callers which remove the file and may have to
/// write it again.
fn read_unchanged_file(
    path: &Path,
    base: Option<FileSignature>,
    own_signatures: &[FileSignature],
) -> Result<Option<Vec<u8>>, SaveConflictKind> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if base.is_none() && holds_no_file(path, &error) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(SaveConflictKind::Deleted);
        }
        Err(_) => return Err(SaveConflictKind::Unreadable),
    };
    let size_bytes = bytes.len() as u64;
    let content_hash = pathing::content_hash(&bytes);
    let same_content = |signature: &FileSignature| {
        signature.size_bytes == size_bytes && signature.content_hash == content_hash
    };
    if base.iter().chain(own_signatures).any(same_content) {
        return Ok(Some(bytes));
    }
    Err(SaveConflictKind::Modified)
}

/// Conflict state of a page against its file, using the page's own base and
/// last local save signature.
pub fn detect_page_conflict(page: &Page, path: &Path) -> Option<SaveConflictKind> {
    read_unchanged_page_file(page, path).err()
}

/// Content of the file of a page if it is no conflict by [`detect_page_conflict`];
/// `None` if a page without a base has no file.
pub fn read_unchanged_page_file(
    page: &Page,
    path: &Path,
) -> Result<Option<Vec<u8>>, SaveConflictKind> {
    let own: Vec<FileSignature> = page.last_local_save_signature.into_iter().collect();
    read_unchanged_file(path, page.file_signature, &own)
}
