use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::config::PersistenceConfig;
use crate::core::document::{BlockId, Document, FileSignature, LineEnding, PageKey, PageOrigin};
use crate::core::mounts::load_workspace_mounts;

use super::{PageFile, PagePlaces, PersistenceError, display_name_from_filename};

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
    /// Agreed on-disk base of the page when the snapshot was written. `None`
    /// if the entry is absent, as in artifacts of older versions;
    /// `Some(None)` (`null`) for a page never saved.
    #[serde(default, deserialize_with = "present_base")]
    base: Option<Option<RecoveryBase>>,
    /// Mount of a mounted page, needed if the page is not loaded at recovery:
    /// it was never saved or its file is gone.
    #[serde(default)]
    mount: Option<RecoveryMount>,
    /// File of a local page (`Page::local_path`), needed in the same case.
    #[serde(default)]
    local_path: Option<PathBuf>,
    /// Style of the file, needed in the same case. Missing in artifacts of older
    /// versions.
    #[serde(default)]
    line_ending: Option<LineEnding>,
}

/// Tell an entry which says `null` from a missing one.
fn present_base<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<RecoveryBase>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecoveryMount {
    alias: String,
    relative_path: PathBuf,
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

/// Whether a recorded path names a Markdown file below its mount.
fn is_mount_file(path: &Path) -> bool {
    path.components()
        .all(|component| matches!(component, Component::Normal(_)))
        && path.extension().is_some_and(|extension| extension == "md")
}

/// The origin of the page `key` at a recorded local path, if loading would read
/// that file as this page. Another path could lead a save to any file.
fn local_origin_at(
    path: &Path,
    key: &PageKey,
    workspace_dir: &Path,
    places: &PagePlaces,
) -> Option<PageOrigin> {
    let climbs = path
        .components()
        .any(|component| matches!(component, Component::ParentDir));
    let name = path.file_name()?.to_str()?;
    if climbs || PageKey::from_name(&display_name_from_filename(name)) != *key {
        return None;
    }
    places
        .origin_by_place(&workspace_dir.join(path))
        .filter(|origin| !matches!(origin, PageOrigin::Mounted { .. }))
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
            base: Some(page.file_signature.map(RecoveryBase::from_signature)),
            mount: match &page.origin {
                // A path which is not UTF-8 cannot be written to JSON.
                PageOrigin::Mounted {
                    mount_alias,
                    relative_path,
                } if relative_path.to_str().is_some() => Some(RecoveryMount {
                    alias: mount_alias.clone(),
                    relative_path: relative_path.clone(),
                }),
                _ => None,
            },
            local_path: page
                .local_path
                .clone()
                .filter(|path| path.to_str().is_some()),
            line_ending: Some(page.line_ending),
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
/// Assumes the default directories; [`recover_pages`] takes the configured ones.
pub fn recover_dirty_pages(
    document: &mut Document,
    workspace_dir: &Path,
) -> Result<Vec<PageKey>, PersistenceError> {
    let config = PersistenceConfig::default();
    recover_pages(document, workspace_dir, &config).map(|recovered| recovered.keys)
}

/// The pages taken from a recovery artifact.
#[derive(Debug, Default)]
pub struct RecoveredPages {
    pub keys: Vec<PageKey>,
    /// Those which were never saved. A file of their name has to be checked
    /// with [`settle_never_saved_page`].
    pub never_saved: Vec<PageKey>,
}

/// Give a recovered page which was never saved its base
/// (spec/96-file-reload.md section 4.3): the file if it holds what a save would
/// write, otherwise none.
pub fn settle_never_saved_page(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) {
    // The page loaded from a file of its name has left that file's signature.
    if let Some(page) = document.get_page_mut(page_key) {
        page.file_signature = None;
        page.last_local_save_signature = None;
    }
    super::conflict::adopt_written_file(document, page_key, workspace_dir, config);
}

/// [`recover_dirty_pages`], naming the pages which were never saved.
pub fn recover_pages(
    document: &mut Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> Result<RecoveredPages, PersistenceError> {
    let path = recovery_artifact_path(workspace_dir);
    if !path.exists() {
        return Ok(RecoveredPages::default());
    }

    let payload = std::fs::read(path)?;
    let artifact: RecoveryArtifact = serde_json::from_slice(&payload)?;
    if artifact.pages.is_empty() {
        return Ok(RecoveredPages::default());
    }

    let mut recovered = RecoveredPages::default();
    let mounts = load_workspace_mounts(workspace_dir).unwrap_or_default();
    let places = PagePlaces::new(workspace_dir, &mounts, config);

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
        // Without its mount configured, the page is recovered as a local one.
        if let Some(mount) = snapshot
            .mount
            .filter(|mount| is_mount_file(&mount.relative_path))
            .filter(|mount| mounts.iter().any(|found| found.alias == mount.alias))
        {
            recovered_page.origin = PageOrigin::Mounted {
                mount_alias: mount.alias,
                relative_path: mount.relative_path,
            };
        } else if let Some(local_path) = snapshot.local_path
            && let Some(origin) = local_origin_at(&local_path, &page_key, workspace_dir, &places)
        {
            recovered_page.origin = origin;
            recovered_page.local_path = Some(local_path);
        }
        if let Some(line_ending) = snapshot.line_ending {
            recovered_page.line_ending = line_ending;
        }
        // The loaded page knows where the file is now.
        let preserved = document.get_page(&page_key).map(|page| {
            (
                page.origin.clone(),
                page.local_path.clone(),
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

        if let Some((
            origin,
            local_path,
            mtime,
            file_signature,
            last_local_save_signature,
            line_ending,
        )) = preserved
        {
            recovered_page.origin = origin;
            recovered_page.local_path = local_path;
            recovered_page.mtime = mtime;
            recovered_page.line_ending = line_ending;
            recovered_page.file_signature = file_signature;
            recovered_page.last_local_save_signature = last_local_save_signature;
        }
        // The recovered local version rests on the recorded base, not on the
        // disk state loaded now. A file that changed since then therefore
        // shows up as a conflict instead of being overwritten
        // (spec/96-file-reload.md section 4.3).
        if let Some(Some(base)) = recorded_base {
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

        if matches!(recorded_base, Some(None)) {
            recovered.never_saved.push(page_key.clone());
        }
        recovered.keys.push(page_key);
    }

    Ok(recovered)
}
