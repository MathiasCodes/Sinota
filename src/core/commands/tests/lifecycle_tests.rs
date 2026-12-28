use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
use crate::core::document::{BlockType, LineEnding, Page, PageKey, PageOrigin};
use crate::core::index::LinkIndex;
use crate::core::navigation_history::HistoryEntry;
use crate::core::persistence::page_file_path;
use crate::core::text::TextBuffer;
use crate::core::view_mode::{DateRange, ViewMode};
use crate::core::view_state::{PaneId, ViewState, ViewTarget};
use std::cell::RefCell;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use tempfile::tempdir;

fn setup_executor_on_page(
    page_name: &str,
) -> (CommandExecutor, PageKey, crate::core::document::BlockId) {
    let mut document = Document::new();
    document.get_or_create_page(page_name.to_string());
    let page_key = PageKey::from_name(page_name);
    let block_id = document.create_block_with_text("root");
    document.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());
    (executor, page_key, block_id)
}

/// Write the file of a page as the version Sinota knows.
fn write_known_file(
    executor: &mut CommandExecutor,
    page_key: &PageKey,
    path: &std::path::Path,
    content: &str,
) {
    std::fs::write(path, content).unwrap();
    let page = executor.document.get_page_mut(page_key).unwrap();
    page.file_signature = crate::core::persistence::file_signature_from_path(path);
}

#[test]
fn test_confirm_rename_page_rejects_journal_page() {
    let (mut executor, journal_key, _block_id) = setup_executor_on_page("2026_02_13");
    assert!(journal_key.is_journal());

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "Renamed Journal".to_string(),
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&journal_key).is_some());
}

#[test]
fn test_confirm_rename_page_rejects_collision_without_side_effects() {
    let (mut executor, alpha_key, block_id) = setup_executor_on_page("Alpha");
    executor.document.get_or_create_page("Beta".to_string());
    let beta_key = PageKey::from_name("Beta");

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: " beta ".to_string(),
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&alpha_key).is_some());
    assert!(executor.document.get_page(&beta_key).is_some());
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha_key));
}

#[test]
fn test_confirm_rename_page_success_updates_key_and_display_name() {
    let (mut executor, old_key, block_id) = setup_executor_on_page("Alpha");
    let new_key = PageKey::from_name("New Name");

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });

    assert!(result.success);
    assert!(executor.document.get_page(&old_key).is_none());

    let renamed_page = executor
        .document
        .get_page(&new_key)
        .expect("renamed page should exist");
    assert_eq!(renamed_page.display_name, "New Name");
    assert_eq!(renamed_page.root_blocks, vec![block_id]);
    assert_eq!(executor.view_mode, ViewMode::single_page(new_key));
}

#[test]
fn test_confirm_rename_page_rewrites_links_globally_including_property_blocks() {
    let (mut executor, _old_key, _block_id) = setup_executor_on_page("Old Name");

    let holder_key = PageKey::from_name("Holder");
    executor.document.get_or_create_page("Holder".to_string());

    let content_block = executor
        .document
        .create_block_with_text("content [[Old Name]] and [Ref]([[Old Name]])");
    executor
        .document
        .add_root_block_to_page(&holder_key, content_block);

    let property_block = executor
        .document
        .create_block_with_text("alias:: [[Old Name]]");
    executor
        .document
        .get_block_mut(&property_block)
        .unwrap()
        .block_type = BlockType::Property;
    executor
        .document
        .add_root_block_to_page(&holder_key, property_block);

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });
    assert!(result.success);

    let content_text = executor
        .document
        .get_block(&content_block)
        .unwrap()
        .text
        .to_string();
    assert_eq!(content_text, "content [[New Name]] and [Ref]([[New Name]])");

    let property_text = executor
        .document
        .get_block(&property_block)
        .unwrap()
        .text
        .to_string();
    assert_eq!(property_text, "alias:: [[New Name]]");
}

#[test]
fn test_confirm_rename_page_preserves_labels_and_plain_text() {
    let (mut executor, _old_key, _block_id) = setup_executor_on_page("Old Name");
    let holder_key = PageKey::from_name("Holder");
    executor.document.get_or_create_page("Holder".to_string());

    let block = executor.document.create_block_with_text(
        "Old Name [Reference]([[Old Name]]) [site](https://old.name.example)",
    );
    executor.document.add_root_block_to_page(&holder_key, block);

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });
    assert!(result.success);

    let text = executor
        .document
        .get_block(&block)
        .unwrap()
        .text
        .to_string();
    assert_eq!(
        text,
        "Old Name [Reference]([[New Name]]) [site](https://old.name.example)"
    );
}

#[test]
fn rename_inside_template_rewrites_link_but_keeps_reverse_index_excluded() {
    let (mut executor, old_key, _) = setup_executor_on_page("Old Name");
    let host_key = PageKey::from_name("Host");
    executor.document.get_or_create_page("Host".to_string());
    let template = executor
        .document
        .create_block_with_text("template:: Examples");
    let source = executor
        .document
        .create_block_with_text("[[Old Name]] #Meeting");
    executor
        .document
        .add_root_block_to_page(&host_key, template);
    executor.document.set_parent(&source, Some(template));
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    let new_key = PageKey::from_name("New Name");

    assert!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&old_key)
            .is_empty()
    );
    assert!(
        executor
            .execute(Command::ConfirmRenamePage {
                new_name: "New Name".into()
            })
            .success
    );
    assert!(
        executor
            .document
            .get_block(&source)
            .unwrap()
            .text_content()
            .contains("[[New Name]]")
    );
    assert!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&new_key)
            .is_empty()
    );
    assert!(
        executor
            .link_index
            .borrow()
            .blocks_by_tag("meeting")
            .is_empty()
    );
}

#[test]
fn test_confirm_rename_page_rebuilds_link_index_for_new_key() {
    let (mut executor, _old_key, _block_id) = setup_executor_on_page("Old Name");
    let holder_key = PageKey::from_name("Holder");
    executor.document.get_or_create_page("Holder".to_string());
    let backlink_block = executor
        .document
        .create_block_with_text("points to [[Old Name]]");
    executor
        .document
        .add_root_block_to_page(&holder_key, backlink_block);

    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let old_key = PageKey::from_name("Old Name");
    let new_key = PageKey::from_name("New Name");
    assert_eq!(
        executor.link_index.borrow().get_page_backlinks(&old_key),
        vec![backlink_block]
    );

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });
    assert!(result.success);

    assert!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&old_key)
            .is_empty()
    );
    assert_eq!(
        executor.link_index.borrow().get_page_backlinks(&new_key),
        vec![backlink_block]
    );
}

#[test]
fn test_confirm_rename_page_reconciles_view_state_and_navigation_history_targets() {
    let (mut executor, old_key, _block_id) = setup_executor_on_page("Old Name");
    let state = ViewState::new(executor.editor_mode(), 0, None);
    executor
        .view_state_store
        .insert(ViewTarget::SinglePage(old_key.clone()), state.clone());
    executor.navigation_history.push(HistoryEntry::new(
        ViewTarget::SinglePage(old_key.clone()),
        state,
    ));

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });
    assert!(result.success);

    let new_key = PageKey::from_name("New Name");
    assert!(
        executor
            .view_state_store
            .get(&ViewTarget::SinglePage(old_key.clone()))
            .is_none()
    );
    assert!(
        executor
            .view_state_store
            .get(&ViewTarget::SinglePage(new_key.clone()))
            .is_some()
    );

    let nav_result = executor.execute(Command::NavigateBack);
    assert!(nav_result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(new_key));
}

