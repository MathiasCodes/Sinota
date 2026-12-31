//! A copy of a page file gets its block IDs back once the original is gone
//! (`spec/95-persistence.md` §10.3).

use std::path::Path;

use crate::app::runtime::command_execution::execute_command;
use crate::app::runtime::shutdown::{process_shutdown, process_shutdown_with_save_dirty_pages};
use crate::app::runtime::state::PendingLocalSave;
use crate::app::workspace_open::prepare_workspace_open;
use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document};
use crate::core::navigation_history::HistoryEntry;
use crate::core::persistence::{
    PersistenceError, SaveReport, recovery_artifact_path_for_tests, save_dirty_pages, save_page,
};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{PaneViewState, ViewState, ViewTarget};

use super::external_rename_tests::{assert_permanent, block_id, drain, queue, tick};
use super::*;

const ID: &str = "11111111-1111-4111-8111-111111111111";
/// The original and its copy, in the pages folder and in a mount.
const PAIRS: [(&str, &str); 2] = [("pages/Old.md", "pages/New.md"), ("kb/Old.md", "kb/New.md")];

fn original() -> String {
    format!("- text\n  id:: {ID}\n")
}

fn edited(text: &str) -> String {
    format!("- {text}\n  id:: {ID}\n")
}

/// A session with the original and a page which refers to its block.
fn session(old: &str) -> Session {
    let original = original();
    let reference = format!("- see (({ID}))\n");
    let files = [
        (old, original.as_str()),
        ("pages/Ref.md", reference.as_str()),
    ];
    Session::with_files(&files, "ref")
}

fn write_and_report(session: &mut Session, path: &str, content: &str) {
    std::fs::create_dir_all(session.root.join(path).parent().unwrap()).unwrap();
    std::fs::write(session.root.join(path), content).unwrap();
    queue(session, CHANGED, &[path]);
    drain(session);
}

fn remove_and_report(session: &mut Session, path: &str) {
    std::fs::remove_file(session.root.join(path)).unwrap();
    queue(session, REMOVED, &[path]);
    drain(session);
}

fn root_block(session: &Session, key: &str) -> BlockId {
    let key = PageKey::from_name(key);
    session
        .executor
        .document
        .get_page(&key)
        .unwrap()
        .root_blocks[0]
}

fn is_permanent(session: &Session, id: &BlockId) -> bool {
    let block = session.executor.document.get_block(id).unwrap();
    block.is_permanent()
}

fn is_dirty(session: &Session, key: &str) -> bool {
    let key = PageKey::from_name(key);
    session.executor.document.get_page(&key).unwrap().dirty
}

/// The block on `key` is a temporary copy of the one which keeps the ID.
fn assert_copy(session: &Session, key: &str) {
    let block = root_block(session, key);
    assert_ne!(block, block_id(ID), "{key}");
    assert!(!is_permanent(session, &block), "{key}");
}

/// The block on `key` has the ID back and the reference resolves to it.
fn assert_returned(session: &Session, key: &str) {
    assert_permanent(session, ID, key);
    assert_eq!(root_block(session, key), block_id(ID));
    let backlinks = session
        .link_index
        .borrow()
        .get_block_backlinks(&block_id(ID));
    assert_eq!(backlinks, [root_block(session, "ref")]);
}

fn insert_and_save(session: &mut Session, key: &str, text: &str) {
    session.key = PageKey::from_name(key);
    let block = root_block(session, key);
    let document = &mut session.executor.document;
    document.get_block_mut(&block).unwrap().insert_text(0, text);
    document.mark_page_dirty(&session.key);
    session.save();
}

fn show(session: &mut Session, key: &str) {
    session.executor.view_mode = ViewMode::single_page(PageKey::from_name(key));
    session.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(root_block(session, key), 2),
        char_selection: None,
    });
}

fn cursor(session: &Session) -> (BlockId, usize) {
    let mode = session.executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    (cursor.block_id, cursor.byte_offset)
}

