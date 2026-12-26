//! A page is saved to the file it was loaded from
//! (`spec/95-persistence.md` §2.1).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;
use crate::core::config::AppConfig;
use crate::core::document::{Document, LineEnding, PageKey, PageOrigin};

/// Files which lie elsewhere than a save of a new page would put them, and the
/// keys of their pages. Which journal layout that is depends on the
/// configuration.
const FILES: [(&str, &str); 5] = [
    ("README.md", "readme"),
    ("journals/2025_12_20.md", "2025_12_20"),
    ("journals/2025/2025_12_21.md", "2025_12_21"),
    ("pages/2026_03_04.md", "2026_03_04"),
    ("pages/100%.md", "100%"),
];

fn config(year_subdir: bool) -> AppConfig {
    let mut config = AppConfig::default();
    config.persistence.journal_year_subdir = year_subdir;
    config
}

fn write_files(workspace: &Path) {
    write_files_with(workspace, "\n");
}

fn write_files_with(workspace: &Path, line_ending: &str) {
    for folder in ["pages", "journals/2025"] {
        std::fs::create_dir_all(workspace.join(folder)).unwrap();
    }
    for (path, _) in FILES {
        std::fs::write(workspace.join(path), format!("- text{line_ending}")).unwrap();
    }
}

fn markdown_files(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                let relative = path.strip_prefix(dir).unwrap().to_string_lossy();
                found.insert(relative.replace('\\', "/"));
            }
        }
    }
    found
}

fn edit(document: &mut Document, key: &str) {
    let key = PageKey::from_name(key);
    let block = document.get_page(&key).unwrap().root_blocks[0];
    let block = document.get_block_mut(&block).unwrap();
    block.insert_text(0, "edited ");
    document.mark_page_dirty(&key);
}

fn save(document: &mut Document, workspace: &Path, config: &AppConfig) {
    let report = save_dirty_pages(document, workspace, config).unwrap();
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
}

fn assert_all_edited(workspace: &Path) {
    assert_all_edited_with(workspace, "\n");
}

fn assert_all_edited_with(workspace: &Path, line_ending: &str) {
    for (path, _) in FILES {
        let markdown = std::fs::read_to_string(workspace.join(path)).unwrap();
        assert_eq!(markdown, format!("- edited text{line_ending}"), "{path}");
    }
    let expected: BTreeSet<String> = FILES.iter().map(|(path, _)| path.to_string()).collect();
    assert_eq!(markdown_files(workspace), expected);
}

#[test]
fn edited_pages_are_saved_to_the_files_they_were_loaded_from() {
    for year_subdir in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        write_files(workspace.path());
        let config = config(year_subdir);
        let mut document = load_document(workspace.path(), &config).unwrap();

        for (_, key) in FILES {
            edit(&mut document, key);
        }
        save(&mut document, workspace.path(), &config);

        assert_all_edited(workspace.path());
    }
}

#[test]
fn external_change_and_deletion_of_such_files_are_conflicts() {
    for year_subdir in [false, true] {
        for (kind, external) in [
            (SaveConflictKind::Modified, Some("- changed outside\n")),
            (SaveConflictKind::Deleted, None),
        ] {
            let workspace = tempfile::tempdir().unwrap();
            write_files(workspace.path());
            let config = config(year_subdir);
            let mut document = load_document(workspace.path(), &config).unwrap();
            for (path, key) in FILES {
                edit(&mut document, key);
                match external {
                    Some(markdown) => std::fs::write(workspace.path().join(path), markdown),
                    None => std::fs::remove_file(workspace.path().join(path)),
                }
                .unwrap();
            }

            let report = save_dirty_pages(&mut document, workspace.path(), &config).unwrap();

            assert_eq!(report.conflicts.len(), FILES.len());
            assert!(report.conflicts.iter().all(|found| found.kind == kind));
        }
    }
}

#[test]
fn reload_keeps_the_file() {
    for year_subdir in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        write_files(workspace.path());
        let config = config(year_subdir);
        let mut document = load_document(workspace.path(), &config).unwrap();

        for (_, key) in FILES {
            let key = PageKey::from_name(key);
            crate::core::reload::reload_page(&mut document, &key, workspace.path(), None, &config)
                .unwrap();
        }
        for (_, key) in FILES {
            edit(&mut document, key);
        }
        save(&mut document, workspace.path(), &config);

        assert_all_edited(workspace.path());
    }
}

#[test]
fn import_keeps_the_file() {
    let workspace = tempfile::tempdir().unwrap();
    let config = config(false);
    let mut document = load_document(workspace.path(), &config).unwrap();
    write_files(workspace.path());

    for (path, key) in FILES {
        crate::core::reload::import_new_page(
            &mut document,
            &PageKey::from_name(key),
            &workspace.path().join(path),
            workspace.path(),
            &config,
            None,
        )
        .unwrap();
        edit(&mut document, key);
    }
    save(&mut document, workspace.path(), &config);

    assert_all_edited(workspace.path());
}

