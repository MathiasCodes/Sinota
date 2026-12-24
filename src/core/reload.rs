// Public API for future features
#![allow(dead_code)]

//! File reload functionality for handling externally modified files.
//!
//! This module provides automatic reloading of files that have been
//! modified by external editors (VS Code, Obsidian, etc.).
//! File change detection is handled by the file_watcher module.

use std::path::Path;

use crate::core::document::{Block, BlockId, Document, PageKey, PageOrigin};
use crate::core::logging::LogLevel;
use crate::core::persistence::{PageFile, log_validation_report, page_file_path_for_page};

mod conflict;
mod matching;
mod retry;
pub use conflict::{
    ConflictCopy, ResolvedConflict, resolve_conflict_headless, resolve_conflict_noted,
    write_conflict_copy,
};
use matching::find_matching_block;
pub use retry::RetryManager;

/// Report generated after reloading a page.
///
/// Provides statistics about what changed during the reload operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadReport {
    /// The page that was reloaded
    pub page_key: PageKey,

    /// Number of blocks added (present in new version but not in old)
    pub blocks_added: usize,

    /// Number of blocks removed (present in old version but not in new)
    pub blocks_removed: usize,

    /// Number of blocks modified (present in both but with different content)
    pub blocks_modified: usize,

    /// Suggested new cursor block ID if cursor was on this page
    /// None if cursor should move to first block
    pub cursor_mapping: Option<BlockId>,

    /// Block IDs that existed before the reload (for index cleanup)
    /// Used by link index to remove old references before rebuilding
    pub old_block_ids: Vec<BlockId>,
}

/// Errors that can occur during page reload.
#[derive(Debug)]
pub enum ReloadError {
    /// I/O error reading the file
    Io(std::io::Error),

    /// Page not found in document
    PageNotFound(String),

    /// File was loaded but the resulting page is empty/default — nothing to import.
    /// Used exclusively by `import_new_page` to distinguish a no-op from a real
    /// failure so callers can log at debug rather than warn level.
    EmptyPage,

    /// Parse error when loading the file
    /// Contains error message from parser
    ParseError(String),

    /// Validation error when loading the file
    /// Contains validation report with warnings
    /// Note: Validation errors are typically non-fatal and the page can still be reloaded
    ValidationError(String),
    /// Import or reload would introduce duplicate page/alias identity.
    DuplicateConflict(String),
}

impl From<std::io::Error> for ReloadError {
    fn from(e: std::io::Error) -> Self {
        ReloadError::Io(e)
    }
}

impl std::fmt::Display for ReloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReloadError::Io(e) => write!(f, "I/O error: {}", e),
            ReloadError::PageNotFound(key) => write!(f, "Page not found: {}", key),
            ReloadError::EmptyPage => write!(f, "Page is empty — nothing to import"),
            ReloadError::ParseError(msg) => write!(f, "Parse error: {}", msg),
            ReloadError::ValidationError(msg) => write!(f, "Validation error: {}", msg),
            ReloadError::DuplicateConflict(msg) => write!(f, "Duplicate conflict: {}", msg),
        }
    }
}

impl std::error::Error for ReloadError {}