#[test]
fn copy_gets_the_id_when_the_original_file_is_deleted() {
    for (old, new) in PAIRS {
        let mut session = session(old);
        write_and_report(&mut session, new, &original());
        assert_copy(&session, "new");

        remove_and_report(&mut session, old);

        assert_returned(&session, "new");
        assert!(!is_dirty(&session, "new"), "{new}");
        insert_and_save(&mut session, "new", "edited ");
        assert_eq!(session.file(new), edited("edited text"));
    }
}

#[test]
fn copy_gets_the_id_when_the_original_is_deleted_in_sinota() {
    for (old, new) in PAIRS {
        let mut session = session(old);
        session
            .executor
            .set_trash_delete_for_test(|path| std::fs::remove_file(path));
        write_and_report(&mut session, new, &original());
        show(&mut session, "old");

        let executed = execute_command(
            &Command::ConfirmDeletePage,
            &mut session.executor,
            &mut session.runtime_state,
        );

        assert!(executed.result.success, "{old}");
        assert!(!session.root.join(old).exists());
        assert_returned(&session, "new");
        insert_and_save(&mut session, "new", "edited ");
        assert_eq!(session.file(new), edited("edited text"));
    }
}

#[test]
fn copy_gets_the_id_when_the_original_is_reloaded_without_it() {
    for (old, new) in PAIRS {
        let mut session = session(old);
        write_and_report(&mut session, new, &original());

        write_and_report(&mut session, old, "- something else\n");

        assert_returned(&session, "new");
        assert_ne!(root_block(&session, "old"), block_id(ID));
        insert_and_save(&mut session, "new", "edited ");
        assert_eq!(session.file(new), edited("edited text"));
    }
}

#[test]
fn unsaved_text_and_cursor_of_the_copy_stay() {
    for (old, new) in PAIRS {
        let mut session = session(old);
        write_and_report(&mut session, new, &original());
        show(&mut session, "new");
        let executed = execute_command(
            &Command::InsertText {
                text: "my ".to_string(),
            },
            &mut session.executor,
            &mut session.runtime_state,
        );
        assert!(executed.result.success);
        let (_, offset) = cursor(&session);

        remove_and_report(&mut session, old);

        assert_returned(&session, "new");
        assert_eq!(cursor(&session), (block_id(ID), offset), "{new}");
        assert_eq!(text_of(&session, "new").unwrap(), "temy xt");
        // The Undo history is cleared as on a reload.
        session.executor.execute(Command::Undo);
        assert_eq!(text_of(&session, "new").unwrap(), "temy xt");
        session.key = PageKey::from_name("new");
        session.save();
        assert_eq!(session.file(new), edited("temy xt"));
    }
}

#[test]
fn copy_saved_without_the_id_is_written_again() {
    for (old, new) in PAIRS {
        let mut session = session(old);
        write_and_report(&mut session, new, &original());
        insert_and_save(&mut session, "new", "my ");
        assert_eq!(session.file(new), "- my text\n");

        remove_and_report(&mut session, old);

        assert_returned(&session, "new");
        assert!(is_dirty(&session, "new"), "{new}");
        session.key = PageKey::from_name("new");
        session.save();
        assert_eq!(session.file(new), edited("my text"));
    }
}

#[test]
fn first_copy_in_load_order_gets_the_id() {
    // The winner comes first on startup, but is reported last.
    for (first, second) in [
        ("pages/B.md", "pages/a.md"),
        ("pages/Z.md", "A.md"),
        ("journals/2026_03_04.md", "pages/A.md"),
        ("pages/Z.md", "kb/A.md"),
    ] {
        let key_of = |path: &str| {
            let name = path.rsplit('/').next().unwrap();
            name.trim_end_matches(".md").to_string()
        };
        let (winner, other) = (key_of(first), key_of(second));
        let mut session = session("pages/Old.md");
        write_and_report(&mut session, second, &original());
        write_and_report(&mut session, first, &original());

        remove_and_report(&mut session, "pages/Old.md");

        assert_returned(&session, &winner);
        assert_copy(&session, &other);

        remove_and_report(&mut session, first);

        assert_returned(&session, &other);
    }
}

