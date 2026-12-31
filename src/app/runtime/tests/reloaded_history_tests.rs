//! Back and Forward to a page which was reloaded in the meantime show a
//! selection or a cursor (`spec/20-editor-interaction.md` §2.3.3).

use crate::core::commands::EditorMode;
use crate::core::document::BlockId;
use crate::core::view_mode::{DateRange, ViewMode};

use super::*;

const DAY_FILE: &str = "journals/2026_03_04.md";
const DAY_KEY: &str = "2026_03_04";

fn select(block: BlockId) -> EditorMode {
    EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    }
}

fn edit(block: BlockId) -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(block, 2),
        char_selection: None,
    }
}

/// The content blocks of the page `key`, without a journal frontmatter.
fn content(session: &Session, key: &str) -> Vec<BlockId> {
    let document = &session.executor.document;
    let page = document.get_page(&PageKey::from_name(key)).unwrap();
    document.displayed_root_blocks(page).to_vec()
}

fn run(session: &mut Session, command: Command) {
    assert!(session.executor.execute(command).success);
}

fn open(session: &mut Session, name: &str) {
    run(
        session,
        Command::OpenPageByName {
            query: name.to_string(),
        },
    );
}

/// Replace the content of `path` so that its blocks get new IDs, go there with
/// `command` and expect `mode` on the first content block of `key`.
fn assert_first_block_after_reload(
    session: &mut Session,
    (path, key, new_content): (&str, &str, &str),
    command: Command,
    in_edit_mode: bool,
) {
    let old = content(session, key);
    std::fs::write(session.root.join(path), new_content).unwrap();
    report(session, CHANGED, &[path]);
    let new = content(session, key);
    assert!(old.iter().all(|block| !new.contains(block)));

    run(session, command);

    let first = new[0];
    let expected = if in_edit_mode {
        EditorMode::Edit {
            cursor: Cursor::new(first, 0),
            char_selection: None,
        }
    } else {
        select(first)
    };
    assert_eq!(session.executor.editor_mode(), expected);
}

fn page_session() -> Session {
    let files = [
        ("pages/Old.md", "- one\n- two\n"),
        ("pages/Other.md", "- other\n"),
    ];
    Session::with_files(&files, "old")
}

#[test]
fn back_to_a_reloaded_page_selects_its_first_block() {
    for (mode, in_edit_mode) in [
        (select as fn(BlockId) -> EditorMode, false),
        (edit as fn(BlockId) -> EditorMode, true),
    ] {
        let mut session = page_session();
        open(&mut session, "old");
        let second = content(&session, "old")[1];
        session.executor.set_editor_mode(mode(second));
        open(&mut session, "other");

        assert_first_block_after_reload(
            &mut session,
            ("pages/Old.md", "old", "- uno\n- dos\n"),
            Command::NavigateBack,
            in_edit_mode,
        );
    }
}

#[test]
fn forward_to_a_reloaded_page_selects_its_first_block() {
    for (mode, in_edit_mode) in [
        (select as fn(BlockId) -> EditorMode, false),
        (edit as fn(BlockId) -> EditorMode, true),
    ] {
        let mut session = page_session();
        open(&mut session, "other");
        open(&mut session, "old");
        let second = content(&session, "old")[1];
        session.executor.set_editor_mode(mode(second));
        run(&mut session, Command::NavigateBack);

        assert_first_block_after_reload(
            &mut session,
            ("pages/Old.md", "old", "- uno\n- dos\n"),
            Command::NavigateForward,
            in_edit_mode,
        );
    }
}

fn text(session: &Session, block: BlockId) -> String {
    let block = session.executor.document.get_block(&block);
    block.unwrap().text_content()
}

/// Type after going back and expect the text on the first block of `key`, which
/// is displayed, and every other block as it was.
fn assert_types_on_first_block_of(session: &mut Session, key: &str) {
    let first = content(session, key)[0];
    let before = text(session, first);
    run(
        session,
        Command::InsertText {
            text: "typed ".to_string(),
        },
    );
    assert_eq!(text(session, first), format!("typed {before}"));
}