/// `Alpha` with a known file, renamed to `ALPHA`. `prepare` gets the path which
/// the new name leads to. Returns the result and the names of all page files.
fn rename_alpha_in_case(prepare: impl Fn(&std::path::Path)) -> (bool, Vec<String>) {
    let workspace = tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let (mut executor, page_key, _) = setup_executor_on_page("Alpha");
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );
    write_known_file(
        &mut executor,
        &page_key,
        &pages.join("Alpha.md"),
        "- root\n",
    );
    prepare(&pages.join("ALPHA.md"));

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "ALPHA".to_string(),
    });

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.display_name == "ALPHA", result.success);
    let mut files: Vec<_> = std::fs::read_dir(&pages)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    (result.success, files)
}

/// On Windows the new path names the file of the page itself.
#[test]
fn a_page_can_be_renamed_only_in_case() {
    let (success, files) = rename_alpha_in_case(|_| {});

    assert!(success);
    assert_eq!(files, ["ALPHA.md"]);
}

/// A link stands in for a file system which ignores case.
#[cfg(unix)]
#[test]
fn the_own_file_under_another_spelling_is_no_existing_target() {
    let (success, files) = rename_alpha_in_case(|new_path| {
        std::os::unix::fs::symlink("Alpha.md", new_path).unwrap();
    });

    assert!(success);
    assert_eq!(files, ["ALPHA.md"]);
}

#[cfg(target_os = "linux")]
#[test]
fn another_file_which_differs_only_in_case_is_an_existing_target() {
    let (success, files) = rename_alpha_in_case(|new_path| {
        std::fs::write(new_path, "- other\n").unwrap();
    });

    assert!(!success);
    assert_eq!(files, ["ALPHA.md", "Alpha.md"]);
}

/// Renaming the link would replace the only file with the text by a link to
/// itself.
#[cfg(target_os = "linux")]
#[test]
fn a_link_does_not_replace_the_file_it_leads_to() {
    let (success, files) = rename_alpha_in_case(|new_path| {
        let link = new_path.with_file_name("Alpha.md");
        std::fs::rename(&link, new_path).unwrap();
        std::os::unix::fs::symlink("ALPHA.md", link).unwrap();
    });

    assert!(!success);
    assert_eq!(files, ["ALPHA.md", "Alpha.md"]);
}

#[test]
fn test_confirm_rename_page_rejects_existing_unloaded_local_target_file() {
    let workspace = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join("pages")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Alpha");
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    let source_path = page_file_path(
        &page_key,
        "Alpha",
        workspace.path(),
        &executor.persistence_config,
        true,
    )
    .unwrap();
    std::fs::write(&source_path, "- alpha\n").unwrap();

    let colliding_target = page_file_path(
        &PageKey::from_name("New Name"),
        "New Name",
        workspace.path(),
        &executor.persistence_config,
        true,
    )
    .unwrap();
    std::fs::write(&colliding_target, "- existing skipped file\n").unwrap();

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    assert_eq!(cursor_block_id(&executor), block_id);
    assert!(source_path.exists());
    assert!(colliding_target.exists());
}

#[test]
fn test_confirm_move_page_to_workspace_writes_target_and_removes_current_page() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");
    let other_page = executor
        .document
        .get_or_create_page("Inbox".to_string())
        .key
        .clone();
    let other_block = executor.document.create_block_with_text("fallback");
    executor
        .document
        .add_root_block_to_page(&other_page, other_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace, persistence.clone());

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });

    assert!(result.success);
    assert!(executor.document.get_page(&page_key).is_none());
    assert_eq!(executor.view_mode, ViewMode::single_page(other_page));

    let moved_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    let moved_content = std::fs::read_to_string(moved_path).unwrap();
    assert!(moved_content.contains("- root"));
}

#[test]
fn test_confirm_move_page_to_workspace_rejects_existing_destination_without_side_effects() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace, persistence.clone());

    let existing_target_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&existing_target_path, "- existing").unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    assert_eq!(
        std::fs::read_to_string(existing_target_path).unwrap(),
        "- existing"
    );
}

#[test]
fn test_confirm_move_page_to_workspace_rejects_selected_linked_page_destination_collision_without_side_effects()
 {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();

    let (mut executor, root_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    let linked_key = PageKey::from_name("Anhang");
    let linked_block = executor.document.create_block_with_text("linked content");
    executor.document.get_or_create_page("Anhang".to_string());
    executor
        .document
        .add_root_block_to_page(&linked_key, linked_block);
    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace, persistence.clone());

    let existing_linked_target_path =
        page_file_path(&linked_key, "Anhang", &target_workspace, &persistence, true).unwrap();
    std::fs::write(&existing_linked_target_path, "- existing linked").unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![linked_key.clone()],
        placeholder_text: None,
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&root_key).is_some());
    assert!(executor.document.get_page(&linked_key).is_some());
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(executor.view_mode, ViewMode::single_page(root_key.clone()));
    assert_eq!(
        std::fs::read_to_string(existing_linked_target_path).unwrap(),
        "- existing linked"
    );
    let root_target_path = page_file_path(
        &root_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    assert!(!root_target_path.exists());
}

#[test]
fn test_confirm_move_page_to_workspace_rejects_unconfirmed_new_target_without_side_effects() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace, persistence);

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: false,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
    assert!(!target_workspace.exists());
}

#[test]
fn test_confirm_move_page_to_workspace_can_keep_placeholder_page_in_source_workspace() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");
    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &source_path, "- original");

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: true,
        linked_page_keys: Vec::new(),
        placeholder_text: Some("Diese Seite wurde nach 'Sensibel' verschoben".to_string()),
    });

    assert!(result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    let placeholder_block = executor.document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(
        placeholder_block.text_content(),
        "Diese Seite wurde nach 'Sensibel' verschoben"
    );

    let moved_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    let moved_content = std::fs::read_to_string(moved_path).unwrap();
    assert!(moved_content.contains("- root"));

    let source_content = std::fs::read_to_string(source_path).unwrap();
    assert!(source_content.contains("Diese Seite wurde nach 'Sensibel' verschoben"));
}

#[test]
fn test_confirm_move_page_to_workspace_placeholder_failure_restores_document_and_link_index() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(&current_workspace).unwrap();
    std::fs::write(current_workspace.join("pages"), "not a directory").unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    let linked_page_key = PageKey::from_name("Vertrag Ziel");
    executor
        .document
        .get_or_create_page("Vertrag Ziel".to_string());
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("[[Vertrag Ziel]]");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert_eq!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&linked_page_key),
        vec![block_id]
    );

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let target_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: true,
        linked_page_keys: Vec::new(),
        placeholder_text: Some("Diese Seite wurde verschoben".to_string()),
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "[[Vertrag Ziel]]"
    );
    assert_eq!(
        executor
            .link_index
            .borrow()
            .get_page_backlinks(&linked_page_key),
        vec![block_id]
    );
    assert!(
        !target_path.exists(),
        "target page should be removed again when placeholder write rollback fails"
    );
}

