use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::core::document::{Block, BlockId, Document, LoadedWorkspace, Page, PageKey, PageOrigin};
use crate::core::logging::LogLevel;
use crate::core::mounts::{load_workspace_mounts, load_workspace_mounts_into_cache};

use super::{
    NotedMountPoint, PageFile, PersistenceError, WorkspaceGitignore, journal_date_from_filename,
    unreadable_folders,
};

#[derive(Debug)]
struct LoadedPage {
    page: Page,
    blocks: HashMap<BlockId, Block>,
    source_path: PathBuf,
    root_alias: String,
    root_index: usize,
    sort_key: String,
    duplicate_id_repairs: Vec<BlockId>,
}

pub(super) fn load_document(
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> Result<Document, PersistenceError> {
    let mut document = Document::new();

    if !workspace_dir.exists() {
        return Ok(document);
    }
    let mut loaded_workspace = LoadedWorkspace::at(workspace_dir);
    loaded_workspace
        .mount_points
        .extend(NotedMountPoint::of(None, workspace_dir));
    document.loaded_workspace = Some(loaded_workspace);

    let mut loaded_pages = Vec::new();
    let mut unreadable = Vec::new();
    let workspace_gitignore =
        WorkspaceGitignore::load(workspace_dir, config.persistence.respect_gitignore);

    load_from_dir(
        &workspace_dir.join(&config.persistence.journal_directory),
        &mut loaded_pages,
        LoadRoot {
            root_dir: workspace_dir.join(&config.persistence.journal_directory),
            root_alias: "local".to_string(),
            root_index: 0,
            recursive: true,
            journal_dir: true,
            journal_title_template: &config.persistence.journal_title_template,
            gitignore: &workspace_gitignore,
            excluded_subtree: None,
            origin: LoadOrigin::LocalJournal,
        },
        &mut unreadable,
    )?;

    load_from_dir(
        &workspace_dir.join(&config.persistence.pages_directory),
        &mut loaded_pages,
        LoadRoot {
            root_dir: workspace_dir.join(&config.persistence.pages_directory),
            root_alias: "local".to_string(),
            root_index: 1,
            recursive: false,
            journal_dir: false,
            journal_title_template: &config.persistence.journal_title_template,
            gitignore: &workspace_gitignore,
            excluded_subtree: None,
            origin: LoadOrigin::LocalNormal,
        },
        &mut unreadable,
    )?;

    load_from_dir(
        workspace_dir,
        &mut loaded_pages,
        LoadRoot {
            root_dir: workspace_dir.to_path_buf(),
            root_alias: "local".to_string(),
            root_index: 2,
            recursive: false,
            journal_dir: false,
            journal_title_template: &config.persistence.journal_title_template,
            gitignore: &workspace_gitignore,
            excluded_subtree: None,
            origin: LoadOrigin::LocalNormal,
        },
        &mut unreadable,
    )?;

    // Remembered, so that the folder of a mount stays known once it has vanished.
    let mounts = load_workspace_mounts_into_cache(workspace_dir).map_err(|err| {
        PersistenceError::LoadConflict(format!("invalid mount configuration: {}", err))
    })?;
    if let Some(loaded_workspace) = document.loaded_workspace.as_mut() {
        loaded_workspace.mount_points.extend(
            mounts
                .iter()
                .filter_map(|mount| NotedMountPoint::of(Some(mount.alias.clone()), &mount.path)),
        );
    }

    for (mount_offset, mount) in mounts.into_iter().enumerate() {
        let mount_path = mount.path.clone();
        let mount_root_for_origin = mount_path.clone();
        let mount_alias = mount.alias.clone();
        let excluded_subtree = mount_path.join(&config.persistence.assets_directory);
        let mount_gitignore =
            WorkspaceGitignore::load(&mount_path, config.persistence.respect_gitignore);
        load_from_dir(
            &mount_path,
            &mut loaded_pages,
            LoadRoot {
                root_dir: mount_path.clone(),
                root_alias: mount_alias.clone(),
                root_index: 3 + mount_offset,
                recursive: true,
                journal_dir: false,
                journal_title_template: &config.persistence.journal_title_template,
                gitignore: &mount_gitignore,
                excluded_subtree: Some(excluded_subtree),
                origin: LoadOrigin::Mounted {
                    mount_alias,
                    mount_root: mount_root_for_origin,
                },
            },
            &mut unreadable,
        )?;
    }
    if let Some(loaded_workspace) = document.loaded_workspace.as_mut() {
        unreadable.sort();
        unreadable.dedup();
        loaded_workspace.unreadable_folders = unreadable;
    }

    validate_global_uniqueness(&loaded_pages)?;

    // Fixed order independent of directory listing order: root load order,
    // then root-relative path with `/` separators in byte order, the same on
    // every platform (spec 95 section 10.3).
    sort_loaded_pages(&mut loaded_pages);

    let mut block_owners: HashMap<BlockId, String> = HashMap::new();
    for mut loaded in loaded_pages {
        super::log_within_file_duplicates(&loaded.page.key, &loaded.duplicate_id_repairs);
        let copies = super::make_cross_page_duplicates_temporary(
            &mut loaded.page,
            &mut loaded.blocks,
            |id| block_owners.get(id).cloned(),
        );
        document.record_copied_ids(copies);
        for id in loaded.blocks.keys() {
            block_owners.insert(*id, loaded.page.key.as_str().to_string());
        }
        if !matches!(loaded.page.origin, PageOrigin::Mounted { .. }) {
            loaded.page.local_path = Some(local_page_path(&loaded.source_path, workspace_dir));
        }
        document.insert_page(loaded.page);
        for (_, block) in loaded.blocks {
            document.insert_block(block);
        }
    }

    Ok(document)
}

/// `path` as kept in `Page::local_path`. A content directory outside the
/// workspace root keeps the full path.
fn local_page_path(path: &Path, workspace_dir: &Path) -> PathBuf {
    path.strip_prefix(workspace_dir)
        .unwrap_or(path)
        .to_path_buf()
}

/// Fixed load order: root load order, then the root-relative path in byte order.
fn sort_loaded_pages(loaded_pages: &mut [LoadedPage]) {
    loaded_pages.sort_by(|a, b| {
        compare_load_order(
            &(a.root_index, a.sort_key.as_str()),
            &(b.root_index, b.sort_key.as_str()),
        )
    });
}

/// Order of two `(root index, root-relative path)` keys.
pub(super) fn compare_load_order(
    a: &(usize, impl AsRef<str>),
    b: &(usize, impl AsRef<str>),
) -> std::cmp::Ordering {
    a.0.cmp(&b.0)
        .then_with(|| a.1.as_ref().as_bytes().cmp(b.1.as_ref().as_bytes()))
}

/// The load order key of a page of the document, as [`load_document`] assigns
/// it: journal folder, pages folder, workspace root, then the mounts.
pub(super) fn page_load_order(
    page: &Page,
    workspace_dir: &Path,
    config: &crate::core::config::PersistenceConfig,
) -> (usize, String) {
    if let PageOrigin::Mounted {
        mount_alias,
        relative_path,
    } = &page.origin
    {
        let mounts = load_workspace_mounts(workspace_dir).unwrap_or_default();
        let index = mounts
            .iter()
            .position(|mount| &mount.alias == mount_alias)
            .unwrap_or(mounts.len());
        return (3 + index, relative_sort_key(Path::new(""), relative_path));
    }
    let path =
        super::page_file_path_for_page(page, workspace_dir, config, false).unwrap_or_default();
    let (index, root) = if matches!(page.origin, PageOrigin::LocalJournal) {
        (0, workspace_dir.join(&config.journal_directory))
    } else if path.starts_with(workspace_dir.join(&config.pages_directory)) {
        (1, workspace_dir.join(&config.pages_directory))
    } else {
        (2, workspace_dir.to_path_buf())
    };
    (index, relative_sort_key(&root, &path))
}

/// Path relative to its root with components joined by `/`, so the load order
/// is the same on every platform.
fn relative_sort_key(root_dir: &Path, path: &Path) -> String {
    path.strip_prefix(root_dir)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

enum LoadOrigin {
    LocalNormal,
    LocalJournal,
    Mounted {
        mount_alias: String,
        mount_root: PathBuf,
    },
}

struct LoadRoot<'a> {
    root_dir: PathBuf,
    root_alias: String,
    root_index: usize,
    recursive: bool,
    journal_dir: bool,
    journal_title_template: &'a str,
    gitignore: &'a WorkspaceGitignore,
    excluded_subtree: Option<PathBuf>,
    origin: LoadOrigin,
}

fn load_from_dir(
    dir: &Path,
    loaded_pages: &mut Vec<LoadedPage>,
    root: LoadRoot<'_>,
    unreadable: &mut Vec<PathBuf>,
) -> Result<(), PersistenceError> {
    if !dir.exists() {
        return Ok(());
    }

    // Without its root there is nothing to open; a subfolder is left out.
    let entries = match unreadable_folders::read_folder(dir) {
        Err(error) if dir != root.root_dir && unreadable_folders::is_missing_permission(&error) => {
            unreadable_folders::leave_out(dir, &root.root_dir, unreadable);
            return Ok(());
        }
        entries => entries?,
    };

    for entry in entries {
        let entry = entry?;
        let path = entry.path();

        if let Some(excluded_subtree) = &root.excluded_subtree
            && path.starts_with(excluded_subtree)
        {
            continue;
        }

        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                if unreadable_folders::is_missing_permission(&error) {
                    leave_out_entry(&path, &root, unreadable);
                }
                continue;
            }
        };

        if metadata.is_dir() {
            if root.gitignore.is_ignored(&path, true) {
                continue;
            }
            if root.recursive {
                load_from_dir(
                    &path,
                    loaded_pages,
                    LoadRoot {
                        root_dir: root.root_dir.clone(),
                        root_alias: root.root_alias.clone(),
                        root_index: root.root_index,
                        recursive: root.recursive,
                        journal_dir: root.journal_dir,
                        journal_title_template: root.journal_title_template,
                        gitignore: root.gitignore,
                        excluded_subtree: root.excluded_subtree.clone(),
                        origin: clone_load_origin(&root.origin),
                    },
                    unreadable,
                )?;
            }
            continue;
        }

        if !metadata.is_file() {
            continue;
        }

        if root.gitignore.is_ignored(&path, false) {
            continue;
        }

        match path.extension().and_then(|s| s.to_str()) {
            Some("md") => load_markdown_file(&path, loaded_pages, &root)?,
            Some("json") => {
                crate::log_event!(
                    LogLevel::Warn,
                    "PERSISTENCE_SKIP_JSON_FILE",
                    "path" => path.display()
                );
            }
            _ => {}
        }
    }

    Ok(())
}

