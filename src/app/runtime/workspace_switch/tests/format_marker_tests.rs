use std::fs;
use std::path::Path;

use super::super::*;
use super::SwitchContext;
use crate::core::document::PageKey;
use crate::core::workspace_format::{marker_path, snapshot_tree};

fn write_marker(workspace: &Path, text: &str) {
    fs::create_dir_all(workspace.join(".sinota")).unwrap();
    fs::write(marker_path(workspace), text).unwrap();
}

fn make_current_page_dirty(context: &mut SwitchContext) {
    let key = PageKey::from_name("Unsaved");
    context
        .executor
        .document
        .get_or_create_page("Unsaved".to_string());
    let block = context.executor.document.create_block_with_text("unsaved");
    context
        .executor
        .document
        .add_root_block_to_page(&key, block);
    context.executor.document.mark_page_dirty(&key);
}

fn assert_refused_switch(marker_text: &str) {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    write_marker(target.path(), marker_text);
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(target.path().join("pages/a.md"), "- a\n").unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    make_current_page_dirty(&mut context);
    // The switcher is open in startup selection mode and must stay open.
    context.workspace_switcher.open_for_startup(Vec::new());
    let source_before = snapshot_tree(source.path());
    let target_before = snapshot_tree(target.path());
    assert!(!context.workspace_state_path.exists());

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, source.path());
    assert_eq!(snapshot_tree(source.path()), source_before);
    assert_eq!(snapshot_tree(target.path()), target_before);
    assert!(!context.workspace_state_path.exists());
    assert_eq!(context.workspace_state, WorkspaceState::default());
    assert!(context.workspace_switcher.is_open());
    assert!(context.workspace_switcher.is_startup_selection());
    let error = context.workspace_switcher.error().expect("inline message");
    assert!(error.contains(&target.path().display().to_string()));
    assert!(context.executor.document.dirty_page_count() > 0);
}

#[test]
fn switch_to_newer_marker_is_refused_before_any_write() {
    assert_refused_switch("format_version = 2\n");
}

#[test]
fn switch_to_unreadable_markers_is_refused_before_any_write() {
    assert_refused_switch("format_version = [");
    assert_refused_switch("format_version = \"1\"\n");
    assert_refused_switch("format_version = 0\n");
    assert_refused_switch("format_version = -1\n");
    assert_refused_switch("other = 1\n");
}

#[test]
fn switch_to_current_marker_opens_without_rewriting_it() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let text = "format_version = 1\n# keep\n";
    write_marker(target.path(), text);
    let mut context = SwitchContext::new(source.path(), AppConfig::default());

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert_eq!(
        fs::read_to_string(marker_path(target.path())).unwrap(),
        text
    );
}

#[test]
fn switch_to_missing_marker_adds_marker_and_keeps_pages_identical() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    let page = target.path().join("pages/a.md");
    fs::write(&page, "- a\n").unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert_eq!(
        fs::read_to_string(marker_path(target.path())).unwrap(),
        "format_version = 1\n"
    );
    assert_eq!(fs::read(&page).unwrap(), b"- a\n");
}
