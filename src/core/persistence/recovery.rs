use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::document::{BlockId, Document, FileSignature, PageKey};

use super::{PageFile, PersistenceError};

#[cfg(test)]
use super::AtomicWriteFailpoint;

const RECOVERY_ARTIFACT_VERSION: u32 = 1;
const RECOVERY_ARTIFACT_FILE: &str = "dirty-pages.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecoveryArtifact {
    version: u32,
    pages: Vec<RecoveryPageSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecoveryPageSnapshot {
    key: String,
    display_name: String,
    markdown: String,
    /// Agreed on-disk base of the page when the snapshot was written. Absent
    /// in artifacts of older versions and for pages never saved.
    #[serde(default)]
    base: Option<RecoveryBase>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct RecoveryBase {
    modified: std::time::SystemTime,
    size_bytes: u64,
    content_hash: u64,
}

impl RecoveryBase {
    fn from_signature(signature: FileSignature) -> Self {
        Self {
            modified: signature.modified,
            size_bytes: signature.size_bytes,
            content_hash: signature.content_hash,
        }
    }

    fn to_signature(self) -> FileSignature {
        FileSignature {
            modified: self.modified,
            size_bytes: self.size_bytes,
            content_hash: self.content_hash,
        }
    }
}

fn recovery_artifact_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir
        .join(".sinota")
        .join("recovery")
        .join(RECOVERY_ARTIFACT_FILE)
}

/// Persist a recovery artifact for all dirty pages.
///
/// Returns the number of pages written to the artifact.
pub fn write_recovery_artifact(
    document: &Document,
    workspace_dir: &Path,
) -> Result<usize, PersistenceError> {
    write_recovery_artifact_impl(document, workspace_dir, None, &HashSet::new())
}

/// Like [`write_recovery_artifact`], leaving out pages whose local version is
/// already kept in a conflict copy (spec/96-file-reload.md section 4.3).
pub fn write_recovery_artifact_excluding(
    document: &Document,
    workspace_dir: &Path,
    excluded: &HashSet<PageKey>,
) -> Result<usize, PersistenceError> {
    write_recovery_artifact_impl(document, workspace_dir, None, excluded)
}

#[cfg(test)]
pub(crate) fn write_recovery_artifact_with_failpoint(
    document: &Document,
    workspace_dir: &Path,
    failpoint: AtomicWriteFailpoint,
) -> Result<usize, PersistenceError> {
    write_recovery_artifact_impl(document, workspace_dir, Some(failpoint), &HashSet::new())
}

fn write_recovery_artifact_impl(
    document: &Document,
    workspace_dir: &Path,
    #[cfg(test)] failpoint: Option<AtomicWriteFailpoint>,
    #[cfg(not(test))] _failpoint: Option<()>,
    excluded: &HashSet<PageKey>,
) -> Result<usize, PersistenceError> {
    let dirty_pages: Vec<_> = document
        .get_dirty_pages()
        .into_iter()
        .filter(|page| !excluded.contains(&page.key))
        .collect();
    if dirty_pages.is_empty() {
        clear_recovery_artifact(workspace_dir)?;
        return Ok(0);
    }

    let mut snapshots = Vec::with_capacity(dirty_pages.len());
    for page in &dirty_pages {
        let page_file = PageFile::from_page_in_document(page, document);
        let markdown = page_file.to_markdown_with_permanent_ids(&page_file.permanent_block_ids);
        snapshots.push(RecoveryPageSnapshot {
            key: page.key.as_str().to_string(),
            display_name: page.display_name.clone(),
            markdown,
            base: page.file_signature.map(RecoveryBase::from_signature),
        });
    }

    let artifact = RecoveryArtifact {
        version: RECOVERY_ARTIFACT_VERSION,
        pages: snapshots,
    };

    let path = recovery_artifact_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_vec_pretty(&artifact)?;
    #[cfg(test)]
    write_recovery_payload_atomically(&path, &payload, failpoint)?;
    #[cfg(not(test))]
    write_recovery_payload_atomically(&path, &payload, _failpoint)?;

    Ok(artifact.pages.len())
}