/// An entry which cannot be examined, so it may be a file or a folder.
fn leave_out_entry(path: &Path, root: &LoadRoot<'_>, unreadable: &mut Vec<PathBuf>) {
    if root.gitignore.is_ignored(path, false) || root.gitignore.is_ignored(path, true) {
        return;
    }
    // Without subfolders, the entry is not known to concern any page.
    if root.recursive {
        unreadable_folders::leave_out(path, &root.root_dir, unreadable);
    } else {
        unreadable_folders::log_left_out(path);
    }
}

fn clone_load_origin(origin: &LoadOrigin) -> LoadOrigin {
    match origin {
        LoadOrigin::LocalNormal => LoadOrigin::LocalNormal,
        LoadOrigin::LocalJournal => LoadOrigin::LocalJournal,
        LoadOrigin::Mounted {
            mount_alias,
            mount_root,
        } => LoadOrigin::Mounted {
            mount_alias: mount_alias.clone(),
            mount_root: mount_root.clone(),
        },
    }
}

fn load_markdown_file(
    path: &Path,
    loaded_pages: &mut Vec<LoadedPage>,
    root: &LoadRoot<'_>,
) -> Result<(), PersistenceError> {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid filename"))?;

    let mut page_file = PageFile::load_from_file(path)?;

    if root.journal_dir {
        let journal_date = match journal_date_from_filename(filename) {
            Some(date) => date,
            None => {
                crate::log_event!(
                    LogLevel::Warn,
                    "PERSISTENCE_SKIP_NON_JOURNAL_FILE",
                    "path" => path.display()
                );
                return Ok(());
            }
        };

        page_file.page.key = crate::core::journal::format_journal_filename(journal_date);
        page_file.page.display_name = crate::core::journal::format_journal_display_name(
            journal_date,
            root.journal_title_template,
        );
    }

    let (mut page, blocks, report) = page_file.to_page_and_blocks();
    super::log_validation_report(&page.key, &report);
    if page.is_default() {
        return Ok(());
    }
    page.origin = match &root.origin {
        LoadOrigin::LocalNormal => PageOrigin::LocalNormal,
        LoadOrigin::LocalJournal => PageOrigin::LocalJournal,
        LoadOrigin::Mounted {
            mount_alias,
            mount_root,
        } => {
            let relative_path = path.strip_prefix(mount_root).unwrap_or(path).to_path_buf();
            PageOrigin::Mounted {
                mount_alias: mount_alias.clone(),
                relative_path,
            }
        }
    };

    loaded_pages.push(LoadedPage {
        page,
        blocks,
        source_path: path.to_path_buf(),
        root_alias: root.root_alias.clone(),
        root_index: root.root_index,
        sort_key: relative_sort_key(&root.root_dir, path),
        duplicate_id_repairs: page_file.duplicate_id_repairs.clone(),
    });

    Ok(())
}