#[test]
fn duplicate_found_on_loading_gets_the_id() {
    for (old, new) in [("pages/A.md", "pages/B.md"), ("pages/A.md", "kb/B.md")] {
        let original = original();
        let reference = format!("- see (({ID}))\n");
        let files = [
            (old, original.as_str()),
            (new, original.as_str()),
            ("pages/Ref.md", reference.as_str()),
        ];
        let mut session = Session::with_files(&files, "ref");
        assert_copy(&session, "b");

        remove_and_report(&mut session, old);

        assert_returned(&session, "b");
    }
}

#[test]
fn deleting_a_single_block_gives_no_copy_the_id() {
    let content = format!("- text\n  id:: {ID}\n- more\n");
    let files = [("pages/Old.md", content.as_str())];
    let mut session = Session::with_files(&files, "old");
    write_and_report(&mut session, "pages/New.md", &content);
    session.executor.view_mode = ViewMode::single_page(PageKey::from_name("old"));
    session.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id(ID)),
        multi_block_selection: None,
        table_row_selection: None,
    });

    for command in [Command::DeleteSelectionSubtree, Command::Undo] {
        let executed = execute_command(&command, &mut session.executor, &mut session.runtime_state);
        assert!(executed.result.success, "{command:?}");
        tick(&mut session);
        assert_copy(&session, "new");
    }

    assert_permanent(&session, ID, "old");
}

#[test]
fn copy_with_another_permanent_id_keeps_it() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "pages/New.md", &original());
    let copy = root_block(&session, "new");
    assert!(session.executor.document.promote_block_id(&copy));

    remove_and_report(&mut session, "pages/Old.md");

    assert_eq!(root_block(&session, "new"), copy);
    assert!(session.executor.document.get_block(&block_id(ID)).is_none());
}

#[test]
fn blocks_of_a_conflict_copy_get_no_id() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "pages/New.md", &original());
    session.key = PageKey::from_name("old");
    let document = &mut session.executor.document;
    let block = document.get_block_mut(&block_id(ID)).unwrap();
    block.insert_text(0, "unsaved ");
    document.mark_page_dirty(&session.key);

    remove_and_report(&mut session, "pages/Old.md");

    assert_returned(&session, "new");
    let copy = session
        .executor
        .document
        .pages()
        .find(|page| page.display_name.contains("(conflict "))
        .unwrap();
    let copied = copy.root_blocks[0];
    assert!(!is_permanent(&session, &copied));
}

#[test]
fn references_in_the_other_pane_and_history_follow_the_copy() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "pages/New.md", &original());
    let copy = root_block(&session, "new");
    session.executor.view_state_store.insert(
        ViewTarget::SinglePage(PageKey::from_name("new")),
        crate::core::view_state::ViewState::new(
            EditorMode::Select {
                selected_block: Some(copy),
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        ),
    );
    session.runtime_state.last_focus = Some(copy);

    remove_and_report(&mut session, "pages/Old.md");

    let target = ViewTarget::SinglePage(PageKey::from_name("new"));
    let state = session.executor.view_state_store.get(&target).unwrap();
    assert!(matches!(
        state.editor_mode,
        EditorMode::Select {
            selected_block: Some(id),
            ..
        } if id == block_id(ID)
    ));
    assert_eq!(session.runtime_state.last_focus, Some(block_id(ID)));
}

/// The cursor on the block of the original, then the page `Ref` is shown.
fn leave_the_original(session: &mut Session) {
    show(session, "old");
    let executed = execute_command(
        &Command::OpenPageAndJumpToBlock {
            page_key: PageKey::from_name("ref"),
            block_id: root_block(session, "ref"),
        },
        &mut session.executor,
        &mut session.runtime_state,
    );
    assert!(executed.result.success);
}

