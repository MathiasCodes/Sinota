//! Recovery artifacts outside the workspace (`spec/95-persistence.md` §10.4).

use std::fs;

use tempfile::TempDir;

use super::*;
use crate::core::config::AppConfig;
use crate::core::persistence::recovery::RecoveredPages;
use crate::core::persistence::{load_document, recover_pages, write_recovery_artifact};

/// A workspace with the pages A, B, C and D, whose texts are their names.
struct Fixture {
    temp: TempDir,
    workspace: PathBuf,
    config: AppConfig,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let fixture = Fixture {
            workspace: temp.path().join("ws"),
            config: AppConfig::default(),
            temp,
        };
        fixture.create_files();
        fixture
    }

    fn create_files(&self) {
        let pages = self.workspace.join("pages");
        fs::create_dir_all(&pages).unwrap();
        for name in ["A", "B", "C", "D"] {
            fs::write(pages.join(format!("{name}.md")), format!("- {name}\n")).unwrap();
        }
    }

    fn load(&self) -> Document {
        load_document(&self.workspace, &self.config).unwrap()
    }

    /// The document with `text` as the unsaved text of the page `name`.
    fn edited(&self, name: &str, text: &str) -> Document {
        let mut document = self.load();
        let key = PageKey::from_name(name);
        let block = document.get_page(&key).unwrap().root_blocks[0];
        let block = document.get_block_mut(&block).unwrap();
        block.delete_text(0, name.len());
        block.insert_text(0, text);
        document.mark_page_dirty(&key);
        document
    }

    /// Store that text outside the workspace, as another session would.
    fn store(&self, name: &str, text: &str) -> PathBuf {
        let (path, pages) = self.write(&self.edited(name, text), None).unwrap();
        assert_eq!(pages, 1);
        path
    }

    fn write(&self, document: &Document, own: Option<&Path>) -> Option<(PathBuf, usize)> {
        write_recovery_fallback(
            document,
            &self.workspace,
            &self.config.persistence,
            &HashSet::new(),
            own,
            &Default::default(),
        )
        .unwrap()
    }

    fn recover(&self) -> (Document, RecoveredPages) {
        let mut document = self.load();
        let found = recover_pages(&mut document, &self.workspace, &self.config.persistence);
        (document, found)
    }
}

/// Drop the artifacts of an earlier case. Its workspace is gone, so they would
/// count as those of a moved one.
fn forget_fallbacks() {
    let _ = fs::remove_dir_all(fallback_folder().unwrap());
}

fn text(document: &Document, name: &str) -> String {
    let page = document.get_page(&PageKey::from_name(name)).unwrap();
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    block.text_content().to_string()
}

fn names(found: &RecoveredPages) -> Vec<&str> {
    let mut names: Vec<_> = found.keys.iter().map(PageKey::as_str).collect();
    names.sort_unstable();
    names
}

#[test]
fn a_fallback_is_recovered_and_stays_until_it_is_removed() {
    let fixture = Fixture::new();
    let path = fixture.store("A", "unsaved");

    for _ in 0..2 {
        let (document, found) = fixture.recover();
        assert_eq!(names(&found), ["a"]);
        assert_eq!(text(&document, "A"), "unsaved");
        assert_eq!(found.fallbacks.applied, std::slice::from_ref(&path));
        assert!(found.fallbacks.withheld.is_empty());
    }

    remove_recovery_fallback(&path).unwrap();
    remove_recovery_fallback(&path).unwrap();
    let (document, found) = fixture.recover();
    assert!(found.keys.is_empty() && found.fallbacks.applied.is_empty());
    assert_eq!(text(&document, "A"), "A");
}

fn insert(document: &mut Document, name: &str, text: &str) {
    let key = PageKey::from_name(name);
    let block = document.get_page(&key).unwrap().root_blocks[0];
    document.get_block_mut(&block).unwrap().insert_text(0, text);
    document.mark_page_dirty(&key);
}

