use std::path::Path;

use crate::core::document::{Document, Page, PageKey};

use super::{
    PageFile, PageWriteOutcome, PersistenceError, PreparedPageSave, SaveReport, SaveWarning,
    detect_disk_conflict, file_signature_from_path, page_file_path_for_page, pathing,
};

fn repair_frontmatter_children(document: &mut Document, page_key: &PageKey) -> usize {
    let Some(page) = document.get_page(page_key) else {
        return 0;
    };

    let root_blocks = page.root_blocks.clone();
    let mut property_prefix_len = 0;
    for root_id in &root_blocks {
        let Some(block) = document.get_block(root_id) else {
            continue;
        };
        if block.is_property_block() {
            property_prefix_len += 1;
        } else {
            break;
        }
    }

    let property_blocks = root_blocks[..property_prefix_len].to_vec();
    let mut moved_root_ids = Vec::new();

    for property_id in property_blocks {
        let child_ids = match document.get_block(&property_id) {
            Some(block) => block.children.clone(),
            None => continue,
        };

        if child_ids.is_empty() {
            continue;
        }

        if let Some(property_block) = document.get_block_mut(&property_id) {
            property_block.children.clear();
        }

        for child_id in child_ids {
            if let Some(child_block) = document.get_block_mut(&child_id) {
                child_block.parent = None;
            }
            moved_root_ids.push(child_id);
        }
    }

    if moved_root_ids.is_empty() {
        return 0;
    }

    let Some(page) = document.get_page_mut(page_key) else {
        return 0;
    };
    page.root_blocks.splice(
        property_prefix_len..property_prefix_len,
        moved_root_ids.iter().copied(),
    );

    moved_root_ids.len()
}

pub(super) fn prepare_page_save(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> Result<PreparedPageSave, PersistenceError> {
    if document.get_page(page_key).is_none() {
        return Err(PersistenceError::PageNotFound(
            page_key.as_str().to_string(),
        ));
    }

    let moved_root_count = repair_frontmatter_children(document, page_key);
    let page = document
        .get_page(page_key)
        .ok_or_else(|| PersistenceError::PageNotFound(page_key.as_str().to_string()))?;
    let path = page_file_path_for_page(page, workspace_dir, &config.persistence, true)?;
    let page_file = PageFile::from_page_in_document(page, document);
    let mut warnings = Vec::new();
    if moved_root_count > 0 {
        warnings.push(SaveWarning::RepairedFrontmatterChildren {
            page_key: page_key.clone(),
            moved_root_count,
        });
    }
    let base_signature = page.file_signature;
    let last_local_save_signature = page.last_local_save_signature;
    let rendered_markdown = page_file.to_file_content();
    let expected_size_bytes = rendered_markdown.len() as u64;
    let expected_content_hash = pathing::content_hash(rendered_markdown.as_bytes());

    Ok(PreparedPageSave {
        page_key: page_key.clone(),
        path,
        page_file,
        rendered_markdown,
        expected_size_bytes,
        expected_content_hash,
        warnings,
        base_signature,
        last_local_save_signature,
    })
}

pub(super) fn write_prepared_page_save_checked(
    prepared: &PreparedPageSave,
    known_own: &[crate::core::document::FileSignature],
) -> Result<PageWriteOutcome, PersistenceError> {
    let mut own: Vec<crate::core::document::FileSignature> = known_own.to_vec();
    own.extend(prepared.last_local_save_signature);
    if let Some(kind) = detect_disk_conflict(&prepared.path, prepared.base_signature, &own) {
        return Ok(PageWriteOutcome::Conflict(kind));
    }
    write_prepared_page_save(prepared).map(PageWriteOutcome::Written)
}

pub(super) fn write_prepared_page_save(
    prepared: &PreparedPageSave,
) -> Result<Option<crate::core::document::FileSignature>, PersistenceError> {
    super::write_markdown_file_atomically(&prepared.path, prepared.rendered_markdown.as_bytes())?;
    Ok(file_signature_from_path(&prepared.path))
}

pub(super) fn save_page(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    let prepared = prepare_page_save(document, page_key, workspace_dir, config)?;
    let signature = match write_prepared_page_save_checked(&prepared, &[])? {
        PageWriteOutcome::Written(signature) => signature,
        PageWriteOutcome::Conflict(kind) => {
            let mut report = SaveReport::new(0);
            report.conflicts.push(super::SaveConflict {
                page_key: page_key.clone(),
                kind,
            });
            return Ok(report);
        }
    };

    if let Some(page_mut) = document.get_page_mut(page_key)
        && let Some(signature) = signature
    {
        page_mut.mtime = Some(signature.modified);
        page_mut.file_signature = Some(signature);
        page_mut.last_local_save_signature = Some(signature);
    }

    let mut report = SaveReport::new(1);
    report.extend_warnings(prepared.warnings);
    Ok(report)
}

pub(super) fn save_document(
    document: &mut Document,
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    std::fs::create_dir_all(workspace_dir)?;

    let page_keys: Vec<PageKey> = document
        .pages()
        .filter(|p| !p.is_default())
        .map(|p| p.key.clone())
        .collect();

    let mut report = SaveReport::new(page_keys.len());
    for page_key in page_keys {
        let page_report = save_page(document, &page_key, workspace_dir, config)?;
        report.saved_pages -= page_report.conflicts.len();
        report.conflicts.extend(page_report.conflicts);
        report.extend_warnings(page_report.warnings);
    }

    Ok(report)
}

pub(super) fn save_dirty_pages(
    document: &mut Document,
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> Result<SaveReport, PersistenceError> {
    std::fs::create_dir_all(workspace_dir)?;

    let dirty_pages = document.get_dirty_pages();
    let count = dirty_pages.len();

    let page_keys: Vec<PageKey> = dirty_pages.iter().map(|p| p.key.clone()).collect();

    let mut report = SaveReport::new(count);
    for page_key in page_keys {
        let page_report = save_page(document, &page_key, workspace_dir, config)?;
        if page_report.conflicts.is_empty() {
            document.mark_page_clean(&page_key);
        } else {
            // A conflicted page keeps its edits in memory and stays dirty;
            // the caller resolves it with a conflict copy.
            report.saved_pages -= page_report.conflicts.len();
            report.conflicts.extend(page_report.conflicts);
        }
        report.extend_warnings(page_report.warnings);
    }

    Ok(report)
}

pub(super) fn is_externally_modified(page: &Page, file_path: &Path) -> bool {
    let Some((modified, size_bytes)) = pathing::file_metadata_from_path(file_path) else {
        return false;
    };

    if page.last_local_save_signature.is_some_and(|signature| {
        signature.modified == modified && signature.size_bytes == size_bytes
    }) {
        return false;
    }

    if let Some(stored_signature) = page.file_signature {
        if stored_signature.modified == modified && stored_signature.size_bytes == size_bytes {
            return false;
        }

        let Some(current_signature) = pathing::file_signature_from_path(file_path) else {
            return false;
        };

        if page.last_local_save_signature == Some(current_signature) {
            return false;
        }

        return current_signature != stored_signature;
    }

    match page.mtime {
        Some(page_mtime) => modified > page_mtime,
        None => false,
    }
}
