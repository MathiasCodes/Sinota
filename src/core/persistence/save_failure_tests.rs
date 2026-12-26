//! A page which cannot be saved does not keep the others from being saved
//! (`spec/96-file-reload.md` §4.4).

use std::fs;

use crate::core::config::AppConfig;
use crate::core::document::{Document, LineEnding, PageKey, PageOrigin};
use crate::core::persistence::{
    prepare_page_save, save_dirty_pages, save_document, write_prepared_page_save_checked,
};

/// Why a page cannot be saved. Neither needs file permissions.
#[derive(Clone, Copy, Debug)]
enum Cause {
    /// Writing fails.
    FolderInPlaceOfTheFile,
    /// Preparing fails.
    MissingMount,
}

fn add_page(document: &mut Document, name: &str) -> PageKey {
    let key = document.get_or_create_page(name.to_string()).key.clone();
    document.get_page_mut(&key).unwrap().line_ending = LineEnding::Lf;
    let block = document.create_block_with_text(name);
    assert!(document.add_root_block_to_page(&key, block));
    document.mark_page_dirty(&key);
    key
}

fn break_page(document: &mut Document, workspace: &std::path::Path, key: &PageKey, cause: Cause) {
    match cause {
        Cause::FolderInPlaceOfTheFile => {
            let name = document.get_page(key).unwrap().display_name.clone();
            fs::create_dir_all(workspace.join("pages").join(format!("{name}.md"))).unwrap();
        }
        Cause::MissingMount => {
            document.get_page_mut(key).unwrap().origin = PageOrigin::Mounted {
                mount_alias: "gone".to_string(),
                relative_path: "Page.md".into(),
            };
        }
    }
}

/// Three dirty pages, of which those at `failing` in the order of the save
/// cannot be saved. The order differs from document to document.
fn check(failing: &[usize], cause: Cause) {
    let case = format!("{failing:?} {cause:?}");
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    for name in ["One", "Two", "Three"] {
        add_page(&mut document, name);
    }
    let order: Vec<PageKey> = document
        .get_dirty_pages()
        .iter()
        .map(|page| page.key.clone())
        .collect();
    for index in failing {
        break_page(&mut document, workspace.path(), &order[*index], cause);
    }

    let report = save_dirty_pages(&mut document, workspace.path(), &config).unwrap();

    assert_eq!(report.saved_pages, 3 - failing.len(), "{case}");
    assert!(report.conflicts.is_empty(), "{case}");
    let failed: Vec<&PageKey> = report.failed.iter().map(|f| &f.page_key).collect();
    let expected: Vec<&PageKey> = failing.iter().map(|index| &order[*index]).collect();
    assert_eq!(failed, expected, "{case}");
    for (index, key) in order.iter().enumerate() {
        let page = document.get_page(key).unwrap();
        assert_eq!(page.dirty, failing.contains(&index), "{case}: {index}");
        if !failing.contains(&index) {
            let path = workspace
                .path()
                .join("pages")
                .join(format!("{}.md", page.display_name));
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                format!("- {}\n", page.display_name),
                "{case}"
            );
        }
    }
}

#[test]
fn failing_page_does_not_end_the_save_of_dirty_pages() {
    for cause in [Cause::FolderInPlaceOfTheFile, Cause::MissingMount] {
        for failing in [&[0][..], &[2], &[0, 2]] {
            check(failing, cause);
        }
    }
}

#[test]
fn failing_page_does_not_end_the_save_of_a_document() {
    let workspace = tempfile::tempdir().unwrap();
    let mut document = Document::new();
    let bad = add_page(&mut document, "Bad");
    add_page(&mut document, "Good");
    break_page(&mut document, workspace.path(), &bad, Cause::MissingMount);

    let report = save_document(&mut document, workspace.path(), &AppConfig::default()).unwrap();

    assert_eq!(report.saved_pages, 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].page_key, bad);
    assert!(report.failed[0].error.contains("mount alias 'gone'"));
    assert!(workspace.path().join("pages/Good.md").is_file());
}

#[test]
fn new_page_with_a_name_too_long_for_a_file_fails_without_a_conflict() {
    let workspace = tempfile::tempdir().unwrap();
    fs::create_dir_all(workspace.path().join("pages")).unwrap();
    let mut document = Document::new();
    let key = add_page(&mut document, &"a".repeat(300));

    let report = save_dirty_pages(&mut document, workspace.path(), &AppConfig::default()).unwrap();

    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].page_key, key);
    assert!(document.get_page(&key).unwrap().dirty);
}

#[test]
fn folder_lost_between_preparing_and_writing_is_not_created_again() {
    let workspace = tempfile::tempdir().unwrap();
    let mut document = Document::new();
    let key = add_page(&mut document, "New");
    let config = AppConfig::default();
    let prepared = prepare_page_save(&mut document, &key, workspace.path(), &config).unwrap();
    let pages = workspace.path().join("pages");
    fs::remove_dir(&pages).unwrap();

    let error = write_prepared_page_save_checked(&prepared).unwrap_err();

    assert!(error.to_string().contains("folder is missing"), "{error}");
    assert!(!pages.exists());
}
