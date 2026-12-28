//! Replacing loaded pages with their files, one or several at once
//! (`spec/96-file-reload.md` §3.3). Pages which took block IDs or aliases from
//! each other are replaced together, so no page is compared with the old state
//! of another one.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::core::config::AppConfig;
use crate::core::document::{Block, BlockId, Document, Page, PageKey, PageOrigin};
use crate::core::persistence::{PageFile, log_validation_report, page_file_path_for_page};

use super::matching::find_matching_block;
use super::{ReloadError, ReloadReport, collect_aliases_from_blocks, other_page_owner};

/// The loaded but not yet inserted new version of a page.
struct StagedPage {
    key: PageKey,
    page: Page,
    blocks: HashMap<BlockId, Block>,
    old_block_ids: Vec<BlockId>,
    duplicate_id_repairs: Vec<BlockId>,
}

/// Replace the pages `page_keys` with the content of their files.
///
/// Every file is loaded and validated before the document changes, so a
/// failure leaves all pages as they are. `cursor_block_id` gets a
/// `cursor_mapping` in the report of the page which holds it.
pub fn reload_pages(
    document: &mut Document,
    page_keys: &[PageKey],
    data_dir: &Path,
    cursor_block_id: Option<BlockId>,
    config: &AppConfig,
) -> Result<Vec<ReloadReport>, ReloadError> {
    let mut staged = Vec::with_capacity(page_keys.len());
    for key in page_keys {
        staged.push(stage_page(document, key, data_dir, config)?);
    }

    validate_aliases(document, &staged, &HashSet::new())
        .map_err(|(_, message)| ReloadError::DuplicateConflict(message))?;
    repair_duplicates(document, &mut staged);

    let reports = staged
        .iter()
        .map(|staged_page| {
            let cursor = cursor_block_id
                .filter(|id| page_keys.len() == 1 || staged_page.old_block_ids.contains(id));
            report(document, staged_page, cursor)
        })
        .collect();
    replace_pages(document, staged);

    Ok(reports)
}

/// Like [`reload_pages`], but a page whose file cannot be loaded or is rejected
/// stays as it is and does not keep the others from being loaded. Returns those
/// pages with the reason.
pub(super) fn reload_loadable_pages(
    document: &mut Document,
    page_keys: &[PageKey],
    data_dir: &Path,
    config: &AppConfig,
) -> Vec<(PageKey, ReloadError)> {
    let (mut staged, failed) =
        stage_loadable(document, page_keys, &HashSet::new(), data_dir, config);
    repair_duplicates(document, &mut staged);
    replace_pages(document, staged);
    failed
}

/// The pages of `page_keys` which [`reload_pages`] could not replace, with the
/// reason. The pages `removed` leave the document before. Nothing is changed.
pub fn find_unloadable_pages(
    document: &Document,
    page_keys: &[PageKey],
    removed: &HashSet<PageKey>,
    data_dir: &Path,
    config: &AppConfig,
) -> Vec<(PageKey, ReloadError)> {
    stage_loadable(document, page_keys, removed, data_dir, config).1
}

fn stage_loadable(
    document: &Document,
    page_keys: &[PageKey],
    removed: &HashSet<PageKey>,
    data_dir: &Path,
    config: &AppConfig,
) -> (Vec<StagedPage>, Vec<(PageKey, ReloadError)>) {
    let mut failed = Vec::new();
    let mut staged = Vec::with_capacity(page_keys.len());
    for key in page_keys {
        match stage_page(document, key, data_dir, config) {
            Ok(page) => staged.push(page),
            Err(error) => failed.push((key.clone(), error)),
        }
    }
    // A page which stays keeps its aliases, so the rest is validated again.
    while let Err((key, message)) = validate_aliases(document, &staged, removed) {
        staged.retain(|page| page.key != key);
        failed.push((key, ReloadError::DuplicateConflict(message)));
    }
    (staged, failed)
}

fn replace_pages(document: &mut Document, staged: Vec<StagedPage>) {
    for staged_page in &staged {
        document.release_block_ids(&staged_page.old_block_ids);
        for block_id in &staged_page.old_block_ids {
            document.remove_block(block_id);
        }
    }
    for staged_page in staged {
        document.insert_page(staged_page.page);
        for (_, block) in staged_page.blocks {
            document.insert_block(block);
        }
    }
}

