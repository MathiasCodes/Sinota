//! A recovered page which was never saved does not replace a file of its name
//! (`spec/96-file-reload.md` §4.3).

use std::fs;
use std::path::{Path, PathBuf};

use super::SwitchContext;
use super::recovered_page_tests::{IDLE, config, start, start_with, tick, wait};
use crate::app::runtime::background_tick::process_background_tick;
use crate::core::document::{Document, LineEnding, PageKey, PageOrigin};
use crate::core::journal::format_journal_filename;
#[cfg(unix)]
use crate::core::persistence::save_dirty_pages;
use crate::core::persistence::write_recovery_artifact;

/// Leave the recovery artifact of a new page "local" which was never saved.
fn crash_before_first_save(workspace: &Path, name: &str, origin: Option<PageOrigin>) {
    let mut document = Document::new();
    document.get_or_create_page(name.to_string());
    let key = PageKey::from_name(name);
    let block = document.create_block_with_text("local");
    assert!(document.add_root_block_to_page(&key, block));
    let page = document.get_page_mut(&key).unwrap();
    page.line_ending = LineEnding::Lf;
    if let Some(origin) = origin {
        page.origin = origin;
    }
    document.mark_page_dirty(&key);
    write_recovery_artifact(&document, workspace).unwrap();
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// The conflict copies in `directory`.
fn copies(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("(conflict"))
        .map(|path| read(&path))
        .collect()
}

fn text(context: &SwitchContext, name: &str) -> String {
    let document = &context.executor.document;
    let page = document.get_page(&PageKey::from_name(name)).unwrap();
    document
        .get_block(&page.root_blocks[0])
        .unwrap()
        .text_content()
}

fn dirty(context: &SwitchContext, name: &str) -> bool {
    let key = PageKey::from_name(name);
    context.executor.document.get_page(&key).unwrap().dirty
}

fn autosave(context: &mut SwitchContext) {
    tick(context);
    wait(context, IDLE + 1);
}

fn assert_both_kept(context: &mut SwitchContext, name: &str, file: &Path, copy_dir: &Path) {
    autosave(context);

    assert_eq!(read(file), "- external\n");
    assert_eq!(text(context, name), "external");
    assert_eq!(copies(copy_dir), ["- local\n"]);
    let alert = &context.executor.status_alert().unwrap().message;
    assert!(alert.contains("(conflict"), "{alert}");
}

#[test]
fn never_saved_page_does_not_replace_a_file_found_at_recovery() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    let file = pages.join("Page.md");
    crash_before_first_save(workspace.path(), "Page", None);
    write(&file, "- external\n");

    let mut context = start(workspace.path());

    assert_both_kept(&mut context, "Page", &file, &pages);
}

#[test]
fn a_file_which_was_not_loaded_is_kept_too() {
    let journal = format_journal_filename(chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap());
    let mount = tempfile::tempdir().unwrap();
    let mounted = PageOrigin::Mounted {
        mount_alias: "notes".to_string(),
        relative_path: "Page.md".into(),
    };
    let cases: [(&str, Option<PageOrigin>, PathBuf); 3] = [
        ("Page", None, "pages/Page.md".into()),
        ("Page", Some(mounted), mount.path().join("Page.md")),
        (&journal, None, format!("journals/{journal}.md").into()),
    ];
    for (name, origin, path) in cases {
        let workspace = tempfile::tempdir().unwrap();
        write(
            &workspace.path().join(".sinota/mounts.toml"),
            &format!(
                "version = 1\n[mounts.notes]\npath = {}\n",
                toml::Value::String(mount.path().to_string_lossy().into_owned())
            ),
        );
        let file = workspace.path().join(&path);
        crash_before_first_save(workspace.path(), name, origin);
        write(&file, "- external\n");
        // An ignored file is not loaded.
        let ignore_root = if path.is_absolute() {
            mount.path()
        } else {
            workspace.path()
        };
        write(&ignore_root.join(".gitignore"), "*.md\n");
        let mut config = config();
        config.persistence.respect_gitignore = true;

        let mut context = start_with(workspace.path(), config);

        let copy_dir = if path.is_absolute() {
            mount.path().to_path_buf()
        } else {
            workspace.path().join("pages")
        };
        assert_both_kept(&mut context, name, &file, &copy_dir);
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;

    let workspace = tempfile::tempdir().unwrap();
    let file = workspace.path().join("pages/Page.md");
    crash_before_first_save(workspace.path(), "Page", None);
    write(&file, "- external\n");
    write(&workspace.path().join(".gitignore"), "*.md\n");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // Root ignores the mode.
    if fs::read(&file).is_ok() {
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        return;
    }
    let mut config = config();
    config.persistence.respect_gitignore = true;
    let mut context = start_with(workspace.path(), config);

    autosave(&mut context);

    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read(&file), "- external\n");
    assert!(dirty(&context, "Page"));
}

#[test]
fn file_with_the_content_of_the_page_is_its_base() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    crash_before_first_save(workspace.path(), "Page", None);
    write(&pages.join("Page.md"), "- local\n");

    let mut context = start(workspace.path());
    autosave(&mut context);

    assert!(copies(&pages).is_empty());
    assert!(context.executor.status_alert().is_none());
    assert!(!dirty(&context, "Page"));
    assert_eq!(read(&pages.join("Page.md")), "- local\n");
}

