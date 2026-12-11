use std::path::{Path, PathBuf};

use crate::core::config::AppConfig;
use crate::core::document::{Page, PageKey, PageOrigin};
use crate::core::journal::format_journal_filename;
use crate::core::persistence::load_document;

#[test]
fn new_normal_page_has_local_normal_origin() {
    let page = Page::new("Project Notes".to_string());
    assert!(matches!(page.origin, PageOrigin::LocalNormal));
}

#[test]
fn new_journal_page_has_local_journal_origin() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 5, 5).unwrap();
    let journal_name = format_journal_filename(day);
    let page = Page::new(journal_name);
    assert!(matches!(page.origin, PageOrigin::LocalJournal));
}

#[test]
fn mounted_page_keeps_alias_and_relative_path() {
    let page = Page::new_mounted(
        "Knowledge".to_string(),
        "kb".to_string(),
        PathBuf::from("docs/Knowledge.md"),
    );

    assert!(matches!(
        page.origin,
        PageOrigin::Mounted {
            mount_alias,
            relative_path
        } if mount_alias == "kb" && relative_path == Path::new("docs/Knowledge.md")
    ));
}

#[test]
fn loaded_local_pages_keep_local_origins() {
    let workspace = tempfile::tempdir().unwrap();
    let pages_dir = workspace.path().join("pages");
    let journals_dir = workspace.path().join("journals");
    std::fs::create_dir_all(&pages_dir).unwrap();
    std::fs::create_dir_all(&journals_dir).unwrap();

    std::fs::write(pages_dir.join("Project.md"), "- normal").unwrap();
    std::fs::write(journals_dir.join("2026_05_05.md"), "- journal").unwrap();

    let config = AppConfig::default();
    let document = load_document(workspace.path(), &config).unwrap();

    let normal_key = PageKey::from_name("Project");
    let journal_key = PageKey::from_name("2026_05_05");

    let normal_page = document.get_page(&normal_key).unwrap();
    let journal_page = document.get_page(&journal_key).unwrap();

    assert!(matches!(normal_page.origin, PageOrigin::LocalNormal));
    assert!(matches!(journal_page.origin, PageOrigin::LocalJournal));
}