/// Reload a single page from disk.
///
/// This function loads the page from its file, removes the old version from the
/// document, and inserts the new version. It generates a report of what changed.
///
/// # Arguments
/// * `document` - The document to update
/// * `page_key` - The key of the page to reload
/// * `data_dir` - The directory where page files are stored
/// * `cursor_block_id` - Optional cursor block ID for cursor preservation
///
/// # Returns
/// A `ReloadReport` with statistics about the reload operation, including
/// cursor mapping suggestion if cursor_block_id was provided.
///
/// # Errors
/// Returns `ReloadError::PageNotFound` if the page doesn't exist in the document.
/// Returns `ReloadError::Io` if there's an error reading the file.
///
/// # Notes
/// - The old page and all its blocks are removed from the document
/// - The new page and blocks are inserted with their IDs from the file
/// - The page's mtime is updated to reflect the file's current mtime
/// - Validation warnings from parsing are logged and otherwise non-fatal
/// - If cursor_block_id is provided, attempts to find matching block in new version
pub fn reload_page(
    document: &mut Document,
    page_key: &PageKey,
    data_dir: &Path,
    cursor_block_id: Option<BlockId>,
    config: &crate::core::config::AppConfig,
) -> Result<ReloadReport, ReloadError> {
    // Get the old page to access its display name
    let old_page = document
        .get_page(page_key)
        .ok_or_else(|| ReloadError::PageNotFound(page_key.as_str().to_string()))?;
    let old_origin = old_page.origin.clone();
    let old_local_path = old_page.local_path.clone();

    // Collect old block IDs before removing them
    let old_block_ids: Vec<BlockId> = document
        .blocks_for_page(page_key)
        .iter()
        .map(|b| b.id)
        .collect();

    // Load the new page from file
    // ensure_dirs = false because this is a read operation (reload)
    let file_path = page_file_path_for_page(
        old_page,
        data_dir,
        &config.persistence,
        false, // ensure_dirs: don't create directories for read operations
    )?;
    let page_file = PageFile::load_from_file(&file_path)?;
    let (mut new_page, new_blocks, validation_report) = page_file.to_page_and_blocks();
    log_validation_report(page_key, &validation_report);
    new_page.origin = old_origin.clone();
    new_page.local_path = old_local_path;

    if matches!(old_origin, PageOrigin::LocalJournal)
        && let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str())
    {
        let display_name = crate::core::journal::format_journal_display_name(
            date,
            &config.persistence.journal_title_template,
        );
        new_page.display_name = display_name;
    }
    new_page.key = page_key.clone();

    if let Err(message) = validate_identity_uniqueness_for_reload(
        document,
        page_key,
        &new_page.root_blocks,
        &new_blocks,
    ) {
        return Err(ReloadError::DuplicateConflict(message));
    }

    crate::core::persistence::log_within_file_duplicates(page_key, &page_file.duplicate_id_repairs);

    // A block ID owned by another page stays there; the incoming copy becomes
    // temporary. Blocks of the page being replaced do not count.
    let mut new_blocks = new_blocks;
    {
        let replaced: std::collections::HashSet<BlockId> = old_block_ids.iter().copied().collect();
        crate::core::persistence::make_cross_page_duplicates_temporary(
            &mut new_page,
            &mut new_blocks,
            |id| other_page_owner(document, id, &replaced),
        );
    }

    // Note: Validation warnings are logged during parsing but are non-fatal.
    // The page is reloaded even if there are warnings.

    // Calculate statistics for the report
    let old_ids_set: std::collections::HashSet<_> = old_block_ids.iter().copied().collect();
    let mut blocks_added = 0usize;
    let mut blocks_modified = 0;
    let mut blocks_unchanged_or_modified = 0usize;

    for (block_id, new_block) in &new_blocks {
        if old_ids_set.contains(block_id) {
            blocks_unchanged_or_modified += 1;
            if let Some(old_block) = document.get_block(block_id)
                && !old_block.text.text_eq(&new_block.text)
            {
                blocks_modified += 1;
            }
        } else {
            blocks_added += 1;
        }
    }
    let blocks_removed = old_ids_set
        .len()
        .saturating_sub(blocks_unchanged_or_modified);

    // Cursor preservation: try to find matching block if cursor was on this page
    let cursor_mapping = if let Some(old_cursor_block) = cursor_block_id {
        // Check if cursor block still exists (same ID)
        if new_blocks.contains_key(&old_cursor_block) {
            Some(old_cursor_block)
        } else {
            // Try to find matching block by content
            if let Some(old_block) = document.get_block(&old_cursor_block) {
                find_matching_block(old_block, &new_blocks)
            } else {
                None
            }
        }
    } else {
        None
    };

    // Remove old blocks from document
    for block_id in &old_block_ids {
        document.remove_block(block_id);
    }

    // Insert new page (replaces old page with same key)
    document.insert_page(new_page.clone());

    // Insert new blocks
    for (_, block) in new_blocks {
        document.insert_block(block);
    }

    // Generate report
    Ok(ReloadReport {
        page_key: page_key.clone(),
        blocks_added,
        blocks_removed,
        blocks_modified,
        cursor_mapping,
        old_block_ids,
    })
}

