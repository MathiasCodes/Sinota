//! Switching to a workspace with folders which cannot be read
//! (`spec/95-persistence.md` §2.1).

#![cfg(unix)]

use std::fs;

use super::SwitchContext;
use super::recovered_page_tests::config;
use super::workspace_open_consistency_tests::{init_repo, retain_auto_stash};
use crate::core::document::PageKey;
use crate::core::permission_test_support::Unreadable;

#[test]
fn a_switch_shows_the_retained_stash_together_with_the_warning() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    retain_auto_stash(&mut init_repo(target.path()));
    let locked = target.path().join("journals/locked");
    fs::create_dir_all(&locked).unwrap();
    let Some(_locked) = Unreadable::new(locked.clone()) else {
        return;
    };
    let mut config = config();
    config.git.enabled = true;
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());

    let alert = context.executor.status_alert().unwrap().message.clone();
    assert!(alert.contains("retained auto-stash"), "{alert}");
    assert!(alert.contains(locked.to_str().unwrap()), "{alert}");
}

#[test]
fn a_switch_opens_the_workspace_and_names_the_unreadable_folders() {
    for folders in [1, 5] {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let journals = target.path().join("journals");
        fs::create_dir_all(target.path().join("pages")).unwrap();
        fs::write(target.path().join("pages/Page.md"), "- base\n").unwrap();
        let paths: Vec<_> = (0..folders)
            .map(|number| journals.join(format!("locked{number}")))
            .collect();
        for path in &paths {
            fs::create_dir_all(path).unwrap();
        }
        let locks: Vec<_> = paths.iter().cloned().map(Unreadable::new).collect();
        if locks.iter().any(Option::is_none) {
            return;
        }
        let mut context = SwitchContext::new(source.path(), config());

        context.switch_to(target.path());

        assert_eq!(context.workspace_dir, target.path());
        let document = &context.executor.document;
        assert!(document.get_page(&PageKey::from_name("Page")).is_some());
        let alert = context.executor.status_alert().unwrap().message.clone();
        for (number, path) in paths.iter().enumerate() {
            let named = alert.contains(path.to_str().unwrap());
            assert_eq!(named, number < 3, "{alert}");
        }
    }
}
