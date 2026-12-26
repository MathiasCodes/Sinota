//! A file replaced outside Sinota by one with the same size and modification
//! time is noticed and never overwritten (`spec/96-file-reload.md` §4.3).

use std::time::SystemTime;

use crate::app::runtime::conflict_resolution::register_save_conflict;
use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::app::runtime::shutdown::process_shutdown;
use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::persistence::save_dirty_pages;

use super::external_rename_tests::{drain, queue};
use super::external_takeover_tests::{Case, Doc, ONE, SWAP, TWO};
use super::*;

/// As long as `ONE`, so that both files have the same size.
const TWIN: Doc = Doc {
    id: TWO.id,
    alias: "duo",
    text: "other [[Target]]",
};

const TWIN_SWAP: Case = Case {
    name: "twin swap",
    before: &[("A", ONE), ("B", TWIN)],
    after: &[("A", TWIN), ("B", ONE)],
    ..SWAP
};

fn modified_time(session: &Session, path: &str) -> SystemTime {
    let metadata = std::fs::metadata(session.root.join(path)).unwrap();
    metadata.modified().unwrap()
}

fn set_modified_time(session: &Session, path: &str, time: SystemTime) {
    let file = std::fs::File::options()
        .write(true)
        .open(session.root.join(path))
        .unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn swapped_files_with_equal_size_and_time_are_reloaded() {
    let paths = ["pages/A.md", "pages/B.md"];
    for order in [["A", "B"], ["B", "A"]] {
        for ticks_between in [false, true] {
            let label = format!("{order:?} ticks: {ticks_between}");
            let mut session = TWIN_SWAP.session();
            let times = paths.map(|path| modified_time(&session, path));
            let sizes = paths.map(|path| session.file(path).len());
            assert_eq!(sizes[0], sizes[1]);
            TWIN_SWAP.rename_files(&session);
            // Each name keeps the time its page was loaded with.
            for (path, time) in paths.iter().zip(times) {
                set_modified_time(&session, path, time);
            }

            for name in order {
                TWIN_SWAP.report(&mut session, name);
                if ticks_between {
                    session.ticks();
                }
            }
            drain(&mut session);

            assert!(session.conflict_copy("pages").is_none(), "{label}");
            TWIN_SWAP.assert_result(&mut session, &label);
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Save {
    Autosave,
    Manual,
    Shutdown,
}

#[test]
fn no_save_overwrites_a_replaced_file_with_equal_size_and_time() {
    const PATH: &str = "pages/A.md";
    const EXTERNAL: &str = "- disk two\n";
    for save in [Save::Autosave, Save::Manual, Save::Shutdown] {
        let mut session = Session::with_files(&[(PATH, "- disk one\n")], "a");
        let time = modified_time(&session, PATH);
        session.edit();
        std::fs::write(session.root.join(PATH), EXTERNAL).unwrap();
        set_modified_time(&session, PATH, time);

        // No file event: only the check before the write can notice.
        let config = AppConfig::default();
        match save {
            Save::Autosave => {
                maybe_schedule_autosave(
                    &config,
                    &session.root,
                    &mut session.executor,
                    &mut session.runtime_state,
                );
                flush_autosave_pipeline(
                    &config,
                    &mut session.executor,
                    &mut session.runtime_state,
                    None,
                );
            }
            Save::Manual => {
                // As before the Git commands.
                let document = &mut session.executor.document;
                let report = save_dirty_pages(document, &session.root, &config).unwrap();
                for conflict in &report.conflicts {
                    register_save_conflict(
                        &mut session.runtime_state,
                        &conflict.page_key,
                        conflict.kind,
                    );
                }
            }
            Save::Shutdown => {
                let message = process_shutdown(
                    &config,
                    &session.root,
                    &mut session.executor,
                    &mut session.runtime_state,
                );
                assert_eq!(message, None);
            }
        }
        assert_eq!(session.file(PATH), EXTERNAL, "{save:?}");

        if !matches!(save, Save::Shutdown) {
            session.ticks();
        }
        assert_eq!(session.file(PATH), EXTERNAL, "{save:?}");
        let copy = session.conflict_copy("pages");
        assert!(
            copy.is_some_and(|copy| copy.contains("edited disk one")),
            "{save:?}"
        );
        assert_eq!(
            text_of(&session, "a").as_deref(),
            Some("disk two"),
            "{save:?}"
        );
    }
}

#[test]
fn two_quick_own_saves_are_no_external_change() {
    const PATH: &str = "pages/A.md";
    let mut session = Session::with_files(&[(PATH, "- text\n")], "a");
    let page = session.executor.document.get_page(&session.key).unwrap();
    let block = page.root_blocks[0];
    session.executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 0),
        char_selection: None,
    });
    for text in ["a", "b"] {
        let text = text.to_string();
        let result = session.executor.execute(Command::InsertText { text });
        assert!(result.success);
        session.save();
    }
    let saved = text_of(&session, "a");

    queue(&mut session, CHANGED, &[PATH]);
    drain(&mut session);

    assert!(session.conflict_copy("pages").is_none());
    assert_eq!(text_of(&session, "a"), saved);
    assert!(session.executor.execute(Command::Undo).success);
    assert_ne!(text_of(&session, "a"), saved);
}
