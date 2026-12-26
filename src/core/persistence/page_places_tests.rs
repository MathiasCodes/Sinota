//! Loading and [`PagePlaces`] agree on which files are pages
//! (`spec/95-persistence.md` §2.1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;
use crate::core::config::AppConfig;
use crate::core::document::PageOrigin;
use crate::core::mounts::{load_workspace_mounts, path_to_toml_string_for_tests};

/// Files of the workspace and of the mount "kb" inside it, and whether they
/// are pages.
const FILES: [(&str, bool); 22] = [
    ("Root.md", true),
    ("Root.txt", false),
    ("IgnoredRoot.md", false),
    ("other/Other.md", false),
    (".sinota/Internal.md", false),
    ("pages/Page.md", true),
    ("pages/2026_01_01.md", true),
    ("pages/IgnoredPage.md", false),
    ("pages/sub/Nested.md", false),
    ("journals/2026_02_01.md", true),
    ("journals/2025/2025_02_01.md", true),
    ("journals/deep/er/2024_02_01.md", true),
    ("journals/Notes.md", false),
    ("journals/2026-02-02.md", false),
    ("journals/ignored/2026_02_03.md", false),
    ("kb/Mounted.md", true),
    ("kb/sub/Deeper.md", true),
    ("kb/.git/InGit.md", true),
    ("kb/sub/assets/NotTheAssets.md", true),
    ("kb/assets/Asset.md", false),
    ("kb/assets/sub/Below.md", false),
    ("kb/ignored/InIgnored.md", false),
];

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[test]
fn loading_and_the_shared_places_agree() {
    let workspace = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    // Mount paths are compared as resolved.
    let root = std::fs::canonicalize(workspace.path()).unwrap();
    let root = root.as_path();
    for (path, _) in FILES {
        write(&root.join(path), &format!("- {path}\n"));
    }
    write(&outside.path().join("Outside.md"), "- outside\n");
    write(&outside.path().join("assets/Hidden.md"), "- hidden\n");
    write(
        &root.join(".sinota/mounts.toml"),
        &format!(
            "[mounts.kb]\npath = \"kb\"\n[mounts.out]\npath = {}\n",
            path_to_toml_string_for_tests(outside.path())
        ),
    );
    write(
        &root.join(".gitignore"),
        "IgnoredRoot.md\nIgnoredPage.md\nignored/\n",
    );
    write(&root.join("kb/.gitignore"), "ignored/\n");

    let config = AppConfig::default();
    let mounts = load_workspace_mounts(root).unwrap();
    let outside_root = mounts.iter().find(|m| m.alias == "out").unwrap();
    let outside_root = outside_root.path.clone();
    let places = PagePlaces::new(root, &mounts, &config.persistence);

    let mut expected: Vec<PathBuf> = FILES
        .iter()
        .filter(|(_, loaded)| *loaded)
        .map(|(path, _)| root.join(path))
        .chain([outside_root.join("Outside.md")])
        .collect();
    expected.sort();

    let document = load_document(root, &config).unwrap();
    let mut loaded = BTreeMap::new();
    for page in document.pages().filter(|page| !page.is_default()) {
        let path = page_file_path_for_page(page, root, &config.persistence, false).unwrap();
        loaded.insert(path, page.origin.clone());
    }
    assert_eq!(loaded.keys().cloned().collect::<Vec<_>>(), expected);

    let mut found = places.page_files_below(root);
    found.extend(places.page_files_below(&outside_root));
    found.sort();
    assert_eq!(found, expected);
    for (path, origin) in loaded {
        assert_eq!(
            format!("{:?}", places.page_origin(&path)),
            format!("{:?}", Some(origin)),
            "{}",
            path.display()
        );
    }
    for (path, _) in FILES.iter().filter(|(_, loaded)| !*loaded) {
        assert!(places.page_origin(&root.join(path)).is_none(), "{path}");
    }
}

#[test]
fn nothing_is_listed_below_an_ignored_folder() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    write(&root.join(".gitignore"), "old/\n");
    write(&root.join("journals/old/deep/2026_01_01.md"), "- text\n");
    let places = PagePlaces::new(root, &[], &AppConfig::default().persistence);

    for folder in ["journals/old", "journals/old/deep"] {
        assert!(places.lies_in_ignored_folder(&root.join(folder)));
        assert!(places.page_files_below(&root.join(folder)).is_empty());
    }
    assert!(!places.lies_in_ignored_folder(&root.join("journals")));
}

#[test]
fn removal_ignores_gitignore() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    write(&root.join(".gitignore"), "*.md\n");
    let places = PagePlaces::new(root, &[], &AppConfig::default().persistence);
    let path = root.join("pages/Page.md");

    assert!(places.page_origin(&path).is_none());
    assert!(matches!(
        places.origin_by_place(&path),
        Some(PageOrigin::LocalNormal)
    ));
}
