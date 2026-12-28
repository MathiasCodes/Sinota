// Public API for future features
#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::core::document::{
    Block, BlockId, BlockType, Document, FileSignature, LineEnding, Page, PageKey,
};

mod atomic_write;
mod conflict;
mod conversions;
mod disconnected;
mod duplicate_ids;
mod frontmatter;
mod gitignore;
mod load;
mod markdown_io;
mod mount_point;
mod page_places;
mod pathing;
mod recovery;
mod recovery_fallback;
mod save;
mod unreadable_folders;
mod validation_log;

/// Validation warning types for data integrity checks.
#[derive(Debug, Clone, PartialEq)]
pub enum ValidationWarning {
    MissingRootBlock {
        page_key: PageKey,
        block_id: BlockId,
    },
    MissingChild {
        parent_id: BlockId,
        child_id: BlockId,
    },
    CircularChildReference {
        parent_id: BlockId,
        child_id: BlockId,
    },
    #[allow(dead_code)]
    InconsistentParent {
        block_id: BlockId,
        expected: Option<BlockId>,
        actual: Option<BlockId>,
    },
    #[allow(dead_code)]
    OrphanedBlock { block_id: BlockId },
}

/// Report of validation warnings found during document load.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationReport {
    warnings: Vec<ValidationWarning>,
}

impl ValidationReport {
    pub fn new() -> Self {
        Self {
            warnings: Vec::new(),
        }
    }

    pub fn add_warning(&mut self, warning: ValidationWarning) {
        self.warnings.push(warning);
    }

    pub fn has_warnings(&self) -> bool {
        !self.warnings.is_empty()
    }

    pub fn warnings(&self) -> &[ValidationWarning] {
        &self.warnings
    }
}

impl Default for ValidationReport {
    fn default() -> Self {
        Self::new()
    }
}

/// Storage format version for forward compatibility.
pub const STORAGE_VERSION: u32 = 1;

/// Serializable representation of a block.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredBlock {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<BlockId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<BlockId>,
    #[serde(default)]
    pub block_type: BlockType,
    #[serde(default)]
    pub collapsed: bool,
}

/// Serializable representation of a page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredPage {
    pub key: String,
    pub display_name: String,
    #[serde(default)]
    pub root_blocks: Vec<BlockId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<std::time::SystemTime>,
}

/// Complete storage format for a page file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageFile {
    pub version: u32,
    pub page: StoredPage,
    pub blocks: HashMap<BlockId, StoredBlock>,
    #[serde(skip)]
    pub permanent_block_ids: std::collections::HashSet<BlockId>,
    #[serde(skip)]
    pub file_signature: Option<FileSignature>,
    #[serde(skip)]
    pub last_local_save_signature: Option<FileSignature>,
    /// Line-ending style applied to the written file (spec/95-persistence.md §9.1.1).
    #[serde(skip)]
    pub line_ending: LineEnding,
    /// Block IDs that occurred more than once within the parsed file; the later
    /// occurrences were made temporary. Logged by the caller once the page is
    /// accepted (spec/95-persistence.md section 10.3).
    #[serde(skip)]
    pub duplicate_id_repairs: Vec<BlockId>,
}

/// Persistence error type.
#[derive(Debug)]
pub enum PersistenceError {
    Io(std::io::Error),
    Json(serde_json::Error),
    PageNotFound(String),
    LoadConflict(String),
    /// The drive holding this folder is disconnected.
    Disconnected(PathBuf),
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistenceError::Io(e) => write!(f, "I/O error: {}", e),
            PersistenceError::Json(e) => write!(f, "Serialization error: {}", e),
            PersistenceError::PageNotFound(key) => write!(f, "Page not found: {}", key),
            PersistenceError::LoadConflict(message) => write!(f, "Load conflict: {}", message),
            PersistenceError::Disconnected(folder) => {
                write!(f, "Folder is disconnected: {}", folder.display())
            }
        }
    }
}

impl std::error::Error for PersistenceError {}

impl From<std::io::Error> for PersistenceError {
    fn from(e: std::io::Error) -> Self {
        PersistenceError::Io(e)
    }
}