fn stage_page(
    document: &Document,
    page_key: &PageKey,
    data_dir: &Path,
    config: &AppConfig,
) -> Result<StagedPage, ReloadError> {
    let old_page = document
        .get_page(page_key)
        .ok_or_else(|| ReloadError::PageNotFound(page_key.as_str().to_string()))?;

    let old_block_ids = document
        .blocks_for_page(page_key)
        .iter()
        .map(|block| block.id)
        .collect();

    // ensure_dirs = false because this is a read operation (reload)
    let file_path = page_file_path_for_page(old_page, data_dir, &config.persistence, false)?;
    let page_file = PageFile::load_from_file(&file_path)?;
    let (mut page, blocks, validation_report) = page_file.to_page_and_blocks();
    log_validation_report(page_key, &validation_report);
    page.origin = old_page.origin.clone();
    page.local_path = old_page.local_path.clone();

    if matches!(page.origin, PageOrigin::LocalJournal)
        && let Some(date) = crate::core::view_mode::parse_journal_date(page_key.as_str())
    {
        page.display_name = crate::core::journal::format_journal_display_name(
            date,
            &config.persistence.journal_title_template,
        );
    }
    page.key = page_key.clone();

    Ok(StagedPage {
        key: page_key.clone(),
        page,
        blocks,
        old_block_ids,
        duplicate_id_repairs: page_file.duplicate_id_repairs,
    })
}

/// No alias of a new version may name a page, or be an alias of a page which
/// stays or of another new version. The error names the rejected page.
fn validate_aliases(
    document: &Document,
    staged: &[StagedPage],
    removed: &HashSet<PageKey>,
) -> Result<(), (PageKey, String)> {
    let replaced: HashSet<&PageKey> = staged.iter().map(|page| &page.key).collect();
    let mut taken: HashMap<PageKey, String> = HashMap::new();
    for page in document.pages() {
        if replaced.contains(&page.key) || removed.contains(&page.key) {
            continue;
        }
        for alias in document.get_aliases_for_lookup(&page.key) {
            taken.insert(alias, page.display_name.clone());
        }
    }

    for staged_page in staged {
        let aliases =
            collect_aliases_from_blocks(&staged_page.page.root_blocks, &staged_page.blocks);
        for alias in &aliases {
            if *alias == staged_page.key || removed.contains(alias) {
                continue;
            }
            if let Some(existing) = document.get_page(alias) {
                let message = format!(
                    "alias '{}' collides with page '{}'",
                    alias.as_str(),
                    existing.display_name
                );
                return Err((staged_page.key.clone(), message));
            }
            if let Some(owner) = taken.get(alias) {
                let message = format!(
                    "alias '{}' collides with alias on page '{}'",
                    alias.as_str(),
                    owner
                );
                return Err((staged_page.key.clone(), message));
            }
        }
        for alias in aliases {
            taken.insert(alias, staged_page.page.display_name.clone());
        }
    }
    Ok(())
}

/// A block ID owned by a page which stays, or by another new version, stays
/// there; the other copy becomes temporary. A page which keeps an ID in its new
/// version has priority.
fn repair_duplicates(document: &mut Document, staged: &mut [StagedPage]) {
    let mut copies = Vec::new();
    let replaced: HashSet<BlockId> = staged
        .iter()
        .flat_map(|page| page.old_block_ids.iter().copied())
        .collect();

    let mut claimed: HashMap<BlockId, PageKey> = HashMap::new();
    for staged_page in staged.iter() {
        for id in &staged_page.old_block_ids {
            if staged_page.blocks.contains_key(id) {
                claimed.insert(*id, staged_page.key.clone());
            }
        }
    }

    for staged_page in staged.iter_mut() {
        crate::core::persistence::log_within_file_duplicates(
            &staged_page.key,
            &staged_page.duplicate_id_repairs,
        );
        let key = staged_page.key.clone();
        copies.extend(
            crate::core::persistence::make_cross_page_duplicates_temporary(
                &mut staged_page.page,
                &mut staged_page.blocks,
                |id| match claimed.get(id) {
                    Some(owner) if *owner != key => Some(owner.as_str().to_string()),
                    Some(_) => None,
                    None => other_page_owner(document, id, &replaced),
                },
            ),
        );
        for id in staged_page.blocks.keys() {
            claimed.insert(*id, key.clone());
        }
    }
    document.record_copied_ids(copies);
}

/// What the replacement of a page changes, computed before the change.
fn report(document: &Document, staged: &StagedPage, cursor: Option<BlockId>) -> ReloadReport {
    let old_ids: HashSet<&BlockId> = staged.old_block_ids.iter().collect();
    let mut blocks_added = 0;
    let mut blocks_modified = 0;
    let mut blocks_kept = 0;

    for (block_id, new_block) in &staged.blocks {
        if old_ids.contains(block_id) {
            blocks_kept += 1;
            if let Some(old_block) = document.get_block(block_id)
                && !old_block.text.text_eq(&new_block.text)
            {
                blocks_modified += 1;
            }
        } else {
            blocks_added += 1;
        }
    }

    // Keep the cursor's block if it still exists, else match it by content.
    let cursor_mapping = cursor.and_then(|cursor| {
        if staged.blocks.contains_key(&cursor) {
            Some(cursor)
        } else {
            document
                .get_block(&cursor)
                .and_then(|block| find_matching_block(block, &staged.blocks))
        }
    });

    ReloadReport {
        page_key: staged.key.clone(),
        blocks_added,
        blocks_removed: old_ids.len().saturating_sub(blocks_kept),
        blocks_modified,
        cursor_mapping,
        old_block_ids: staged.old_block_ids.clone(),
    }
}
