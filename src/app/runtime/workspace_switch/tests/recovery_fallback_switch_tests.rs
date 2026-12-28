//! Switching to and from a workspace with unsaved text outside it
//! (`spec/95-persistence.md` §10.4).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::SwitchContext;
use super::recovered_page_tests::{config, tick};
use crate::core::document::PageKey;
use crate::core::persistence::{
    load_document, recovery_artifact_path_for_tests, write_recovery_fallback,
};

/// A workspace whose page holds "base", and its artifact with "my base".
fn workspace_with_fallback() -> (tempfile::TempDir, PathBuf) {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path();
    fs::create_dir_all(path.join("pages")).unwrap();
    fs::write(path.join("pages/Page.md"), "- base\n").unwrap();
    let fallback = store_my_base(path);
    (workspace, fallback)
}

/// Store "my base" as the unsaved text of the page outside the workspace.
fn store_my_base(path: &Path) -> PathBuf {
    let config = config();
    let mut document = load_document(path, &config).unwrap();
    let key = PageKey::from_name("Page");
    let block = document.get_page(&key).unwrap().root_blocks[0];
    let block = document.get_block_mut(&block).unwrap();
    block.insert_text(0, "my ");
    document.mark_page_dirty(&key);
    let excluded = HashSet::new();
    let written = write_recovery_fallback(
        &document,
        path,
        &config.persistence,
        &excluded,
        None,
        &Default::default(),
    );
    let (fallback, _) = written.unwrap().unwrap();
    fallback
}

fn file(workspace: &Path) -> String {
    fs::read_to_string(workspace.join("pages/Page.md")).unwrap()
}

#[test]
fn switching_recovers_the_text_and_switching_away_saves_it() {
    for tick_before in [false, true] {
        let source = tempfile::tempdir().unwrap();
        let (target, fallback) = workspace_with_fallback();
        let mut context = SwitchContext::new(source.path(), config());

        context.switch_to(target.path());

        assert_eq!(context.workspace_dir, target.path());
        assert_eq!(context.executor.document.dirty_page_count(), 1);
        assert!(fallback.exists());
        assert_eq!(file(target.path()), "- base\n");
        if tick_before {
            tick(&mut context);
            assert!(!fallback.exists());
            assert!(recovery_artifact_path_for_tests(target.path()).exists());
        }

        context.switch_to(source.path());

        assert_eq!(context.workspace_dir, source.path());
        assert_eq!(file(target.path()), "- my base\n");
        assert!(!fallback.exists());
        assert!(!recovery_artifact_path_for_tests(target.path()).exists());
    }
}

#[test]
fn switching_to_a_renamed_workspace_recovers_the_text_and_names_the_former_path() {
    for changed in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let former = temp.path().join("former");
        fs::create_dir_all(former.join("pages")).unwrap();
        for (name, text) in [("Page", "base"), ("Two", "two"), ("Three", "three")] {
            fs::write(
                former.join(format!("pages/{name}.md")),
                format!("- {text}\n"),
            )
            .unwrap();
        }
        let fallback = store_my_base(&former);
        // Another session has left another text of the page.
        let other = fallback.with_file_name("other.json");
        let stored = fs::read_to_string(&fallback).unwrap();
        let mut stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
        stored["session"] = "another".into();
        stored["written"]["secs_since_epoch"] = 0.into();
        stored["pages"][0]["markdown"] = "- other text\n".into();
        fs::write(&other, stored.to_string()).unwrap();
        let target = temp.path().join("renamed");
        fs::rename(&former, &target).unwrap();
        if changed {
            fs::write(target.join("pages/Page.md"), "- external\n").unwrap();
        }
        let source = tempfile::tempdir().unwrap();
        let mut context = SwitchContext::new(source.path(), config());

        context.switch_to(&target);

        let alert = context.executor.status_alert().unwrap().message.clone();
        let former_path = former.display().to_string();
        let notice = rust_i18n::t!("persistence.alert.recovery_moved", former = &former_path);
        assert_eq!(alert.matches(notice.as_ref()).count(), 1, "{alert}");
        assert!(alert.contains(&other.display().to_string()), "{alert}");
        tick(&mut context);
        let alert = context.executor.status_alert().unwrap().message.clone();
        assert_eq!(alert.matches(&former_path).count(), 1, "{alert}");

        context.switch_to(source.path());

        assert!(!fallback.exists());
        assert!(other.exists());
        if changed {
            assert_eq!(file(&target), "- external\n");
            let copies: Vec<String> = fs::read_dir(target.join("pages"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.to_string_lossy().contains("conflict"))
                .map(|path| fs::read_to_string(path).unwrap())
                .collect();
            assert_eq!(copies, ["- my base\n"]);
        } else {
            assert_eq!(file(&target), "- my base\n");
        }
    }
    for locale in ["en", "de"] {
        let notice = rust_i18n::t!(
            "persistence.alert.recovery_moved",
            locale = locale,
            former = "/former"
        );
        assert!(notice.contains("/former"), "{locale}: {notice}");
    }
}

#[test]
fn switching_without_the_drive_names_the_text_and_keeps_it() {
    let source = tempfile::tempdir().unwrap();
    let (target, fallback) = workspace_with_fallback();
    fs::remove_file(target.path().join("pages/Page.md")).unwrap();
    let mut context = SwitchContext::new(source.path(), config());

    context.switch_to(target.path());

    let alert = context.executor.status_alert().unwrap().message.clone();
    assert!(
        alert.contains(&fallback.display().to_string()),
        "unexpected alert: {alert}"
    );
    tick(&mut context);
    context.switch_to(source.path());
    assert_eq!(context.workspace_dir, source.path());
    assert!(fallback.exists());
}