/// Handle a page that has been deleted externally.
///
/// This function removes the page and all its blocks from the document.
/// The caller is responsible for:
/// - Clearing undo/redo history for the page
/// - Rebuilding link indices
/// - Moving the cursor if it was on the deleted page
/// - Displaying a notification to the user
///
/// # Arguments
/// * `document` - The document to update
/// * `page_key` - The key of the page to remove
///
/// # Returns
/// The number of blocks that were removed, or None if the page didn't exist.
///
/// # Notes
/// - Removes the page from the document's page list
/// - Removes all blocks belonging to the page (including nested blocks)
/// - Does not modify the file system
pub fn handle_deleted_page(document: &mut Document, page_key: &PageKey) -> Option<usize> {
    // Check if page exists
    document.get_page(page_key)?;

    // Collect all block IDs for this page
    let block_ids: Vec<BlockId> = document
        .blocks_for_page(page_key)
        .iter()
        .map(|b| b.id)
        .collect();

    let blocks_removed = block_ids.len();

    // Remove all blocks
    for block_id in &block_ids {
        document.remove_block(block_id);
    }

    // Remove the page
    document.remove_page(page_key);

    Some(blocks_removed)
}

/// Report generated after importing a new page from an externally created file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// The page that was imported
    pub page_key: PageKey,

    /// Number of blocks loaded from the file
    pub blocks_imported: usize,
}

/// Import a page from a file that does not yet exist in the in-memory document.
///
/// Called when the file watcher emits a `Create`/`Modified` event for a file
/// whose page key is not present in `document`. Loads the file using the normal
/// persistence pipeline and inserts the new page and its blocks.
///
/// # Returns
/// `ImportReport` on success. Returns `ReloadError::EmptyPage` when the loaded
/// page is empty/default (nothing to import). Returns `ReloadError::Io` on read
/// failure.
pub fn import_new_page(
    document: &mut Document,
    page_key: &PageKey,
    file_path: &Path,
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
    page_origin: Option<PageOrigin>,
) -> Result<ImportReport, ReloadError> {
    let page_file = PageFile::load_from_file(file_path)?;
    let (mut page, mut blocks, validation_report) = page_file.to_page_and_blocks();
    // Validation warnings are non-fatal: they are logged and the import proceeds.
    log_validation_report(page_key, &validation_report);

    // Always normalise the key to the canonical form derived from the file-watcher
    // event. `to_page_and_blocks` uses the filename from the file contents, which
    // may differ in case or whitespace on case-insensitive file systems.
    page.key = page_key.clone();

    if let Some(origin) = page_origin {
        page.origin = origin;
    }
    if !matches!(page.origin, PageOrigin::Mounted { .. }) {
        let local_path = file_path.strip_prefix(workspace_dir).unwrap_or(file_path);
        page.local_path = Some(local_path.to_path_buf());
    }
    // Journal pages need a formatted display name derived from the date.
    if matches!(page.origin, PageOrigin::LocalJournal)
        && let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str())
    {
        page.display_name = crate::core::journal::format_journal_display_name(
            date,
            &config.persistence.journal_title_template,
        );
    }

    if let Err(message) = validate_identity_uniqueness_for_import(
        document,
        page_key,
        &page.display_name,
        &page.root_blocks,
        &blocks,
    ) {
        return Err(ReloadError::DuplicateConflict(message));
    }

    // Skip empty/default pages — nothing useful to import.
    if page.is_default() {
        crate::log_event!(
            LogLevel::Debug,
            "IMPORT_SKIPPED",
            "page" => page_key.as_str(),
            "reason" => "default_page"
        );
        return Err(ReloadError::EmptyPage);
    }

    // Repair only after the import is accepted, so a rejected import logs nothing.
    crate::core::persistence::log_within_file_duplicates(page_key, &page_file.duplicate_id_repairs);
    crate::core::persistence::make_cross_page_duplicates_temporary(&mut page, &mut blocks, |id| {
        other_page_owner(document, id, &std::collections::HashSet::new())
    });

    let blocks_imported = blocks.len();

    document.insert_page(page);
    for (_, block) in blocks {
        document.insert_block(block);
    }

    Ok(ImportReport {
        page_key: page_key.clone(),
        blocks_imported,
    })
}