#[test]
fn only_the_newest_artifact_of_a_session_counts() {
    for fallback_last in [true, false] {
        forget_fallbacks();
        let fixture = Fixture::new();
        let write = |document: &Document, outside: bool| {
            if outside {
                fixture.write(document, None).unwrap();
            } else {
                write_recovery_artifact(document, &fixture.workspace).unwrap();
            }
        };
        let mut document = fixture.load();
        insert(&mut document, "A", "older ");
        insert(&mut document, "B", "saved since ");
        write(&document, !fallback_last);
        insert(&mut document, "A", "not ");
        document.mark_page_clean(&PageKey::from_name("B"));
        write(&document, fallback_last);

        let (document, found) = fixture.recover();

        assert_eq!(names(&found), ["a"], "{fallback_last}");
        assert_eq!(text(&document, "A"), "not older A");
        assert_eq!(text(&document, "B"), "B");
        assert_eq!(found.fallbacks.applied.len(), 1);
        assert_eq!(found.fallbacks.withheld, []);
    }
}

/// The clock was an hour ahead when the session began and is right since.
#[test]
fn a_clock_which_is_set_back_does_not_make_newer_text_outdated() {
    let fixture = Fixture::new();
    let mut document = fixture.edited("A", "older");
    let hour = std::time::Duration::from_secs(3600);
    document.loaded_workspace.as_mut().unwrap().loaded_at.0 += hour;
    write_recovery_artifact(&document, &fixture.workspace).unwrap();
    insert(&mut document, "A", "not ");
    let (path, _) = fixture.write(&document, None).unwrap();

    let written = read_artifact(&path).unwrap().unwrap().stored_text();
    assert!(written.unwrap().written > std::time::SystemTime::now() + hour / 2);
    assert_eq!(text(&fixture.recover().0, "A"), "not older");
}

/// The drive is read-only when it is back, so the artifact there stays.
#[test]
fn text_which_a_later_session_has_recovered_does_not_come_back() {
    let fixture = Fixture::new();
    let mut first = fixture.edited("A", "one");
    write_recovery_artifact(&first, &fixture.workspace).unwrap();
    insert(&mut first, "A", "two ");
    let (of_first, _) = fixture.write(&first, None).unwrap();

    let mut previous = of_first;
    for (before, added) in [("two one", "three "), ("three two one", "four ")] {
        let (mut document, _) = fixture.recover();
        assert_eq!(text(&document, "A"), before);
        insert(&mut document, "A", added);
        let (path, _) = fixture.write(&document, None).unwrap();
        remove_recovery_fallback(&previous).unwrap();
        previous = path;
    }

    let (document, found) = fixture.recover();
    assert_eq!(text(&document, "A"), "four three two one");
    assert_eq!(found.fallbacks.applied, [previous]);
    assert_eq!(found.fallbacks.withheld, []);

    // The first session was still running and has stored newer text.
    insert(&mut first, "A", "own ");
    write_recovery_artifact(&first, &fixture.workspace).unwrap();
    let (document, found) = fixture.recover();
    assert_eq!(text(&document, "A"), "own two one");
    assert_eq!(found.fallbacks.withheld.len(), 1);
}

#[test]
fn different_texts_of_two_sessions_are_recovered_one_after_the_other() {
    let fixture = Fixture::new();
    let first = fixture.store("A", "first");
    fixture.store("A", "second");
    fixture.store("A", "second");
    fixture.store("B", "only here");

    let (document, found) = fixture.recover();

    assert_eq!(names(&found), ["a", "b"]);
    assert_eq!(text(&document, "A"), "second");
    assert_eq!(text(&document, "B"), "only here");
    assert_eq!(found.fallbacks.applied.len(), 3);
    let withheld = WithheldRecovery {
        path: first.clone(),
        pages: 1,
        reason: WithheldReason::OtherText,
    };
    assert_eq!(found.fallbacks.withheld, [withheld]);

    for path in found.fallbacks.applied {
        remove_recovery_fallback(&path).unwrap();
    }
    let (document, found) = fixture.recover();
    assert_eq!(text(&document, "A"), "first");
    assert_eq!(found.fallbacks.applied, [first]);
}

/// The next artifact replaces that of the workspace, so it cannot wait.
#[test]
fn the_artifact_in_the_workspace_comes_first() {
    let fixture = Fixture::new();
    let document = fixture.edited("A", "in the workspace");
    write_recovery_artifact(&document, &fixture.workspace).unwrap();
    let path = crate::core::persistence::recovery_artifact_path_for_tests(&fixture.workspace);
    let mut artifact: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // As written by an older version.
    for name in ["written", "session"] {
        artifact.as_object_mut().unwrap().remove(name).unwrap();
    }
    fs::write(&path, artifact.to_string()).unwrap();
    let newer = fixture.store("A", "outside");

    let (document, found) = fixture.recover();

    assert_eq!(text(&document, "A"), "in the workspace");
    assert_eq!(found.fallbacks.withheld[0].path, newer);
}