fn validate_global_uniqueness(loaded_pages: &[LoadedPage]) -> Result<(), PersistenceError> {
    let mut page_key_sources: HashMap<PageKey, Vec<&LoadedPage>> = HashMap::new();
    for loaded in loaded_pages {
        page_key_sources
            .entry(loaded.page.key.clone())
            .or_default()
            .push(loaded);
    }

    for (page_key, sources) in &page_key_sources {
        if sources.len() > 1 {
            return Err(PersistenceError::LoadConflict(format!(
                "duplicate page key '{}': {}",
                page_key.as_str(),
                format_sources(sources)
            )));
        }
    }

    let mut alias_sources: HashMap<PageKey, Vec<&LoadedPage>> = HashMap::new();
    for loaded in loaded_pages {
        for alias_key in collect_aliases_for_loaded_page(loaded) {
            alias_sources.entry(alias_key).or_default().push(loaded);
        }
    }

    for (alias_key, sources) in &alias_sources {
        if sources.len() > 1 {
            return Err(PersistenceError::LoadConflict(format!(
                "alias collision '{}': {}",
                alias_key.as_str(),
                format_sources(sources)
            )));
        }
    }

    for (alias_key, alias_sources_for_key) in &alias_sources {
        if let Some(page_sources_for_key) = page_key_sources.get(alias_key) {
            let alias_owner_key = &alias_sources_for_key[0].page.key;
            if page_sources_for_key[0].page.key != *alias_owner_key {
                return Err(PersistenceError::LoadConflict(format!(
                    "alias '{}' collides with page key '{}': alias source [{}], page source [{}]",
                    alias_key.as_str(),
                    alias_key.as_str(),
                    format_source(alias_sources_for_key[0]),
                    format_source(page_sources_for_key[0])
                )));
            }
        }
    }

    Ok(())
}

