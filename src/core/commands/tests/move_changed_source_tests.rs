//! Moving a page to another workspace keeps a file which was changed outside
//! Sinota (`spec/96-file-reload.md` §4.3).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use super::{
    DeletedSource, MoveToWorkspacePlan, MoveWorkspaceAssetPlan, MoveWorkspaceAssetTransfer,
    build_move_to_workspace_plan, delete_move_asset_sources, delete_move_sources,
    write_move_asset_targets, write_move_targets,
};
use crate::core::commands::types::CommandFailureReason;
use crate::core::commands::{Command, CommandExecutor, CommandResult};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::core::view_mode::ViewMode;

/// Workspace with the pages "Root", which is shown and moved, and "Linked".
struct Fixture {
    folder: tempfile::TempDir,
    executor: CommandExecutor,
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let workspace = folder.path().join("source");
        std::fs::create_dir_all(workspace.join("pages")).unwrap();
        for name in ["Root", "Linked"] {
            let file = workspace.join(format!("pages/{name}.md"));
            std::fs::write(file, format!("- {name}\n")).unwrap();
        }
        let config = AppConfig::default();
        let document = load_document(&workspace, &config).unwrap();
        let root = PageKey::from_name("Root");
        let block = document.get_page(&root).unwrap().root_blocks[0];
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(block, 0),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        executor.set_persistence_context(workspace, config.persistence);
        executor.view_mode = ViewMode::single_page(root);
        Fixture { folder, executor }
    }

    fn source(&self, name: &str) -> PathBuf {
        self.folder.path().join(format!("source/pages/{name}.md"))
    }

    fn target(&self) -> PathBuf {
        self.folder.path().join("target")
    }

    fn write(&self, name: &str, content: &str) {
        std::fs::write(self.source(name), content).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.source(name)).unwrap()
    }

    /// Turn a page into one which was never saved.
    fn forget_base(&mut self, name: &str) {
        let page = self
            .executor
            .document
            .get_page_mut(&PageKey::from_name(name));
        let page = page.unwrap();
        page.file_signature = None;
        page.last_local_save_signature = None;
        page.dirty = true;
    }

    fn edit(&mut self, name: &str) {
        let key = PageKey::from_name(name);
        let document = &mut self.executor.document;
        let block = document.get_page(&key).unwrap().root_blocks[0];
        let block = document.get_block_mut(&block).unwrap();
        block.insert_text(0, "unsaved ");
        document.mark_page_dirty(&key);
    }

    fn move_pages(&mut self, placeholder: bool) -> CommandResult {
        let target_workspace_path = self.target();
        self.executor.execute(Command::ConfirmMovePageToWorkspace {
            target_workspace_path,
            target_workspace_creation_confirmed: true,
            keep_placeholder_page: placeholder,
            linked_page_keys: vec![PageKey::from_name("Linked")],
            placeholder_text: placeholder.then(|| "moved".to_string()),
        })
    }

    /// Plan the move of both pages and write their targets.
    fn written_targets(&self) -> (MoveToWorkspacePlan, MoveWorkspaceAssetPlan) {
        let pages = build_move_to_workspace_plan(
            &self.executor.document,
            &self.folder.path().join("source"),
            &self.target(),
            &AppConfig::default().persistence,
            &PageKey::from_name("Root"),
            &[PageKey::from_name("Linked")],
        )
        .unwrap();
        write_move_targets(&pages).unwrap();
        let assets = MoveWorkspaceAssetPlan {
            transfers: Vec::new(),
            delete_source_paths: Vec::new(),
        };
        (pages, assets)
    }

    fn undo_move(
        &mut self,
        pages: &MoveToWorkspacePlan,
        assets: &MoveWorkspaceAssetPlan,
        deleted: &[DeletedSource],
    ) {
        let workspace = self.folder.path().join("source");
        self.executor.undo_move(&workspace, pages, assets, deleted);
    }

    fn text(&self, name: &str) -> String {
        let document = &self.executor.document;
        let page = document.get_page(&PageKey::from_name(name)).unwrap();
        let block = document.get_block(&page.root_blocks[0]).unwrap();
        block.text_content().to_string()
    }
}

#[test]
fn a_file_changed_outside_prevents_the_move() {
    for changed in ["Root", "Linked"] {
        for placeholder in [false, true] {
            for (dirty, never_saved) in [(false, false), (true, false), (true, true)] {
                let label = format!("{changed}, {placeholder}, {dirty}, {never_saved}");
                let mut fixture = Fixture::new();
                if dirty {
                    fixture.edit(changed);
                }
                if never_saved {
                    fixture.forget_base(changed);
                }
                fixture.write(changed, "- external\n");
                let text = fixture.text(changed);

                let result = fixture.move_pages(placeholder);

                assert!(!result.success, "{label}");
                let reason = Some(CommandFailureReason::MoveSourceChanged);
                assert_eq!(result.failure_reason, reason, "{label}");
                assert_eq!(result.failure_cause.as_deref(), Some(changed), "{label}");
                assert_eq!(fixture.read(changed), "- external\n", "{label}");
                assert_eq!(fixture.text(changed), text, "{label}");
                for name in ["Root", "Linked"] {
                    assert!(fixture.source(name).exists(), "{label}: {name}");
                }
                assert!(!fixture.target().exists(), "{label}");
            }
        }
    }
}