#[test]
fn crash_recovery_keeps_the_file() {
    for year_subdir in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        write_files(workspace.path());
        let config = config(year_subdir);
        let mut document = load_document(workspace.path(), &config).unwrap();
        for (_, key) in FILES {
            edit(&mut document, key);
        }
        write_recovery_artifact(&document, workspace.path()).unwrap();

        let mut restarted = load_document(workspace.path(), &config).unwrap();
        let recovered = recover_dirty_pages(&mut restarted, workspace.path()).unwrap();
        assert_eq!(recovered.len(), FILES.len());
        save(&mut restarted, workspace.path(), &config);

        assert_all_edited(workspace.path());
    }
}

/// Edit pages of `FILES` and leave their recovery data, as after a crash.
fn crash_with_edits(workspace: &Path, config: &AppConfig) {
    write_files(workspace);
    crash_with_edits_of_written_files(workspace, config);
}

fn crash_with_edits_of_written_files(workspace: &Path, config: &AppConfig) {
    let mut document = load_document(workspace, config).unwrap();
    for (_, key) in FILES {
        edit(&mut document, key);
    }
    write_recovery_artifact(&document, workspace).unwrap();
}

fn recover(workspace: &Path, config: &AppConfig) -> Document {
    let mut document = load_document(workspace, config).unwrap();
    recover_pages(&mut document, workspace, &config.persistence).unwrap();
    document
}

#[test]
fn crash_recovery_keeps_a_file_which_is_no_longer_loaded() {
    // One of the styles is not the native one.
    for (year_subdir, line_ending) in [(false, "\n"), (true, "\r\n")] {
        let workspace = tempfile::tempdir().unwrap();
        let config = config(year_subdir);
        write_files_with(workspace.path(), line_ending);
        crash_with_edits_of_written_files(workspace.path(), &config);
        std::fs::write(workspace.path().join(".gitignore"), "*.md\n").unwrap();
        assert_eq!(
            load_document(workspace.path(), &config)
                .unwrap()
                .pages()
                .count(),
            0
        );

        let mut restarted = recover(workspace.path(), &config);
        save(&mut restarted, workspace.path(), &config);

        assert_all_edited_with(workspace.path(), line_ending);
    }
}

/// The page is a conflict of its own file, not of one at the computed path.
#[test]
fn crash_recovery_keeps_the_path_of_a_missing_file() {
    let workspace = tempfile::tempdir().unwrap();
    let config = config(true);
    crash_with_edits(workspace.path(), &config);
    for (path, _) in FILES {
        std::fs::remove_file(workspace.path().join(path)).unwrap();
    }

    let restarted = recover(workspace.path(), &config);

    for (path, key) in FILES {
        let page = restarted.get_page(&PageKey::from_name(key)).unwrap();
        assert_eq!(page.local_path.as_deref(), Some(Path::new(path)));
        assert_eq!(
            detect_page_conflict(page, &workspace.path().join(path)),
            Some(SaveConflictKind::Deleted)
        );
    }
}

#[test]
fn crash_recovery_follows_a_file_moved_meanwhile() {
    let workspace = tempfile::tempdir().unwrap();
    let config = config(false);
    crash_with_edits(workspace.path(), &config);
    let moved = workspace.path().join("pages/README.md");
    std::fs::rename(workspace.path().join("README.md"), &moved).unwrap();

    let mut restarted = recover(workspace.path(), &config);
    save(&mut restarted, workspace.path(), &config);

    assert_eq!(std::fs::read_to_string(moved).unwrap(), "- edited text\n");
    assert!(!workspace.path().join("README.md").exists());
}

#[test]
fn recovery_accepts_only_a_local_file_of_the_page() {
    let outside = tempfile::tempdir().unwrap();
    let absolute = outside.path().join("New.md");
    for (recorded, accepted) in [
        ("New.md", true),
        ("pages/new.md", true),
        ("../New.md", false),
        ("journals/../../New.md", false),
        ("pages/../New.md", false),
        (absolute.to_str().unwrap(), false),
        ("pages/sub/New.md", false),
        (".sinota/New.md", false),
        ("pages/New.txt", false),
        ("pages/Other.md", false),
    ] {
        let workspace = tempfile::tempdir().unwrap();
        let mut document = Document::new();
        let key = document.get_or_create_page("New".to_string()).key.clone();
        let block = document.create_block_with_text("text");
        document.add_root_block_to_page(&key, block);
        let page = document.get_page_mut(&key).unwrap();
        page.local_path = Some(recorded.into());
        page.dirty = true;
        write_recovery_artifact(&document, workspace.path()).unwrap();

        let restarted = recover(workspace.path(), &config(false));

        let page = restarted.get_page(&key).unwrap();
        assert_eq!(page.local_path.is_some(), accepted, "{recorded}");
    }
}