fn collect_aliases_for_loaded_page(loaded: &LoadedPage) -> Vec<PageKey> {
    if matches!(loaded.page.origin, PageOrigin::LocalJournal) {
        return Vec::new();
    }

    let mut aliases = Vec::new();
    for block_id in &loaded.page.root_blocks {
        let Some(block) = loaded.blocks.get(block_id) else {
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

fn format_sources(sources: &[&LoadedPage]) -> String {
    sources
        .iter()
        .map(|source| format_source(source))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_source(source: &LoadedPage) -> String {
    format!(
        "root='{}', path='{}'",
        source.root_alias,
        source.source_path.display()
    )
}

#[cfg(test)]
mod order_tests {
    use super::relative_sort_key;
    use std::path::Path;

    #[test]
    fn relative_sort_key_uses_slash_separator_in_byte_order() {
        let root = Path::new("root");
        let mut keys = vec![
            relative_sort_key(root, &root.join("sub0.md")),
            relative_sort_key(root, &root.join("sub").join("x.md")),
            relative_sort_key(root, &root.join("a.md")),
        ];
        keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        assert_eq!(keys, vec!["a.md", "sub/x.md", "sub0.md"]);
    }

    #[test]
    fn load_order_sorts_root_index_first_then_path_bytes() {
        use super::compare_load_order;
        let mut entries = vec![
            (1usize, "a.md"),
            (0, "sub0.md"),
            (0, "sub/x.md"),
            (2, "0.md"),
        ];
        entries.sort_by(compare_load_order);
        assert_eq!(
            entries,
            vec![(0, "sub/x.md"), (0, "sub0.md"), (1, "a.md"), (2, "0.md")]
        );
    }
}