#[test]
fn history_and_stored_view_of_the_original_do_not_lead_to_the_copy() {
    let mut session = session("pages/Old.md");
    leave_the_original(&mut session);
    let old = ViewTarget::SinglePage(PageKey::from_name("old"));
    session
        .executor
        .view_state_store
        .insert(old.clone(), block_state(block_id(ID)));
    write_and_report(&mut session, "pages/New.md", &original());

    write_and_report(&mut session, "pages/Old.md", "- something else\n");

    assert_returned(&session, "new");
    let stored = session.executor.view_state_store.get(&old).unwrap();
    // Both fall back to the block which the page has now.
    let shown = root_block(&session, "old");
    assert_eq!(stored.editor_mode.selected_block(), Some(shown));
    session.executor.execute(Command::NavigateBack);
    assert_eq!(session.executor.current_view_target(), old);
    assert_eq!(cursor(&session), (shown, 0));
    session.executor.execute(Command::InsertText {
        text: "typed ".to_string(),
    });
    assert_eq!(text_of(&session, "old").unwrap(), "typed something else");
    assert_eq!(text_of(&session, "new").unwrap(), "text");
}

fn block_state(block: BlockId) -> ViewState {
    ViewState::new(
        EditorMode::Select {
            selected_block: Some(block),
            multi_block_selection: None,
            table_row_selection: None,
        },
        0,
        None,
    )
}

fn excerpt_of_the_original() -> ViewTarget {
    ViewTarget::BlockExcerpt {
        source_page: PageKey::from_name("old"),
        root_block_id: block_id(ID),
    }
}

/// An excerpt of the original in the other pane and one in the history.
fn keep_excerpts(session: &mut Session) {
    let excerpt = excerpt_of_the_original();
    session
        .executor
        .pane_state
        .set_reference(PaneViewState::new(
            excerpt.clone(),
            block_state(block_id(ID)),
        ));
    session
        .executor
        .navigation_history
        .push(HistoryEntry::new(excerpt, block_state(block_id(ID))));
}

/// Neither the other pane nor the history shows an excerpt any more.
fn assert_no_excerpt(session: &mut Session) -> ViewTarget {
    let pane = session.executor.pane_state.reference().unwrap();
    let target = pane.target.clone();
    assert!(!matches!(target, ViewTarget::BlockExcerpt { .. }));
    while session.executor.execute(Command::NavigateBack).success {
        let shown = session.executor.current_view_target();
        assert!(!matches!(shown, ViewTarget::BlockExcerpt { .. }));
    }
    target
}

#[test]
fn excerpts_of_the_original_do_not_lead_to_the_copy() {
    for deleted in [false, true] {
        let mut session = session("pages/Old.md");
        write_and_report(&mut session, "pages/New.md", &original());
        keep_excerpts(&mut session);

        if deleted {
            remove_and_report(&mut session, "pages/Old.md");
        } else {
            write_and_report(&mut session, "pages/Old.md", "- something else\n");
        }

        assert_returned(&session, "new");
        let target = assert_no_excerpt(&mut session);
        if !deleted {
            assert_eq!(target, ViewTarget::SinglePage(PageKey::from_name("old")));
        }
    }
}

#[test]
fn copy_on_a_disconnected_drive_is_written_once_it_is_back() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "kb/New.md", &original());
    let (drive, unplugged) = (session.root.join("kb"), session.root.join("unplugged"));
    std::fs::rename(&drive, &unplugged).unwrap();

    // The mounts cannot be read for a report while the drive is gone.
    std::fs::remove_file(session.root.join("pages/Old.md")).unwrap();
    let removed = FileEvent::Deleted("old".to_string());
    session.runtime_state.pending_file_events.push_back(removed);
    drain(&mut session);

    assert_returned(&session, "new");
    assert!(is_dirty(&session, "new"));
    std::fs::rename(&unplugged, &drive).unwrap();
    session.key = PageKey::from_name("new");
    session.save();
    assert_eq!(session.file("kb/New.md"), original());
}