impl From<serde_json::Error> for PersistenceError {
    fn from(e: serde_json::Error) -> Self {
        PersistenceError::Json(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveWarning {
    RepairedFrontmatterChildren {
        page_key: PageKey,
        moved_root_count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    pub saved_pages: usize,
    pub warnings: Vec<SaveWarning>,
    /// Pages whose write was skipped because their file changed or vanished
    /// on disk (spec/96-file-reload.md section 4.3). They stay dirty.
    pub conflicts: Vec<SaveConflict>,
    /// Pages which could not be prepared or written. They stay dirty; the
    /// other pages of the save are not affected.
    pub failed: Vec<SaveFailure>,
}

/// A page which could not be saved, with the cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFailure {
    pub page_key: PageKey,
    pub error: String,
}

impl SaveReport {
    pub fn new(saved_pages: usize) -> Self {
        Self {
            saved_pages,
            warnings: Vec::new(),
            conflicts: Vec::new(),
            failed: Vec::new(),
        }
    }

    pub fn add_warning(&mut self, warning: SaveWarning) {
        self.warnings.push(warning);
    }

    pub fn extend_warnings(&mut self, warnings: Vec<SaveWarning>) {
        self.warnings.extend(warnings);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreparedPageSave {
    pub page_key: PageKey,
    pub path: PathBuf,
    pub page_file: PageFile,
    /// Exact file content to write, in the page's line-ending style.
    pub rendered_markdown: String,
    pub expected_size_bytes: u64,
    pub expected_content_hash: u64,
    pub warnings: Vec<SaveWarning>,
    /// Agreed on-disk base of the page when the save was prepared.
    pub base_signature: Option<FileSignature>,
    /// Last signature written by Sinota for the page when prepared.
    pub last_local_save_signature: Option<FileSignature>,
}

/// Result of a save-boundary checked page write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageWriteOutcome {
    /// The signature of the written content.
    Written(FileSignature),
    /// The file diverged from the agreed base; nothing was written.
    Conflict(SaveConflictKind),
}

#[deprecated(
    since = "0.2.0",
    note = "Use crate::core::workspace_state::resolve_workspace_dir(&state) instead"
)]
pub fn get_data_dir() -> PathBuf {
    #[allow(deprecated)]
    pathing::get_data_dir()
}

pub fn ensure_workspace_dir(
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> std::io::Result<PathBuf> {
    pathing::ensure_workspace_dir(workspace_dir, config)
}

/// Whether `workspace_dir` holds a page or journal file. A known workspace
/// without one probably lies on a disconnected drive (spec 97 section 5.4).
pub fn holds_page_file(
    workspace_dir: &Path,
    config: &crate::core::config::PersistenceConfig,
) -> bool {
    PagePlaces::new(workspace_dir, &[], config).holds_local_page_file()
}

pub fn validate_and_repair_page(
    page: &mut Page,
    blocks: &mut HashMap<BlockId, Block>,
) -> ValidationReport {
    markdown_io::validate_and_repair_page(page, blocks)
}

pub fn page_filename(display_name: &str) -> String {
    pathing::page_filename(display_name)
}

pub fn display_name_from_filename(filename: &str) -> String {
    pathing::display_name_from_filename(filename)
}

fn journal_date_from_filename(filename: &str) -> Option<chrono::NaiveDate> {
    pathing::journal_date_from_filename(filename)
}

pub fn page_file_path(
    page_key: &PageKey,
    display_name: &str,
    data_dir: &std::path::Path,
    config: &crate::core::config::PersistenceConfig,
    ensure_dirs: bool,
) -> std::io::Result<PathBuf> {
    pathing::page_file_path(page_key, display_name, data_dir, config, ensure_dirs)
}

pub fn page_file_path_for_page(
    page: &crate::core::document::Page,
    workspace_dir: &std::path::Path,
    config: &crate::core::config::PersistenceConfig,
    ensure_dirs: bool,
) -> std::io::Result<PathBuf> {
    pathing::page_file_path_for_page(page, workspace_dir, config, ensure_dirs)
}

pub fn content_root_dir_for_page(
    page: &crate::core::document::Page,
    workspace_dir: &std::path::Path,
) -> std::io::Result<PathBuf> {
    pathing::content_root_dir_for_page(page, workspace_dir)
}

pub(crate) fn write_markdown_file_atomically(path: &Path, payload: &[u8]) -> std::io::Result<()> {
    atomic_write::write_markdown_file_atomically(path, payload)
}

#[cfg(test)]
pub(crate) use atomic_write::{
    AtomicWriteFailpoint, atomic_staged_files_for_destination, atomic_staging_candidate_path,
    write_markdown_file_atomically_with_failpoint,
};

pub fn save_page(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &std::path::Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    save::save_page(document, page_key, workspace_dir, config)
}

pub fn prepare_page_save(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &std::path::Path,
    config: &crate::core::config::AppConfig,
) -> Result<PreparedPageSave, PersistenceError> {
    save::prepare_page_save(document, page_key, workspace_dir, config)
}

pub fn write_prepared_page_save(
    prepared: &PreparedPageSave,
) -> Result<FileSignature, PersistenceError> {
    save::write_prepared_page_save(prepared)
}

/// Write a prepared save unless the file diverged from the agreed base
/// immediately before the write.
pub fn write_prepared_page_save_checked(
    prepared: &PreparedPageSave,
) -> Result<PageWriteOutcome, PersistenceError> {
    save::write_prepared_page_save_checked(prepared)
}

pub fn save_document(
    document: &mut Document,
    workspace_dir: &std::path::Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    save::save_document(document, workspace_dir, config)
}

pub fn save_dirty_pages(
    document: &mut Document,
    workspace_dir: &std::path::Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    save::save_dirty_pages(document, workspace_dir, config)
}

/// Fingerprint (size, content hash) of the file at `path`; `None` when it
/// does not exist or cannot be read.
pub fn disk_fingerprint(path: &Path) -> Option<(u64, u64)> {
    file_signature_from_path(path).map(|signature| (signature.size_bytes, signature.content_hash))
}

/// Hash of the content a save of the page would write.
pub fn page_local_fingerprint(document: &Document, page_key: &PageKey) -> Option<u64> {
    let page = document.get_page(page_key)?;
    let content = PageFile::from_page_in_document(page, document).to_file_content();
    Some(pathing::content_hash(content.as_bytes()))
}

pub fn write_recovery_artifact_excluding(
    document: &Document,
    workspace_dir: &Path,
    excluded: &std::collections::HashSet<PageKey>,
    saving: &RunningSaves,
) -> Result<usize, PersistenceError> {
    recovery::write_recovery_artifact_excluding(document, workspace_dir, excluded, saving)
}

pub fn write_recovery_artifact(
    document: &Document,
    workspace_dir: &Path,
) -> Result<usize, PersistenceError> {
    recovery::write_recovery_artifact(document, workspace_dir)
}

#[cfg(test)]
pub(crate) use recovery::{
    recovery_artifact_path_for_tests, recovery_artifact_staged_files,
    write_recovery_artifact_with_failpoint,
};

pub fn clear_recovery_artifact(workspace_dir: &Path) -> Result<(), PersistenceError> {
    recovery::clear_recovery_artifact(workspace_dir)
}

pub fn file_signature_from_path(path: &Path) -> Option<FileSignature> {
    pathing::file_signature_from_path(path)
}

pub(crate) fn written_file_signature(path: &Path, content: &[u8]) -> FileSignature {
    pathing::written_file_signature(path, content)
}

pub fn recover_dirty_pages(
    document: &mut Document,
    workspace_dir: &Path,
) -> Result<Vec<PageKey>, PersistenceError> {
    recovery::recover_dirty_pages(document, workspace_dir)
}

pub use recovery::{RunningSaves, SavedContent, recover_pages, settle_never_saved_page};
pub use recovery_fallback::{
    RecoveryFallbacks, WithheldReason, remove_recovery_fallback, write_recovery_fallback,
};

/// The folder of the recovery artifacts outside the workspace in this test.
#[cfg(test)]
pub(crate) fn recovery_fallback_folder_for_tests() -> std::path::PathBuf {
    recovery_fallback::fallback_folder().unwrap()
}

pub fn is_externally_modified(page: &Page, file_path: &std::path::Path) -> bool {
    save::is_externally_modified(page, file_path)
}

/// [`is_externally_modified`] with the error of a file which cannot be read.
pub(crate) fn read_external_modification(
    page: &crate::core::document::Page,
    file_path: &std::path::Path,
) -> std::io::Result<bool> {
    save::read_external_modification(page, file_path)
}

/// Whether `path` is the staged file of an atomic save.
pub(crate) fn is_staged_save_file(path: &std::path::Path) -> bool {
    atomic_write::is_staged_file(path)
}

pub(crate) use atomic_write::STAGED_FILES_IGNORE_RULE;

pub fn load_document(
    workspace_dir: &std::path::Path,
    config: &crate::core::config::AppConfig,
) -> Result<Document, PersistenceError> {
    load::load_document(workspace_dir, config)
}

pub use conflict::{SaveConflict, SaveConflictKind, detect_disk_conflict, detect_page_conflict};
pub use conflict::{adopt_written_file, is_new_page_without_text, read_unchanged_page_file};
pub use disconnected::{
    disconnected_folder, disconnected_folder_around, is_workspace_disconnected,
};
pub(crate) use duplicate_ids::{
    ReturnedId, log_within_file_duplicates, make_cross_page_duplicates_temporary,
    return_released_block_ids,
};
pub use gitignore::WorkspaceGitignore;
pub(crate) use mount_point::NotedMountPoint;
pub use page_places::PagePlaces;
pub(crate) use pathing::differs_in_case_only;
pub(crate) use validation_log::log_validation_report;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod file_location_tests;

#[cfg(test)]
mod load_unreadable_tests;

#[cfg(test)]
mod page_places_tests;

#[cfg(test)]
mod save_failure_tests;

#[cfg(test)]
mod line_ending_tests;

#[cfg(test)]
mod change_detection_tests;

#[cfg(test)]
mod validation_log_tests;
