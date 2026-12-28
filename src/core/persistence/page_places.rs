//! The places a restart loads pages from (`spec/95-persistence.md` §2.1), so
//! that what happens while Sinota runs follows the same rules.

use std::path::{Component, Path, PathBuf};

use crate::core::config::PersistenceConfig;
use crate::core::document::PageOrigin;
use crate::core::mounts::WorkspaceMount;

use super::{WorkspaceGitignore, journal_date_from_filename, unreadable_folders};

/// The page places of a workspace and its mounts, with their `.gitignore`.
#[derive(Clone)]
pub struct PagePlaces {
    workspace_dir: PathBuf,
    journals_dir: PathBuf,
    pages_dir: PathBuf,
    gitignore: WorkspaceGitignore,
    mounts: Vec<MountPlace>,
}

#[derive(Clone)]
struct MountPlace {
    alias: String,
    path: PathBuf,
    assets_dir: PathBuf,
    gitignore: WorkspaceGitignore,
}

impl PagePlaces {
    pub fn new(
        workspace_dir: &Path,
        mounts: &[WorkspaceMount],
        config: &PersistenceConfig,
    ) -> Self {
        Self {
            workspace_dir: workspace_dir.to_path_buf(),
            journals_dir: workspace_dir.join(&config.journal_directory),
            pages_dir: workspace_dir.join(&config.pages_directory),
            gitignore: WorkspaceGitignore::load(workspace_dir, config.respect_gitignore),
            mounts: mounts
                .iter()
                .map(|mount| MountPlace {
                    alias: mount.alias.clone(),
                    path: mount.path.clone(),
                    assets_dir: mount.path.join(&config.assets_directory),
                    gitignore: WorkspaceGitignore::load(&mount.path, config.respect_gitignore),
                })
                .collect(),
        }
    }

    /// Whether the `..` components of `path`, relative to the workspace, are
    /// none but those of the configured pages or journals directory.
    pub(super) fn climbs_as_configured(&self, path: &Path) -> bool {
        let climbs = |path: &Path| {
            path.components()
                .any(|component| component == Component::ParentDir)
        };
        !climbs(path)
            || [&self.pages_dir, &self.journals_dir]
                .into_iter()
                .any(|directory| {
                    self.workspace_dir
                        .join(path)
                        .strip_prefix(directory)
                        .is_ok_and(|rest| !climbs(rest))
                })
    }

    /// The origin of the page which loading reads from a file at `path`, if it
    /// reads one there.
    pub fn page_origin(&self, path: &Path) -> Option<PageOrigin> {
        self.origin_by_place(path)
            .filter(|origin| !self.is_ignored(path, origin))
    }

    /// [`page_origin`](Self::page_origin) without `.gitignore`: the removal of
    /// an ignored file still concerns a page which was created under its name.
    pub fn origin_by_place(&self, path: &Path) -> Option<PageOrigin> {
        if path.extension().is_none_or(|extension| extension != "md") {
            return None;
        }
        if let Some(mount) = self.mount_of(path) {
            if path.starts_with(&mount.assets_dir) {
                return None;
            }
            return Some(PageOrigin::Mounted {
                mount_alias: mount.alias.clone(),
                relative_path: path.strip_prefix(&mount.path).ok()?.to_path_buf(),
            });
        }
        if path.starts_with(&self.journals_dir) {
            return path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(journal_date_from_filename)
                .map(|_| PageOrigin::LocalJournal);
        }
        path.parent()
            .is_some_and(|parent| parent == self.workspace_dir || parent == self.pages_dir)
            .then_some(PageOrigin::LocalNormal)
    }

    /// Whether page files can lie in `folder` or below it: it contains a place
    /// which is scanned, or lies in one which is scanned with its subfolders.
    pub fn concerns_folder(&self, folder: &Path) -> bool {
        self.contains_place(folder)
            || match self.mount_of(folder) {
                Some(mount) => !folder.starts_with(&mount.assets_dir),
                None => folder.starts_with(&self.journals_dir),
            }
    }

    /// If `path` is the `.gitignore` of the workspace or of a mount, take in its
    /// rules as they are now next to the former ones. Returns whether they have
    /// changed; they apply to the folder of the file.
    pub fn widen_gitignore(&mut self, path: &Path) -> bool {
        if path.file_name().is_none_or(|name| name != ".gitignore") {
            return false;
        }
        let Some(folder) = path.parent() else {
            return false;
        };
        // The workspace can be a mount as well.
        let mut changed = folder == self.workspace_dir && self.gitignore.widen(folder);
        for mount in &mut self.mounts {
            changed |= folder == mount.path && mount.gitignore.widen(folder);
        }
        changed
    }

    /// Whether only `.gitignore` keeps loading from reading a file at `path`.
    pub fn is_excluded(&self, path: &Path) -> bool {
        self.origin_by_place(path)
            .is_some_and(|origin| self.is_ignored(path, &origin))
    }

