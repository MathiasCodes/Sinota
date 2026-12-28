//! Watching a folder although one below it cannot be watched. `notify` ends the
//! walk through a tree at the first such folder.

use std::fs;
use std::path::{Component, Path, PathBuf};

use notify::ErrorKind;

/// The folders which were left out, with the reason.
pub(super) type LeftOut = Vec<(PathBuf, notify::Error)>;

/// Watch `root` and all below it with `watch`, which watches recursively.
///
/// A folder below `root` which cannot be read or has vanished is left out. The
/// direct subfolders of those above it are then watched one by one. This fails
/// if `root` itself cannot be watched, or for any other error.
pub(super) fn watch_tree(
    root: &Path,
    watch: &mut dyn FnMut(&Path) -> notify::Result<()>,
) -> notify::Result<LeftOut> {
    let mut left_out = Vec::new();
    watch_folder(root, &mut Vec::new(), watch, &mut left_out)?;
    Ok(left_out)
}

/// `above` holds the folders which lead to `folder`, to recognise a link loop.
fn watch_folder(
    folder: &Path,
    above: &mut Vec<PathBuf>,
    watch: &mut dyn FnMut(&Path) -> notify::Result<()>,
    left_out: &mut LeftOut,
) -> notify::Result<()> {
    let Err(error) = watch(folder) else {
        return Ok(());
    };
    // `notify` has watched the folder itself if it failed for one below it.
    let below = error
        .paths
        .first()
        .is_some_and(|path| path != folder && path.starts_with(folder));
    if !below || !concerns_one_folder(&error) {
        return Err(error);
    }
    above.push(fs::canonicalize(folder).map_err(notify::Error::io)?);
    let watched = watch_subfolders(folder, above, watch, left_out);
    above.pop();
    watched
}

fn watch_subfolders(
    folder: &Path,
    above: &mut Vec<PathBuf>,
    watch: &mut dyn FnMut(&Path) -> notify::Result<()>,
    left_out: &mut LeftOut,
) -> notify::Result<()> {
    for entry in fs::read_dir(folder).map_err(notify::Error::io)? {
        let path = entry.map_err(notify::Error::io)?.path();
        // As `notify` does, follow links and pass over what cannot be read.
        if !path.is_dir() || fs::canonicalize(&path).map_or(true, |target| above.contains(&target))
        {
            continue;
        }
        match watch_folder(&path, above, watch, left_out) {
            Err(error) if concerns_one_folder(&error) => left_out.push((path, error)),
            watched => watched?,
        }
    }
    Ok(())
}

/// A folder cannot be read or has vanished.
fn concerns_one_folder(error: &notify::Error) -> bool {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    match &error.kind {
        ErrorKind::Io(error) => matches!(error.kind(), NotFound | PermissionDenied),
        ErrorKind::PathNotFound => true,
        _ => false,
    }
}

/// `path`, below `root`, without the detours through links which lead back to a
/// folder above them.
///
/// Watching a subfolder on its own does not know the folders above it. `notify`
/// then follows such a link and reports what it leads to under the longer path.
pub(super) fn without_link_loops(root: &Path, path: &Path) -> PathBuf {
    let (Ok(relative), Some(name)) = (path.strip_prefix(root), path.file_name()) else {
        return path.to_path_buf();
    };
    // The folders between the root and the name. There are none for the root
    // itself, and without a link among them there is no detour.
    let between = relative.parent().unwrap_or(Path::new(""));
    let mut folder = root.to_path_buf();
    let through_link = between.components().any(|component| {
        folder.push(component);
        folder.is_symlink()
    });
    if !through_link {
        return path.to_path_buf();
    }
    let identity = |folder: &Path| fs::canonicalize(folder).ok();
    let mut walked = vec![(root.to_path_buf(), identity(root))];
    folder = root.to_path_buf();
    // The name itself stays: a new link is not what it leads to.
    for component in between.components() {
        let Component::Normal(part) = component else {
            return path.to_path_buf();
        };
        folder.push(part);
        let target = identity(&folder);
        match walked
            .iter()
            .position(|(_, above)| target.is_some() && *above == target)
        {
            Some(index) => {
                walked.truncate(index + 1);
                folder.clone_from(&walked[index].0);
            }
            None => walked.push((folder.clone(), target)),
        }
    }
    folder.join(name)
}