#[test]
fn an_unchanged_file_is_moved_with_the_unsaved_text() {
    for placeholder in [false, true] {
        let mut fixture = Fixture::new();
        fixture.edit("Root");

        assert!(fixture.move_pages(placeholder).success);

        let moved = |name: &str| {
            let file = fixture.target().join(format!("pages/{name}.md"));
            std::fs::read_to_string(file).unwrap()
        };
        assert_eq!(moved("Root"), "- unsaved Root\n");
        assert_eq!(moved("Linked"), "- Linked\n");
        assert!(!fixture.source("Linked").exists());
        if placeholder {
            assert_eq!(fixture.read("Root"), "- moved\n");
        } else {
            assert!(!fixture.source("Root").exists());
        }
    }
}

#[test]
fn a_file_holding_the_text_of_a_never_saved_page_is_moved() {
    let mut fixture = Fixture::new();
    fixture.forget_base("Root");

    assert!(fixture.move_pages(false).success);

    assert!(!fixture.source("Root").exists());
    assert!(fixture.target().join("pages/Root.md").exists());
}

#[test]
fn a_page_whose_file_is_gone_is_moved() {
    let mut fixture = Fixture::new();
    std::fs::remove_file(fixture.source("Root")).unwrap();

    assert!(fixture.move_pages(false).success);

    assert!(fixture.target().join("pages/Root.md").exists());
}

#[test]
fn a_file_which_cannot_be_read_prevents_the_move() {
    for unreadable in ["Root", "Linked"] {
        for placeholder in [false, true] {
            let mut fixture = Fixture::new();
            // A folder in its place, as a file without read permission is
            // readable for root.
            std::fs::remove_file(fixture.source(unreadable)).unwrap();
            std::fs::create_dir(fixture.source(unreadable)).unwrap();

            let result = fixture.move_pages(placeholder);

            let reason = Some(CommandFailureReason::MoveSourceChanged);
            assert_eq!(result.failure_reason, reason, "{unreadable}");
            assert_eq!(result.failure_cause.as_deref(), Some(unreadable));
            for name in ["Root", "Linked"] {
                assert!(fixture.source(name).exists(), "{unreadable}: {name}");
            }
            assert!(!fixture.target().exists(), "{unreadable}");
        }
    }
}

/// The files are compared again when they are deleted, and those deleted before
/// get their former content back instead of the unsaved text.
#[test]
fn a_change_while_the_files_are_deleted_restores_the_others() {
    let mut fixture = Fixture::new();
    fixture.edit("Root");
    let (pages, assets) = fixture.written_targets();
    fixture.write("Linked", "- external\n");
    let document = &fixture.executor.document;

    let mut deleted = Vec::new();
    let result = delete_move_sources(document, &pages.all_pages, &mut deleted);
    assert_eq!(result.unwrap_err(), Some(PageKey::from_name("Linked")));
    fixture.undo_move(&pages, &assets, &deleted);

    assert_eq!(fixture.read("Root"), "- Root\n");
    assert_eq!(fixture.read("Linked"), "- external\n");
    assert!(!fixture.target().join("pages/Root.md").exists());
    assert!(!fixture.target().join("pages/Linked.md").exists());
}

#[test]
fn a_change_before_the_placeholder_is_written_is_kept() {
    let mut fixture = Fixture::new();
    fixture.write("Root", "- external\n");
    let source = fixture.source("Root");

    let result = fixture.executor.replace_current_page_with_placeholder(
        &PageKey::from_name("Root"),
        &source,
        "moved".to_string(),
    );

    assert!(result.is_err());
    assert_eq!(fixture.read("Root"), "- external\n");
}

#[test]
fn a_failed_placeholder_restores_the_linked_pages() {
    let mut fixture = Fixture::new();
    fixture.edit("Linked");
    // A new page whose file cannot be written.
    fixture.forget_base("Root");
    std::fs::remove_file(fixture.source("Root")).unwrap();
    std::fs::create_dir(fixture.source("Root")).unwrap();

    let result = fixture.move_pages(true);

    assert!(!result.success);
    assert_eq!(result.failure_reason, None);
    assert_eq!(fixture.read("Linked"), "- Linked\n");
    assert_eq!(fixture.text("Linked"), "unsaved Linked");
    assert_eq!(fixture.text("Root"), "Root");
    assert!(!fixture.target().join("pages/Root.md").exists());
    assert!(!fixture.target().join("pages/Linked.md").exists());
}

