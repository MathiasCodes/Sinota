use std::fs;
use std::path::Path;

use chrono::NaiveDate;

use super::*;
use crate::core::document::{BlockIdType, Page};
use crate::core::persistence::{
    SaveConflictKind, page_file_path, page_file_path_for_page, save_dirty_pages, save_page,
};

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 7)
        .unwrap()
        .and_hms_opt(14, 32, 5)
        .unwrap()
}

fn add_page(document: &mut Document, name: &str, text: &str) -> PageKey {
    let key = document.get_or_create_page(name.to_string()).key.clone();
    let block = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&key, block));
    key
}

fn file_of(document: &Document, key: &PageKey, dir: &Path, config: &AppConfig) -> PathBuf {
    page_file_path_for_page(
        document.get_page(key).unwrap(),
        dir,
        &config.persistence,
        false,
    )
    .unwrap()
}

fn edit_first_block(document: &mut Document, key: &PageKey, text: &str) {
    let block_id = document.get_page(key).unwrap().root_blocks[0];
    let block = document.get_block_mut(&block_id).unwrap();
    let len = block.text_len_bytes();
    block.delete_text(0, len);
    block.insert_text(0, text);
    document.mark_page_dirty(key);
}

fn write_externally(path: &Path, content: &str) {
    // Make the mtime differ from the saved one even on coarse clocks.
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(path, content).unwrap();
}

#[test]
fn save_boundary_detects_external_change_and_skips_the_write() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);

    write_externally(&path, "- external\n");
    edit_first_block(&mut document, &key, "local");

    let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();

    assert_eq!(report.saved_pages, 0);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].page_key, key);
    assert_eq!(report.conflicts[0].kind, SaveConflictKind::Modified);
    assert_eq!(fs::read_to_string(&path).unwrap(), "- external\n");
    assert!(document.get_page(&key).unwrap().dirty);
}

#[test]
fn save_boundary_detects_external_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);

    fs::remove_file(&path).unwrap();
    edit_first_block(&mut document, &key, "local");

    let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();

    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].kind, SaveConflictKind::Deleted);
    assert!(!path.exists(), "the deleted file must not be recreated");
    assert!(document.get_page(&key).unwrap().dirty);
}

#[test]
fn own_save_signature_and_unchanged_file_are_not_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();

    // Unchanged file: a second local edit saves normally, twice in a row.
    for text in ["one", "two"] {
        edit_first_block(&mut document, &key, text);
        let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();
        assert!(report.conflicts.is_empty());
        assert_eq!(report.saved_pages, 1);
        assert!(!document.get_page(&key).unwrap().dirty);
    }
    let path = file_of(&document, &key, dir.path(), &config);
    assert!(fs::read_to_string(path).unwrap().contains("two"));
}

#[test]
fn unrelated_dirty_pages_save_when_one_page_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let conflicted = add_page(&mut document, "Conflicted", "base");
    let other = add_page(&mut document, "Other", "base");
    save_page(&mut document, &conflicted, dir.path(), &config).unwrap();
    save_page(&mut document, &other, dir.path(), &config).unwrap();
    let conflicted_path = file_of(&document, &conflicted, dir.path(), &config);
    let other_path = file_of(&document, &other, dir.path(), &config);

    write_externally(&conflicted_path, "- external\n");
    edit_first_block(&mut document, &conflicted, "local conflicted");
    edit_first_block(&mut document, &other, "local other");

    let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();

    assert_eq!(report.saved_pages, 1);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(
        fs::read_to_string(&conflicted_path).unwrap(),
        "- external\n"
    );
    assert!(
        fs::read_to_string(&other_path)
            .unwrap()
            .contains("local other")
    );
    assert!(document.get_page(&conflicted).unwrap().dirty);
    assert!(!document.get_page(&other).unwrap().dirty);
}

#[test]
fn copy_name_gets_a_counter_on_collision() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "local");

    let first = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();
    let second = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();
    let third = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();

    assert_eq!(first.display_name, "Plan (conflict 2026-12-07 1432)");
    assert_eq!(second.display_name, "Plan (conflict 2026-12-07 1432) 2");
    assert_eq!(third.display_name, "Plan (conflict 2026-12-07 1432) 3");
    assert!(first.path.exists() && second.path.exists() && third.path.exists());
    assert_eq!(first.path.parent(), second.path.parent());
}

#[test]
fn copy_contains_no_id_lines_and_creates_no_duplicate_ids() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "referenced block");
    let block_id = document.get_page(&key).unwrap().root_blocks[0];
    document.get_block_mut(&block_id).unwrap().id_type = BlockIdType::Permanent;

    let copy = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();

    let content = fs::read_to_string(&copy.path).unwrap();
    assert!(content.contains("referenced block"));
    assert!(!content.contains("id::"), "copy must not write id:: lines");
    assert!(copy.imported);
    let copy_blocks = document.blocks_for_page(&copy.key);
    assert_eq!(copy_blocks.len(), 1);
    assert_ne!(copy_blocks[0].id, block_id);
    assert_eq!(copy_blocks[0].id_type, BlockIdType::Temporary);
    // The original keeps its permanent block.
    assert_eq!(document.get_page(&key).unwrap().root_blocks, vec![block_id]);
}