#[test]
fn test_confirm_move_page_to_workspace_moves_only_selected_linked_pages() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");
    let selected_linked_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let selected_linked_block = executor
        .document
        .create_block_with_text("selected linked page");
    executor
        .document
        .add_root_block_to_page(&selected_linked_key, selected_linked_block);

    let unselected_linked_key = PageKey::from_name("Notiz");
    executor.document.get_or_create_page("Notiz".to_string());
    let unselected_linked_block = executor
        .document
        .create_block_with_text("unselected linked page");
    executor
        .document
        .add_root_block_to_page(&unselected_linked_key, unselected_linked_block);

    let fallback_page = executor
        .document
        .get_or_create_page("Inbox".to_string())
        .key
        .clone();
    let fallback_block = executor.document.create_block_with_text("fallback");
    executor
        .document
        .add_root_block_to_page(&fallback_page, fallback_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let selected_source_path = page_file_path(
        &selected_linked_key,
        "Anhang",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &selected_linked_key,
        &selected_source_path,
        "- selected source",
    );

    let unselected_source_path = page_file_path(
        &unselected_linked_key,
        "Notiz",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &unselected_linked_key,
        &unselected_source_path,
        "- unselected source",
    );

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![selected_linked_key.clone()],
        placeholder_text: None,
    });

    assert!(result.success);
    assert!(executor.document.get_page(&page_key).is_none());
    assert!(executor.document.get_page(&selected_linked_key).is_none());
    assert!(executor.document.get_page(&unselected_linked_key).is_some());
    match &executor.view_mode {
        ViewMode::SinglePage(active_page) => {
            assert_ne!(active_page, &page_key);
            assert_ne!(active_page, &selected_linked_key);
            assert!(
                active_page == &unselected_linked_key || active_page == &fallback_page,
                "expected view to fall back to one of the remaining pages"
            );
        }
        other => panic!("expected SinglePage fallback after move, got {other:?}"),
    }
    assert!(!root_source_path.exists());
    assert!(!selected_source_path.exists());
    assert!(unselected_source_path.exists());

    let root_target_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    let selected_target_path = page_file_path(
        &selected_linked_key,
        "Anhang",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    let unselected_target_path = page_file_path(
        &unselected_linked_key,
        "Notiz",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();

    assert!(
        std::fs::read_to_string(root_target_path)
            .unwrap()
            .contains("- root")
    );
    assert!(
        std::fs::read_to_string(selected_target_path)
            .unwrap()
            .contains("selected linked page")
    );
    assert!(!unselected_target_path.exists());
}

#[test]
fn test_confirm_move_page_to_workspace_keeps_open_page_when_target_is_mounted_directory() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");
    let linked_page_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let linked_block = executor
        .document
        .create_block_with_text("selected linked page");
    executor
        .document
        .add_root_block_to_page(&linked_page_key, linked_block);

    let previous_page_key = PageKey::from_name("Projekt");
    executor.document.get_or_create_page("Projekt".to_string());
    let previous_block = executor.document.create_block_with_text("previous");
    executor
        .document
        .add_root_block_to_page(&previous_page_key, previous_block);
    executor.navigation_history.push(HistoryEntry::new(
        ViewTarget::SinglePage(previous_page_key.clone()),
        ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(previous_block, 0),
                char_selection: None,
            },
            5,
            None,
        ),
    ));

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let linked_source_path = page_file_path(
        &linked_page_key,
        "Anhang",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &linked_page_key,
        &linked_source_path,
        "- linked source",
    );

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: mount_root.path().to_path_buf(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![linked_page_key.clone()],
        placeholder_text: None,
    });

    assert!(result.success);
    assert_eq!(result.restored_scroll_top, None);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    let root_page = executor.document.get_page(&page_key).unwrap();
    assert!(matches!(
        &root_page.origin,
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } if mount_alias == "kb" && relative_path == &std::path::PathBuf::from("pages/Arbeitsvertrag.md")
    ));
    assert!(executor.document.get_page(&linked_page_key).is_none());
    assert!(!root_source_path.exists());
    assert!(!linked_source_path.exists());
    assert_eq!(
        std::fs::read_to_string(mount_root.path().join("pages/Arbeitsvertrag.md"))
            .unwrap()
            .trim_end(),
        "- root"
    );
    assert!(executor.navigation_history.can_go_back());
    assert!(!executor.navigation_history.can_go_forward());
}

/// Rename or delete a never saved page "Plan" while its file holds `content`.
/// Returns the file and the workspace which holds it.
fn run_on_never_saved_page(command: Command, content: &str) -> (PathBuf, tempfile::TempDir) {
    let workspace = tempdir().unwrap();
    let (mut executor, page_key, _block_id) = setup_executor_on_page("Plan");
    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());
    let page = executor.document.get_page_mut(&page_key).unwrap();
    page.line_ending = LineEnding::Lf;
    let file = page_file_path(&page_key, "Plan", workspace.path(), &persistence, true).unwrap();
    std::fs::write(&file, content).unwrap();

    assert!(executor.execute(command).success);

    assert!(executor.document.get_page(&page_key).is_none());
    (file, workspace)
}

fn rename_to_draft() -> Command {
    Command::ConfirmRenamePage {
        new_name: "Draft".to_string(),
    }
}

#[test]
fn rename_and_delete_of_a_never_saved_page_leave_a_foreign_file() {
    for command in [rename_to_draft(), Command::ConfirmDeletePage] {
        let (file, _workspace) = run_on_never_saved_page(command, "- foreign\n");

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "- foreign\n");
        assert!(!file.with_file_name("Draft.md").exists());
    }
}

#[test]
fn rename_and_delete_of_a_never_saved_page_take_the_file_holding_its_text() {
    let (file, _workspace) = run_on_never_saved_page(rename_to_draft(), "- root\n");
    assert!(!file.exists());
    let renamed = file.with_file_name("Draft.md");
    assert_eq!(std::fs::read_to_string(renamed).unwrap(), "- root\n");

    let (file, _workspace) = run_on_never_saved_page(Command::ConfirmDeletePage, "- root\n");
    assert!(!file.exists());
}

#[test]
fn moving_a_dirty_page_into_a_mount_continues_with_the_written_target() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();
    let config = crate::core::config::AppConfig::default();
    let (mut executor, page_key, block_id) = setup_executor_on_page("Plan");
    executor.set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
    let page = executor.document.get_page_mut(&page_key).unwrap();
    page.line_ending = LineEnding::Lf;
    crate::core::persistence::save_page(
        &mut executor.document,
        &page_key,
        workspace.path(),
        &config,
    )
    .unwrap();
    // Unsaved text: the old file no longer holds what the move writes.
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "new ");
    executor.document.mark_page_dirty(&page_key);

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: mount_root.path().to_path_buf(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });
    assert!(result.success);

    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "later ");
    executor.document.mark_page_dirty(&page_key);
    let report = crate::core::persistence::save_dirty_pages(
        &mut executor.document,
        workspace.path(),
        &config,
    )
    .unwrap();

    assert!(report.conflicts.is_empty());
    let target = mount_root.path().join("pages/Plan.md");
    assert_eq!(
        std::fs::read_to_string(target).unwrap(),
        "- later new root\n"
    );
}

