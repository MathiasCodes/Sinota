//! Opening a workspace with folders which cannot be read
//! (`spec/95-persistence.md` §2.1).

#![cfg(unix)]

use std::fs;
use std::path::PathBuf;

use super::{PersistenceError, holds_page_file, load_document};
use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey};
use crate::core::permission_test_support::Unreadable;

/// A workspace `ws` with the mount `kb` on the folder `drive` beside it.
struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    /// `files` are relative to the folder which holds `ws` and `drive`.
    fn new(files: &[&str]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let root = fs::canonicalize(temp.path()).unwrap();
        for folder in ["ws/journals", "ws/pages", "ws/.sinota", "drive"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(
            root.join("ws/.sinota/mounts.toml"),
            "[mounts.kb]\npath = \"../drive\"\n",
        )
        .unwrap();
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "- text\n").unwrap();
        }
        Self { _temp: temp, root }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn lock(&self, path: &str) -> Option<Unreadable> {
        Unreadable::new(self.path(path))
    }

    fn load(&self) -> Result<Document, PersistenceError> {
        load_document(&self.path("ws"), &AppConfig::default())
    }

    /// The folders of which the user is told.
    fn reported(&self, document: &Document) -> Vec<String> {
        let loaded = document.loaded_workspace.as_ref().unwrap();
        loaded
            .unreadable_folders
            .iter()
            .map(|folder| {
                let folder = folder.strip_prefix(&self.root).unwrap();
                folder.to_string_lossy().into_owned()
            })
            .collect()
    }
}

fn has(document: &Document, name: &str) -> bool {
    document.get_page(&PageKey::from_name(name)).is_some()
}

#[test]
fn unreadable_subfolders_at_any_depth_are_left_out_and_noted() {
    let fixture = Fixture::new(&[
        "ws/journals/2025/2025_01_01.md",
        "ws/journals/2026_01_01.md",
        "drive/a/b/locked/Hidden.md",
        "drive/a/b/Kept.md",
        "drive/Top.md",
    ]);
    let (Some(_journals), Some(_mount)) = (
        fixture.lock("ws/journals/2025"),
        fixture.lock("drive/a/b/locked"),
    ) else {
        return;
    };

    let document = fixture.load().unwrap();

    assert!(has(&document, "Kept") && has(&document, "Top") && has(&document, "2026_01_01"));
    assert!(!has(&document, "Hidden") && !has(&document, "2025_01_01"));
    assert_eq!(
        fixture.reported(&document),
        ["drive/a/b/locked", "ws/journals/2025"]
    );
}

#[test]
fn a_folder_which_can_only_be_listed_is_left_out_and_noted() {
    let fixture = Fixture::new(&["drive/listed/Hidden.md", "drive/Top.md"]);
    let Some(_listed) = Unreadable::not_enterable(fixture.path("drive/listed")) else {
        return;
    };

    let document = fixture.load().unwrap();

    assert!(has(&document, "Top") && !has(&document, "Hidden"));
    assert_eq!(fixture.reported(&document), ["drive/listed"]);
}

#[test]
fn folders_of_the_operating_system_are_left_out_silently() {
    let folders = [
        "drive/lost+found",
        "drive/system volume information",
        "drive/$Recycle.Bin/S-1",
        "ws/journals/lost+found",
    ];
    let fixture = Fixture::new(&["drive/Top.md"]);
    for folder in folders {
        fs::create_dir_all(fixture.path(folder)).unwrap();
    }
    let locks: Vec<_> = folders.iter().map(|folder| fixture.lock(folder)).collect();
    if locks.iter().any(Option::is_none) {
        return;
    }

    let document = fixture.load().unwrap();

    assert!(has(&document, "Top"));
    assert_eq!(fixture.reported(&document), Vec::<String>::new());
}

#[test]
fn ignored_folders_and_the_asset_folder_of_a_mount_are_not_noted() {
    let fixture = Fixture::new(&["drive/Top.md", "drive/ignored/Hidden.md"]);
    fs::write(fixture.path("drive/.gitignore"), "ignored/\n").unwrap();
    fs::create_dir_all(fixture.path("drive/assets")).unwrap();
    let (Some(_ignored), Some(_assets)) =
        (fixture.lock("drive/ignored"), fixture.lock("drive/assets"))
    else {
        return;
    };

    let document = fixture.load().unwrap();

    assert!(has(&document, "Top"));
    assert_eq!(fixture.reported(&document), Vec::<String>::new());
}