#[test]
fn journal_page_copy_becomes_a_normal_local_page() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "2026_12_07", "journal text");
    assert!(matches!(
        document.get_page(&key).unwrap().origin,
        PageOrigin::LocalJournal
    ));

    let copy = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();

    let copy_page = document.get_page(&copy.key).unwrap();
    assert!(matches!(copy_page.origin, PageOrigin::LocalNormal));
    assert_eq!(
        copy.path.parent().unwrap(),
        dir.path().join(&config.persistence.pages_directory)
    );
    assert!(
        fs::read_to_string(&copy.path)
            .unwrap()
            .contains("journal text")
    );
}

#[test]
fn mounted_page_copy_is_written_next_to_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let mount_dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".sinota")).unwrap();
    fs::write(
        dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();
    fs::create_dir_all(mount_dir.path().join("sub")).unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let mut page = Page::new("Note".to_string());
    page.origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: PathBuf::from("sub/Note.md"),
    };
    let key = page.key.clone();
    document.insert_page(page);
    let block = document.create_block_with_text("mounted text");
    assert!(document.add_root_block_to_page(&key, block));

    let copy = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();

    let expected_dir = page_file_path_for_page(
        document.get_page(&key).unwrap(),
        dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    assert_eq!(copy.path.parent(), expected_dir.parent());
    assert!(copy.path.exists());
    match &document.get_page(&copy.key).unwrap().origin {
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => {
            assert_eq!(mount_alias, "kb");
            assert_eq!(
                relative_path,
                &PathBuf::from("sub").join("Note (conflict 2026-12-07 1432).md")
            );
        }
        other => panic!("copy must stay mounted, got {other:?}"),
    }
}

#[test]
fn failing_copy_write_leaves_the_original_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);
    write_externally(&path, "- external\n");
    edit_first_block(&mut document, &key, "local");

    // Replace the pages directory by a plain file so the copy cannot be
    // created next to the original.
    let pages_dir = dir.path().join(&config.persistence.pages_directory);
    let moved = dir.path().join("moved-pages");
    fs::rename(&pages_dir, &moved).unwrap();
    fs::write(&pages_dir, "not a directory").unwrap();

    let result = resolve_conflict_headless(
        &mut document,
        &key,
        SaveConflictKind::Modified,
        dir.path(),
        &config,
        now(),
    );

    assert!(result.is_err());
    assert!(document.get_page(&key).unwrap().dirty);
    assert_eq!(
        document
            .get_block(&document.get_page(&key).unwrap().root_blocks[0])
            .unwrap()
            .text
            .to_string(),
        "local"
    );
    assert_eq!(
        fs::read_to_string(moved.join(path.file_name().unwrap())).unwrap(),
        "- external\n"
    );
}

#[test]
fn headless_resolution_keeps_both_versions() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = page_file_path(&key, "Plan", dir.path(), &config.persistence, false).unwrap();
    write_externally(&path, "- external\n");
    edit_first_block(&mut document, &key, "local");

    let copy = resolve_conflict_headless(
        &mut document,
        &key,
        SaveConflictKind::Modified,
        dir.path(),
        &config,
        now(),
    )
    .unwrap();

    assert!(fs::read_to_string(&copy.path).unwrap().contains("local"));
    let page = document.get_page(&key).unwrap();
    assert!(!page.dirty);
    let text = document
        .get_block(&page.root_blocks[0])
        .unwrap()
        .text
        .to_string();
    assert_eq!(text, "external");
}

#[test]
fn copy_drops_alias_property_and_workspace_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = document.get_or_create_page("Plan".to_string()).key.clone();
    let alias = crate::core::document::Block::new_property("alias:: Roadmap");
    let alias_id = alias.id;
    document.insert_block(alias);
    let body = document.create_block_with_text("body text");
    assert!(document.add_root_block_to_page(&key, alias_id));
    assert!(document.add_root_block_to_page(&key, body));
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);
    assert!(fs::read_to_string(&path).unwrap().contains("alias"));

    let copy = write_conflict_copy(&mut document, &key, dir.path(), &config, now()).unwrap();

    let content = fs::read_to_string(&copy.path).unwrap();
    assert!(content.contains("body text"));
    assert!(!content.to_lowercase().contains("alias"), "{content}");
    assert!(copy.imported, "copy must import without alias rejection");
    crate::core::persistence::load_document(dir.path(), &config)
        .expect("workspace with original and copy must load");
}

#[test]
fn mtime_only_change_is_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);

    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120))
        .unwrap();
    drop(file);
    edit_first_block(&mut document, &key, "local");

    let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();

    assert!(report.conflicts.is_empty());
    assert_eq!(report.saved_pages, 1);
    assert!(fs::read_to_string(&path).unwrap().contains("local"));
}

