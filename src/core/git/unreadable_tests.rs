//! Tracked files in folders which cannot be read.

use std::fs;
use std::path::{Path, PathBuf};

use git2::Repository;
use tempfile::TempDir;

use super::commands::{commit_all_changes, has_stashable_changes};
use super::status::{GitStatus, compute_status_for_content_root};
use crate::core::permission_test_support::Unreadable;

const TRACKED: [&str; 3] = ["pages/a.md", "pages/sub/deep/b.md", "other.md"];

/// A committed content root, which is `prefix` inside its repository.
struct Fixture {
    _temp_dir: TempDir,
    repo: Repository,
    root: PathBuf,
    prefix: &'static str,
}

impl Fixture {
    fn new(prefix: &'static str) -> Self {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        let root = temp_dir.path().join(prefix);
        for path in TRACKED {
            write(&root, path, "committed");
        }
        let fixture = Self {
            _temp_dir: temp_dir,
            repo,
            root,
            prefix,
        };
        assert!(fixture.commit());
        fixture
    }

    fn commit(&self) -> bool {
        commit_all_changes(self.repo.path(), &self.root, "Commit").unwrap()
    }

    fn stashable(&self) -> bool {
        has_stashable_changes(&self.repo, self.repo.path(), &self.root).unwrap()
    }

    fn status(&self) -> GitStatus {
        compute_status_for_content_root(&self.repo, &self.root).unwrap()
    }

    fn committed(&self, path: &str) -> Option<String> {
        let path = Path::new(self.prefix).join(path);
        let tree = self.repo.head().unwrap().peel_to_tree().unwrap();
        let entry = tree.get_path(&path).ok()?;
        let blob = self.repo.find_blob(entry.id()).ok()?;
        Some(String::from_utf8(blob.content().to_vec()).unwrap())
    }

    fn indexed(&self, path: &str) -> bool {
        let mut index = self.repo.index().unwrap();
        index.read(true).unwrap();
        index
            .get_path(&Path::new(self.prefix).join(path), 0)
            .is_some()
    }
}

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

type MakeUnreadable = fn(PathBuf) -> Option<Unreadable>;

const MODES: [(&str, MakeUnreadable); 3] = [
    ("000", Unreadable::new),
    ("600", Unreadable::not_enterable),
    ("300", Unreadable::not_listable),
];

#[test]
fn files_in_an_unreadable_folder_are_not_committed_as_deleted() {
    for prefix in ["", "notes"] {
        for folder in ["pages", "pages/sub", "pages/sub/deep"] {
            for (mode, make_unreadable) in MODES {
                let context = format!("{prefix:?} {folder} {mode}");
                let fixture = Fixture::new(prefix);
                let Some(_guard) = make_unreadable(fixture.root.join(folder)) else {
                    return;
                };

                assert_eq!(fixture.status(), GitStatus::Clean, "{context}");
                assert!(!fixture.stashable(), "{context}");
                assert!(!fixture.commit(), "{context}");

                write(&fixture.root, "other.md", "changed");
                assert_eq!(
                    fixture.status(),
                    GitStatus::Dirty {
                        uncommitted: 1,
                        ahead: 0,
                        behind: 0
                    },
                    "{context}"
                );
                assert!(fixture.stashable(), "{context}");
                assert!(fixture.commit(), "{context}");

                assert_eq!(fixture.committed("other.md").unwrap(), "changed");
                for path in ["pages/a.md", "pages/sub/deep/b.md"] {
                    assert_eq!(
                        fixture.committed(path).as_deref(),
                        Some("committed"),
                        "{context} {path}"
                    );
                    assert!(fixture.indexed(path), "{context} {path}");
                }
            }
        }
    }
}

#[test]
fn gone_files_are_committed_as_deleted() {
    type Change = fn(&Path);
    let cases: [(Change, &[&str]); 4] = [
        (
            |root| fs::remove_file(root.join("pages/a.md")).unwrap(),
            &["pages/a.md"],
        ),
        (
            |root| fs::remove_dir_all(root.join("pages")).unwrap(),
            &["pages/a.md", "pages/sub/deep/b.md"],
        ),
        (
            |root| {
                fs::remove_dir_all(root.join("pages/sub")).unwrap();
                fs::write(root.join("pages/sub"), "file").unwrap();
            },
            &["pages/sub/deep/b.md"],
        ),
        (
            |root| {
                fs::remove_file(root.join("pages/a.md")).unwrap();
                write(root, "pages/a.md/c.md", "new");
            },
            &["pages/a.md"],
        ),
    ];
    for (change, gone) in cases {
        let fixture = Fixture::new("notes");
        change(&fixture.root);

        assert!(fixture.stashable());
        assert!(!fixture.status().is_clean());
        assert!(fixture.commit());

        for path in gone {
            assert_ne!(fixture.committed(path).as_deref(), Some("committed"));
            assert!(!fixture.indexed(path), "{path}");
        }
        assert_eq!(fixture.status(), GitStatus::Clean);
    }
}

#[test]
fn files_replaced_by_a_socket_or_a_pipe_are_committed_as_deleted() {
    type Replace = fn(&Path) -> bool;
    let replacements: [Replace; 2] = [
        // The socket stays when the listener is closed. A sandbox may refuse it.
        |path| std::os::unix::net::UnixListener::bind(path).is_ok(),
        |path| {
            let made = std::process::Command::new("mkfifo").arg(path).status();
            made.unwrap().success()
        },
    ];
    for replace in replacements {
        let fixture = Fixture::new("");
        let path = fixture.root.join("pages/a.md");
        fs::remove_file(&path).unwrap();
        if !replace(&path) {
            continue;
        }

        assert!(fixture.stashable());
        assert!(!fixture.status().is_clean());
        assert!(fixture.commit());

        assert_eq!(fixture.committed("pages/a.md"), None);
        assert!(!fixture.indexed("pages/a.md"));
    }
}

#[test]
fn an_intent_to_add_file_in_an_unreadable_folder_is_not_committed() {
    for (mode, make_unreadable) in MODES {
        let fixture = Fixture::new("");
        write(&fixture.root, "pages/new.md", "text");
        let added = std::process::Command::new("git")
            .args(["add", "-N", "pages/new.md"])
            .current_dir(&fixture.root)
            .status()
            .unwrap();
        assert!(added.success());
        let Some(_guard) = make_unreadable(fixture.root.join("pages")) else {
            return;
        };

        write(&fixture.root, "other.md", "changed");
        assert!(fixture.commit(), "{mode}");

        assert_eq!(fixture.committed("pages/new.md"), None, "{mode}");
        assert_eq!(fixture.committed("pages/a.md").unwrap(), "committed");
    }
}

/// The files behind the link are not those of the folder which it replaced.
#[cfg(unix)]
#[test]
fn files_of_a_folder_replaced_by_a_link_are_committed_as_deleted() {
    let fixture = Fixture::new("");
    fs::rename(fixture.root.join("pages"), fixture.root.join("moved")).unwrap();
    std::os::unix::fs::symlink("moved", fixture.root.join("pages")).unwrap();

    assert!(fixture.commit());

    assert_eq!(fixture.committed("pages/a.md"), None);
    assert_eq!(fixture.committed("moved/a.md").unwrap(), "committed");
    assert_eq!(fixture.status(), GitStatus::Clean);
}