#[test]
fn id_given_back_while_a_save_is_running_makes_the_page_dirty() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "pages/New.md", &original());
    // The save has not written yet, so the file still holds the line.
    session.runtime_state.pending_local_saves.insert(
        PageKey::from_name("new"),
        PendingLocalSave {
            dirty_generation: 0,
            content_hash: 0,
            size_bytes: 0,
        },
    );

    remove_and_report(&mut session, "pages/Old.md");

    assert_returned(&session, "new");
    assert!(is_dirty(&session, "new"));
}

#[test]
fn id_given_back_at_shutdown_is_in_the_file_after_the_next_start() {
    let mut session = session("pages/Old.md");
    session.config.git.enabled = false;
    write_and_report(&mut session, "pages/New.md", &original());
    insert_and_save(&mut session, "new", "my ");
    // Unsaved text of the original, whose file is deleted just before the end.
    let key = PageKey::from_name("old");
    let document = &mut session.executor.document;
    let block = document.get_block_mut(&block_id(ID)).unwrap();
    block.insert_text(0, "unsaved ");
    document.mark_page_dirty(&key);
    std::fs::remove_file(session.root.join("pages/Old.md")).unwrap();

    process_shutdown(
        &session.config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
    );

    let mut document = prepare_workspace_open(&session.root, &session.config)
        .unwrap()
        .document;
    save_dirty_pages(&mut document, &session.root, &session.config).unwrap();
    assert_eq!(session.file("pages/New.md"), edited("my text"));
}

/// `B` holds a copy of the block of `A` and was saved without its `id::` line.
/// `A` has unsaved text, and its file has been replaced by one without the ID.
fn replaced_original(copy: &str) -> Session {
    let original = original();
    let files = [("pages/A.md", original.as_str()), (copy, original.as_str())];
    let mut session = Session::with_files(&files, "a");
    session.config.git.enabled = false;
    insert_and_save(&mut session, "b", "my ");
    assert_eq!(session.file(copy), "- my text\n");
    let key = PageKey::from_name("a");
    let document = &mut session.executor.document;
    let block = document.get_block_mut(&block_id(ID)).unwrap();
    block.insert_text(0, "unsaved ");
    document.mark_page_dirty(&key);
    std::fs::write(session.root.join("pages/A.md"), "- other\n").unwrap();
    session
}

fn quit(session: &mut Session) {
    process_shutdown(
        &session.config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
    );
}

fn conflict_copy_files(session: &Session, folder: &str) -> Vec<String> {
    std::fs::read_dir(session.root.join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("(conflict "))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

fn has_artifact(session: &Session) -> bool {
    recovery_artifact_path_for_tests(&session.root).exists()
}

#[test]
fn id_given_back_by_a_resolution_at_shutdown_is_saved() {
    for copy in ["pages/B.md", "kb/B.md"] {
        let mut session = replaced_original(copy);

        quit(&mut session);

        assert_eq!(session.file(copy), edited("my text"));
        assert_eq!(session.file("pages/A.md"), "- other\n");
        assert_eq!(conflict_copy_files(&session, "pages"), ["- unsaved text\n"]);
        assert!(!has_artifact(&session), "{copy}");
    }
}

fn add_unsaved_text_to_copy(session: &mut Session) {
    let block = root_block(session, "b");
    let document = &mut session.executor.document;
    document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "local ");
    document.mark_page_dirty(&PageKey::from_name("b"));
}

#[test]
fn unsaved_text_of_the_copy_is_saved_with_the_returned_id() {
    let mut session = replaced_original("pages/B.md");
    add_unsaved_text_to_copy(&mut session);

    quit(&mut session);

    assert_eq!(session.file("pages/B.md"), edited("local my text"));
    assert_eq!(conflict_copy_files(&session, "pages"), ["- unsaved text\n"]);
    assert!(!has_artifact(&session));
}

const ARTIFACT_BEFORE_WRITE: &str = "artifact-before-write.json";

/// Keep a copy of the artifact as it is when a returned ID is written.
fn keep_artifact_and_save_page(
    document: &mut Document,
    page_key: &PageKey,
    workspace_dir: &Path,
    config: &AppConfig,
) -> Result<SaveReport, PersistenceError> {
    std::fs::copy(
        recovery_artifact_path_for_tests(workspace_dir),
        workspace_dir.join(ARTIFACT_BEFORE_WRITE),
    )?;
    save_page(document, page_key, workspace_dir, config)
}

