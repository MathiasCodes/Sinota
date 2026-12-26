//! A page which cannot be saved aborts the switch, but not the save of the
//! other pages (`spec/97-workspace-management.md` §5.4).

use std::fs;

use super::super::*;
use super::SwitchContext;
use crate::core::document::{PageKey, PageOrigin};
use crate::core::persistence::{load_document, recovery_artifact_path_for_tests};

#[test]
fn switch_with_a_failing_page_saves_the_others_and_is_aborted() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let pages = source.path().join("pages");
    fs::create_dir_all(&pages).unwrap();
    for name in ["Good", "Changed", "Bad"] {
        fs::write(pages.join(format!("{name}.md")), format!("- {name}\n")).unwrap();
    }
    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    context.executor.document = load_document(source.path(), &context.config).unwrap();
    for name in ["Good", "Changed", "Bad"] {
        let document = &mut context.executor.document;
        let key = PageKey::from_name(name);
        let block = document.get_page(&key).unwrap().root_blocks[0];
        document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "my ");
        document.mark_page_dirty(&key);
    }
    let bad = PageKey::from_name("Bad");
    context.executor.document.get_page_mut(&bad).unwrap().origin = PageOrigin::Mounted {
        mount_alias: "gone".to_string(),
        relative_path: "Bad.md".into(),
    };
    fs::write(pages.join("Changed.md"), "- external\n").unwrap();
    crate::core::persistence::write_recovery_artifact(&context.executor.document, source.path())
        .unwrap();

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, source.path());
    assert_eq!(
        fs::read_to_string(pages.join("Good.md")).unwrap(),
        "- my Good\n"
    );
    let document = &context.executor.document;
    assert!(
        !document
            .get_page(&PageKey::from_name("Good"))
            .unwrap()
            .dirty
    );
    assert!(document.get_page(&bad).unwrap().dirty);
    let error = context.workspace_switcher.error.clone().unwrap();
    assert!(error.contains("\"Bad\""), "{error}");
    assert_eq!(context.runtime_state.flash_message, Some(error));
    assert!(
        context
            .runtime_state
            .conflict_blocked_pages
            .contains_key(&PageKey::from_name("Changed"))
    );
    assert!(recovery_artifact_path_for_tests(source.path()).exists());
    assert!(context.runtime_state.save_failures.contains_key(&bad));

    // Once the page can be saved, the switch goes ahead.
    context.runtime_state.unsynced_autosave = true;
    context.executor.document.get_page_mut(&bad).unwrap().origin = PageOrigin::LocalNormal;
    context.switch_to(target.path());

    assert_ne!(context.workspace_dir, source.path());
    assert!(context.runtime_state.save_failures.is_empty());
    assert!(!context.runtime_state.unsynced_autosave);
    assert_eq!(
        fs::read_to_string(pages.join("Bad.md")).unwrap(),
        "- my Bad\n"
    );
}