#[test]
fn test_confirm_move_page_to_workspace_restores_previous_history_target_without_forwarding_moved_page()
 {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");

    let previous_page_key = PageKey::from_name("Projekt");
    executor.document.get_or_create_page("Projekt".to_string());
    let previous_block = executor.document.create_block_with_text("previous");
    executor
        .document
        .add_root_block_to_page(&previous_page_key, previous_block);

    let selected_linked_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let selected_linked_block = executor
        .document
        .create_block_with_text("selected linked page");
    executor
        .document
        .add_root_block_to_page(&selected_linked_key, selected_linked_block);

    let fallback_page = executor
        .document
        .get_or_create_page("Inbox".to_string())
        .key
        .clone();
    let fallback_block = executor.document.create_block_with_text("fallback");
    executor
        .document
        .add_root_block_to_page(&fallback_page, fallback_block);

    executor.navigation_history.push(HistoryEntry::new(
        ViewTarget::SinglePage(previous_page_key.clone()),
        ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(previous_block, 0),
                char_selection: None,
            },
            9,
            None,
        ),
    ));
    executor.navigation_history.push(HistoryEntry::new(
        ViewTarget::SinglePage(selected_linked_key.clone()),
        ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(selected_linked_block, 0),
                char_selection: None,
            },
            4,
            None,
        ),
    ));

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let selected_source_path = page_file_path(
        &selected_linked_key,
        "Anhang",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &selected_linked_key,
        &selected_source_path,
        "- selected source",
    );

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![selected_linked_key.clone()],
        placeholder_text: None,
    });

    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(9));
    assert_eq!(executor.view_mode, ViewMode::single_page(previous_page_key));
    assert!(!executor.navigation_history.can_go_forward());
    assert!(executor.document.get_page(&page_key).is_none());
    assert!(executor.document.get_page(&selected_linked_key).is_none());
}

#[test]
fn test_confirm_move_page_to_workspace_moves_exclusive_workspace_assets() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    std::fs::create_dir_all(current_workspace.join("assets")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("Root ![Doc](assets/root.png)");

    let linked_page_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let linked_block = executor
        .document
        .create_block_with_text("![Attachment](assets/linked.png)");
    executor
        .document
        .add_root_block_to_page(&linked_page_key, linked_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let linked_source_path = page_file_path(
        &linked_page_key,
        "Anhang",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &linked_page_key,
        &linked_source_path,
        "- linked source",
    );

    let root_asset_source = current_workspace.join("assets").join("root.png");
    let linked_asset_source = current_workspace.join("assets").join("linked.png");
    std::fs::write(&root_asset_source, b"root-asset").unwrap();
    std::fs::write(&linked_asset_source, b"linked-asset").unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![linked_page_key.clone()],
        placeholder_text: None,
    });

    assert!(result.success);
    assert!(!root_asset_source.exists());
    assert!(!linked_asset_source.exists());
    assert_eq!(
        std::fs::read(target_workspace.join("assets").join("root.png")).unwrap(),
        b"root-asset"
    );
    assert_eq!(
        std::fs::read(target_workspace.join("assets").join("linked.png")).unwrap(),
        b"linked-asset"
    );
}

#[test]
fn test_confirm_move_page_to_workspace_retains_shared_workspace_assets_in_source() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    std::fs::create_dir_all(current_workspace.join("assets")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("Root ![Doc](assets/shared.png)");

    let remaining_page_key = PageKey::from_name("Notiz");
    executor.document.get_or_create_page("Notiz".to_string());
    let remaining_block = executor
        .document
        .create_block_with_text("Still here ![Doc](assets/shared.png)");
    executor
        .document
        .add_root_block_to_page(&remaining_page_key, remaining_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let shared_asset_source = current_workspace.join("assets").join("shared.png");
    std::fs::write(&shared_asset_source, b"shared-asset").unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });

    assert!(result.success);
    assert!(shared_asset_source.exists());
    assert_eq!(
        std::fs::read(&shared_asset_source).unwrap(),
        b"shared-asset"
    );
    assert_eq!(
        std::fs::read(target_workspace.join("assets").join("shared.png")).unwrap(),
        b"shared-asset"
    );
    assert!(executor.document.get_page(&remaining_page_key).is_some());
}

#[test]
fn test_confirm_move_page_to_workspace_rejects_selected_linked_page_collision_without_side_effects()
{
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    std::fs::create_dir_all(target_workspace.join("pages")).unwrap();

    let (mut executor, page_key, block_id) = setup_executor_on_page("Arbeitsvertrag");
    let linked_page_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let linked_block = executor
        .document
        .create_block_with_text("selected linked page");
    executor
        .document
        .add_root_block_to_page(&linked_page_key, linked_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(&mut executor, &page_key, &root_source_path, "- root source");

    let linked_source_path = page_file_path(
        &linked_page_key,
        "Anhang",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &linked_page_key,
        &linked_source_path,
        "- linked source",
    );

    let existing_target_path = page_file_path(
        &linked_page_key,
        "Anhang",
        &target_workspace,
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&existing_target_path, "- existing").unwrap();

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: vec![linked_page_key.clone()],
        placeholder_text: None,
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert!(executor.document.get_page(&linked_page_key).is_some());
    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
    assert!(root_source_path.exists());
    assert!(linked_source_path.exists());
    assert_eq!(
        std::fs::read_to_string(existing_target_path).unwrap(),
        "- existing"
    );
}

#[test]
fn test_confirm_move_page_to_workspace_placeholder_keeps_root_only_and_removes_selected_linked_pages()
 {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Privat");
    let target_workspace = workspace_root.path().join("Sensibel");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();

    let (mut executor, page_key, _block_id) = setup_executor_on_page("Arbeitsvertrag");
    let linked_page_key = PageKey::from_name("Anhang");
    executor.document.get_or_create_page("Anhang".to_string());
    let linked_block = executor
        .document
        .create_block_with_text("selected linked page");
    executor
        .document
        .add_root_block_to_page(&linked_page_key, linked_block);

    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());

    let root_source_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &page_key,
        &root_source_path,
        "- original root",
    );

    let linked_source_path = page_file_path(
        &linked_page_key,
        "Anhang",
        &current_workspace,
        &persistence,
        true,
    )
    .unwrap();
    write_known_file(
        &mut executor,
        &linked_page_key,
        &linked_source_path,
        "- original linked",
    );

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace.clone(),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: true,
        linked_page_keys: vec![linked_page_key.clone()],
        placeholder_text: Some("Diese Seite wurde nach 'Sensibel' verschoben".to_string()),
    });

    assert!(result.success);
    assert!(executor.document.get_page(&page_key).is_some());
    assert!(executor.document.get_page(&linked_page_key).is_none());
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));

    let root_page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(root_page.root_blocks.len(), 1);
    let placeholder_block = executor
        .document
        .get_block(&root_page.root_blocks[0])
        .unwrap();
    assert_eq!(
        placeholder_block.text_content(),
        "Diese Seite wurde nach 'Sensibel' verschoben"
    );

    let root_target_path = page_file_path(
        &page_key,
        "Arbeitsvertrag",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();
    let linked_target_path = page_file_path(
        &linked_page_key,
        "Anhang",
        &target_workspace,
        &persistence,
        false,
    )
    .unwrap();

    assert!(
        std::fs::read_to_string(root_target_path)
            .unwrap()
            .contains("- root")
    );
    assert!(
        std::fs::read_to_string(linked_target_path)
            .unwrap()
            .contains("selected linked page")
    );
    assert!(
        std::fs::read_to_string(root_source_path)
            .unwrap()
            .contains("Diese Seite wurde nach 'Sensibel' verschoben")
    );
    assert!(!linked_source_path.exists());
}