#[test]
fn end_after_the_write_of_a_returned_id_recovers_without_a_conflict() {
    let mut session = replaced_original("pages/B.md");
    add_unsaved_text_to_copy(&mut session);
    process_shutdown_with_save_dirty_pages(
        &session.config,
        &session.root,
        &mut session.executor,
        &mut session.runtime_state,
        save_dirty_pages,
        keep_artifact_and_save_page,
    );
    // Sinota ends right after that write: its artifact is the last one.
    let artifact = recovery_artifact_path_for_tests(&session.root);
    std::fs::create_dir_all(artifact.parent().unwrap()).unwrap();
    std::fs::rename(session.root.join(ARTIFACT_BEFORE_WRITE), artifact).unwrap();

    let mut document = prepare_workspace_open(&session.root, &session.config)
        .unwrap()
        .document;
    save_dirty_pages(&mut document, &session.root, &session.config).unwrap();

    assert_eq!(conflict_copy_files(&session, "pages"), ["- unsaved text\n"]);
    assert_eq!(session.file("pages/B.md"), edited("local my text"));
}

#[cfg(unix)]
#[test]
fn copy_which_cannot_be_written_at_shutdown_is_kept_for_recovery() {
    use std::os::unix::fs::PermissionsExt;

    let mut session = replaced_original("kb/B.md");
    let kb = session.root.join("kb");
    let set_mode =
        |mode| std::fs::set_permissions(&kb, std::fs::Permissions::from_mode(mode)).unwrap();
    set_mode(0o555);
    // Privileged users write regardless.
    if std::fs::write(kb.join("probe"), "x").is_ok() {
        set_mode(0o755);
        return;
    }

    quit(&mut session);

    set_mode(0o755);
    assert_eq!(session.file("kb/B.md"), "- my text\n");
    assert!(is_dirty(&session, "b"));
    let mut document = prepare_workspace_open(&session.root, &session.config)
        .unwrap()
        .document;
    save_dirty_pages(&mut document, &session.root, &session.config).unwrap();
    assert_eq!(session.file("kb/B.md"), edited("my text"));
}

#[test]
fn copy_changed_outside_is_not_overwritten_at_shutdown() {
    for unsaved in [false, true] {
        let mut session = replaced_original("pages/B.md");
        if unsaved {
            add_unsaved_text_to_copy(&mut session);
        }
        std::fs::write(session.root.join("pages/B.md"), "- external\n").unwrap();

        quit(&mut session);

        assert_eq!(session.file("pages/B.md"), "- external\n", "{unsaved}");
        let mut copies = conflict_copy_files(&session, "pages");
        copies.sort();
        let mut expected = vec!["- unsaved text\n"];
        if unsaved {
            expected.insert(0, "- local my text\n");
        }
        assert_eq!(copies, expected, "{unsaved}");
        assert!(!has_artifact(&session), "{unsaved}");
    }
}

#[test]
fn shutdown_without_a_returned_id_writes_no_page_again() {
    let files = [("pages/A.md", "- a\n"), ("pages/B.md", "- b\n")];
    let mut session = Session::with_files(&files, "a");
    session.config.git.enabled = false;
    for key in ["a", "b"] {
        let block = root_block(&session, key);
        let document = &mut session.executor.document;
        document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "local ");
        document.mark_page_dirty(&PageKey::from_name(key));
    }
    std::fs::write(session.root.join("pages/A.md"), "- external\n").unwrap();

    quit(&mut session);

    assert_eq!(session.file("pages/A.md"), "- external\n");
    assert_eq!(session.file("pages/B.md"), "- local b\n");
    assert_eq!(conflict_copy_files(&session, "pages"), ["- local a\n"]);
    assert!(!has_artifact(&session));
}

