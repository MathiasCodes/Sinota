//! Confirming the rename dialog finishes a running autosave first
//! (`spec/95-persistence.md` §7.3).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::*;
use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::ui::input::NormalizedKey;

fn replace_text(executor: &mut CommandExecutor, block: BlockId, page: &str, text: &str) {
    let block_mut = executor.document.get_block_mut(&block).unwrap();
    let len = block_mut.text_len_bytes();
    block_mut.delete_text(0, len);
    block_mut.insert_text(0, text);
    executor.document.mark_page_dirty(&PageKey::from_name(page));
}

#[test]
fn rename_confirmed_during_an_autosave_leaves_no_old_file_and_no_conflict() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("Foo.md"), "- original\n").unwrap();

    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let document = load_document(workspace.path(), &config).unwrap();
    let page = PageKey::from_name("Foo");
    let block = document.get_page(&page).unwrap().root_blocks[0];
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 0),
        link_index,
        1000,
    );
    executor.set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
    executor.view_mode = ViewMode::single_page(page.clone());
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);

    replace_text(&mut executor, block, "Foo", "autosaved");
    maybe_schedule_autosave(&config, workspace.path(), &mut executor, &mut runtime_state);
    // The worker has written the file, but its completion is not applied yet.
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(pages.join("Foo.md")).unwrap() != "- autosaved\n" {
        assert!(Instant::now() < deadline, "autosave did not write the page");
        std::thread::sleep(Duration::from_millis(5));
    }
    replace_text(&mut executor, block, "Foo", "edited afterwards");

    let mut workspace_state = WorkspaceState::default();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut quick_open = QuickOpenState::new(20);
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut pending_workspace_switch = None;
    let mut should_quit = false;
    let workspace_state_path = workspace.path().join("workspaces.toml");
    rename_page_dialog.open(page, "Foo".to_string(), &executor.document);
    let mut context = DialogDispatchContext {
        executor: &mut executor,
        config: &config,
        runtime_state: &mut runtime_state,
        workspace_state: &mut workspace_state,
        quick_open: &mut quick_open,
        workspace_dir: workspace.path(),
        workspace_state_path: &workspace_state_path,
        rename_page_dialog: &mut rename_page_dialog,
        delete_page_dialog: &mut delete_page_dialog,
        move_page_dialog: &mut move_page_dialog,
        workspace_switcher: &mut workspace_switcher,
        pending_workspace_switch: &mut pending_workspace_switch,
        should_quit: &mut should_quit,
    };
    let keymap = Keymap::arrow_first();
    let backspace = NormalizedKey::bare(NormalizedKeyCode::Backspace);
    let typed = "Bar"
        .chars()
        .map(|c| NormalizedKey::bare(NormalizedKeyCode::Char(c)));
    let keys = std::iter::repeat_n(backspace, "Foo".len())
        .chain(typed)
        .chain([NormalizedKey::bare(NormalizedKeyCode::Enter)]);
    for key in keys {
        assert!(dispatch_dialog_key_event_with_keymap(
            &key,
            &keymap,
            &mut context,
        ));
    }
    assert!(!context.rename_page_dialog.is_open());
    assert!(!pages.join("Foo.md").exists());

    maybe_schedule_autosave(&config, workspace.path(), &mut executor, &mut runtime_state);
    flush_autosave_pipeline(&config, &mut executor, &mut runtime_state, None);

    assert!(runtime_state.conflict_blocked_pages.is_empty());
    assert_eq!(executor.document.dirty_page_count(), 0);
    assert!(!pages.join("Foo.md").exists());
    assert_eq!(
        std::fs::read_to_string(pages.join("Bar.md")).unwrap(),
        "- edited afterwards\n"
    );
}
