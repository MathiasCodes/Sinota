//! Save-conflict detection (spec/96-file-reload.md section 4.3).
//!
//! A conflict exists when a page's file changed or disappeared on disk since
//! the agreed base: the last on-disk signature Sinota loaded or wrote.

use std::path::Path;

use crate::core::document::{FileSignature, Page, PageKey};

use super::{is_externally_modified, pathing};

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

/// Compare the file at `path` with the agreed `base` signature.
///
/// Only content counts (size and content hash); a changed modification time
/// alone is not a change. `own_signatures` are further disk states known to
/// be written by Sinota itself; they never count as a change. Without a base
/// there is nothing to compare against, so no conflict is reported. With a
/// base, an unreadable file fails closed as `Unreadable`.
pub fn detect_disk_conflict(
    path: &Path,
    base: Option<FileSignature>,
    own_signatures: &[FileSignature],
) -> Option<SaveConflictKind> {
    let base = base?;
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Some(SaveConflictKind::Deleted);
        }
        Err(_) => return Some(SaveConflictKind::Unreadable),
    };
    if let Ok(modified) = metadata.modified() {
        let size_bytes = metadata.len();
        let quick_match = |signature: &FileSignature| {
            signature.modified == modified && signature.size_bytes == size_bytes
        };
        if quick_match(&base) || own_signatures.iter().any(quick_match) {
            return None;
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Some(SaveConflictKind::Deleted);
        }
        Err(_) => return Some(SaveConflictKind::Unreadable),
    };
    let size_bytes = bytes.len() as u64;
    let content_hash = pathing::content_hash(&bytes);
    let same_content = |signature: &FileSignature| {
        signature.size_bytes == size_bytes && signature.content_hash == content_hash
    };
    if same_content(&base) || own_signatures.iter().any(same_content) {
        return None;
    }
    Some(SaveConflictKind::Modified)
}

/// Conflict state of a page against its file, using the page's own base and
/// last local save signature.
pub fn detect_page_conflict(page: &Page, path: &Path) -> Option<SaveConflictKind> {
    if page.file_signature.is_none() {
        return is_externally_modified(page, path).then_some(SaveConflictKind::Modified);
    }
    let own: Vec<FileSignature> = page.last_local_save_signature.into_iter().collect();
    detect_disk_conflict(path, page.file_signature, &own)
}
