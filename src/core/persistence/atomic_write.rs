use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::core::logging::LogLevel;

pub(super) fn write_file_atomically(path: &Path, payload: &[u8]) -> io::Result<()> {
    write_file_atomically_impl(path, payload, None)
}

pub(super) fn write_markdown_file_atomically(path: &Path, payload: &[u8]) -> io::Result<()> {
    write_file_atomically(path, payload)
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AtomicWriteFailpoint {
    AfterStageSyncBeforeReplace,
    ParentDirectorySync,
}

#[cfg(test)]
pub(crate) fn write_markdown_file_atomically_with_failpoint(
    path: &Path,
    payload: &[u8],
    failpoint: AtomicWriteFailpoint,
) -> io::Result<()> {
    write_file_atomically_with_failpoint(path, payload, failpoint)
}

#[cfg(test)]
pub(crate) fn write_file_atomically_with_failpoint(
    path: &Path,
    payload: &[u8],
    failpoint: AtomicWriteFailpoint,
) -> io::Result<()> {
    write_file_atomically_impl(path, payload, Some(failpoint))
}

#[cfg(test)]
pub(crate) fn atomic_staging_candidate_path(destination: &Path) -> PathBuf {
    staged_path_in_parent(destination)
}

#[cfg(test)]
pub(crate) fn atomic_staged_files_for_destination(destination: &Path) -> Vec<PathBuf> {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let mut files = fs::read_dir(parent)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with(".sinota-save-"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn write_file_atomically_impl(
    path: &Path,
    payload: &[u8],
    #[cfg(test)] failpoint: Option<AtomicWriteFailpoint>,
    #[cfg(not(test))] _failpoint: Option<()>,
) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("destination '{}' has no parent directory", path.display()),
        )
    })?;

    fs::create_dir_all(parent)?;
    let (staged_file, staged_path) = create_staged_file(path)?;
    let mut staged_file = Some(staged_file);

    let write_result = (|| -> io::Result<()> {
        let file = staged_file
            .as_mut()
            .expect("staged file should remain available until replace");
        file.write_all(payload)?;
        file.sync_all()?;

        #[cfg(test)]
        if failpoint == Some(AtomicWriteFailpoint::AfterStageSyncBeforeReplace) {
            return Err(io::Error::other(
                "injected atomic save failure before replace",
            ));
        }

        staged_file.take();
        fs::rename(&staged_path, path)?;

        let synced = sync_parent_directory(path);
        #[cfg(test)]
        let synced = if failpoint == Some(AtomicWriteFailpoint::ParentDirectorySync) {
            Err(io::Error::other("injected parent directory flush failure"))
        } else {
            synced
        };
        // The file has been replaced, so the write has succeeded.
        if let Err(error) = synced {
            crate::log_event!(
                LogLevel::Warn,
                "SAVE_PARENT_SYNC_FAILED",
                "path" => path.display(),
                "error" => error.to_string()
            );
        }
        Ok(())
    })();

    if write_result.is_err() {
        staged_file.take();
        let _ = fs::remove_file(&staged_path);
    }

    write_result
}

fn create_staged_file(destination: &Path) -> io::Result<(File, PathBuf)> {
    // Each attempt uses a unique, exclusively created path, so concurrent
    // saves never share or remove each other's staged file.
    let mut attempts = 0;
    loop {
        let staged_path = staged_path_in_parent(destination);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged_path)
        {
            Ok(file) => return Ok((file, staged_path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempts < 8 => {
                attempts += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

const MAX_STAGED_STEM_CHARS: usize = 64;
const STAGED_PREFIX: &str = ".sinota-save-";
const STAGED_SUFFIX: &str = ".tmp";
/// All names of [`staged_path_in_parent`], as a rule for `.gitignore`.
pub(crate) const STAGED_FILES_IGNORE_RULE: &str = ".sinota-save-*.tmp";

pub(super) fn is_staged_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(STAGED_PREFIX) && name.ends_with(STAGED_SUFFIX))
}

fn staged_path_in_parent(destination: &Path) -> PathBuf {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let stem = destination
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("page");
    // The stem is only a hint for humans; truncate it so the final name
    // (prefix, uuid, suffix) stays far below the 255-byte file-name limit.
    let safe_stem = stem
        .chars()
        .take(MAX_STAGED_STEM_CHARS)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();

    parent.join(format!(
        "{STAGED_PREFIX}{}-{}{STAGED_SUFFIX}",
        safe_stem,
        uuid::Uuid::new_v4().simple()
    ))
}

#[cfg(not(windows))]
fn sync_parent_directory(path: &Path) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("destination '{}' has no parent directory", path.display()),
        )
    })?;
    File::open(parent)?.sync_all()
}

#[cfg(windows)]
fn sync_parent_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}
