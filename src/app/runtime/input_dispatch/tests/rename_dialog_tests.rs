//! Confirming the rename dialog finishes a running autosave first
//! (`spec/95-persistence.md` §7.3).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::*;
use crate::app::runtime::background_tick::process_background_tick;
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

/// The page `Foo` with the text "original" is shown.
struct Session {
    workspace: tempfile::TempDir,
    pages: PathBuf,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    block: BlockId,
}

fn open_foo() -> Session {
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
    executor.view_mode = ViewMode::single_page(page);
    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
    Session {
        workspace,
        pages,
        config,
        executor,
        runtime_state,
        block,
    }
}

/// Rename the page `Foo` to `Bar` with the keyboard.
fn rename_foo_to_bar(session: &mut Session) {
    let workspace_dir = session.workspace.path();
    let mut workspace_state = WorkspaceState::default();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut quick_open = QuickOpenState::new(20);
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut pending_workspace_switch = None;
    let mut should_quit = false;
    let workspace_state_path = workspace_dir.join("workspaces.toml");
    rename_page_dialog.open(
        PageKey::from_name("Foo"),
        "Foo".to_string(),
        &session.executor.document,
    );
    let mut context = DialogDispatchContext {
        executor: &mut session.executor,
        config: &session.config,
        runtime_state: &mut session.runtime_state,
        workspace_state: &mut workspace_state,
        quick_open: &mut quick_open,
        workspace_dir,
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
    assert!(!session.pages.join("Foo.md").exists());
}

/// The external version cannot be loaded, so the conflict stays open.
#[test]
fn a_page_renamed_after_its_conflict_copy_gets_no_second_one() {
    let mut session = open_foo();
    replace_text(&mut session.executor, session.block, "Foo", "local");
    std::fs::write(session.pages.join("Foo.md"), [0xffu8, 0xfe]).unwrap();
    let retry_conflicts = |session: &mut Session| {
        maybe_schedule_autosave(
            &session.config,
            session.workspace.path(),
            &mut session.executor,
            &mut session.runtime_state,
        );
        flush_autosave_pipeline(
            &session.config,
            &mut session.executor,
            &mut session.runtime_state,
            None,
        );
        for retry_at in session.runtime_state.conflict_blocked_pages.values_mut() {
            *retry_at = Instant::now();
        }
        let link_index = Rc::clone(session.executor.link_index());
        process_background_tick(
            &mut session.config,
            session.workspace.path(),
            &mut session.executor,
            &mut session.runtime_state,
            &link_index,
            None,
        );
    };
    let copies = |session: &Session| {
        let files = std::fs::read_dir(&session.pages).unwrap();
        files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.contains("(conflict "))
            .count()
    };
    let (foo, bar) = (PageKey::from_name("Foo"), PageKey::from_name("Bar"));
    // As a workspace switch does, which also copies over such a file.
    let link_index = Rc::clone(session.executor.link_index());
    let copy = crate::app::runtime::conflict_resolution::write_copy_or_block(
        &session.config,
        session.workspace.path(),
        &mut session.executor,
        &mut session.runtime_state,
        &link_index,
        &foo,
    );
    assert!(copy.is_some());
    retry_conflicts(&mut session);
    assert_eq!(copies(&session), 1);

    rename_foo_to_bar(&mut session);
    let state = &session.runtime_state;
    assert!(!state.conflict_copy_records.contains_key(&foo));
    assert!(!state.conflict_blocked_pages.contains_key(&foo));
    assert_eq!(state.retry_manager.retry_count(&foo), 0);
    retry_conflicts(&mut session);

    assert_eq!(copies(&session), 1);
    assert_eq!(
        std::fs::read(session.pages.join("Bar.md")).unwrap(),
        [0xffu8, 0xfe]
    );
    // Text typed after the copy needs one of its own, once the file can be
    // loaded.
    replace_text(&mut session.executor, session.block, "Bar", "typed later");
    session.runtime_state.retry_manager.clear(&bar);
    retry_conflicts(&mut session);
    assert_eq!(copies(&session), 1);
    std::fs::write(session.pages.join("Bar.md"), "- external\n").unwrap();
    session.runtime_state.retry_manager.clear(&bar);
    retry_conflicts(&mut session);
    let document = &session.executor.document;
    let page = document.get_page(&bar).unwrap();
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.text_content(), "external");
}

#[test]
fn rename_confirmed_during_an_autosave_leaves_no_old_file_and_no_conflict() {
    let mut session = open_foo();
    let Session {
        workspace,
        pages,
        config,
        executor,
        runtime_state,
        block,
    } = &mut session;

    replace_text(executor, *block, "Foo", "autosaved");
    maybe_schedule_autosave(config, workspace.path(), executor, runtime_state);
    // The worker has written the file, but its completion is not applied yet.
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(pages.join("Foo.md")).unwrap() != "- autosaved\n" {
        assert!(Instant::now() < deadline, "autosave did not write the page");
        std::thread::sleep(Duration::from_millis(5));
    }
    replace_text(executor, *block, "Foo", "edited afterwards");

    rename_foo_to_bar(&mut session);

    let Session {
        workspace,
        pages,
        config,
        executor,
        runtime_state,
        ..
    } = &mut session;
    maybe_schedule_autosave(config, workspace.path(), executor, runtime_state);
    flush_autosave_pipeline(config, executor, runtime_state, None);

    assert!(runtime_state.conflict_blocked_pages.is_empty());
    assert_eq!(executor.document.dirty_page_count(), 0);
    assert!(!pages.join("Foo.md").exists());
    assert_eq!(
        std::fs::read_to_string(pages.join("Bar.md")).unwrap(),
        "- edited afterwards\n"
    );
}
