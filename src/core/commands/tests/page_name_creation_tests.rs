use super::super::*;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

fn executor_with_source(text: &str) -> CommandExecutor {
    let mut document = Document::new();
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let block = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&source, block));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(block, 6), index, 1000);
    executor.view_mode = ViewMode::single_page(source);
    executor
}

#[derive(Debug, PartialEq)]
struct Before {
    view: ViewMode,
    blocks: usize,
    dirty_pages: usize,
    undo_depth: usize,
}

impl Before {
    fn of(executor: &CommandExecutor) -> Self {
        Self {
            view: executor.view_mode.clone(),
            blocks: executor.document.blocks().count(),
            dirty_pages: executor.document.dirty_page_count(),
            undo_depth: executor.undo_stack_len(),
        }
    }
}

fn assert_rejected(executor: &CommandExecutor, name: &str, before: &Before, reason: &str) {
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name(name))
            .is_none()
    );
    assert_eq!(&Before::of(executor), before);
    let alert = executor.status_alert().expect("status message expected");
    assert!(alert.message.contains(reason), "{}", alert.message);
}

#[test]
fn search_create_rejects_reserved_name() {
    let mut executor = executor_with_source("text");
    let view = Before::of(&executor);
    let result = executor.execute(Command::OpenPageByName {
        query: "CON".to_string(),
    });
    assert!(!result.success);
    assert_rejected(&executor, "CON", &view, "\"CON\" is reserved on Windows");
}

#[test]
fn search_create_rejects_forbidden_character() {
    let mut executor = executor_with_source("text");
    let view = Before::of(&executor);
    let result = executor.execute(Command::OpenPageByName {
        query: "a:b".to_string(),
    });
    assert!(!result.success);
    assert_rejected(&executor, "a:b", &view, "':'");
}

#[test]
fn reference_pane_create_rejects_reserved_name() {
    let mut executor = executor_with_source("text");
    let view = Before::of(&executor);
    let result = executor.execute(Command::OpenPageByNameInReferencePane {
        query: "Nul.txt".to_string(),
        mount_alias: None,
    });
    assert!(!result.success);
    assert_rejected(&executor, "Nul.txt", &view, "reserved");
}

#[test]
fn follow_link_rejects_reserved_name_and_forbidden_character() {
    for (text, name, reason) in [
        ("See [[LPT1 ]]", "LPT1 ", "reserved"),
        ("See [[a|b]]", "a|b", "'|'"),
    ] {
        let mut executor = executor_with_source(text);
        let view = Before::of(&executor);
        let result = executor.execute(Command::FollowLink);
        assert!(!result.success, "{text}");
        assert_rejected(&executor, name, &view, reason);
    }
}

#[test]
fn follow_link_in_reference_pane_rejects_reserved_name() {
    let mut executor = executor_with_source("See [[CON]]");
    let before = Before::of(&executor);
    let result = executor.execute(Command::FollowLinkInReferencePane);
    assert!(!result.success);
    assert_rejected(&executor, "CON", &before, "reserved");
}

#[test]
fn existing_page_loaded_from_disk_with_reserved_name_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("CON.md"), "- on disk\n").unwrap();
    let config = crate::core::config::AppConfig::default();
    let document = crate::core::persistence::load_document(dir.path(), &config).unwrap();
    let key = PageKey::from_name("CON");
    assert_eq!(document.get_page(&key).unwrap().display_name, "CON");

    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::new(index, 1000);
    executor.document = document;
    executor.set_persistence_context(dir.path().to_path_buf(), config.persistence.clone());
    let open = executor.execute(Command::OpenPageByName {
        query: "CON".to_string(),
    });
    assert!(open.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(key.clone()));

    // Follow a link to the same page from another page.
    executor.document.get_or_create_page("Linker".to_string());
    let linker = PageKey::from_name("Linker");
    let block = executor.document.create_block_with_text("See [[CON]]");
    assert!(executor.document.add_root_block_to_page(&linker, block));
    executor.view_mode = ViewMode::single_page(linker);
    crate::core::commands::test_helpers::set_cursor(&mut executor, block, 6);
    assert!(executor.execute(Command::FollowLink).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(key.clone()));

    assert!(executor.status_alert().is_none());
    let page = executor.document.get_page(&key).unwrap();
    assert_eq!(page.display_name, "CON");
    assert!(pages.join("CON.md").exists());
    assert_eq!(
        crate::core::persistence::page_filename(&page.display_name),
        "CON.md"
    );
}

#[test]
fn existing_page_with_reserved_name_still_opens() {
    let mut executor = executor_with_source("text");
    let key = PageKey::from_name("CON");
    executor.document.get_or_create_page("CON".to_string());
    let block = executor.document.create_block_with_text("x");
    assert!(executor.document.add_root_block_to_page(&key, block));

    let result = executor.execute(Command::OpenPageByName {
        query: "CON".to_string(),
    });
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(key));
    assert!(executor.status_alert().is_none());
}

#[test]
fn allowed_names_can_be_created() {
    for name in ["Console", "COM10", "Work/CON", "Dr.", "Zoë 日本", "100%"] {
        let mut executor = executor_with_source("text");
        let result = executor.execute(Command::OpenPageByName {
            query: name.to_string(),
        });
        assert!(result.success, "{name}");
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name(name))
                .is_some()
        );
    }
}

#[test]
fn rename_to_reserved_name_fails_with_message() {
    let mut executor = executor_with_source("text");
    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "aux.notes".to_string(),
    });
    assert!(!result.success);
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Source"))
            .is_some()
    );
    assert!(
        executor
            .status_alert()
            .unwrap()
            .message
            .contains("reserved")
    );
}
