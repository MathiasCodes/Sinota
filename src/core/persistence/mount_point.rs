//! The mount point of the system on which a content root lay when it was loaded
//! (`spec/96-file-reload.md` §4.2). Only Linux and macOS tell the devices of
//! folders, so nothing is noted elsewhere.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotedMountPoint {
    /// The mount, or `None` for the workspace.
    pub(crate) alias: Option<String>,
    /// The folder of the content root.
    pub(crate) folder: PathBuf,
    pub(crate) mount_point: PathBuf,
}

impl NotedMountPoint {
    /// `None` if `folder` is in the root file system or cannot be resolved.
    pub(crate) fn of(alias: Option<String>, folder: &Path) -> Option<Self> {
        let mount_point = find_mount_point(&folder.canonicalize().ok()?, device_of)?;
        Some(Self {
            alias,
            folder: folder.to_path_buf(),
            mount_point,
        })
    }

    pub(super) fn is_gone(&self) -> bool {
        is_gone_by(&self.mount_point, device_of)
    }
}

/// The highest folder above the canonical `folder`, or itself, on the same
/// device. `None` if that is the root of the file system.
fn find_mount_point(folder: &Path, device: impl Fn(&Path) -> Option<u64>) -> Option<PathBuf> {
    let own = device(folder)?;
    let highest = folder
        .ancestors()
        .take_while(|above| device(above) == Some(own))
        .last()?;
    highest.parent().map(|_| highest.to_path_buf())
}

/// Whether nothing is mounted at `mount_point` any more: it cannot be read or
/// is on the device of its parent.
fn is_gone_by(mount_point: &Path, device: impl Fn(&Path) -> Option<u64>) -> bool {
    let Some(own) = device(mount_point) else {
        return true;
    };
    mount_point
        .parent()
        .is_some_and(|parent| device(parent) == Some(own))
}

fn device_of(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // With a trailing slash, an automount which was unmounted while idle is
        // mounted again. Without it, its folder has the device of its parent.
        Some(std::fs::metadata(path.join("")).ok()?.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
#[path = "mount_point_tests.rs"]
mod tests;
