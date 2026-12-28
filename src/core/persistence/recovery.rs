use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::core::config::PersistenceConfig;
use crate::core::document::{
    BlockId, Document, FileSignature, LineEnding, LoadedWorkspace, PageKey, PageOrigin, StoredText,
};
use crate::core::logging::LogLevel;
use crate::core::mounts::load_workspace_mounts;

use super::recovery_fallback::{
    FallbackWorkspace, MovedRecovery, RecoveryFallbacks, UnreadableArtifact, WithheldReason,
    WithheldRecovery, read_fallbacks,
};
use super::{PageFile, PagePlaces, PersistenceError, display_name_from_filename};

#[cfg(test)]
use super::AtomicWriteFailpoint;

const RECOVERY_ARTIFACT_VERSION: u32 = 1;
const RECOVERY_ARTIFACT_FILE: &str = "dirty-pages.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RecoveryArtifact {
    version: u32,
    pub(super) pages: Vec<RecoveryPageSnapshot>,
    /// Missing in artifacts of older versions.
    #[serde(default)]
    written: Option<SystemTime>,
    /// The loading of the workspace whose unsaved text this is. Missing in
    /// artifacts of older versions.
    #[serde(default)]
    session: Option<String>,
    /// What this session has recovered from earlier ones. An artifact of theirs
    /// which could not be removed is outdated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recovered: Vec<StoredText>,
    /// The workspace, if the artifact lies outside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) fallback_of: Option<FallbackWorkspace>,
}

impl RecoveryArtifact {
    pub(super) fn new(
        document: &Document,
        pages: Vec<RecoveryPageSnapshot>,
        fallback_of: Option<FallbackWorkspace>,
    ) -> Self {
        let loaded = document.loaded_workspace.as_ref();
        Self {
            version: RECOVERY_ARTIFACT_VERSION,
            pages,
            written: Some(loaded.map_or_else(SystemTime::now, LoadedWorkspace::now)),
            session: loaded.map(|workspace| workspace.session.to_string()),
            recovered: loaded.map_or_else(Vec::new, |workspace| workspace.recovered.clone()),
            fallback_of,
        }
    }

    pub(super) fn stored_text(&self) -> Option<StoredText> {
        Some(StoredText {
            session: self.session.clone()?,
            written: self.written?,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RecoveryPageSnapshot {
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
    /// What a save running while the snapshot was taken writes. A file with this
    /// content is Sinota's own save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saving: Option<SavedContent>,
}

/// Size and hash of the content which a save writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedContent {
    pub size_bytes: u64,
    pub content_hash: u64,
}

/// The saves which are running or about to run.
pub type RunningSaves = HashMap<PageKey, SavedContent>;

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
    let name = path.file_name()?.to_str()?;
    if !places.climbs_as_configured(path)
        || PageKey::from_name(&display_name_from_filename(name)) != *key
    {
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
    write_recovery_artifact_impl(
        document,
        workspace_dir,
        None,
        &HashSet::new(),
        &RunningSaves::new(),
    )
}

/// Like [`write_recovery_artifact`], leaving out pages whose local version is
/// already kept in a conflict copy (spec/96-file-reload.md section 4.3).
pub fn write_recovery_artifact_excluding(
    document: &Document,
    workspace_dir: &Path,
    excluded: &HashSet<PageKey>,
    saving: &RunningSaves,
) -> Result<usize, PersistenceError> {
    write_recovery_artifact_impl(document, workspace_dir, None, excluded, saving)
}

#[cfg(test)]
pub(crate) fn write_recovery_artifact_with_failpoint(
    document: &Document,
    workspace_dir: &Path,
    failpoint: AtomicWriteFailpoint,
) -> Result<usize, PersistenceError> {
    write_recovery_artifact_impl(
        document,
        workspace_dir,
        Some(failpoint),
        &HashSet::new(),
        &RunningSaves::new(),
    )
}

fn write_recovery_artifact_impl(
    document: &Document,
    workspace_dir: &Path,
    #[cfg(test)] failpoint: Option<AtomicWriteFailpoint>,
    #[cfg(not(test))] _failpoint: Option<()>,
    excluded: &HashSet<PageKey>,
    saving: &RunningSaves,
) -> Result<usize, PersistenceError> {
    let pages = snapshot_dirty_pages(document, excluded, saving);
    if pages.is_empty() {
        clear_recovery_artifact(workspace_dir)?;
        return Ok(0);
    }

    let artifact = RecoveryArtifact::new(document, pages, None);
    let path = recovery_artifact_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(test)]
    write_artifact(&path, &artifact, failpoint)?;
    #[cfg(not(test))]
    write_artifact(&path, &artifact, _failpoint)?;

    Ok(artifact.pages.len())
}

/// The state of all dirty pages except the `excluded` ones.
pub(super) fn snapshot_dirty_pages(
    document: &Document,
    excluded: &HashSet<PageKey>,
    saving: &RunningSaves,
) -> Vec<RecoveryPageSnapshot> {
    let mut snapshots = Vec::new();
    for page in document.get_dirty_pages() {
        if excluded.contains(&page.key) {
            continue;
        }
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
            saving: saving.get(&page.key).copied(),
        });
    }

