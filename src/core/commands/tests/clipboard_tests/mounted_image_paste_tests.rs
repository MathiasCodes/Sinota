use super::*;
use crate::core::document::{Page, PageKey};

#[test]
fn paste_image_on_mounted_page_writes_to_mount_assets_and_inserts_relative_link() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    let page = Page::new_mounted(
        "Mounted".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("Mounted.md"),
    );
    let page_key = PageKey::from_name("Mounted");
    executor.document.insert_page(page);
    let block_id = executor.document.create_block_with_text("");
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState {
        image: Some(ClipboardImageData {
            bytes: vec![255, 0, 0, 255],
            width: 1,
            height: 1,
        }),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    let inserted = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(inserted.starts_with("![image](assets/pasted-"));
    assert!(inserted.ends_with(".png)"));

    let assets_dir = mount_root.path().join("assets");
    assert!(
        assets_dir.is_dir(),
        "mount assets directory should be created"
    );
    let mut entries = std::fs::read_dir(&assets_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1, "exactly one pasted image expected");
    let saved = entries.pop().unwrap();
    assert_eq!(saved.extension().and_then(|v| v.to_str()), Some("png"));
    assert!(executor.status_alert().is_none());

    clear_test_backend();
}

#[test]
fn paste_image_on_local_page_stays_in_workspace_assets_even_with_mounts() {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );

    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();
    executor.set_persistence_context(
        workspace.path().to_path_buf(),
        crate::core::config::PersistenceConfig::default(),
    );

    let page_key = PageKey::from_name("Local");
    executor.document.get_or_create_page("Local".to_string());
    let block_id = executor.document.create_block_with_text("");
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    set_cursor(&mut executor, block_id, 0);

    let state = Rc::new(RefCell::new(ClipboardState {
        image: Some(ClipboardImageData {
            bytes: vec![255, 0, 0, 255],
            width: 1,
            height: 1,
        }),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    assert!(result.success);
    let inserted = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(inserted.starts_with("![image](assets/pasted-"));
    assert!(inserted.ends_with(".png)"));

    assert!(workspace.path().join("assets").is_dir());
    assert!(!mount_root.path().join("assets").is_dir());

    clear_test_backend();
}

/// Paste into the loaded page "Page", whose drive has left `left_behind` empty.
fn assert_paste_fails_on_disconnected_drive(
    workspace: &std::path::Path,
    left_behind: &std::path::Path,
    disconnect: impl FnOnce(),
) {
    let config = crate::core::config::AppConfig::default();
    let mut executor = CommandExecutor::new(
        Rc::new(RefCell::new(LinkIndex::new())),
        config.editor.coalesce_window_ms,
    );
    executor.document = crate::core::persistence::load_document(workspace, &config).unwrap();
    executor.set_persistence_context(workspace.to_path_buf(), config.persistence.clone());
    let page_key = PageKey::from_name("Page");
    let block_id = executor.document.get_page(&page_key).unwrap().root_blocks[0];
    set_cursor(&mut executor, block_id, 0);
    disconnect();

    let state = Rc::new(RefCell::new(ClipboardState {
        image: Some(ClipboardImageData {
            bytes: vec![255, 0, 0, 255],
            width: 1,
            height: 1,
        }),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    let result = executor.execute(Command::PasteFromClipboard);
    clear_test_backend();

    assert!(result.success);
    let alert = &executor.status_alert().unwrap().message;
    assert!(alert.contains("Failed to save image"), "{alert}");
    assert!(
        alert.contains(&left_behind.display().to_string()),
        "{alert}"
    );
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "text");
    assert!(!executor.document.get_page(&page_key).unwrap().dirty);
    assert_eq!(std::fs::read_dir(left_behind).unwrap().count(), 0);
}

#[test]
fn paste_image_on_page_of_a_disconnected_mount_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    // Mount paths are compared as resolved.
    let base = std::fs::canonicalize(root.path()).unwrap();
    let workspace = base.join("ws");
    let drive = base.join("drive");
    std::fs::create_dir_all(workspace.join(".sinota")).unwrap();
    std::fs::create_dir_all(&drive).unwrap();
    std::fs::write(
        workspace.join(".sinota/mounts.toml"),
        "[mounts.kb]\npath = \"../drive\"\n",
    )
    .unwrap();
    std::fs::write(drive.join("Page.md"), "- text\n").unwrap();

    assert_paste_fails_on_disconnected_drive(&workspace, &drive, || {
        std::fs::rename(&drive, base.join("away")).unwrap();
        std::fs::create_dir(&drive).unwrap();
    });
}

#[test]
fn paste_image_on_page_of_a_disconnected_workspace_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("ws");
    std::fs::create_dir_all(workspace.join("pages")).unwrap();
    std::fs::write(workspace.join("pages/Page.md"), "- text\n").unwrap();

    assert_paste_fails_on_disconnected_drive(&workspace, &workspace, || {
        std::fs::rename(&workspace, root.path().join("away")).unwrap();
        std::fs::create_dir(&workspace).unwrap();
    });
}
