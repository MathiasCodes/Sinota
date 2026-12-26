//! The dialog tells which page prevents the move to another workspace
//! (`spec/96-file-reload.md` §4.3).

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::ui::input::NormalizedKey;
use crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogHint;

#[test]
fn a_changed_file_keeps_the_dialog_open_and_is_named() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = folder.path().join("source");
    std::fs::create_dir_all(workspace.join("pages")).unwrap();
    let source = workspace.join("pages/Plan.md");
    std::fs::write(&source, "- original\n").unwrap();

    let config = AppConfig::default();
    let document = load_document(&workspace, &config).unwrap();
    let page = PageKey::from_name("Plan");
    let block = document.get_page(&page).unwrap().root_blocks[0];
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_persistence_context(workspace.clone(), config.persistence.clone());
    executor.view_mode = ViewMode::single_page(page);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), &workspace, &executor);
    std::fs::write(&source, "- external\n").unwrap();

    let pages_directory = &config.persistence.pages_directory;
    let target = folder.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let mut workspace_state = WorkspaceState::default();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    move_page_dialog.open("Plan".to_string(), workspace.clone(), pages_directory, &[]);
    move_page_dialog.set_input(target.display().to_string(), pages_directory, "Plan");
    let mut quick_open = QuickOpenState::new(20);
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut pending_workspace_switch = None;
    let mut should_quit = false;
    let workspace_state_path = folder.path().join("workspaces.toml");
    let mut context = DialogDispatchContext {
        executor: &mut executor,
        config: &config,
        runtime_state: &mut runtime_state,
        workspace_state: &mut workspace_state,
        quick_open: &mut quick_open,
        workspace_dir: &workspace,
        workspace_state_path: &workspace_state_path,
        rename_page_dialog: &mut rename_page_dialog,
        delete_page_dialog: &mut delete_page_dialog,
        move_page_dialog: &mut move_page_dialog,
        workspace_switcher: &mut workspace_switcher,
        pending_workspace_switch: &mut pending_workspace_switch,
        should_quit: &mut should_quit,
    };

    let enter = NormalizedKey::bare(NormalizedKeyCode::Enter);
    assert!(dispatch_dialog_key_event(&enter, &mut context));

    assert!(move_page_dialog.is_open());
    let named = MovePageToWorkspaceDialogHint::SourceChanged("Plan".to_string());
    assert_eq!(move_page_dialog.hint, Some(named));
    assert_eq!(std::fs::read_to_string(&source).unwrap(), "- external\n");
    assert!(!target.join("pages/Plan.md").exists());
}