/// Another program saves one image after both were copied.
#[test]
fn an_image_changed_during_the_move_stays() {
    let mut fixture = Fixture::new();
    let source = fixture.folder.path().join("source");
    let (pages, _) = fixture.written_targets();
    let transfers = ["first.png", "second.png"].map(|name| {
        std::fs::write(source.join(name), "image").unwrap();
        MoveWorkspaceAssetTransfer {
            source_path: source.join(name),
            target_path: fixture.target().join("assets").join(name),
        }
    });
    let assets = MoveWorkspaceAssetPlan {
        delete_source_paths: transfers.iter().map(|t| t.source_path.clone()).collect(),
        transfers: transfers.to_vec(),
    };
    write_move_asset_targets(&assets).unwrap();
    std::fs::write(source.join("second.png"), "newer").unwrap();

    assert!(delete_move_asset_sources(&assets).is_err());
    assert!(!source.join("first.png").exists());
    fixture.undo_move(&pages, &assets, &[]);

    let read = |name| std::fs::read_to_string(source.join(name)).unwrap();
    assert_eq!(read("first.png"), "image");
    assert_eq!(read("second.png"), "newer");
    let left = std::fs::read_dir(fixture.target().join("assets")).unwrap();
    assert_eq!(left.count(), 0);
}

#[cfg(unix)]
#[test]
fn a_copied_image_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let (source, target) = (folder.path().join("a.png"), folder.path().join("b.png"));
    std::fs::write(&source, "image").unwrap();
    std::fs::set_permissions(&source, PermissionsExt::from_mode(0o440)).unwrap();

    super::copy_asset(&source, &target).unwrap();

    let mode = std::fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o440);
}

/// The target stays only if its source cannot be restored, because the drive was
/// disconnected during the move. An unmounted drive can leave an empty folder.
#[test]
fn a_target_is_removed_once_its_source_is_back() {
    for (connected, folder_left) in [(true, true), (false, true), (false, false)] {
        let label = format!("{connected}, {folder_left}");
        let mut fixture = Fixture::new();
        let source = fixture.folder.path().join("source");
        std::fs::write(source.join("image.png"), "image").unwrap();
        let (pages, _) = fixture.written_targets();
        let transfer = MoveWorkspaceAssetTransfer {
            source_path: source.join("image.png"),
            target_path: fixture.target().join("image.png"),
        };
        let assets = MoveWorkspaceAssetPlan {
            delete_source_paths: vec![transfer.source_path.clone()],
            transfers: vec![transfer],
        };
        write_move_asset_targets(&assets).unwrap();
        delete_move_asset_sources(&assets).unwrap();
        let document = &fixture.executor.document;
        let mut deleted = Vec::new();
        delete_move_sources(document, &pages.all_pages[..1], &mut deleted).unwrap();
        assert!(!source.join("pages/Root.md").exists(), "{label}");
        if !connected {
            std::fs::remove_dir_all(&source).unwrap();
        }
        if !connected && folder_left {
            std::fs::create_dir(&source).unwrap();
        }

        fixture.undo_move(&pages, &assets, &deleted);

        let read = |folder: &PathBuf, name| std::fs::read_to_string(folder.join(name)).ok();
        for (name, content) in [("pages/Root.md", "- Root\n"), ("image.png", "image")] {
            let there = Some(content.to_string());
            let [at_source, at_target] = [read(&source, name), read(&fixture.target(), name)];
            let expected = if connected {
                (there, None)
            } else {
                (None, there)
            };
            assert_eq!((at_source, at_target), expected, "{label}: {name}");
        }
        // Its file was not deleted, so the copy is not needed.
        assert_eq!(read(&fixture.target(), "pages/Linked.md"), None, "{label}");
        if !connected {
            assert_eq!(source.exists(), folder_left, "{label}");
        }
        let document = &fixture.executor.document;
        let dirty = |name: &str| document.get_page(&PageKey::from_name(name)).unwrap().dirty;
        assert_eq!(dirty("Root"), !connected, "{label}");
        assert!(!dirty("Linked"), "{label}");
    }
}

#[test]
fn a_file_written_again_during_the_move_is_kept() {
    let mut fixture = Fixture::new();
    let (pages, assets) = fixture.written_targets();
    let mut deleted = Vec::new();
    let document = &fixture.executor.document;
    delete_move_sources(document, &pages.all_pages, &mut deleted).unwrap();
    fixture.write("Root", "- external\n");

    fixture.undo_move(&pages, &assets, &deleted);

    assert_eq!(fixture.read("Root"), "- external\n");
    assert_eq!(fixture.read("Linked"), "- Linked\n");
}