    snapshots
}

pub(super) fn write_artifact(
    path: &Path,
    artifact: &RecoveryArtifact,
    #[cfg(test)] failpoint: Option<AtomicWriteFailpoint>,
    #[cfg(not(test))] _failpoint: Option<()>,
) -> Result<(), PersistenceError> {
    let payload = serde_json::to_vec_pretty(artifact)?;
    #[cfg(test)]
    if let Some(failpoint) = failpoint {
        return super::atomic_write::write_file_atomically_with_failpoint(
            path, &payload, failpoint,
        )
        .map_err(PersistenceError::from);
    }

    super::atomic_write::write_file_atomically(path, &payload).map_err(PersistenceError::from)
}

pub(super) fn read_artifact(path: &Path) -> Result<Option<RecoveryArtifact>, PersistenceError> {
    match std::fs::read(path) {
        Ok(payload) => Ok(Some(serde_json::from_slice(&payload)?)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Keep an artifact in the workspace which cannot be read from being replaced by
/// the next one. A damaged one gets another name. One which only cannot be read
/// now stays for the next opening, so this session must not write there.
fn keep_unreadable(path: PathBuf, error: PersistenceError) -> UnreadableArtifact {
    let mut kept = UnreadableArtifact {
        path,
        error: error.to_string(),
        in_place: true,
    };
    if matches!(error, PersistenceError::Json(_)) {
        let name = format!("damaged-{}.json", uuid::Uuid::new_v4());
        let aside = kept.path.with_file_name(name);
        match std::fs::rename(&kept.path, &aside) {
            Ok(()) => {
                kept.path = aside;
                kept.in_place = false;
            }
            Err(error) => crate::log_event!(
                LogLevel::Warn,
                "RECOVERY_SET_ASIDE_FAILED",
                "path" => kept.path.display(),
                "error" => error.to_string()
            ),
        }
    }
    kept
}

/// Choose the pages to recover, first from the artifact in the workspace, as the
/// next one replaces it, then from the newest fallback on.
///
/// Of one session only its newest artifact counts, and none whose text another
/// session has recovered and stored again. If two sessions differ about a page,
/// the later artifact waits for the next opening. The text of the first one is
/// in the file by then, so the other becomes a conflict copy.
///
/// Also returns what counts as recovered now.
fn choose_snapshots(
    in_workspace: Option<RecoveryArtifact>,
    mut outside: Vec<(PathBuf, RecoveryArtifact)>,
    fallbacks: &mut RecoveryFallbacks,
) -> (Vec<RecoveryPageSnapshot>, Vec<StoredText>) {
    outside.sort_by_key(|(_, artifact)| std::cmp::Reverse(artifact.written));
    let artifacts: Vec<_> = in_workspace
        .map(|artifact| (None, artifact))
        .into_iter()
        .chain(outside.into_iter().map(|(path, found)| (Some(path), found)))
        .collect();
    let stored: Vec<_> = artifacts
        .iter()
        .filter_map(|(_, artifact)| artifact.stored_text())
        .collect();
    let recovered_before: Vec<_> = artifacts
        .iter()
        .flat_map(|(_, artifact)| artifact.recovered.clone())
        .collect();
    // A session still running can have stored newer text since it was recovered.
    let is_outdated = |text: &StoredText| {
        stored
            .iter()
            .any(|other| other.session == text.session && other.written > text.written)
            || recovered_before
                .iter()
                .any(|other| other.session == text.session && other.written >= text.written)
    };

    let mut chosen: HashMap<String, RecoveryPageSnapshot> = HashMap::new();
    let mut order = Vec::new();
    let mut recovered = Vec::new();
    for (path, artifact) in artifacts {
        let text = artifact.stored_text();
        // Only text which is taken over now is reported with its former path.
        let not_moved = |moved: &MovedRecovery| Some(&moved.path) != path.as_ref();
        if text.as_ref().is_some_and(&is_outdated) {
            fallbacks.moved.retain(not_moved);
        } else {
            let differs = artifact.pages.iter().any(|page| {
                chosen
                    .get(&page.key)
                    .is_some_and(|other| other.markdown != page.markdown)
            });
            if let Some(path) = path.clone().filter(|_| differs) {
                fallbacks.moved.retain(|moved| moved.path != path);
                fallbacks.withheld.push(WithheldRecovery {
                    path,
                    pages: artifact.pages.len(),
                    reason: WithheldReason::OtherText,
                });
                continue;
            }
            for page in artifact.pages {
                if !chosen.contains_key(&page.key) {
                    order.push(page.key.clone());
                    chosen.insert(page.key.clone(), page);
                }
            }
        }
        fallbacks.applied.extend(path);
        recovered.extend(text);
        recovered.extend(artifact.recovered);
    }
    let snapshots = order
        .iter()
        .filter_map(|page_key| chosen.remove(page_key))
        .collect();
    (snapshots, recovered)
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
    Ok(recover_pages(document, workspace_dir, &config).keys)
}

/// The pages taken from a recovery artifact.
#[derive(Debug, Default)]
pub struct RecoveredPages {
    pub keys: Vec<PageKey>,
    /// Those which were never saved. A file of their name has to be checked
    /// with [`settle_never_saved_page`].
    pub never_saved: Vec<PageKey>,
    /// Artifacts outside the workspace.
    pub fallbacks: RecoveryFallbacks,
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

/// [`recover_dirty_pages`], naming the pages which were never saved and the
/// artifacts outside the workspace.
pub fn recover_pages(
    document: &mut Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> RecoveredPages {
    let mut recovered = RecoveredPages::default();
    let outside = read_fallbacks(workspace_dir, config, &mut recovered.fallbacks);
    let path = recovery_artifact_path(workspace_dir);
    let in_workspace = read_artifact(&path).unwrap_or_else(|error| {
        recovered.fallbacks.unreadable = Some(keep_unreadable(path, error));
        None
    });
    recovered.fallbacks.in_workspace = in_workspace.is_some();
    let (snapshots, texts) = choose_snapshots(in_workspace, outside, &mut recovered.fallbacks);
    if let Some(workspace) = document.loaded_workspace.as_mut() {
        workspace.recovered = texts;
    }
    if snapshots.is_empty() {
        return recovered;
    }

    let mounts = load_workspace_mounts(workspace_dir).unwrap_or_default();
    let places = PagePlaces::new(workspace_dir, &mounts, config);

    for snapshot in snapshots {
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
        // A save of the recorded text writes exactly this. Parsed and rendered
        // again, some texts differ from it.
        let recorded_text = snapshot.line_ending.map(|line_ending| {
            let content = line_ending.apply(&snapshot.markdown);
            SavedContent {
                size_bytes: content.len() as u64,
                content_hash: super::pathing::content_hash(content.as_bytes()),
            }
        });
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
        // A block moved to a page recovered earlier can get its ID back.
        document.release_block_ids(&old_block_ids);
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
        let copies = super::make_cross_page_duplicates_temporary(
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
        document.record_copied_ids(copies);

        document.insert_page(recovered_page);
        for (_, block) in recovered_blocks {
            document.insert_block(block);
        }

        // A save of the recorded text, or the running one, may have completed,
        // the latter also if the page was edited after it had started.
        let is_saved = [recorded_text, snapshot.saving]
            .into_iter()
            .flatten()
            .any(|saved| {
                super::conflict::adopt_saved_content(
                    document,
                    &page_key,
                    workspace_dir,
                    config,
                    saved,
                )
            });
        if !is_saved && matches!(recorded_base, Some(None)) {
            recovered.never_saved.push(page_key.clone());
        }
        recovered.keys.push(page_key);
    }

    recovered
}