/// The loaded range can end before the anchor day after unloading days.
#[test]
fn back_to_a_stream_whose_anchor_day_is_not_loaded_stays_in_the_loaded_range() {
    let files = [
        ("journals/2026_03_03.md", "- older\n- second\n"),
        (DAY_FILE, "- anchor\n"),
        ("pages/Other.md", "- other\n"),
    ];
    let mut session = Session::with_files(&files, "2026_03_03");
    let day = |day| chrono::NaiveDate::from_ymd_opt(2026, 3, day).unwrap();
    session.executor.view_mode = ViewMode::JournalStream {
        anchor_date: day(4),
        loaded_range: DateRange::new(day(2), day(3)),
    };
    let second = content(&session, "2026_03_03")[1];
    session.executor.set_editor_mode(edit(second));
    open(&mut session, "other");

    assert_first_block_after_reload(
        &mut session,
        ("journals/2026_03_03.md", "2026_03_03", "- uno\n- dos\n"),
        Command::NavigateBack,
        true,
    );

    assert_types_on_first_block_of(&mut session, "2026_03_03");
    let anchor = content(&session, DAY_KEY)[0];
    assert_eq!(text(&session, anchor), "anchor");
}

const ID: &str = "11111111-1111-4111-8111-111111111111";

/// A block with an ID keeps it when it moves to another page outside Sinota.
#[test]
fn back_after_the_block_moved_to_another_page_stays_on_the_shown_one() {
    let moved = format!("- moved\n  id:: {ID}\n");
    for in_stream in [false, true] {
        for (mode, in_edit_mode) in [
            (select as fn(BlockId) -> EditorMode, false),
            (edit as fn(BlockId) -> EditorMode, true),
        ] {
            let (path, key) = if in_stream {
                (DAY_FILE, DAY_KEY)
            } else {
                ("pages/Old.md", "old")
            };
            let source = format!("- stays\n{moved}");
            let files = [(path, source.as_str()), ("pages/B.md", "- other\n")];
            let mut session = Session::with_files(&files, key);
            if in_stream {
                show_stream(&mut session, mode);
            } else {
                open(&mut session, "old");
                let second = content(&session, "old")[1];
                session.executor.set_editor_mode(mode(second));
            }
            let block = content(&session, key)[1];
            open(&mut session, "b");

            std::fs::write(session.root.join(path), "- stays\n").unwrap();
            std::fs::write(session.root.join("pages/B.md"), format!("- other\n{moved}")).unwrap();
            report(&mut session, CHANGED, &[path, "pages/B.md"]);
            assert_eq!(content(&session, "b")[1], block, "the ID moved");
            run(&mut session, Command::NavigateBack);

            let first = content(&session, key)[0];
            let mode = session.executor.editor_mode();
            if in_edit_mode {
                assert_eq!(mode.cursor().map(|cursor| cursor.block_id), Some(first));
                assert_types_on_first_block_of(&mut session, key);
                assert_eq!(text(&session, block), "moved");
            } else {
                assert_eq!(mode, select(first));
            }
        }
    }
}

fn day_session() -> Session {
    let files = [
        (DAY_FILE, "title:: Day\n- one\n- two\n"),
        ("pages/Other.md", "- other\n"),
    ];
    Session::with_files(&files, DAY_KEY)
}

/// Show the day in the Journal Stream, its second content block in `mode`.
fn show_stream(session: &mut Session, mode: fn(BlockId) -> EditorMode) {
    let date = chrono::NaiveDate::from_ymd_opt(2026, 3, 4).unwrap();
    session.executor.view_mode = ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: DateRange::single(date),
    };
    let second = content(session, DAY_KEY)[1];
    session.executor.set_editor_mode(mode(second));
}

#[test]
fn back_and_forward_to_a_reloaded_stream_select_the_first_block_of_the_day() {
    let day = (DAY_FILE, DAY_KEY, "title:: Day\n- uno\n- dos\n");
    for (mode, in_edit_mode) in [
        (select as fn(BlockId) -> EditorMode, false),
        (edit as fn(BlockId) -> EditorMode, true),
    ] {
        let mut session = day_session();
        show_stream(&mut session, mode);
        open(&mut session, "other");
        assert_first_block_after_reload(&mut session, day, Command::NavigateBack, in_edit_mode);

        let mut session = day_session();
        session.executor.view_mode = ViewMode::single_page(PageKey::from_name("other"));
        open(&mut session, "another");
        show_stream(&mut session, mode);
        run(&mut session, Command::NavigateBack);
        assert_first_block_after_reload(&mut session, day, Command::NavigateForward, in_edit_mode);
    }
}
