//! A file with the modification time and size of the known one is compared by
//! content (`spec/96-file-reload.md` §4.3).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::*;
use crate::core::document::{FileSignature, Page};

const KNOWN: &str = "- known text\n";
const OTHER: &str = "- other text\n";

struct File {
    _folder: tempfile::TempDir,
    path: PathBuf,
    signature: FileSignature,
}

fn known_file() -> File {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Page.md");
    std::fs::write(&path, KNOWN).unwrap();
    let signature = file_signature_from_path(&path).unwrap();
    File {
        _folder: folder,
        path,
        signature,
    }
}

fn set_time(path: &Path, time: SystemTime) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// Recovery artifacts hold this hash. If a new Rust version changes it, keep the
/// former function: otherwise every page recovered after the update is a conflict.
#[test]
fn the_content_hash_is_the_same_in_every_version() {
    assert_eq!(
        pathing::content_hash(KNOWN.as_bytes()),
        139_243_287_192_591_657
    );
}

/// Replace the content and keep modification time and size.
fn replace(file: &File) {
    std::fs::write(&file.path, OTHER).unwrap();
    set_time(&file.path, file.signature.modified);
    let current = file_signature_from_path(&file.path).unwrap();
    assert_eq!(current.modified, file.signature.modified);
    assert_eq!(current.size_bytes, file.signature.size_bytes);
}

/// A page knowing `signature` as its loaded file or as its own save.
fn pages(signature: FileSignature, other: FileSignature) -> [(&'static str, Page); 3] {
    let page = |base: FileSignature, own: Option<FileSignature>| {
        let mut page = Page::new("Page".to_string());
        page.mtime = Some(base.modified);
        page.file_signature = Some(base);
        page.last_local_save_signature = own;
        page
    };
    let older = FileSignature {
        modified: other.modified - Duration::from_secs(60),
        ..other
    };
    let mut own_only = page(signature, Some(signature));
    own_only.file_signature = None;
    [
        ("base", page(signature, None)),
        ("own save", page(older, Some(signature))),
        ("own save without base", own_only),
    ]
}

#[test]
fn equal_time_and_size_do_not_hide_other_content() {
    let file = known_file();
    for (label, page) in pages(file.signature, file.signature) {
        assert!(!is_externally_modified(&page, &file.path), "{label}");
    }
    replace(&file);
    for (label, page) in pages(file.signature, file.signature) {
        assert!(is_externally_modified(&page, &file.path), "{label}");
    }

    let older = FileSignature {
        size_bytes: 1,
        ..file.signature
    };
    for (base, own) in [(file.signature, vec![]), (older, vec![file.signature])] {
        assert_eq!(
            detect_disk_conflict(&file.path, Some(base), &own),
            Some(SaveConflictKind::Modified),
            "own: {own:?}"
        );
    }
}

#[test]
fn changed_time_with_equal_content_is_no_conflict() {
    let file = known_file();
    set_time(
        &file.path,
        file.signature.modified + Duration::from_secs(60),
    );

    let (_, page) = &pages(file.signature, file.signature)[0];
    // A clean page is reloaded, a dirty one keeps its edits.
    assert!(is_externally_modified(page, &file.path));
    assert_eq!(detect_page_conflict(page, &file.path), None);
}

#[cfg(unix)]
#[test]
fn unreadable_file_with_equal_time_and_size_fails_closed() {
    use std::os::unix::fs::PermissionsExt;

    let file = known_file();
    replace(&file);
    std::fs::set_permissions(&file.path, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Running with privileges that ignore file permissions.
    if std::fs::read(&file.path).is_ok() {
        return;
    }

    for (label, page) in pages(file.signature, file.signature) {
        assert!(!is_externally_modified(&page, &file.path), "{label}");
    }
    for own in [vec![], vec![file.signature]] {
        assert_eq!(
            detect_disk_conflict(&file.path, Some(file.signature), &own),
            Some(SaveConflictKind::Unreadable)
        );
    }
}

#[test]
fn file_replaced_right_after_a_write_does_not_become_the_base() {
    let file = known_file();
    // Another program replaces the file before the signature is taken.
    std::fs::write(&file.path, "- replaced by another program\n").unwrap();
    let written = pathing::written_file_signature(&file.path, KNOWN.as_bytes());

    assert_eq!(written.size_bytes, file.signature.size_bytes);
    assert_eq!(written.content_hash, file.signature.content_hash);
    assert_eq!(
        detect_disk_conflict(&file.path, Some(written), &[]),
        Some(SaveConflictKind::Modified)
    );
}
