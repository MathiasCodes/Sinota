//! Conflict copies for pages whose file changed on disk while they had local
//! edits (spec/96-file-reload.md section 4.3).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey, PageOrigin};
use crate::core::persistence::{
    PageFile, PersistenceError, SaveConflictKind, content_root_dir_for_page, disconnected_folder,
    page_filename, return_released_block_ids,
};

use super::group::{find_unloadable_pages, reload_loadable_pages};
use super::{ReloadError, import_new_page, reload_page};

/// A conflict copy written next to the original page file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictCopy {
    pub key: PageKey,
    pub display_name: String,
    pub path: PathBuf,
    /// Whether the copy was also loaded into the in-memory document.
    pub imported: bool,
}

/// Name of the conflict copy: `<name> (conflict YYYY-MM-DD HHMM)`, with
/// ` 2`, ` 3`, ... appended while `is_taken` reports a collision.
pub fn conflict_copy_name(
    display_name: &str,
    now: NaiveDateTime,
    is_taken: impl Fn(&str) -> bool,
) -> String {
    let base = format!(
        "{} (conflict {})",
        display_name,
        now.format("%Y-%m-%d %H%M")
    );
    if !is_taken(&base) {
        return base;
    }
    let mut counter = 2u32;
    loop {
        let candidate = format!("{} {}", base, counter);
        if !is_taken(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}

/// Write the local version of `page_key` as a conflict copy next to the
/// original file and load it into the document.
///
/// The copy keeps page properties and block content but writes no `id::`
/// lines, so it never duplicates a permanent block ID. The original page and
/// its file are not touched. A journal page is copied as a normal local page.
pub fn write_conflict_copy(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &AppConfig,
    now: NaiveDateTime,
) -> std::io::Result<ConflictCopy> {
    let page = document
        .get_page(page_key)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "page not found"))?;
    // Last guard: a copy in the folder left behind would be hidden by the drive.
    if let Some(folder) = disconnected_folder(document, page, workspace_dir, &config.persistence) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            PersistenceError::Disconnected(folder),
        ));
    }

    let (dir, copy_origin) = match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            let dir = workspace_dir.join(&config.persistence.pages_directory);
            std::fs::create_dir_all(&dir)?;
            (dir, None)
        }
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => {
            // The folder of the page may be gone: the copy then goes into the
            // root of the mount.
            let root = content_root_dir_for_page(page, workspace_dir)?;
            let parent = relative_path
                .parent()
                .filter(|parent| root.join(parent).is_dir())
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let dir = root.join(&parent);
            if !dir.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "mount directory is not available",
                ));
            }
            (dir, Some((mount_alias.clone(), parent)))
        }
    };

    let name = conflict_copy_name(&page.display_name, now, |candidate| {
        document.get_page(&PageKey::from_name(candidate)).is_some()
            || dir.join(page_filename(candidate)).exists()
    });
    let key = PageKey::from_name(&name);
    let filename = page_filename(&name);
    let path = dir.join(&filename);

    let mut page_file = PageFile::from_page_in_document(page, document);
    page_file.page.key = key.as_str().to_string();
    page_file.page.display_name = name.clone();
    page_file.permanent_block_ids.clear();
    drop_alias_properties(&mut page_file, document);
    page_file.file_signature = None;
    page_file.last_local_save_signature = None;
    crate::core::persistence::write_markdown_file_atomically(
        &path,
        page_file.to_file_content().as_bytes(),
    )?;

    let origin = copy_origin.map(|(mount_alias, parent)| PageOrigin::Mounted {
        mount_alias,
        relative_path: parent.join(&filename),
    });
    let imported = match import_new_page(document, &key, &path, workspace_dir, config, origin) {
        Ok(_) => true,
        Err(error) => {
            log_import_failure(&key, &error);
            false
        }
    };

    Ok(ConflictCopy {
        key,
        display_name: name,
        path,
        imported,
    })
}

/// Remove leading `alias::` property blocks from the copy so the alias stays
/// unique to the original page.
fn drop_alias_properties(page_file: &mut PageFile, document: &Document) {
    let mut kept = Vec::with_capacity(page_file.page.root_blocks.len());
    let mut in_properties = true;
    for block_id in std::mem::take(&mut page_file.page.root_blocks) {
        if in_properties {
            let block = document.get_block(&block_id);
            if block.is_some_and(|block| block.is_property_block()) {
                let is_alias = block
                    .and_then(|block| block.parse_property_line())
                    .is_some_and(|(key, _)| key.eq_ignore_ascii_case("alias"));
                if is_alias {
                    page_file.blocks.remove(&block_id);
                    continue;
                }
            } else {
                in_properties = false;
            }
        }
        kept.push(block_id);
    }
    page_file.page.root_blocks = kept;
}

fn log_import_failure(key: &PageKey, error: &ReloadError) {
    crate::log_event!(
        crate::core::logging::LogLevel::Warn,
        "CONFLICT_COPY_IMPORT_FAILED",
        "page" => key.as_str(),
        "error" => error.to_string()
    );
}

/// Outcome of a headless conflict resolution, for notices and retries.
#[derive(Debug, Clone)]
pub struct ResolvedConflict {
    pub page_key: PageKey,
    pub page_name: String,
    pub kind: SaveConflictKind,
    pub copy: ConflictCopy,
    /// The copy exists but the disk version could not be loaded into the
    /// page, which therefore stays dirty.
    pub reload_pending: bool,
}