#[test]
fn test_confirm_delete_page_hard_delete_removes_file_and_memory() {
    let (mut executor, page_key, _block_id) = setup_executor_on_page("Delete Me");
    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let file_path =
        page_file_path(&page_key, "Delete Me", workspace.path(), &persistence, true).unwrap();
    std::fs::write(&file_path, "- content").unwrap();
    mark_file_loaded(&mut executor, &page_key, &file_path);
    assert!(file_path.exists());

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert!(!file_path.exists());
    assert!(executor.document.get_page(&page_key).is_none());
}

#[test]
fn test_confirm_delete_page_supports_journal_pages() {
    let (mut executor, page_key, _block_id) = setup_executor_on_page("2026_02_10");
    assert!(page_key.is_journal());

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let file_path = page_file_path(
        &page_key,
        "2026_02_10",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&file_path, "- content").unwrap();
    mark_file_loaded(&mut executor, &page_key, &file_path);

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert!(!file_path.exists());
    assert!(executor.document.get_page(&page_key).is_none());
}

#[test]
fn test_confirm_delete_page_uses_active_journal_stream_page() {
    let mut document = Document::new();
    let journal_key = PageKey::from_name("2026_02_15");
    document.get_or_create_page("2026_02_15".to_string());
    let journal_block = document.create_block_with_text("journal entry");
    document.add_root_block_to_page(&journal_key, journal_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(journal_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
        loaded_range: DateRange::single(chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap()),
    };

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let file_path = page_file_path(
        &journal_key,
        "2026_02_15",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&file_path, "- content").unwrap();
    mark_file_loaded(&mut executor, &journal_key, &file_path);

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert!(executor.document.get_page(&journal_key).is_none());
    assert!(!file_path.exists());
}

#[test]
fn test_confirm_delete_page_keeps_journal_stream_context_and_scroll() {
    let mut document = Document::new();

    let older_key = PageKey::from_name("2026_02_14");
    document.get_or_create_page("2026_02_14".to_string());
    let older_block = document.create_block_with_text("older day");
    document.add_root_block_to_page(&older_key, older_block);

    let target_key = PageKey::from_name("2026_02_15");
    document.get_or_create_page("2026_02_15".to_string());
    let target_block = document.create_block_with_text("delete me");
    document.add_root_block_to_page(&target_key, target_block);

    let newer_key = PageKey::from_name("2026_02_16");
    document.get_or_create_page("2026_02_16".to_string());
    let newer_block = document.create_block_with_text("newer day");
    document.add_root_block_to_page(&newer_key, newer_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(target_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
        loaded_range: DateRange::new(
            chrono::NaiveDate::from_ymd_opt(2026, 2, 14).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2026, 2, 16).unwrap(),
        ),
    };
    executor.save_current_view_state(37);

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let file_path = page_file_path(
        &target_key,
        "2026_02_15",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&file_path, "- content").unwrap();
    mark_file_loaded(&mut executor, &target_key, &file_path);

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(37));
    assert!(executor.document.get_page(&target_key).is_none());
    assert!(!file_path.exists());
    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));

    let cursor_block = cursor_block_id(&executor);
    assert_eq!(cursor_block, older_block);
    assert_eq!(
        executor.stream_cursor_context(),
        &crate::core::view_mode::StreamCursorContext::MainContent
    );
}

