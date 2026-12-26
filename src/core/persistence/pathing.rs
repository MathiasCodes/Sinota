use std::path::{Path, PathBuf};

use crate::core::document::{FileSignature, Page, PageKey, PageOrigin};
use crate::core::mounts::load_workspace_mounts_cached;

/// Get the data directory path (DEPRECATED - workspace state is authoritative).
#[deprecated(
    since = "0.2.0",
    note = "Use crate::core::workspace_state::resolve_workspace_dir(&state) instead"
)]
pub fn get_data_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        PathBuf::from(home).join("sinota").join("data")
    } else {
        PathBuf::from("./data")
    }
}

/// Ensure the workspace directory and required subdirectories exist.
pub fn ensure_workspace_dir(
    workspace_dir: &Path,
    config: &crate::core::config::AppConfig,
) -> std::io::Result<PathBuf> {
    let workspace_dir = workspace_dir.to_path_buf();

    std::fs::create_dir_all(&workspace_dir)?;
    std::fs::create_dir_all(workspace_dir.join(&config.persistence.journal_directory))?;
    std::fs::create_dir_all(workspace_dir.join(&config.persistence.pages_directory))?;
    std::fs::create_dir_all(workspace_dir.join(".sinota").join("log"))?;

    Ok(workspace_dir)
}

/// Generate filename for a page from its display name (Markdown format).
pub fn page_filename(display_name: &str) -> String {
    let encoded = display_name.replace('%', "%25").replace('/', "%2F");
    format!("{}.md", encoded)
}

/// Decode display name from filename.
pub fn display_name_from_filename(filename: &str) -> String {
    let raw = filename.strip_suffix(".md").unwrap_or(filename);
    let bytes = raw.as_bytes();
    let mut decoded = String::with_capacity(raw.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = bytes[i + 1] as char;
            let h2 = bytes[i + 2] as char;
            match (h1, h2) {
                ('2', 'F') | ('2', 'f') => {
                    decoded.push('/');
                    i += 3;
                    continue;
                }
                ('2', '5') => {
                    decoded.push('%');
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }

        let ch = raw[i..].chars().next().expect("valid char boundary");
        decoded.push(ch);
        i += ch.len_utf8();
    }

    decoded
}

pub(super) fn journal_date_from_filename(filename: &str) -> Option<chrono::NaiveDate> {
    use crate::core::journal::parse_journal_filename;

    let name = filename.strip_suffix(".md")?;
    parse_journal_filename(name)
}

/// Construct the full file path for a page based on configuration.
pub fn page_file_path(
    page_key: &PageKey,
    display_name: &str,
    data_dir: &Path,
    config: &crate::core::config::PersistenceConfig,
    ensure_dirs: bool,
) -> std::io::Result<PathBuf> {
    use crate::core::journal::{format_journal_filename, parse_journal_filename};

    if let Some(date) = parse_journal_filename(page_key.as_str()) {
        let filename = format!("{}.md", format_journal_filename(date));
        let relative_path = if config.journal_year_subdir {
            PathBuf::from(date.format("%Y").to_string()).join(filename)
        } else {
            PathBuf::from(filename)
        };
        let full_path = data_dir.join(&config.journal_directory).join(relative_path);

        if ensure_dirs && let Some(parent) = full_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        Ok(full_path)
    } else {
        let filename = page_filename(display_name);
        let full_path = data_dir.join(&config.pages_directory).join(filename);

        if ensure_dirs && let Some(parent) = full_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        Ok(full_path)
    }
}

/// Whether the loader reads a local page from `path`: a journal file anywhere
/// below the journal directory, or a file directly in the pages directory or
/// the workspace root.
pub(super) fn is_local_page_path(
    path: &Path,
    workspace_dir: &Path,
    config: &crate::core::config::PersistenceConfig,
) -> bool {
    if path.extension().is_none_or(|extension| extension != "md") {
        return false;
    }
    if path.starts_with(workspace_dir.join(&config.journal_directory)) {
        return path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(journal_date_from_filename)
            .is_some();
    }
    path.parent().is_some_and(|parent| {
        parent == workspace_dir || parent == workspace_dir.join(&config.pages_directory)
    })
}

/// Construct the full file path for a concrete page using its origin metadata.
/// A local page with a known file keeps it; a new one gets the computed path.
pub fn page_file_path_for_page(
    page: &Page,
    workspace_dir: &Path,
    config: &crate::core::config::PersistenceConfig,
    ensure_dirs: bool,
) -> std::io::Result<PathBuf> {
    match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            let Some(local_path) = &page.local_path else {
                return page_file_path(
                    &page.key,
                    &page.display_name,
                    workspace_dir,
                    config,
                    ensure_dirs,
                );
            };
            let full_path = workspace_dir.join(local_path);
            if ensure_dirs && let Some(parent) = full_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            Ok(full_path)
        }
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => {
            let mounts = load_workspace_mounts_cached(workspace_dir)
                .map_err(|e| std::io::Error::other(format!("invalid mounts config: {}", e)))?;
            let mount = mounts
                .iter()
                .find(|m| m.alias == *mount_alias)
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("mount alias '{}' not found", mount_alias),
                    )
                })?;
            let full_path = mount.path.join(relative_path);
            if ensure_dirs && let Some(parent) = full_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            Ok(full_path)
        }
    }
}

/// Resolve the owning content-root directory for a concrete page.
///
/// Local pages/journals map to the active workspace root.
/// Mounted pages map to the configured mount root for their alias.
pub fn content_root_dir_for_page(page: &Page, workspace_dir: &Path) -> std::io::Result<PathBuf> {
    match &page.origin {
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => Ok(workspace_dir.to_path_buf()),
        PageOrigin::Mounted { mount_alias, .. } => {
            let mounts = load_workspace_mounts_cached(workspace_dir)
                .map_err(|e| std::io::Error::other(format!("invalid mounts config: {}", e)))?;
            let mount = mounts
                .iter()
                .find(|m| m.alias == *mount_alias)
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("mount alias '{}' not found", mount_alias),
                    )
                })?;
            Ok(mount.path.clone())
        }
    }
}

pub(super) fn content_hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn file_metadata_from_path(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    Some((modified, metadata.len()))
}

/// Signature of `content` just written to `path`. Only the time is read from
/// the file: another program may have replaced it already.
pub(super) fn written_file_signature(path: &Path, content: &[u8]) -> FileSignature {
    FileSignature {
        modified: file_metadata_from_path(path)
            .map_or_else(std::time::SystemTime::now, |(modified, _)| modified),
        size_bytes: content.len() as u64,
        content_hash: content_hash(content),
    }
}

pub(super) fn file_signature_from_path(path: &Path) -> Option<FileSignature> {
    let (modified, size_bytes) = file_metadata_from_path(path)?;
    let bytes = std::fs::read(path).ok()?;
    Some(FileSignature {
        modified,
        size_bytes,
        content_hash: content_hash(&bytes),
    })
}
