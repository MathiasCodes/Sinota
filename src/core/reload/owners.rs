//! Which loaded pages still own block IDs or aliases that a changed file has
//! taken from them outside Sinota (`spec/96-file-reload.md` §3.3).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::core::config::AppConfig;
use crate::core::document::{BlockId, Document, Page, PageKey};
use crate::core::persistence::{
    PageFile, disconnected_folder, file_signature_from_path, page_file_path_for_page,
};

use super::collect_aliases_from_blocks;

/// Pages which have to be replaced before, or with, an incoming file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StaleOwners {
    /// Their files exist: they are reloaded together with the incoming page.
    pub present: Vec<PageKey>,
    /// Their files are gone: their deletion has to be confirmed first.
    pub gone: Vec<PageKey>,
}

/// The permanent block IDs and the aliases in a file.
struct FileClaims {
    ids: HashSet<BlockId>,
    aliases: HashSet<PageKey>,
}

/// State of the file of a page which owns something an incoming file holds.
enum OwnerFile {
    Gone,
    /// Unchanged, unreadable or never written: it holds everything.
    Holding,
    Changed(FileClaims),
}

fn read_claims(path: &Path) -> Option<FileClaims> {
    let page_file = PageFile::load_from_file(path).ok()?;
    let (page, blocks, _) = page_file.to_page_and_blocks();
    Some(FileClaims {
        aliases: collect_aliases_from_blocks(&page.root_blocks, &blocks)
            .into_iter()
            .collect(),
        ids: page_file.permanent_block_ids.iter().copied().collect(),
    })
}

fn owner_file(
    document: &Document,
    page: &Page,
    workspace_dir: &Path,
    config: &AppConfig,
) -> OwnerFile {
    let Some(base) = page.file_signature else {
        return OwnerFile::Holding;
    };
    let Ok(path) = page_file_path_for_page(page, workspace_dir, &config.persistence, false) else {
        return OwnerFile::Holding;
    };
    if matches!(path.try_exists(), Ok(false)) {
        // The files of a disconnected drive are not deleted.
        let disconnected = disconnected_folder(document, page, workspace_dir, &config.persistence);
        return if disconnected.is_some() {
            OwnerFile::Holding
        } else {
            OwnerFile::Gone
        };
    }
    // Compared by content: files which swap names can keep size and time.
    let Some(current) = file_signature_from_path(&path) else {
        return OwnerFile::Holding;
    };
    let unchanged = [Some(base), page.last_local_save_signature]
        .into_iter()
        .flatten()
        .any(|known| {
            known.size_bytes == current.size_bytes && known.content_hash == current.content_hash
        });
    if unchanged {
        return OwnerFile::Holding;
    }
    read_claims(&path).map_or(OwnerFile::Holding, OwnerFile::Changed)
}

/// Collect the stale owners of the file `path` of the page `page_key`, and
/// those of their files, transitively.
pub fn find_stale_owners(
    document: &Document,
    page_key: &PageKey,
    path: &Path,
    workspace_dir: &Path,
    config: &AppConfig,
) -> StaleOwners {
    let mut owners = StaleOwners::default();
    let Some(incoming) = read_claims(path) else {
        return owners;
    };

    let aliases: HashMap<PageKey, Vec<PageKey>> = document
        .pages()
        .map(|page| (page.key.clone(), document.get_aliases_for_lookup(&page.key)))
        .collect();
    let mut files: HashMap<PageKey, OwnerFile> = HashMap::new();
    let mut found: HashSet<PageKey> = HashSet::from([page_key.clone()]);
    let mut pending = vec![(page_key.clone(), incoming)];

    while let Some((key, claims)) = pending.pop() {
        // (owner, is stale if its file is in this state)
        let mut candidates: Vec<(&Page, Claim)> = Vec::new();
        for id in &claims.ids {
            if let Some(owner) = document.find_page_of_block(id) {
                candidates.push((owner, Claim::Id(*id)));
            }
        }
        for alias in &claims.aliases {
            if *alias == key {
                continue;
            }
            if let Some(owner) = document.get_page(alias) {
                candidates.push((owner, Claim::Name));
            }
            for (owner, owned) in &aliases {
                if owned.contains(alias)
                    && let Some(owner) = document.get_page(owner)
                {
                    candidates.push((owner, Claim::Alias(alias.clone())));
                }
            }
        }
        // A fixed order gives a fixed result for real duplicates.
        candidates.sort_by(|a, b| a.0.key.as_str().cmp(b.0.key.as_str()));

        for (owner, claim) in candidates {
            if owner.key == key || found.contains(&owner.key) {
                continue;
            }
            let file = files
                .entry(owner.key.clone())
                .or_insert_with(|| owner_file(document, owner, workspace_dir, config));
            let stale = match (file, claim) {
                (OwnerFile::Gone, _) => true,
                (OwnerFile::Holding, _) | (OwnerFile::Changed(_), Claim::Name) => false,
                (OwnerFile::Changed(held), Claim::Id(id)) => !held.ids.contains(&id),
                (OwnerFile::Changed(held), Claim::Alias(alias)) => !held.aliases.contains(&alias),
            };
            if !stale {
                continue;
            }
            found.insert(owner.key.clone());
            match files.remove(&owner.key) {
                Some(OwnerFile::Changed(held)) => {
                    owners.present.push(owner.key.clone());
                    pending.push((owner.key.clone(), held));
                }
                _ => owners.gone.push(owner.key.clone()),
            }
        }
    }
    owners
}

/// What an incoming file holds that another page owns.
enum Claim {
    Id(BlockId),
    Alias(PageKey),
    /// An alias which is the name of the owner.
    Name,
}