#[test]
fn a_fallback_is_left_alone_while_most_files_are_missing() {
    let fixture = Fixture::new();
    let path = fixture.store("A", "unsaved");
    let drive = fixture.temp.path().join("unplugged");
    fs::rename(&fixture.workspace, &drive).unwrap();
    fs::create_dir_all(fixture.workspace.join("pages")).unwrap();
    fs::write(fixture.workspace.join("pages/B.md"), "- B\n").unwrap();

    let (document, found) = fixture.recover();

    assert!(found.keys.is_empty());
    assert!(document.get_page(&PageKey::from_name("A")).is_none());
    assert!(found.fallbacks.applied.is_empty());
    let withheld = WithheldRecovery {
        path: path.clone(),
        pages: 1,
        reason: WithheldReason::FilesMissing,
    };
    assert_eq!(found.fallbacks.withheld, [withheld]);

    fs::remove_dir_all(&fixture.workspace).unwrap();
    fs::rename(&drive, &fixture.workspace).unwrap();
    // Some files may have been deleted on another computer.
    fs::remove_file(fixture.workspace.join("pages/C.md")).unwrap();
    fs::remove_file(fixture.workspace.join("pages/D.md")).unwrap();

    let (document, found) = fixture.recover();

    assert_eq!(text(&document, "A"), "unsaved");
    assert_eq!(found.fallbacks.applied, [path]);
}

#[test]
fn only_the_fallbacks_of_the_workspace_are_found() {
    let fixture = Fixture::new();
    fixture.store("A", "unsaved");
    let other = Fixture::new();
    let theirs = other.store("A", "other workspace");
    let folder = fallback_folder().unwrap();
    fs::write(folder.join("broken.json"), "{").unwrap();
    fs::write(folder.join("notes.txt"), "no artifact").unwrap();

    let (document, found) = other.recover();

    assert_eq!(text(&document, "A"), "other workspace");
    assert_eq!(found.fallbacks.applied, [theirs]);
    assert!(folder.join("broken.json").exists());
}

#[cfg(unix)]
#[test]
fn a_workspace_reached_through_a_link_is_the_same() {
    let fixture = Fixture::new();
    fixture.store("A", "unsaved");
    let link = fixture.temp.path().join("link");
    std::os::unix::fs::symlink(&fixture.workspace, &link).unwrap();
    let linked = Fixture {
        temp: tempfile::tempdir().unwrap(),
        workspace: link,
        config: AppConfig::default(),
    };

    assert_eq!(text(&linked.recover().0, "A"), "unsaved");
}

#[test]
fn a_damaged_artifact_in_the_workspace_is_set_aside() {
    let fixture = Fixture::new();
    fixture.store("A", "unsaved");
    let path = crate::core::persistence::recovery_artifact_path_for_tests(&fixture.workspace);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{ \"damaged").unwrap();

    let (document, found) = fixture.recover();

    let kept = found.fallbacks.unreadable.unwrap();
    assert!(!kept.in_place);
    assert_eq!(fs::read_to_string(&kept.path).unwrap(), "{ \"damaged");
    assert_eq!(kept.path.parent(), path.parent());
    assert!(!path.exists());
    assert_eq!(text(&document, "A"), "unsaved");
    assert_eq!(fixture.recover().1.fallbacks.unreadable, None);
}

/// A folder cannot be read as a file on any platform.
#[test]
fn an_artifact_in_the_workspace_which_cannot_be_read_stays() {
    let fixture = Fixture::new();
    fixture.store("A", "unsaved");
    let path = crate::core::persistence::recovery_artifact_path_for_tests(&fixture.workspace);
    fs::create_dir_all(&path).unwrap();

    let (document, found) = fixture.recover();

    let kept = found.fallbacks.unreadable.unwrap();
    assert!(kept.in_place);
    assert_eq!(kept.path, path);
    assert!(path.exists());
    assert_eq!(text(&document, "A"), "unsaved");
}

#[test]
fn without_unsaved_pages_nothing_is_written() {
    let fixture = Fixture::new();
    // Not even the folder is needed.
    fs::write(fallback_folder().unwrap(), "not a folder").unwrap();

    assert_eq!(fixture.write(&fixture.load(), None), None);
}