#[test]
fn an_unreadable_place_itself_fails() {
    for place in ["ws/journals", "ws/pages", "ws", "drive"] {
        let fixture = Fixture::new(&["drive/Top.md"]);
        let Some(_locked) = fixture.lock(place) else {
            return;
        };
        assert!(fixture.load().is_err(), "{place}");
    }
}

#[test]
fn a_place_which_can_only_be_listed_fails() {
    for place in ["ws/journals", "ws/pages", "ws", "drive"] {
        let fixture = Fixture::new(&["drive/Top.md", "ws/pages/Local.md"]);
        let Some(_listed) = Unreadable::not_enterable(fixture.path(place)) else {
            return;
        };
        assert!(fixture.load().is_err(), "{place}");
    }
}

/// Links to a folder behind an inaccessible path, one at each of `links`.
/// `None` if that can be entered all the same.
fn links_to_inaccessible(fixture: &Fixture, links: &[&str]) -> Option<Unreadable> {
    let target = fixture.path("outside/locked/target");
    fs::create_dir_all(&target).unwrap();
    for link in links {
        let link = fixture.path(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, link).unwrap();
    }
    fixture.lock("outside/locked")
}

#[test]
fn a_single_entry_which_cannot_be_examined_is_left_out_alone() {
    let files = [
        "drive/A.md",
        "drive/M.md",
        "drive/Z.md",
        "drive/sub/Deep.md",
        "ws/journals/2025_01_01.md",
        "ws/journals/2026_01_01.md",
    ];
    let fixture = Fixture::new(&files);
    let links = ["drive/link", "drive/sub/link", "ws/journals/link"];
    let Some(_locked) = links_to_inaccessible(&fixture, &links) else {
        return;
    };

    let document = fixture.load().unwrap();

    for name in ["A", "M", "Z", "Deep", "2025_01_01", "2026_01_01"] {
        assert!(has(&document, name), "{name}");
    }
    assert_eq!(fixture.reported(&document), links);
}

#[test]
fn some_entries_which_cannot_be_examined_are_only_logged() {
    let fixture = Fixture::new(&["drive/Top.md", "ws/pages/Local.md"]);
    fs::write(fixture.path("drive/.gitignore"), "ignored\n").unwrap();
    let links = [
        "drive/lost+found",
        "drive/ignored",
        "drive/assets",
        "ws/pages/link",
        "ws/link",
    ];
    let Some(_locked) = links_to_inaccessible(&fixture, &links) else {
        return;
    };

    let document = fixture.load().unwrap();

    assert!(has(&document, "Top") && has(&document, "Local"));
    assert_eq!(fixture.reported(&document), Vec::<String>::new());
}

#[test]
fn a_dangling_link_in_a_mount_is_skipped_without_a_notice() {
    let fixture = Fixture::new(&["drive/Top.md"]);
    std::os::unix::fs::symlink(fixture.path("gone"), fixture.path("drive/Link.md")).unwrap();

    let document = fixture.load().unwrap();

    assert!(has(&document, "Top") && !has(&document, "Link"));
    assert_eq!(fixture.reported(&document), Vec::<String>::new());
}

#[test]
fn unreadable_journal_folders_may_hold_page_files() {
    let holds =
        |fixture: &Fixture| holds_page_file(&fixture.path("ws"), &AppConfig::default().persistence);

    let fixture = Fixture::new(&["ws/journals/2025/2025_01_01.md"]);
    for lock in [Unreadable::new, Unreadable::not_enterable] {
        let Some(_locked) = lock(fixture.path("ws/journals/2025")) else {
            return;
        };
        assert!(holds(&fixture));
    }

    let fixture = Fixture::new(&[]);
    let Some(_locked) = links_to_inaccessible(&fixture, &["ws/journals/2025"]) else {
        return;
    };
    assert!(holds(&fixture));

    let fixture = Fixture::new(&[]);
    fs::create_dir(fixture.path("ws/journals/lost+found")).unwrap();
    let Some(_locked) = fixture.lock("ws/journals/lost+found") else {
        return;
    };
    assert!(!holds(&fixture));
}

#[test]
fn another_error_than_a_missing_permission_fails() {
    let fixture = Fixture::new(&["drive/Top.md"]);
    // A file in place of the journals directory cannot be listed.
    fs::remove_dir(fixture.path("ws/journals")).unwrap();
    fs::write(fixture.path("ws/journals"), "").unwrap();

    assert!(fixture.load().is_err());
}
