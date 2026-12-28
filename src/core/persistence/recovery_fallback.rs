//! Recovery artifacts outside the workspace, for the time in which it cannot be
//! written, for example because its drive is disconnected
//! (`spec/95-persistence.md` §10.4).

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::disconnected::{known_files, most_exist};
use super::recovery::{
    RecoveryArtifact, RunningSaves, read_artifact, snapshot_dirty_pages, write_artifact,
};
use super::{PagePlaces, PersistenceError};
use crate::core::config::PersistenceConfig;
use crate::core::document::{Document, PageKey, PageOrigin};
use crate::core::logging::LogLevel;

/// The workspace a fallback artifact belongs to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct FallbackWorkspace {
    /// Absolute path. Not valid UTF-8 is replaced, as JSON cannot hold it.
    path: String,
    /// The same without links, noted when the workspace was loaded: asking for
    /// it later could wait for a drive which is not there.
    resolved: Option<String>,
    /// Some of its files, relative to it. They tell a connected drive from the
    /// folder it leaves behind, in which Sinota can start as well.
    known_files: Vec<PathBuf>,
}

/// A fallback artifact which is not used for now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithheldRecovery {
    pub path: PathBuf,
    pub pages: usize,
    pub reason: WithheldReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithheldReason {
    /// The drive of the workspace is probably still disconnected.
    FilesMissing,
    /// Another session has left another text of one of its pages. This one is
    /// recovered at the next opening.
    OtherText,
}

/// A recovered fallback artifact which names another path of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedRecovery {
    pub path: PathBuf,
    /// The path of the workspace when the artifact was written.
    pub former: String,
}

/// The artifact in the workspace, if it could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableArtifact {
    /// Where it is now.
    pub path: PathBuf,
    pub error: String,
    /// It still has the name of the artifact in the workspace, so writing or
    /// removing that one would destroy it.
    pub in_place: bool,
}

/// The stored text found when a workspace is opened, apart from the recovered
/// pages.
#[derive(Debug, Default)]
pub struct RecoveryFallbacks {
    /// The artifact in the workspace was read. It may be removed like those in
    /// `applied`.
    pub in_workspace: bool,
    pub unreadable: Option<UnreadableArtifact>,
    /// Recovered. They may be removed once their pages are saved or written to
    /// another artifact.
    pub applied: Vec<PathBuf>,
    /// Those in `applied` whose text comes from another path.
    pub moved: Vec<MovedRecovery>,
    pub withheld: Vec<WithheldRecovery>,
}

/// Like [`write_recovery_artifact_excluding`](super::write_recovery_artifact_excluding),
/// but to the fallback artifact `own` of this session, or to a new one. Returns
/// its path and the number of its pages, or nothing if there is no page to
/// write.
pub fn write_recovery_fallback(
    document: &Document,
    workspace_dir: &Path,
    config: &PersistenceConfig,
    excluded: &HashSet<PageKey>,
    own: Option<&Path>,
    saving: &RunningSaves,
) -> Result<Option<(PathBuf, usize)>, PersistenceError> {
    let pages = snapshot_dirty_pages(document, excluded, saving);
    if pages.is_empty() {
        return Ok(None);
    }
    let count = pages.len();
    let folder = fallback_folder().ok_or_else(|| {
        std::io::Error::new(ErrorKind::NotFound, "no folder for application state")
    })?;
    create_private_folder(&folder)?;
    let path = match own {
        Some(path) => path.to_path_buf(),
        None => folder.join(format!("{}.json", uuid::Uuid::new_v4())),
    };

    // A start without the drive creates today's journal page there.
    let mut known = known_files(document, workspace_dir, config, false);
    if known.is_empty() {
        known = known_files(document, workspace_dir, config, true);
    }
    known.retain(|file| file.to_str().is_some());
    let loaded = document.loaded_workspace.as_ref();
    let workspace = FallbackWorkspace {
        path: absolute_text(workspace_dir),
        resolved: loaded
            .and_then(|loaded| loaded.resolved.as_ref())
            .map(|folder| folder.to_string_lossy().into_owned()),
        known_files: known,
    };
    let artifact = RecoveryArtifact::new(document, pages, Some(workspace));
    write_artifact(&path, &artifact, None)?;
    Ok(Some((path, count)))
}