#[test]
fn a_session_writes_to_its_own_fallback_again() {
    let fixture = Fixture::new();
    let document = fixture.edited("A", "unsaved");
    let (path, _) = fixture.write(&document, None).unwrap();

    assert_eq!(fixture.write(&document, Some(&path)), Some((path, 1)));
}

/// A start without the drive creates the journal page of its day in the folder
/// left behind.
#[test]
fn a_journal_alone_does_not_make_a_drive_connected() {
    let fixture = Fixture::new();
    let journals = fixture.workspace.join("journals");
    fs::create_dir_all(&journals).unwrap();
    fs::write(journals.join("2026_01_02.md"), "- day\n").unwrap();
    assert_eq!(fixture.load().pages().count(), 5);
    fs::remove_file(fixture.workspace.join("pages/C.md")).unwrap();
    fs::remove_file(fixture.workspace.join("pages/D.md")).unwrap();
    fs::remove_file(fixture.workspace.join("pages/B.md")).unwrap();
    fixture.store("A", "unsaved");
    fs::remove_file(fixture.workspace.join("pages/A.md")).unwrap();

    let (_, found) = fixture.recover();

    assert_eq!(names(&found), Vec::<&str>::new());
    assert_eq!(found.fallbacks.withheld.len(), 1);
}

impl Fixture {
    fn add_pages(&self, names: &[&str]) {
        for name in names {
            let file = self.workspace.join(format!("pages/{name}.md"));
            fs::write(file, format!("- {name}\n")).unwrap();
        }
    }

    fn remove_pages(&self, folder: &Path, names: &[&str]) {
        for name in names {
            fs::remove_file(folder.join(format!("pages/{name}.md"))).unwrap();
        }
    }

    /// Rename the folder of the workspace. Returns its former path.
    fn rename(&mut self) -> PathBuf {
        let former = self.workspace.clone();
        self.workspace = self.temp.path().join("moved");
        fs::rename(&former, &self.workspace).unwrap();
        former
    }
}

/// An artifact for another path stays where it is, without a message.
fn assert_left_alone(fixture: &Fixture, artifact: &Path, case: &str) {
    let (document, found) = fixture.recover();

    assert!(found.keys.is_empty(), "{case}");
    assert_eq!(document.dirty_page_count(), 0, "{case}");
    assert!(found.fallbacks.applied.is_empty(), "{case}");
    assert!(found.fallbacks.moved.is_empty(), "{case}");
    assert!(found.fallbacks.withheld.is_empty(), "{case}");
    assert!(artifact.exists(), "{case}");
}

#[test]
fn text_of_a_renamed_workspace_is_recovered_with_its_base() {
    for changed in [false, true] {
        forget_fallbacks();
        let mut fixture = Fixture::new();
        let path = fixture.store("A", "unsaved");
        let former = fixture.rename();
        let file = fixture.workspace.join("pages/A.md");
        if changed {
            fs::write(&file, "- changed elsewhere\n").unwrap();
        }
        let key = PageKey::from_name("A");
        let on_disk = fixture.load().get_page(&key).unwrap().file_signature;

        let (document, found) = fixture.recover();

        assert_eq!(text(&document, "A"), "unsaved");
        assert_eq!(found.fallbacks.applied, std::slice::from_ref(&path));
        let moved = MovedRecovery {
            path,
            former: former.to_str().unwrap().to_string(),
        };
        assert_eq!(found.fallbacks.moved, [moved]);
        // A page whose file differs from its base becomes a conflict at saving.
        let base = document.get_page(&key).unwrap().file_signature;
        assert_eq!(
            base.unwrap().content_hash == on_disk.unwrap().content_hash,
            !changed
        );
    }
}

#[test]
fn an_artifact_for_another_path_must_name_three_pages() {
    for (removed, recovered) in [(&["C", "D"][..], false), (&["D"][..], true)] {
        forget_fallbacks();
        let mut fixture = Fixture::new();
        fixture.remove_pages(&fixture.workspace, removed);
        let path = fixture.store("A", "unsaved");
        fixture.rename();

        if recovered {
            assert_eq!(text(&fixture.recover().0, "A"), "unsaved");
        } else {
            assert_left_alone(&fixture, &path, "two pages");
        }
    }
}