#[test]
fn never_saved_page_without_a_file_is_saved_as_new() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    crash_before_first_save(workspace.path(), "Page", None);

    let mut context = start(workspace.path());
    autosave(&mut context);

    assert_eq!(read(&pages.join("Page.md")), "- local\n");
    assert!(!dirty(&context, "Page"));
}

#[test]
fn artifact_without_a_base_entry_is_applied_as_before() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    write(&pages.join("Page.md"), "- external\n");
    write(
        &workspace.path().join(".sinota/recovery/dirty-pages.json"),
        r#"{"version":1,"pages":[{"key":"page","display_name":"Page","markdown":"- local\n"}]}"#,
    );

    let mut context = start(workspace.path());
    autosave(&mut context);

    assert!(copies(&pages).is_empty());
    assert_eq!(read(&pages.join("Page.md")), "- local\n");
}

#[cfg(unix)]
#[test]
fn file_is_not_overwritten_while_the_conflict_copy_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;

    let journal = format_journal_filename(chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap());
    let workspace = tempfile::tempdir().unwrap();
    let file = workspace.path().join(format!("journals/{journal}.md"));
    // The folder of the conflict copies takes no new file.
    let pages = workspace.path().join("pages");
    crash_before_first_save(workspace.path(), &journal, None);
    write(&file, "- external\n");
    fs::create_dir_all(&pages).unwrap();
    fs::set_permissions(&pages, fs::Permissions::from_mode(0o500)).unwrap();
    // Root ignores the mode.
    let probe = pages.join("probe");
    if fs::write(&probe, "").is_ok() {
        fs::remove_file(&probe).unwrap();
        fs::set_permissions(&pages, fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }

    let mut context = start(workspace.path());
    autosave(&mut context);
    assert_eq!(read(&file), "- external\n");

    let report = save_dirty_pages(
        &mut context.executor.document,
        workspace.path(),
        &context.config,
    )
    .unwrap();
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(read(&file), "- external\n");

    // A second crash before the conflict is resolved.
    write_recovery_artifact(&context.executor.document, workspace.path()).unwrap();
    let mut context = start(workspace.path());
    autosave(&mut context);
    assert_eq!(read(&file), "- external\n");
    assert!(dirty(&context, &journal));
    assert_eq!(text(&context, &journal), "local");

    fs::set_permissions(&pages, fs::Permissions::from_mode(0o700)).unwrap();
    for record in context.runtime_state.conflict_blocked_pages.values_mut() {
        *record = std::time::Instant::now();
    }
    for retry_at in context.runtime_state.copy_retry_at.values_mut() {
        *retry_at = std::time::Instant::now();
    }
    process_background_tick(
        &mut context.config,
        &context.workspace_dir,
        &mut context.executor,
        &mut context.runtime_state,
        &context.link_index,
        None,
    );
    autosave(&mut context);

    assert_eq!(read(&file), "- external\n");
    assert_eq!(text(&context, &journal), "external");
    assert_eq!(copies(&pages), ["- local\n"]);
}

/// Add a new page "Page" with `text` to a document and mark it dirty.
fn new_page(document: &mut Document, text: &str) {
    document.get_or_create_page("Page".to_string());
    let key = PageKey::from_name("Page");
    document.get_page_mut(&key).unwrap().line_ending = LineEnding::Lf;
    let block = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&key, block));
    document.mark_page_dirty(&key);
}

#[test]
fn recovered_new_page_without_text_loads_the_file() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    let mut document = Document::new();
    new_page(&mut document, "");
    write_recovery_artifact(&document, workspace.path()).unwrap();
    write(&pages.join("Page.md"), "- external\n");

    let mut context = start(workspace.path());

    assert_eq!(text(&context, "Page"), "external");
    assert!(!dirty(&context, "Page"));
    autosave(&mut context);
    assert!(context.executor.status_alert().is_none());
    assert!(copies(&pages).is_empty());
    assert_eq!(read(&pages.join("Page.md")), "- external\n");
}

#[test]
fn switch_keeps_a_foreign_file_of_a_new_page() {
    for (local, kept) in [("local", vec!["- local\n"]), ("", Vec::new())] {
        let workspace = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        write(&pages.join("Page.md"), "- external\n");
        let mut context = SwitchContext::new(workspace.path(), config());
        new_page(&mut context.executor.document, local);

        context.switch_to(target.path());

        assert_eq!(context.workspace_dir, target.path(), "{local:?}");
        assert_eq!(read(&pages.join("Page.md")), "- external\n");
        assert_eq!(copies(&pages), kept);
        assert_eq!(context.executor.status_alert().is_some(), !kept.is_empty());
    }
}

#[test]
fn aborted_switch_leaves_a_new_page_without_text_to_the_next_tick() {
    let workspace = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    // The switch is aborted after the save: the target cannot be opened.
    write(
        &target.path().join(".sinota/mounts.toml"),
        "version = invalid\n",
    );
    let pages = workspace.path().join("pages");
    write(&pages.join("Page.md"), "- external\n");
    let mut context = SwitchContext::new(workspace.path(), config());
    new_page(&mut context.executor.document, "");

    context.switch_to(target.path());
    assert_eq!(context.workspace_dir, workspace.path());
    process_background_tick(
        &mut context.config,
        workspace.path(),
        &mut context.executor,
        &mut context.runtime_state,
        &context.link_index,
        None,
    );

    assert_eq!(text(&context, "Page"), "external");
    assert!(!dirty(&context, "Page"));
    assert!(copies(&pages).is_empty());
    assert!(context.executor.status_alert().is_none());
}