#[test]
fn test_confirm_delete_page_uses_journal_host_page_in_backlinks_context() {
    let mut document = Document::new();

    let journal_key = PageKey::from_name("2026_02_15");
    document.get_or_create_page("2026_02_15".to_string());
    let journal_block = document.create_block_with_text("day content");
    document.add_root_block_to_page(&journal_key, journal_block);

    let source_key = PageKey::from_name("Source Page");
    document.get_or_create_page("Source Page".to_string());
    let source_block = document.create_block_with_text("[[2026_02_15]]");
    document.add_root_block_to_page(&source_key, source_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
        loaded_range: DateRange::single(chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap()),
    };
    executor.set_stream_cursor_context(crate::core::view_mode::StreamCursorContext::Backlinks {
        host_page_key: journal_key.clone(),
    });

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let journal_file = page_file_path(
        &journal_key,
        "2026_02_15",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    let source_file = page_file_path(
        &source_key,
        "Source Page",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&journal_file, "- day content").unwrap();
    mark_file_loaded(&mut executor, &journal_key, &journal_file);
    std::fs::write(&source_file, "- [[2026_02_15]]").unwrap();

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert!(executor.document.get_page(&journal_key).is_none());
    assert!(executor.document.get_page(&source_key).is_some());
    assert!(!journal_file.exists());
    assert!(source_file.exists());
}

#[test]
fn test_confirm_delete_page_failure_is_side_effect_safe() {
    let (mut executor, page_key, _block_id) = setup_executor_on_page("Delete Me");
    let roots_before = executor
        .document
        .get_page(&page_key)
        .expect("page should exist")
        .root_blocks
        .clone();

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(!result.success);
    let page_after = executor
        .document
        .get_page(&page_key)
        .expect("page should remain");
    assert_eq!(page_after.root_blocks, roots_before);
}

#[test]
fn test_delete_file_with_strategy_system_trash_auto_never_falls_back_to_hard_delete() {
    let temp = tempdir().unwrap();
    let file_path = temp.path().join("keep-me.md");
    std::fs::write(&file_path, "content").unwrap();

    let result = super::super::lifecycle::delete_file_with_strategy_and_trash(
        &file_path,
        &crate::core::config::DeleteStrategy::SystemTrashAuto,
        |_path| Err(io::Error::other("simulated trash failure")),
    );

    let error = result.expect_err("trash failure must be reported");
    assert!(error.trash_failed);
    assert!(error.cause.to_string().contains("simulated trash failure"));
    assert!(file_path.exists());
    assert_eq!(std::fs::read_to_string(&file_path).unwrap(), "content");
}

#[test]
fn test_delete_file_with_strategy_hard_delete_failure_is_not_a_trash_failure() {
    let temp = tempdir().unwrap();
    let dir_path = temp.path().join("not-a-file");
    std::fs::create_dir(&dir_path).unwrap();

    let error = super::super::lifecycle::delete_file_with_strategy_and_trash(
        &dir_path,
        &crate::core::config::DeleteStrategy::HardDelete,
        |_path| panic!("hard delete must not use the trash"),
    )
    .expect_err("removing a directory as a file must fail");

    assert!(!error.trash_failed);
    assert!(dir_path.exists());
}

#[test]
fn test_confirm_delete_page_with_failing_trash_keeps_file_and_state() {
    let (mut executor, page_key, block_id) = setup_executor_on_page("Delete Me");
    executor
        .link_index
        .borrow_mut()
        .register_page(page_key.clone(), "Delete Me".to_string());
    executor.link_index.borrow_mut().set_block_links(
        block_id,
        crate::core::index::BlockLinks::from_text("see [[Other]]", 0),
    );
    let persistence = crate::core::config::PersistenceConfig::default();
    assert_eq!(
        persistence.delete.strategy,
        crate::core::config::DeleteStrategy::SystemTrashAuto
    );
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());
    executor.set_trash_delete_for_test(|_path| Err(io::Error::other("simulated trash failure")));

    let file_path =
        page_file_path(&page_key, "Delete Me", workspace.path(), &persistence, true).unwrap();
    std::fs::write(&file_path, "- root").unwrap();
    mark_file_loaded(&mut executor, &page_key, &file_path);
    let roots_before = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .root_blocks
        .clone();
    let undo_before = executor.undo_stack_len();
    let redo_before = executor.redo_stack_len();

    let result = executor.execute(Command::ConfirmDeletePage);

    assert!(!result.success);
    assert_eq!(
        result.failure_reason,
        Some(crate::core::commands::types::CommandFailureReason::DeleteTrashFailed)
    );
    assert!(
        result
            .failure_cause
            .as_deref()
            .is_some_and(|cause| cause.contains("simulated trash failure"))
    );
    assert_eq!(std::fs::read_to_string(&file_path).unwrap(), "- root");
    let page_after = executor.document.get_page(&page_key).expect("page remains");
    assert_eq!(page_after.root_blocks, roots_before);
    assert!(executor.document.get_block(&block_id).is_some());
    assert!(
        executor
            .link_index
            .borrow()
            .get_block_links(&block_id)
            .is_some()
    );
    assert!(
        executor
            .link_index
            .borrow()
            .display_name_for_page_target(&page_key)
            .is_some()
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(executor.redo_stack_len(), redo_before);
}

#[test]
fn test_delete_file_with_strategy_hard_delete_removes_file_without_trash() {
    let temp = tempdir().unwrap();
    let file_path = temp.path().join("remove-me.md");
    std::fs::write(&file_path, "content").unwrap();

    let result = super::super::lifecycle::delete_file_with_strategy_and_trash(
        &file_path,
        &crate::core::config::DeleteStrategy::HardDelete,
        |_path| panic!("hard delete must not use the trash"),
    );

    assert!(result.is_ok());
    assert!(!file_path.exists());
}

#[test]
fn journal_stream_delete_reconciles_other_pane_target_and_history() {
    let mut document = Document::new();
    let deleted_key = PageKey::from_name("2026_02_15");
    document.get_or_create_page("2026_02_15".to_string());
    let deleted_block = document.create_block_with_text("deleted journal entry");
    document.add_root_block_to_page(&deleted_key, deleted_block);
    let surviving_key = PageKey::from_name("Surviving Page");
    document.get_or_create_page("Surviving Page".to_string());
    let surviving_block = document.create_block_with_text("survives");
    document.add_root_block_to_page(&surviving_key, surviving_block);

    let anchor = chrono::NaiveDate::from_ymd_opt(2026, 2, 15).unwrap();
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(deleted_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: anchor,
        loaded_range: DateRange::single(anchor),
    };
    executor.save_current_view_state(37);
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(deleted_key.clone()),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(surviving_key.clone()),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(deleted_key.clone()),
            })
            .success
    );
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 19;
    reference.state.source_reveal_block = Some(deleted_block);
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());
    let file_path = page_file_path(
        &deleted_key,
        "2026_02_15",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&file_path, "- deleted journal entry").unwrap();

    assert!(executor.execute(Command::ConfirmDeletePage).success);
    assert_eq!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date: anchor,
            loaded_range: DateRange::single(anchor),
        }
    );
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::JournalStream
    );
    assert_eq!(executor.pane_state.primary().state.scroll_top, 37);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(reference.state.scroll_top, 0);
    assert_eq!(reference.state.source_reveal_block, None);
    assert!(
        !reference
            .navigation_history
            .contains_single_page_target(&deleted_key)
    );
    assert!(
        !executor
            .navigation_history
            .contains_single_page_target(&deleted_key)
    );
}

#[test]
fn move_to_workspace_reconciles_inactive_pane_and_histories_for_root_and_linked_pages() {
    let workspace_root = tempdir().unwrap();
    let current_workspace = workspace_root.path().join("Source");
    let target_workspace = workspace_root.path().join("Target");
    std::fs::create_dir_all(current_workspace.join("pages")).unwrap();
    let (mut executor, root_key, _root_block) = setup_executor_on_page("Root");
    let linked_key = PageKey::from_name("Linked");
    executor.document.get_or_create_page("Linked".to_string());
    let linked_block = executor.document.create_block_with_text("linked source");
    executor
        .document
        .add_root_block_to_page(&linked_key, linked_block);
    let surviving_key = PageKey::from_name("Surviving");
    executor
        .document
        .get_or_create_page("Surviving".to_string());
    let surviving_block = executor.document.create_block_with_text("surviving source");
    executor
        .document
        .add_root_block_to_page(&surviving_key, surviving_block);
    let persistence = crate::core::config::PersistenceConfig::default();
    executor.set_persistence_context(current_workspace.clone(), persistence.clone());
    for (key, name, text) in [
        (&root_key, "Root", "- root source"),
        (&linked_key, "Linked", "- linked source"),
    ] {
        let path = page_file_path(key, name, &current_workspace, &persistence, true).unwrap();
        write_known_file(&mut executor, key, &path, text);
    }

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Surviving".to_string(),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Root".to_string(),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(linked_key.clone()),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(surviving_key.clone()),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(linked_key.clone()),
            })
            .success
    );
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 23;
    reference.state.source_reveal_block = Some(linked_block);
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    assert!(
        executor
            .execute(Command::ConfirmMovePageToWorkspace {
                target_workspace_path: target_workspace,
                target_workspace_creation_confirmed: true,
                keep_placeholder_page: false,
                linked_page_keys: vec![linked_key.clone()],
                placeholder_text: None,
            })
            .success
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(surviving_key.clone())
    );
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::SinglePage(surviving_key));
    assert_eq!(reference.state.scroll_top, 0);
    assert_eq!(reference.state.source_reveal_block, None);
    for deleted in [&root_key, &linked_key] {
        assert!(
            !reference
                .navigation_history
                .contains_single_page_target(deleted)
        );
        assert!(
            !executor
                .navigation_history
                .contains_single_page_target(deleted)
        );
    }
}