#[test]
fn three_quarters_of_the_pages_must_be_in_the_opened_workspace() {
    for (removed, recovered) in [(&["B", "C", "D"][..], false), (&["B", "C"][..], true)] {
        forget_fallbacks();
        let mut fixture = Fixture::new();
        fixture.add_pages(&["E", "F", "G", "H"]);
        let path = fixture.store("A", "unsaved");
        fixture.rename();
        fixture.remove_pages(&fixture.workspace, removed);

        if recovered {
            assert_eq!(text(&fixture.recover().0, "A"), "unsaved");
        } else {
            assert_left_alone(&fixture, &path, "five of eight");
        }
    }
}

#[test]
fn fewer_than_half_of_the_pages_may_be_at_the_former_path() {
    for (left, recovered) in [(&["A", "B"][..], false), (&["A"][..], true)] {
        forget_fallbacks();
        let mut fixture = Fixture::new();
        let path = fixture.store("A", "unsaved");
        let former = fixture.rename();
        fs::create_dir_all(former.join("pages")).unwrap();
        for name in left {
            fs::write(former.join(format!("pages/{name}.md")), "- other\n").unwrap();
        }

        if recovered {
            assert_eq!(text(&fixture.recover().0, "A"), "unsaved");
        } else {
            assert_left_alone(&fixture, &path, "half at the former path");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_workspace_which_is_still_there_without_its_link_has_not_moved() {
    let fixture = Fixture::new();
    let link = fixture.temp.path().join("link");
    std::os::unix::fs::symlink(&fixture.workspace, &link).unwrap();
    let linked = Fixture {
        temp: tempfile::tempdir().unwrap(),
        workspace: link.clone(),
        config: AppConfig::default(),
    };
    let path = linked.store("A", "unsaved");
    fs::remove_file(&link).unwrap();

    assert_left_alone(&Fixture::new(), &path, "complete without its link");
}

#[test]
fn a_former_path_which_was_not_utf8_cannot_be_checked() {
    for name in ["path", "resolved"] {
        forget_fallbacks();
        let mut fixture = Fixture::new();
        let path = fixture.store("A", "unsaved");
        fixture.rename();
        let mut artifact: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        artifact["fallback_of"][name] = "/gone/\u{FFFD}".into();
        fs::write(&path, artifact.to_string()).unwrap();

        assert_left_alone(&fixture, &path, name);
    }
}

#[test]
fn journals_do_not_make_another_path_the_same_workspace() {
    let mut fixture = Fixture::new();
    fixture.remove_pages(&fixture.workspace, &["A", "B", "C", "D"]);
    let journals = fixture.workspace.join("journals");
    fs::create_dir_all(&journals).unwrap();
    for day in 1..=4 {
        fs::write(journals.join(format!("2026_01_0{day}.md")), "- day\n").unwrap();
    }
    let mut document = fixture.load();
    let key = document.pages().next().unwrap().key.clone();
    insert(&mut document, key.as_str(), "unsaved ");
    let (path, _) = fixture.write(&document, None).unwrap();
    assert_eq!(fixture.recover().1.keys.len(), 1);

    fixture.rename();

    assert_left_alone(&fixture, &path, "journals");
}

#[test]
fn only_text_which_is_recovered_now_is_reported_with_its_former_path() {
    let mut fixture = Fixture::new();
    let first = fixture.store("A", "first");
    let second = fixture.store("A", "second");
    fixture.rename();

    let (_, found) = fixture.recover();

    assert_eq!(found.fallbacks.applied, std::slice::from_ref(&second));
    assert_eq!(found.fallbacks.moved.len(), 1);
    assert_eq!(found.fallbacks.moved[0].path, second);
    assert_eq!(found.fallbacks.withheld[0].path, first);

    // A later session has recovered it and stored it again.
    remove_recovery_fallback(&first).unwrap();
    let (mut document, _) = fixture.recover();
    insert(&mut document, "A", "and ");
    let (third, _) = fixture.write(&document, None).unwrap();

    let (document, found) = fixture.recover();

    assert_eq!(text(&document, "A"), "and second");
    assert!(found.fallbacks.applied.contains(&second));
    assert!(found.fallbacks.applied.contains(&third));
    assert_eq!(found.fallbacks.moved, []);
}

#[cfg(unix)]
#[test]
fn others_cannot_read_a_fallback() {
    use std::os::unix::fs::PermissionsExt;

    let path = Fixture::new().store("A", "unsaved");

    let folder = fs::metadata(path.parent().unwrap()).unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
}