pub fn remove_recovery_fallback(path: &Path) -> Result<(), PersistenceError> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Read the fallback artifacts of the workspace, also of its former paths.
/// Those whose drive is probably not back are only named in `found`.
pub(super) fn read_fallbacks(
    workspace_dir: &Path,
    config: &PersistenceConfig,
    found: &mut RecoveryFallbacks,
) -> Vec<(PathBuf, RecoveryArtifact)> {
    let mut artifacts = Vec::new();
    let opened = absolute_text(workspace_dir);
    let resolved = workspace_dir
        .canonicalize()
        .ok()
        .map(|folder| folder.to_string_lossy().into_owned());
    let files = fallback_folder().and_then(|folder| std::fs::read_dir(folder).ok());
    for path in files
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
    {
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let artifact = match read_artifact(&path) {
            Ok(Some(artifact)) => artifact,
            Ok(None) => continue,
            Err(error) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "RECOVERY_LOAD_FAILED",
                    "path" => path.display(),
                    "error" => error.to_string()
                );
                continue;
            }
        };
        let Some(workspace) = &artifact.fallback_of else {
            continue;
        };
        let is_this =
            workspace.path == opened || (resolved.is_some() && workspace.resolved == resolved);
        if !is_this {
            if has_moved_here(workspace, workspace_dir, config) {
                found.moved.push(MovedRecovery {
                    path: path.clone(),
                    former: workspace.path.clone(),
                });
                artifacts.push((path, artifact));
            }
            continue;
        }
        if most_exist(&workspace.known_files, workspace_dir) {
            artifacts.push((path, artifact));
        } else {
            found.withheld.push(WithheldRecovery {
                path,
                pages: artifact.pages.len(),
                reason: WithheldReason::FilesMissing,
            });
        }
    }
    artifacts
}

/// How many pages which are not journals an artifact for another path must name.
const ENOUGH_PAGES: usize = 3;

/// Whether the workspace of an artifact for another path is probably the opened
/// one, for example as its drive has another letter or mount point now. A copy
/// of the workspace cannot be told from it.
fn has_moved_here(
    workspace: &FallbackWorkspace,
    workspace_dir: &Path,
    config: &PersistenceConfig,
) -> bool {
    // Without links as well: a link may be gone while its folder is still there.
    let former: Vec<&str> = std::iter::once(&workspace.path)
        .chain(&workspace.resolved)
        .map(String::as_str)
        .collect();
    // Such a path was not valid UTF-8, so nothing can be checked there.
    if former
        .iter()
        .any(|path| path.contains(char::REPLACEMENT_CHARACTER))
    {
        return false;
    }
    // Journals are named by their date in every workspace.
    let places = PagePlaces::new(workspace_dir, &[], config);
    let pages: Vec<PathBuf> = workspace
        .known_files
        .iter()
        .filter(|file| {
            matches!(
                places.origin_by_place(&workspace_dir.join(file)),
                Some(PageOrigin::LocalNormal)
            )
        })
        .cloned()
        .collect();
    let here = pages
        .iter()
        .filter(|file| workspace_dir.join(file).is_file())
        .count();
    pages.len() >= ENOUGH_PAGES
        && here * 4 >= pages.len() * 3
        && former
            .iter()
            .all(|path| !most_exist(&pages, Path::new(path)))
}

fn absolute_text(folder: &Path) -> String {
    std::path::absolute(folder)
        .unwrap_or_else(|_| folder.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// The texts of the pages are nobody else's business.
fn create_private_folder(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

#[cfg(not(test))]
fn fallback_folder() -> Option<PathBuf> {
    crate::core::config::get_state_dir().map(|folder| folder.join("recovery"))
}

/// Each test has a folder of its own and never writes to that of the user.
#[cfg(test)]
pub(super) fn fallback_folder() -> Option<PathBuf> {
    thread_local! {
        static FOLDER: tempfile::TempDir = tempfile::tempdir().unwrap();
    }
    Some(FOLDER.with(|folder| folder.path().join("recovery")))
}

#[cfg(test)]
#[path = "recovery_fallback_tests.rs"]
mod tests;