#[test]
fn unreadable_file_state_blocks_the_write_and_keeps_the_page_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);
    // A directory in place of the file exists but cannot be read as a file.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    edit_first_block(&mut document, &key, "local");

    let report = save_dirty_pages(&mut document, dir.path(), &config).unwrap();

    assert_eq!(report.saved_pages, 0);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].kind, SaveConflictKind::Unreadable);
    assert!(path.is_dir());
    assert!(document.get_page(&key).unwrap().dirty);
    // No copy is made for an unreadable state.
    assert!(
        resolve_conflict_headless(
            &mut document,
            &key,
            SaveConflictKind::Unreadable,
            dir.path(),
            &config,
            now(),
        )
        .is_err()
    );
}

fn artifact_path(dir: &Path) -> PathBuf {
    dir.join(".sinota")
        .join("recovery")
        .join("dirty-pages.json")
}

#[test]
fn recovery_resolves_a_page_whose_file_changed_since_its_recorded_base() {
    use crate::core::persistence::{
        detect_page_conflict, load_document, recover_dirty_pages, write_recovery_artifact,
    };
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);
    edit_first_block(&mut document, &key, "local unsaved");
    write_recovery_artifact(&document, dir.path()).unwrap();
    // The crash happens; meanwhile the file changes.
    write_externally(&path, "- external\n");

    let mut restarted = load_document(dir.path(), &config).unwrap();
    let recovered = recover_dirty_pages(&mut restarted, dir.path()).unwrap();
    assert_eq!(recovered, vec![key.clone()]);
    let page = restarted.get_page(&key).unwrap();
    assert_eq!(
        detect_page_conflict(page, &path),
        Some(SaveConflictKind::Modified),
        "recovery must not adopt the changed disk state as its base"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "- external\n");

    let copy = resolve_conflict_headless(
        &mut restarted,
        &key,
        SaveConflictKind::Modified,
        dir.path(),
        &config,
        now(),
    )
    .unwrap();
    assert!(
        fs::read_to_string(copy.path)
            .unwrap()
            .contains("local unsaved")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "- external\n");
}

#[test]
fn recovery_of_unchanged_file_and_of_artifact_without_bases_applies_as_before() {
    use crate::core::persistence::{
        detect_page_conflict, load_document, recover_dirty_pages, write_recovery_artifact,
    };
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = add_page(&mut document, "Plan", "base");
    save_page(&mut document, &key, dir.path(), &config).unwrap();
    let path = file_of(&document, &key, dir.path(), &config);
    edit_first_block(&mut document, &key, "local unsaved");
    write_recovery_artifact(&document, dir.path()).unwrap();

    let mut restarted = load_document(dir.path(), &config).unwrap();
    recover_dirty_pages(&mut restarted, dir.path()).unwrap();
    assert_eq!(
        detect_page_conflict(restarted.get_page(&key).unwrap(), &path),
        None
    );

    // An older artifact has no "base" entries: the current disk state is the
    // base, even if the file changed meanwhile.
    let artifact = artifact_path(dir.path());
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(&artifact).unwrap()).unwrap();
    for page in json["pages"].as_array_mut().unwrap() {
        page.as_object_mut().unwrap().remove("base");
    }
    fs::write(&artifact, serde_json::to_vec(&json).unwrap()).unwrap();
    write_externally(&path, "- external\n");
    let mut restarted = load_document(dir.path(), &config).unwrap();
    recover_dirty_pages(&mut restarted, dir.path()).unwrap();
    assert_eq!(
        detect_page_conflict(restarted.get_page(&key).unwrap(), &path),
        None
    );
}

#[test]
fn recovery_artifact_leaves_out_pages_already_kept_in_a_conflict_copy() {
    use crate::core::persistence::write_recovery_artifact_excluding;
    let dir = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let copied = add_page(&mut document, "Copied", "one");
    let other = add_page(&mut document, "Other", "two");
    save_page(&mut document, &copied, dir.path(), &config).unwrap();
    save_page(&mut document, &other, dir.path(), &config).unwrap();
    edit_first_block(&mut document, &copied, "local one");
    edit_first_block(&mut document, &other, "local two");

    let excluded = std::collections::HashSet::from([copied.clone()]);
    let written =
        write_recovery_artifact_excluding(&document, dir.path(), &excluded, &Default::default())
            .unwrap();

    assert_eq!(written, 1);
    let json = fs::read_to_string(artifact_path(dir.path())).unwrap();
    assert!(json.contains("local two"));
    assert!(!json.contains("local one"));

    let all_excluded = std::collections::HashSet::from([copied, other]);
    assert_eq!(
        write_recovery_artifact_excluding(
            &document,
            dir.path(),
            &all_excluded,
            &Default::default()
        )
        .unwrap(),
        0
    );
    assert!(!artifact_path(dir.path()).exists());
}