/// Key of the page that owns `id` in the document, ignoring `replaced` blocks.
fn other_page_owner(
    document: &Document,
    id: &BlockId,
    replaced: &std::collections::HashSet<BlockId>,
) -> Option<String> {
    if replaced.contains(id) {
        return None;
    }
    document.get_block(id)?;
    Some(
        document
            .find_page_of_block(id)
            .map(|page| page.key.as_str().to_string())
            .unwrap_or_else(|| "unknown".to_string()),
    )
}

fn collect_aliases_from_blocks(
    root_blocks: &[BlockId],
    blocks: &std::collections::HashMap<BlockId, Block>,
) -> Vec<PageKey> {
    let mut aliases = Vec::new();
    for block_id in root_blocks {
        let Some(block) = blocks.get(block_id) else {
            continue;
        };
        if !block.is_property_block() {
            break;
        }
        let Some((key, value)) = block.parse_property_line() else {
            continue;
        };
        if !key.eq_ignore_ascii_case("alias") {
            continue;
        }
        for entry in value.split(',') {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            aliases.push(PageKey::from_name(trimmed));
        }
    }
    aliases
}

fn validate_identity_uniqueness_for_import(
    document: &Document,
    new_page_key: &PageKey,
    new_display_name: &str,
    root_blocks: &[BlockId],
    blocks: &std::collections::HashMap<BlockId, Block>,
) -> Result<(), String> {
    if document.get_page(new_page_key).is_some() {
        return Err(format!(
            "page key '{}' already exists (from '{}')",
            new_page_key.as_str(),
            new_display_name
        ));
    }
    let new_aliases = collect_aliases_from_blocks(root_blocks, blocks);
    validate_alias_collisions(document, None, new_page_key, &new_aliases)
}

fn validate_identity_uniqueness_for_reload(
    document: &Document,
    reloaded_page_key: &PageKey,
    root_blocks: &[BlockId],
    blocks: &std::collections::HashMap<BlockId, Block>,
) -> Result<(), String> {
    if document.get_page(reloaded_page_key).is_none() {
        return Err(format!("page '{}' not found", reloaded_page_key.as_str()));
    }
    let reloaded_aliases = collect_aliases_from_blocks(root_blocks, blocks);
    validate_alias_collisions(
        document,
        Some(reloaded_page_key),
        reloaded_page_key,
        &reloaded_aliases,
    )
}

fn validate_alias_collisions(
    document: &Document,
    exclude_page: Option<&PageKey>,
    page_key: &PageKey,
    aliases: &[PageKey],
) -> Result<(), String> {
    for alias in aliases {
        if alias == page_key {
            continue;
        }
        if let Some(existing_page) = document.get_page(alias)
            && exclude_page != Some(&existing_page.key)
        {
            return Err(format!(
                "alias '{}' collides with page '{}'",
                alias.as_str(),
                existing_page.display_name
            ));
        }
    }

    for page in document.pages() {
        if exclude_page == Some(&page.key) {
            continue;
        }
        for existing_alias in document.get_aliases_for_lookup(&page.key) {
            if aliases.iter().any(|alias| alias == &existing_alias) {
                return Err(format!(
                    "alias '{}' collides with alias on page '{}'",
                    existing_alias.as_str(),
                    page.display_name
                ));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;