#[test]
fn test_delete_then_follow_journal_link_opens_empty_recreated_page() {
    let mut document = Document::new();

    let journal_key = PageKey::from_name("2026_02_14");
    document.get_or_create_page("2026_02_14".to_string());
    let journal_block = document.create_block_with_text("[[Target Page]]");
    document.add_root_block_to_page(&journal_key, journal_block);

    let target_key = PageKey::from_name("Target Page");
    document.get_or_create_page("Target Page".to_string());
    let target_block = document.create_block_with_text("original content");
    document.add_root_block_to_page(&target_key, target_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(journal_block, 2),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(journal_key.clone());

    let mut persistence = crate::core::config::PersistenceConfig::default();
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    let workspace = tempdir().unwrap();
    executor.set_persistence_context(workspace.path().to_path_buf(), persistence.clone());

    let target_file = page_file_path(
        &target_key,
        "Target Page",
        workspace.path(),
        &persistence,
        true,
    )
    .unwrap();
    std::fs::write(&target_file, "- original content").unwrap();
    mark_file_loaded(&mut executor, &target_key, &target_file);

    let first_follow = executor.execute(Command::FollowLink);
    assert!(first_follow.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    let delete_result = executor.execute(Command::ConfirmDeletePage);
    assert!(delete_result.success);
    assert!(executor.document.get_page(&target_key).is_none());
    assert!(!target_file.exists());

    executor.view_mode = ViewMode::single_page(journal_key.clone());
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(journal_block, 2),
        char_selection: None,
    };

    let second_follow = executor.execute(Command::FollowLink);
    assert!(second_follow.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    let recreated_page = executor
        .document
        .get_page(&target_key)
        .expect("target page should be recreated");
    assert_eq!(recreated_page.root_blocks.len(), 1);

    let recreated_block = recreated_page.root_blocks[0];
    let recreated_text = executor
        .document
        .get_block(&recreated_block)
        .expect("recreated page block should exist")
        .text
        .to_string();
    assert_eq!(recreated_text, "");
}

#[test]
fn test_confirm_rename_page_renames_mounted_file_and_rewrites_links() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::create_dir_all(mount_root.path().join("nested")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut document = Document::new();
    let mounted_page = Page::new_mounted(
        "Old Name".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("nested/Old Name.md"),
    );
    let mounted_key = mounted_page.key.clone();
    document.insert_page(mounted_page);
    let mounted_block = document.create_block_with_text("mounted content");
    document.add_root_block_to_page(&mounted_key, mounted_block);
    std::fs::write(
        mount_root.path().join("nested/Old Name.md"),
        "- mounted content",
    )
    .unwrap();

    let holder_key = document
        .get_or_create_page("Holder".to_string())
        .key
        .clone();
    let holder_block = document.create_block_with_text("ref [[Old Name]]");
    document.add_root_block_to_page(&holder_key, holder_block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(mounted_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(mounted_key.clone());
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );
    mark_file_loaded(
        &mut executor,
        &mounted_key,
        &mount_root.path().join("nested/Old Name.md"),
    );

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });
    assert!(result.success);

    assert!(!mount_root.path().join("nested/Old Name.md").exists());
    assert!(mount_root.path().join("nested/New Name.md").exists());
    assert_eq!(
        executor
            .document
            .get_block(&holder_block)
            .unwrap()
            .text_content(),
        "ref [[New Name]]"
    );
}

#[test]
fn test_confirm_rename_page_rejects_existing_unloaded_mounted_target_file() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::create_dir_all(mount_root.path().join("nested")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut document = Document::new();
    let mounted_page = Page::new_mounted(
        "Old Name".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("nested/Old Name.md"),
    );
    let mounted_key = mounted_page.key.clone();
    document.insert_page(mounted_page);
    let mounted_block = document.create_block_with_text("mounted content");
    document.add_root_block_to_page(&mounted_key, mounted_block);

    let source_file = mount_root.path().join("nested/Old Name.md");
    let colliding_target = mount_root.path().join("nested/New Name.md");
    std::fs::write(&source_file, "- mounted content").unwrap();
    std::fs::write(&colliding_target, "- existing skipped file").unwrap();

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(mounted_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(mounted_key.clone());
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    });

    assert!(!result.success);
    assert!(executor.document.get_page(&mounted_key).is_some());
    assert_eq!(executor.view_mode, ViewMode::single_page(mounted_key));
    assert!(source_file.exists());
    assert!(colliding_target.exists());
}

#[test]
fn test_confirm_rename_page_allows_mounted_date_like_page() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut document = Document::new();
    let mounted_page = Page::new_mounted(
        "2026_05_05".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("2026_05_05.md"),
    );
    let mounted_key = mounted_page.key.clone();
    document.insert_page(mounted_page);
    let mounted_block = document.create_block_with_text("mounted content");
    document.add_root_block_to_page(&mounted_key, mounted_block);
    std::fs::write(mount_root.path().join("2026_05_05.md"), "- mounted content").unwrap();

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(mounted_block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(mounted_key.clone());
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    mark_file_loaded(
        &mut executor,
        &mounted_key,
        &mount_root.path().join("2026_05_05.md"),
    );

    let result = executor.execute(Command::ConfirmRenamePage {
        new_name: "Mounted Date Renamed".to_string(),
    });
    assert!(result.success);
    assert!(!mount_root.path().join("2026_05_05.md").exists());
    assert!(mount_root.path().join("Mounted Date Renamed.md").exists());
}

#[test]
fn test_confirm_delete_page_deletes_mounted_file() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut document = Document::new();
    let mounted_page = Page::new_mounted(
        "Mounted Delete".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("Mounted Delete.md"),
    );
    let page_key = mounted_page.key.clone();
    document.insert_page(mounted_page);
    let block = document.create_block_with_text("content");
    document.add_root_block_to_page(&page_key, block);
    std::fs::write(mount_root.path().join("Mounted Delete.md"), "- content").unwrap();

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );
    // Never touch the developer's real system trash from tests.
    executor.set_trash_delete_for_test(|path| std::fs::remove_file(path));
    mark_file_loaded(
        &mut executor,
        &page_key,
        &mount_root.path().join("Mounted Delete.md"),
    );

    let result = executor.execute(Command::ConfirmDeletePage);
    assert!(result.success);
    assert!(executor.document.get_page(&page_key).is_none());
    assert!(!mount_root.path().join("Mounted Delete.md").exists());
}

#[test]
fn test_confirm_move_page_to_workspace_rejects_mounted_root_page() {
    let workspace = tempdir().unwrap();
    let mount_root = tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();

    let mut document = Document::new();
    let mounted_page = Page::new_mounted(
        "Mounted Move".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("Mounted Move.md"),
    );
    let page_key = mounted_page.key.clone();
    document.insert_page(mounted_page);
    let block = document.create_block_with_text("content");
    document.add_root_block_to_page(&page_key, block);

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key);
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    let target_workspace = workspace.path().join("target");
    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path: target_workspace,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });
    assert!(!result.success);
}