/// Resolve the conflicts of several recovered pages together, so a block ID
/// which moved between their files stays permanent
/// (spec/96-file-reload.md section 3.3): first all copies are written, then the
/// pages whose files are gone are removed, then the others are loaded at once.
/// `without_copy` are pages which take their file with nothing to keep.
///
/// A page whose copy cannot be written or whose file cannot be loaded stays
/// dirty; no copy is written while the file cannot be loaded. Returns the pages
/// with a copy, in the order of `conflicts`.
pub fn resolve_conflicts_together(
    document: &mut Document,
    conflicts: &[(PageKey, SaveConflictKind)],
    without_copy: &[PageKey],
    workspace_dir: &Path,
    config: &AppConfig,
    now: NaiveDateTime,
) -> Vec<ResolvedConflict> {
    let mut resolved: Vec<(usize, ResolvedConflict)> = Vec::with_capacity(conflicts.len());
    let mut copy = |document: &mut Document, index: usize| {
        let (page_key, kind) = &conflicts[index];
        let page_name = document
            .get_page(page_key)
            .map(|page| page.display_name.clone())
            .unwrap_or_else(|| page_key.as_str().to_string());
        match copy_for_conflict(document, page_key, *kind, workspace_dir, config, now) {
            Ok(copy) => {
                let conflict = ResolvedConflict {
                    page_key: page_key.clone(),
                    page_name,
                    kind: *kind,
                    copy,
                    reload_pending: false,
                };
                resolved.push((index, conflict));
                true
            }
            Err(error) => {
                crate::log_event!(
                    crate::core::logging::LogLevel::Warn,
                    "SAVE_CONFLICT_UNRESOLVED",
                    "page" => page_key.as_str(),
                    "error" => error.to_string()
                );
                false
            }
        }
    };

    // The pages which go free their aliases, so they come first.
    let mut removed = HashSet::new();
    let mut load = without_copy.to_vec();
    for (index, (page_key, kind)) in conflicts.iter().enumerate() {
        match kind {
            SaveConflictKind::Modified => load.push(page_key.clone()),
            _ => {
                if copy(document, index) && *kind == SaveConflictKind::Deleted {
                    removed.insert(page_key.clone());
                }
            }
        }
    }
    let unloadable = find_unloadable_pages(document, &load, &removed, workspace_dir, config);
    for (page_key, error) in &unloadable {
        log_reload_failure(page_key, error);
    }
    load.retain(|key| unloadable.iter().all(|(failed, _)| failed != key));
    for (index, (page_key, kind)) in conflicts.iter().enumerate() {
        if *kind == SaveConflictKind::Modified && load.contains(page_key) && !copy(document, index)
        {
            load.retain(|key| key != page_key);
        }
    }
    for page_key in &removed {
        super::handle_deleted_page(document, page_key);
    }
    resolved.sort_by_key(|(index, _)| *index);
    let mut resolved: Vec<ResolvedConflict> =
        resolved.into_iter().map(|(_, conflict)| conflict).collect();

    let failed = reload_loadable_pages(document, &load, workspace_dir, config);
    for (page_key, error) in &failed {
        log_reload_failure(page_key, error);
    }
    for page_key in &load {
        if !failed.iter().any(|(failed_key, _)| failed_key == page_key) {
            document.mark_page_clean(page_key);
        }
    }
    for conflict in &mut resolved {
        conflict.reload_pending = document
            .get_page(&conflict.page_key)
            .is_some_and(|page| page.dirty);
    }
    // After the loop above: a returned ID can make a loaded page dirty again.
    return_released_block_ids(document, workspace_dir, &config.persistence);
    resolved
}

fn log_reload_failure(page_key: &PageKey, error: &ReloadError) {
    crate::log_event!(
        crate::core::logging::LogLevel::Warn,
        "RELOAD_FAILED",
        "page" => page_key.as_str(),
        "error" => error.to_string()
    );
}

fn copy_for_conflict(
    document: &mut Document,
    page_key: &PageKey,
    kind: SaveConflictKind,
    workspace_dir: &Path,
    config: &AppConfig,
    now: NaiveDateTime,
) -> std::io::Result<ConflictCopy> {
    if kind == SaveConflictKind::Unreadable {
        return Err(std::io::Error::other("page file state cannot be read"));
    }
    write_conflict_copy(document, page_key, workspace_dir, config, now)
}

/// Resolve a save conflict without any runtime state: write the conflict
/// copy, then load the disk version into the original page (or remove it when
/// its file is gone). Used where the application is about to leave the
/// document, for example at shutdown or a workspace switch.
///
/// On a failed copy write nothing changes and the page stays dirty.
pub fn resolve_conflict_headless(
    document: &mut Document,
    page_key: &PageKey,
    kind: SaveConflictKind,
    workspace_dir: &Path,
    config: &AppConfig,
    now: NaiveDateTime,
) -> std::io::Result<ConflictCopy> {
    let copy = copy_for_conflict(document, page_key, kind, workspace_dir, config, now)?;
    match kind {
        SaveConflictKind::Modified => {
            if reload_page(document, page_key, workspace_dir, None, config).is_ok() {
                document.mark_page_clean(page_key);
            }
        }
        SaveConflictKind::Deleted => {
            super::handle_deleted_page(document, page_key);
        }
        SaveConflictKind::Unreadable => {}
    }
    return_released_block_ids(document, workspace_dir, &config.persistence);
    Ok(copy)
}

#[cfg(test)]
#[path = "conflict_tests.rs"]
mod tests;