/// Also a page which was never saved, so that only the recovery data know its
/// mount.
#[test]
fn crash_recovery_keeps_the_mount() {
    let workspace = tempfile::tempdir().unwrap();
    let mount = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount.path())
        ),
    )
    .unwrap();
    std::fs::create_dir_all(mount.path().join("sub")).unwrap();
    std::fs::write(mount.path().join("sub/Loaded.md"), "- text\n").unwrap();
    let config = config(false);
    let mut document = load_document(workspace.path(), &config).unwrap();
    edit(&mut document, "Loaded");
    let key = document.get_or_create_page("New".to_string()).key.clone();
    document.get_page_mut(&key).unwrap().origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "sub/New.md".into(),
    };
    let block = document.create_block_with_text("text");
    document.add_root_block_to_page(&key, block);
    edit(&mut document, "New");
    write_recovery_artifact(&document, workspace.path()).unwrap();

    let mut restarted = load_document(workspace.path(), &config).unwrap();
    recover_dirty_pages(&mut restarted, workspace.path()).unwrap();
    save(&mut restarted, workspace.path(), &config);

    // A new file gets the native style.
    let native = LineEnding::platform_native().apply("- edited text\n");
    for (path, expected) in [
        ("sub/Loaded.md", "- edited text\n"),
        ("sub/New.md", &*native),
    ] {
        let markdown = std::fs::read_to_string(mount.path().join(path)).unwrap();
        assert_eq!(markdown, expected, "{path}");
    }
    assert!(markdown_files(workspace.path()).is_empty());
}

fn add_mounted_page(document: &mut Document, name: &str, relative_path: PathBuf) {
    let key = document.get_or_create_page(name.to_string()).key.clone();
    document.get_page_mut(&key).unwrap().origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path,
    };
    let block = document.create_block_with_text("text");
    document.add_root_block_to_page(&key, block);
    document.mark_page_dirty(&key);
}

#[test]
fn recovery_saves_a_page_of_a_removed_mount_as_local_page() {
    let workspace = tempfile::tempdir().unwrap();
    let config = config(false);
    let mut document = Document::new();
    add_mounted_page(&mut document, "New", "New.md".into());
    write_recovery_artifact(&document, workspace.path()).unwrap();

    let mut restarted = load_document(workspace.path(), &config).unwrap();
    recover_dirty_pages(&mut restarted, workspace.path()).unwrap();
    save(&mut restarted, workspace.path(), &config);

    let expected = BTreeSet::from(["pages/New.md".to_string()]);
    assert_eq!(markdown_files(workspace.path()), expected);
}

#[test]
fn recovery_accepts_only_a_markdown_file_below_the_mount() {
    for recorded in ["../Outside.md", "/tmp/Outside.md", "sub/Page.txt"] {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
        std::fs::create_dir_all(workspace.path().join("kb")).unwrap();
        std::fs::write(
            workspace.path().join(".sinota/mounts.toml"),
            "[mounts.kb]\npath = \"kb\"\n",
        )
        .unwrap();
        let mut document = Document::new();
        add_mounted_page(&mut document, "New", recorded.into());
        write_recovery_artifact(&document, workspace.path()).unwrap();

        let mut restarted = load_document(workspace.path(), &config(false)).unwrap();
        recover_dirty_pages(&mut restarted, workspace.path()).unwrap();

        let page = restarted.get_page(&PageKey::from_name("New")).unwrap();
        assert!(matches!(page.origin, PageOrigin::LocalNormal), "{recorded}");
    }
}

#[test]
#[cfg(unix)]
fn a_path_which_is_not_utf8_does_not_prevent_the_recovery_data() {
    use std::os::unix::ffi::OsStringExt;

    let workspace = tempfile::tempdir().unwrap();
    let mut document = Document::new();
    let path = std::ffi::OsString::from_vec(b"odd\xff.md".to_vec());
    add_mounted_page(&mut document, "Odd", path.into());
    add_mounted_page(&mut document, "Fine", "Fine.md".into());
    let key = document.get_or_create_page("Local".to_string()).key.clone();
    let page = document.get_page_mut(&key).unwrap();
    page.local_path = Some(std::ffi::OsString::from_vec(b"local\xff.md".to_vec()).into());
    page.dirty = true;

    let written = write_recovery_artifact(&document, workspace.path()).unwrap();

    assert_eq!(written, 3);
}

#[test]
fn new_pages_are_created_at_the_computed_path() {
    for (year_subdir, journal) in [
        (false, "journals/2026_03_04.md"),
        (true, "journals/2026/2026_03_04.md"),
    ] {
        let workspace = tempfile::tempdir().unwrap();
        let config = config(year_subdir);
        let mut document = Document::new();
        for name in ["New", "2026_03_04"] {
            let key = document.get_or_create_page(name.to_string()).key.clone();
            let block = document.create_block_with_text("text");
            document.add_root_block_to_page(&key, block);
        }

        save(&mut document, workspace.path(), &config);

        let expected = BTreeSet::from(["pages/New.md".to_string(), journal.to_string()]);
        assert_eq!(markdown_files(workspace.path()), expected);
    }
}
