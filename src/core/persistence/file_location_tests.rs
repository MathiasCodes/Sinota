//! A page is saved to the file it was loaded from
//! (`spec/95-persistence.md` §2.1).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;
use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey, PageOrigin};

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
    for folder in ["pages", "journals/2025"] {
        std::fs::create_dir_all(workspace.join(folder)).unwrap();
    }
    for (path, _) in FILES {
        std::fs::write(workspace.join(path), "- text\n").unwrap();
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
    for (path, _) in FILES {
        let markdown = std::fs::read_to_string(workspace.join(path)).unwrap();
        assert_eq!(markdown, "- edited text\n", "{path}");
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

    for path in ["sub/Loaded.md", "sub/New.md"] {
        let markdown = std::fs::read_to_string(mount.path().join(path)).unwrap();
        assert_eq!(markdown, "- edited text\n", "{path}");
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
fn a_mount_path_which_is_not_utf8_does_not_prevent_the_recovery_data() {
    use std::os::unix::ffi::OsStringExt;

    let workspace = tempfile::tempdir().unwrap();
    let mut document = Document::new();
    let path = std::ffi::OsString::from_vec(b"odd\xff.md".to_vec());
    add_mounted_page(&mut document, "Odd", path.into());
    add_mounted_page(&mut document, "Fine", "Fine.md".into());

    let written = write_recovery_artifact(&document, workspace.path()).unwrap();

    assert_eq!(written, 2);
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