/// Rename, delete and move the page `name` of the loaded workspace, whose
/// drive has left the empty folder `left_behind`.
fn assert_lifecycle_fails_on_disconnected_drive(
    workspace: &std::path::Path,
    name: &str,
    left_behind: &std::path::Path,
    disconnect: impl FnOnce(),
) {
    let config = crate::core::config::AppConfig::default();
    let document = crate::core::persistence::load_document(workspace, &config).unwrap();
    let page_key = PageKey::from_name(name);
    let block = document.get_page(&page_key).unwrap().root_blocks[0];
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.set_persistence_context(workspace.to_path_buf(), config.persistence.clone());
    executor.set_trash_delete_for_test(|_| panic!("no file may be touched"));
    disconnect();

    let target = tempdir().unwrap();
    let target_workspace = target.path().join("target");
    let commands = [
        Command::ConfirmRenamePage {
            new_name: "Renamed".to_string(),
        },
        Command::ConfirmDeletePage,
        Command::ConfirmMovePageToWorkspace {
            target_workspace_path: target_workspace.clone(),
            target_workspace_creation_confirmed: true,
            keep_placeholder_page: false,
            linked_page_keys: Vec::new(),
            placeholder_text: None,
        },
    ];
    for command in commands {
        let delete = matches!(command, Command::ConfirmDeletePage);

        let result = executor.execute(command);

        assert!(!result.success);
        if delete {
            let cause = result.failure_cause.unwrap();
            assert!(cause.contains("disconnected"), "{cause}");
        }
        let page = executor.document.get_page(&page_key).unwrap();
        assert_eq!(page.display_name, name);
        assert_eq!(page.root_blocks, [block]);
        assert_eq!(
            executor.document.get_block(&block).unwrap().text_content(),
            "text"
        );
        assert_eq!(std::fs::read_dir(left_behind).unwrap().count(), 0);
        assert!(!target_workspace.exists());
    }
}

#[test]
fn test_lifecycle_commands_fail_on_disconnected_workspace() {
    let root = tempdir().unwrap();
    let workspace = root.path().join("ws");
    std::fs::create_dir_all(workspace.join("pages")).unwrap();
    std::fs::write(workspace.join("pages/Page.md"), "- text\n").unwrap();

    assert_lifecycle_fails_on_disconnected_drive(&workspace, "Page", &workspace, || {
        std::fs::rename(&workspace, root.path().join("away")).unwrap();
        std::fs::create_dir(&workspace).unwrap();
    });
}

#[test]
fn test_lifecycle_commands_fail_on_disconnected_mount() {
    let root = tempdir().unwrap();
    // Mount paths are compared as resolved.
    let base = std::fs::canonicalize(root.path()).unwrap();
    let workspace = base.join("ws");
    let drive = base.join("drive");
    std::fs::create_dir_all(workspace.join(".sinota")).unwrap();
    std::fs::create_dir_all(drive.join("sub")).unwrap();
    std::fs::write(
        workspace.join(".sinota/mounts.toml"),
        "[mounts.kb]\npath = \"../drive\"\n",
    )
    .unwrap();
    std::fs::write(drive.join("sub/Page.md"), "- text\n").unwrap();

    assert_lifecycle_fails_on_disconnected_drive(&workspace, "Page", &drive, || {
        std::fs::rename(&drive, base.join("away")).unwrap();
        std::fs::create_dir(&drive).unwrap();
    });
}

/// Move the local page "Move" into the mount folder `drive`, after `prepare`
/// has changed it. The workspace and the folder are kept by the result.
fn move_into_mount(
    drive_files: &[&str],
    prepare: impl FnOnce(&std::path::Path),
) -> (tempfile::TempDir, std::path::PathBuf, CommandResult) {
    move_with_mount(drive_files, |drive| {
        prepare(drive);
        drive.to_path_buf()
    })
}

/// Like [`move_into_mount`], with the target returned by `prepare`.
fn move_with_mount(
    drive_files: &[&str],
    prepare: impl FnOnce(&std::path::Path) -> std::path::PathBuf,
) -> (tempfile::TempDir, std::path::PathBuf, CommandResult) {
    let root = tempdir().unwrap();
    // Mount paths are compared as resolved.
    let base = std::fs::canonicalize(root.path()).unwrap();
    let workspace = base.join("ws");
    let drive = base.join("drive");
    std::fs::create_dir_all(workspace.join(".sinota")).unwrap();
    std::fs::create_dir_all(workspace.join("pages")).unwrap();
    std::fs::create_dir_all(&drive).unwrap();
    std::fs::write(
        workspace.join(".sinota/mounts.toml"),
        "[mounts.kb]\npath = \"../drive\"\n",
    )
    .unwrap();
    std::fs::write(workspace.join("pages/Move.md"), "- text\n").unwrap();
    for name in drive_files {
        std::fs::write(drive.join(name), "- other\n").unwrap();
    }
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.document = crate::core::persistence::load_document(&workspace, &config).unwrap();
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Move"));
    executor.set_persistence_context(workspace, config.persistence.clone());
    let target_workspace_path = prepare(&drive);

    let result = executor.execute(Command::ConfirmMovePageToWorkspace {
        target_workspace_path,
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    });
    (root, drive, result)
}

#[test]
fn test_move_into_a_disconnected_mount_fails() {
    for leave_empty in [true, false] {
        let (root, drive, result) = move_into_mount(&["Other.md"], |drive| {
            std::fs::remove_file(drive.join("Other.md")).unwrap();
            if !leave_empty {
                std::fs::remove_dir(drive).unwrap();
            }
        });

        assert!(!result.success, "{leave_empty}");
        assert!(root.path().join("ws/pages/Move.md").is_file());
        if leave_empty {
            assert_eq!(std::fs::read_dir(&drive).unwrap().count(), 0);
        } else {
            assert!(!drive.exists());
        }
    }
}

fn assert_move_refused(result: &CommandResult, root: &std::path::Path, drive: &std::path::Path) {
    assert!(!result.success);
    assert_eq!(
        result.failure_reason,
        Some(crate::core::commands::types::CommandFailureReason::MoveTargetDisconnected)
    );
    assert_eq!(result.failure_cause, Some(drive.display().to_string()));
    assert_eq!(
        std::fs::read_to_string(root.join("ws/pages/Move.md")).unwrap(),
        "- text\n"
    );
}

#[test]
fn test_move_below_a_disconnected_mount_fails() {
    for leave_empty in [true, false] {
        let (root, drive, result) = move_with_mount(&["Other.md"], |drive| {
            std::fs::remove_file(drive.join("Other.md")).unwrap();
            if !leave_empty {
                std::fs::remove_dir(drive).unwrap();
            }
            drive.join("sub/deeper")
        });

        assert_move_refused(&result, root.path(), &drive);
        assert!(!drive.join("sub").exists(), "{leave_empty}");
    }
}

#[cfg(unix)]
#[test]
fn test_move_into_a_disconnected_mount_through_a_link_fails() {
    // A link above the missing folder, and a link to the missing folder itself.
    for (link_to, below) in [("", "drive"), ("drive", "")] {
        let (root, drive, result) = move_with_mount(&["Other.md"], |drive| {
            std::fs::remove_file(drive.join("Other.md")).unwrap();
            std::fs::remove_dir(drive).unwrap();
            let base = drive.parent().unwrap();
            let link = base.join("link");
            std::os::unix::fs::symlink(base.join(link_to), &link).unwrap();
            if below.is_empty() {
                link
            } else {
                link.join(below)
            }
        });

        assert_move_refused(&result, root.path(), &drive);
        assert!(!drive.exists(), "{link_to}");
    }
}

#[test]
fn test_move_into_a_connected_or_new_mount_succeeds() {
    for files in [&["Other.md"][..], &[]] {
        let (_root, drive, result) = move_into_mount(files, |_| {});

        assert!(result.success, "{files:?}");
        assert!(drive.join("pages/Move.md").is_file(), "{files:?}");
    }
}
