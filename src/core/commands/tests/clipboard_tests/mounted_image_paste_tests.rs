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