    /// The folder of the mount `alias`.
    pub fn mount_path(&self, alias: &str) -> Option<&Path> {
        self.mounts
            .iter()
            .find(|mount| mount.alias == alias)
            .map(|mount| mount.path.as_path())
    }

    /// Whether loading does not enter `folder`, because `.gitignore` excludes
    /// it or a folder above it within its place.
    pub fn lies_in_ignored_folder(&self, folder: &Path) -> bool {
        folder.ancestors().any(|folder| self.is_pruned(folder))
    }

    /// Whether `path` is or lies in a `.git` folder of a mount.
    pub fn lies_in_mount_git_folder(&self, path: &Path) -> bool {
        self.mount_of(path)
            .and_then(|mount| path.strip_prefix(&mount.path).ok())
            .is_some_and(|inner| inner.iter().any(|name| name == ".git"))
    }

    /// The files at and below `folder` which loading would read, in a fixed
    /// order.
    pub fn page_files_below(&self, folder: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        if !self.lies_in_ignored_folder(folder) {
            self.collect_page_files(folder, &mut files);
        }
        files.sort();
        files
    }

    fn collect_page_files(&self, folder: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for path in entries.filter_map(|entry| entry.ok().map(|entry| entry.path())) {
            if path.is_dir() {
                if self.concerns_folder(&path) && !self.is_pruned(&path) {
                    self.collect_page_files(&path, files);
                }
            } else if path.is_file() && self.page_origin(&path).is_some() {
                files.push(path);
            }
        }
    }

    /// Whether loading would read a file of the workspace itself, leaving its
    /// mounts aside. The search ends at the first one.
    pub(super) fn holds_local_page_file(&self) -> bool {
        self.holds_page_file_in(&self.workspace_dir, false)
            || self.holds_page_file_in(&self.pages_dir, false)
            || self.holds_page_file_in(&self.journals_dir, true)
    }

    /// What lies below the journals directory and cannot be read for lack of
    /// permission may hold one, apart from the folders of the operating system.
    /// A scanned place which cannot be read itself shows none.
    fn holds_page_file_in(&self, folder: &Path, recursive: bool) -> bool {
        let may_hold_one = |path: &Path, error: &std::io::Error| {
            unreadable_folders::is_missing_permission(error)
                && path.strip_prefix(&self.journals_dir).is_ok_and(|below| {
                    !below.as_os_str().is_empty() && !unreadable_folders::is_in_system_folder(below)
                })
        };
        let entries = match unreadable_folders::read_folder(folder) {
            Ok(entries) => entries,
            Err(error) => return may_hold_one(folder, &error),
        };
        entries.filter_map(Result::ok).any(|entry| {
            let path = entry.path();
            match std::fs::metadata(&path) {
                Ok(metadata) if metadata.is_dir() => {
                    recursive && !self.is_pruned(&path) && self.holds_page_file_in(&path, true)
                }
                Ok(metadata) => metadata.is_file() && self.page_origin(&path).is_some(),
                Err(error) => recursive && !self.is_pruned(&path) && may_hold_one(&path, &error),
            }
        })
    }

    fn mount_of(&self, path: &Path) -> Option<&MountPlace> {
        self.mounts
            .iter()
            .find(|mount| path.starts_with(&mount.path))
    }

    fn contains_place(&self, folder: &Path) -> bool {
        [&self.workspace_dir, &self.journals_dir, &self.pages_dir]
            .into_iter()
            .chain(self.mounts.iter().map(|mount| &mount.path))
            .any(|place| place.starts_with(folder))
    }

    /// Whether loading does not enter the ignored `folder`. The scanned places
    /// themselves are entered in any case.
    fn is_pruned(&self, folder: &Path) -> bool {
        let gitignore = self
            .mount_of(folder)
            .map_or(&self.gitignore, |mount| &mount.gitignore);
        !self.contains_place(folder) && gitignore.is_ignored(folder, true)
    }

    /// Whether `.gitignore` excludes the file, or a folder between it and the
    /// place it is scanned from.
    fn is_ignored(&self, path: &Path, origin: &PageOrigin) -> bool {
        let (root, gitignore) = match (origin, self.mount_of(path)) {
            (PageOrigin::Mounted { .. }, Some(mount)) => (mount.path.as_path(), &mount.gitignore),
            (PageOrigin::LocalJournal, _) => (self.journals_dir.as_path(), &self.gitignore),
            // Scanned without subfolders.
            _ => (path.parent().unwrap_or(path), &self.gitignore),
        };
        gitignore.is_ignored(path, false)
            || path
                .ancestors()
                .skip(1)
                .take_while(|folder| *folder != root && folder.starts_with(root))
                .any(|folder| gitignore.is_ignored(folder, true))
    }
}