fn write_recovery_payload_atomically(
    path: &Path,
    payload: &[u8],
    #[cfg(test)] failpoint: Option<AtomicWriteFailpoint>,
    #[cfg(not(test))] _failpoint: Option<()>,
) -> Result<(), PersistenceError> {
    #[cfg(test)]
    if let Some(failpoint) = failpoint {
        return super::atomic_write::write_file_atomically_with_failpoint(path, payload, failpoint)
            .map_err(PersistenceError::from);
    }

    super::atomic_write::write_file_atomically(path, payload).map_err(PersistenceError::from)
}

#[cfg(test)]
pub(crate) fn recovery_artifact_staged_files(workspace_dir: &Path) -> Vec<PathBuf> {
    super::atomic_staged_files_for_destination(&recovery_artifact_path(workspace_dir))
}

#[cfg(test)]
pub(crate) fn recovery_artifact_path_for_tests(workspace_dir: &Path) -> PathBuf {
    recovery_artifact_path(workspace_dir)
}

/// Remove the recovery artifact on clean shutdown or when no dirty pages remain.
pub fn clear_recovery_artifact(workspace_dir: &Path) -> Result<(), PersistenceError> {
    let path = recovery_artifact_path(workspace_dir);
    if path.exists() {
        std::fs::remove_file(&path)?;
    }

    if let Some(parent) = path.parent() {
        let _ = std::fs::remove_dir(parent);
    }

    Ok(())
}

/// Recover unsaved dirty pages from a previously persisted recovery artifact.
///
/// Returns the recovered page keys. If no artifact exists, returns an empty vector.
pub fn recover_dirty_pages(
    document: &mut Document,
    workspace_dir: &Path,
) -> Result<Vec<PageKey>, PersistenceError> {
    let path = recovery_artifact_path(workspace_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }

    let payload = std::fs::read(path)?;
    let artifact: RecoveryArtifact = serde_json::from_slice(&payload)?;
    if artifact.pages.is_empty() {
        return Ok(Vec::new());
    }

    let mut recovered_keys = Vec::new();

    for snapshot in artifact.pages {
        let page_file =
            PageFile::from_markdown(&snapshot.markdown, &snapshot.key, &snapshot.display_name);
        let (mut recovered_page, mut recovered_blocks, validation_report) =
            page_file.to_page_and_blocks();
        super::log_validation_report(&recovered_page.key, &validation_report);
        if recovered_page.is_default() {
            continue;
        }

        let page_key = recovered_page.key.clone();
        let recorded_base = snapshot.base;
        let preserved_signatures = document.get_page(&page_key).map(|page| {
            (
                page.mtime,
                page.file_signature,
                page.last_local_save_signature,
                page.line_ending,
            )
        });

        let old_block_ids: Vec<BlockId> = document
            .blocks_for_page(&page_key)
            .iter()
            .map(|block| block.id)
            .collect();
        for block_id in old_block_ids {
            document.remove_block(&block_id);
        }

        if let Some((mtime, file_signature, last_local_save_signature, line_ending)) =
            preserved_signatures
        {
            recovered_page.mtime = mtime;
            recovered_page.line_ending = line_ending;
            recovered_page.file_signature = file_signature;
            recovered_page.last_local_save_signature = last_local_save_signature;
        }
        // The recovered local version rests on the recorded base, not on the
        // disk state loaded now. A file that changed since then therefore
        // shows up as a conflict instead of being overwritten
        // (spec/96-file-reload.md section 4.3).
        if let Some(base) = recorded_base {
            recovered_page.file_signature = Some(base.to_signature());
        }
        recovered_page.dirty = true;
        super::log_within_file_duplicates(&page_key, &page_file.duplicate_id_repairs);

        // Blocks of other pages keep their IDs; the recovered copy becomes temporary.
        super::make_cross_page_duplicates_temporary(
            &mut recovered_page,
            &mut recovered_blocks,
            |id| {
                document.get_block(id)?;
                Some(
                    document
                        .find_page_of_block(id)
                        .map(|page| page.key.as_str().to_string())
                        .unwrap_or_else(|| "unknown".to_string()),
                )
            },
        );

        document.insert_page(recovered_page);
        for (_, block) in recovered_blocks {
            document.insert_block(block);
        }

        recovered_keys.push(page_key);
    }

    Ok(recovered_keys)
}