#[test]
fn undo_step_of_an_unrelated_page_survives() {
    let mut session = session("pages/Old.md");
    write_and_report(&mut session, "pages/New.md", &original());
    let before = text_of(&session, "ref").unwrap();
    show(&mut session, "ref");
    let executed = execute_command(
        &Command::InsertText {
            text: "my ".to_string(),
        },
        &mut session.executor,
        &mut session.runtime_state,
    );
    assert!(executed.result.success);

    remove_and_report(&mut session, "pages/Old.md");

    assert_returned(&session, "new");
    assert!(session.executor.execute(Command::Undo).success);
    assert_eq!(text_of(&session, "ref").unwrap(), before);
}

const QUERY_PAGE: &str = "- {{query\n  FROM blocks\n  WHERE block.tags HAS \"Link\"\n  SELECT block.link, block.page\n  VIEW TABLE\n  }}\n";

/// Show the query page with the result row at `row_index` selected.
fn select_result_row(session: &mut Session, row_index: usize) {
    session.executor.view_mode = ViewMode::single_page(PageKey::from_name("q"));
    session.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(root_block(session, "q")),
        multi_block_selection: None,
        table_row_selection: None,
    });
    for _ in 0..=row_index {
        assert!(session.executor.execute(Command::SelectNextBlock).success);
    }
}

fn selected_row(session: &Session) -> (usize, Option<PageKey>, Option<BlockId>) {
    let mode = session.executor.editor_mode();
    let selection = mode.table_row_selection().expect("a selected row");
    let source = selection.source_page_key.clone();
    (
        selection.active_row_index(),
        source,
        selection.source_block_id,
    )
}

#[test]
fn selected_result_row_keeps_its_position_when_its_source_page_is_reloaded() {
    let source = "- one #Link\n- two #Link\n";
    let files = [("pages/Q.md", QUERY_PAGE), ("pages/Src.md", source)];
    let mut session = Session::with_files(&files, "q");
    select_result_row(&mut session, 1);
    let before = selected_row(&session).2.unwrap();

    write_and_report(&mut session, "pages/Src.md", &format!("{source}- more\n"));

    assert!(session.executor.document.get_block(&before).is_none());
    assert_eq!(selected_row(&session).0, 1);
    assert!(
        session
            .executor
            .execute(Command::EnterEditFromSelection)
            .success
    );
    let source_page = ViewTarget::SinglePage(PageKey::from_name("src"));
    assert_eq!(session.executor.current_view_target(), source_page);
    let key = PageKey::from_name("src");
    let page = session.executor.document.get_page(&key).unwrap();
    let mode = session.executor.editor_mode();
    let focused = mode
        .selected_block()
        .or_else(|| mode.cursor().map(|cursor| cursor.block_id));
    assert_eq!(focused, Some(page.root_blocks[1]));
}

#[test]
fn selected_result_row_does_not_follow_the_copy_by_id() {
    let content = format!("- text #Link\n  id:: {ID}\n");
    let files = [
        ("pages/Q.md", QUERY_PAGE),
        ("pages/Aaa.md", content.as_str()),
        ("pages/Old.md", content.as_str()),
        ("pages/Zzz.md", "- last #Link\n"),
    ];
    let mut session = Session::with_files(&files, "q");
    // Loading gives the ID to the first page; Old takes it over here.
    remove_and_report(&mut session, "pages/Aaa.md");
    write_and_report(&mut session, "pages/Aaa.md", &content);
    assert_copy(&session, "aaa");
    select_result_row(&mut session, 1);
    assert_eq!(selected_row(&session).2, Some(block_id(ID)));

    remove_and_report(&mut session, "pages/Old.md");

    assert_permanent(&session, ID, "aaa");
    let (row_index, _, source_block) = selected_row(&session);
    assert_eq!(row_index, 1);
    assert_ne!(source_block, Some(block_id(ID)));
    assert!(
        session
            .executor
            .execute(Command::EnterEditFromSelection)
            .success
    );
    let shown = ViewTarget::SinglePage(PageKey::from_name("zzz"));
    assert_eq!(session.executor.current_view_target(), shown);
}
