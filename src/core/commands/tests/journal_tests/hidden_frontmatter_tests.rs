//! Journal pages do not display their frontmatter, so cursor and selection
//! never reach it (`spec/194-numbered-lists.md` §5, `spec/20` §2.5).

use super::*;
use crate::core::document::Page;
use crate::core::view_mode::SinglePageCursorContext;

const LINE: &str = "list:: numbered";

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2025, 12, 20, 12, 0, 0).unwrap()
}

fn date(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 12, day).unwrap()
}

fn day_key(day: u32) -> PageKey {
    PageKey::from_name(&crate::core::journal::format_journal_filename(date(day)))
}

fn add_day(document: &mut Document, day: u32, texts: &[&str]) -> Vec<BlockId> {
    let (key, first) = add_journal_page(document, date(day));
    let mut blocks = vec![first];
    for _ in texts.iter().skip(1) {
        let block = document.create_block();
        document.add_root_block_to_page(&key, block);
        blocks.push(block);
    }
    for (block, text) in blocks.iter().zip(texts) {
        document.get_block_mut(block).unwrap().text = TextBuffer::from_str(text);
    }
    blocks
}

fn number(document: &mut Document, day: u32) -> BlockId {
    document
        .add_property_block(&day_key(day), LINE)
        .expect("page")
}

fn executor(document: Document, block: BlockId) -> CommandExecutor {
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, Cursor::new(block, 0), index, 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    executor
}

fn stream(executor: &mut CommandExecutor, oldest: u32, newest: u32) {
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date(newest),
        loaded_range: DateRange::new(date(oldest), date(newest)),
    };
}

fn single(executor: &mut CommandExecutor, day: u32) {
    executor.view_mode = ViewMode::single_page(day_key(day));
}

fn run(executor: &mut CommandExecutor, command: Command) {
    let name = format!("{command:?}");
    assert!(executor.execute(command).success, "{name} failed");
}

fn text(executor: &CommandExecutor, block: BlockId) -> String {
    executor.document.get_block(&block).unwrap().text_content()
}

fn active(executor: &CommandExecutor) -> BlockId {
    match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => cursor.block_id,
        EditorMode::Select { selected_block, .. } => selected_block.expect("selection"),
        EditorMode::Visual { anchor, .. } => anchor.block_id,
    }
}

fn selected(executor: &CommandExecutor) -> Vec<BlockId> {
    match executor.editor_mode() {
        EditorMode::Select {
            multi_block_selection: Some(selection),
            ..
        } => selection.selected_block_ids.clone(),
        _ => vec![active(executor)],
    }
}

fn roots(executor: &CommandExecutor, day: u32) -> Vec<String> {
    executor
        .document
        .get_page(&day_key(day))
        .unwrap()
        .root_blocks
        .iter()
        .map(|id| text(executor, *id))
        .collect()
}

/// Today's list numbered through the command, then left for another day.
fn numbered_today() -> (CommandExecutor, BlockId) {
    let mut document = Document::new();
    let today = add_day(&mut document, 20, &[""])[0];
    let older = add_day(&mut document, 19, &["older"])[0];
    let mut executor = executor(document, today);
    single(&mut executor, 20);
    run(&mut executor, Command::ToggleNumberedList);
    run(&mut executor, Command::OpenJournalDate { date: date(19) });
    assert_eq!(active(&executor), older);
    (executor, today)
}

fn assert_types_into(executor: &mut CommandExecutor, block: BlockId, entry: &str) {
    assert_eq!(active(executor), block, "entered through {entry}");
    if executor.editor_mode().cursor().is_none() {
        run(executor, Command::EnterEditFromSelection);
    }
    run(executor, Command::InsertText { text: "x".into() });
    assert_eq!(text(executor, block), "x", "typed after {entry}");
    assert_eq!(roots(executor, 20), [LINE, "x"], "typed after {entry}");
}

#[test]
fn every_entry_command_places_the_cursor_on_a_content_block() {
    let date_20 = date(20);
    let single_page_entries = [
        Command::OpenTodayJournal,
        Command::OpenJournalDate { date: date_20 },
        Command::OpenNextDay,
        Command::OpenPageByName {
            query: "2025_12_20".into(),
        },
        Command::ToggleJournalStream,
        Command::OpenJournalAtDate { date: date_20 },
        Command::JumpToJournalDate { date: date_20 },
    ];
    for command in single_page_entries {
        let (mut executor, today) = numbered_today();
        let entry = format!("{command:?}");
        run(&mut executor, command);
        assert_types_into(&mut executor, today, &entry);
    }

    for command in [Command::JumpToTodayAndEdit, Command::JumpToPreviousDay] {
        let (mut executor, today) = numbered_today();
        stream(&mut executor, 19, 20);
        let entry = format!("{command:?}");
        run(&mut executor, command);
        assert_types_into(&mut executor, today, &entry);
    }
}

#[test]
fn jump_to_next_day_and_leaving_the_stream_skip_frontmatter() {
    let mut document = Document::new();
    let newer = add_day(&mut document, 20, &["newer"])[0];
    let older = add_day(&mut document, 19, &["older"])[0];
    number(&mut document, 19);
    let mut executor = executor(document, newer);
    stream(&mut executor, 19, 20);

    run(&mut executor, Command::JumpToNextDay);
    assert_eq!(active(&executor), older);

    run(&mut executor, Command::ToggleJournalStream);
    assert_eq!(active(&executor), older);
}

#[test]
fn navigating_back_to_a_numbered_day_lands_on_content() {
    let mut document = Document::new();
    let today = add_day(&mut document, 20, &["today"])[0];
    number(&mut document, 20);
    let older = add_day(&mut document, 19, &["older"])[0];
    let mut executor = executor(document, older);
    single(&mut executor, 19);

    let target = crate::core::view_state::ViewTarget::SinglePage(day_key(20));
    assert!(executor.activate_view_target(&target).success);
    assert_eq!(active(&executor), today);
}

#[test]
fn navigation_stays_below_the_frontmatter_of_a_single_day() {
    let mut document = Document::new();
    let blocks = add_day(&mut document, 20, &["one", "two"]);
    let line = number(&mut document, 20);
    let mut executor = executor(document, blocks[0]);
    single(&mut executor, 20);

    for command in [Command::MoveUp, Command::ExtendSelectionUp] {
        set_cursor(&mut executor, blocks[0], 0);
        executor.execute(command);
        assert_eq!(active(&executor), blocks[0]);
    }

    set_cursor(&mut executor, blocks[1], 0);
    run(&mut executor, Command::DocumentHome);
    assert_eq!(active(&executor), blocks[0]);

    for command in [
        Command::SelectPrevBlock,
        Command::SelectPageUp,
        Command::ExtendBlockSelectionUp,
        Command::MoveSelectionUp,
    ] {
        set_selected_block(&mut executor, Some(blocks[0]));
        executor.execute(command.clone());
        assert!(!selected(&executor).contains(&line), "{command:?}");
        assert_eq!(roots(&executor, 20), [LINE, "one", "two"], "{command:?}");
    }

    set_selected_block(&mut executor, None);
    run(&mut executor, Command::SelectPageUp);
    assert_eq!(active(&executor), blocks[0]);

    set_cursor(&mut executor, blocks[0], 0);
    executor.execute(Command::DeleteBackward);
    executor.execute(Command::DeleteWordBackward);
    executor.execute(Command::Indent);
    assert_eq!(active(&executor), blocks[0]);
    assert_eq!(roots(&executor, 20), [LINE, "one", "two"]);
}

#[test]
fn stream_navigation_skips_frontmatter_between_days() {
    let mut document = Document::new();
    let newer = add_day(&mut document, 20, &["newer"])[0];
    let newer_line = number(&mut document, 20);
    let older = add_day(&mut document, 19, &["older"])[0];
    let older_line = number(&mut document, 19);
    let mut executor = executor(document, newer);
    stream(&mut executor, 19, 20);

    set_cursor(&mut executor, newer, 0);
    executor.execute(Command::MoveDown);
    assert_eq!(active(&executor), older, "MoveDown");
    executor.execute(Command::MoveUp);
    assert_eq!(active(&executor), newer, "MoveUp");
    executor.execute(Command::MoveUp);
    assert_eq!(active(&executor), newer, "MoveUp at the top");

    for (start, command, expected) in [
        (newer, Command::SelectNextBlock, older),
        (older, Command::SelectPrevBlock, newer),
        (newer, Command::SelectPrevBlock, newer),
        (older, Command::SelectPageUp, newer),
        (newer, Command::SelectPageDown, older),
    ] {
        set_selected_block(&mut executor, Some(start));
        executor.execute(command.clone());
        assert_eq!(active(&executor), expected, "{command:?}");
    }

    for (command, start) in [
        (Command::ExtendBlockSelectionUp, newer),
        (Command::ExtendBlockSelectionDown, newer),
    ] {
        set_selected_block(&mut executor, Some(start));
        executor.execute(command);
        let selected = selected(&executor);
        assert!(!selected.contains(&newer_line) && !selected.contains(&older_line));
    }
}

fn day_with_only_frontmatter() -> (CommandExecutor, BlockId) {
    let mut document = Document::new();
    let older = add_day(&mut document, 19, &["older"])[0];
    document.get_or_create_page_with_key(day_key(20), "December 20, 2025".into());
    number(&mut document, 20);
    (executor(document, older), older)
}

#[test]
fn entering_a_day_with_only_frontmatter_provides_a_content_block() {
    let date_20 = date(20);
    for command in [
        Command::OpenTodayJournal,
        Command::OpenPageByName {
            query: "2025_12_20".into(),
        },
        Command::ToggleJournalStream,
        Command::OpenJournalAtDate { date: date_20 },
        Command::JumpToJournalDate { date: date_20 },
    ] {
        let (mut executor, _) = day_with_only_frontmatter();
        let entry = format!("{command:?}");
        single(&mut executor, 19);
        run(&mut executor, command);
        let block = active(&executor);
        assert_types_into(&mut executor, block, &entry);
    }

    for command in [Command::JumpToTodayAndEdit, Command::JumpToPreviousDay] {
        let (mut executor, _) = day_with_only_frontmatter();
        stream(&mut executor, 19, 20);
        let entry = format!("{command:?}");
        run(&mut executor, command);
        let block = active(&executor);
        assert_types_into(&mut executor, block, &entry);
    }
}

#[test]
fn deleting_the_last_content_block_leaves_an_empty_one() {
    let mut document = Document::new();
    let only = add_day(&mut document, 20, &["only"])[0];
    number(&mut document, 20);
    let mut executor = executor(document, only);
    single(&mut executor, 20);
    set_selected_block(&mut executor, Some(only));

    run(&mut executor, Command::DeleteSelectionSubtree);
    assert_eq!(roots(&executor, 20), [LINE, ""]);
    let replacement = active(&executor);
    assert_eq!(text(&executor, replacement), "");

    run(&mut executor, Command::Undo);
    assert_eq!(roots(&executor, 20), [LINE, "only"]);
    run(&mut executor, Command::Redo);
    assert_eq!(roots(&executor, 20), [LINE, ""]);
}

#[test]
fn restored_view_state_and_undo_step_leave_the_frontmatter() {
    let mut document = Document::new();
    let today = add_day(&mut document, 20, &["today"])[0];
    let line = number(&mut document, 20);
    let older = add_day(&mut document, 19, &["older"])[0];
    let mut executor = executor(document, older);
    let edit_line = EditorMode::Edit {
        cursor: Cursor::new(line, 0),
        char_selection: None,
    };
    let select_line = EditorMode::Select {
        selected_block: Some(line),
        multi_block_selection: None,
        table_row_selection: None,
    };

    let targets = [
        crate::core::view_state::ViewTarget::SinglePage(day_key(20)),
        crate::core::view_state::ViewTarget::JournalStream,
    ];
    for target in targets {
        for mode in [edit_line.clone(), select_line.clone()] {
            let state = crate::core::view_state::ViewState::new(mode, 0, None);
            executor.restore_view_state(&target, state);
            if target == crate::core::view_state::ViewTarget::JournalStream {
                assert_ne!(active(&executor), line, "{target:?}");
            } else {
                assert_eq!(active(&executor), today, "{target:?}");
            }
        }
    }

    single(&mut executor, 20);
    executor.single_page_cursor_context = SinglePageCursorContext::MainContent;
    set_cursor(&mut executor, today, 0);
    run(&mut executor, Command::InsertText { text: "a".into() });
    executor
        .undo_stack
        .last_mut()
        .expect("undo step")
        .before_mode = edit_line;
    run(&mut executor, Command::Undo);
    assert_eq!(active(&executor), today);
}

#[test]
fn opening_a_frontmatter_line_as_source_lands_on_content() {
    let mut document = Document::new();
    let older = add_day(&mut document, 19, &["older"])[0];
    let today = add_day(&mut document, 20, &["today"])[0];
    let line = number(&mut document, 20);
    let mut executor = executor(document, older);
    single(&mut executor, 19);

    let result = executor.open_query_result_source(day_key(20), Some(line));

    assert!(result.success);
    assert_eq!(active(&executor), today);
}

#[test]
fn page_properties_command_has_no_effect_on_a_journal_day() {
    let mut document = Document::new();
    let today = add_day(&mut document, 20, &["today"])[0];
    document.get_or_create_page("Note".to_string());
    let note = document.create_block_with_text("[[2025_12_20]]");
    document.add_root_block_to_page(&PageKey::from_name("Note"), note);
    document.clear_all_dirty_flags();
    let mut executor = executor(document, today);
    single(&mut executor, 20);

    let assert_no_effect = |executor: &mut CommandExecutor, block: BlockId| {
        run(executor, Command::GoToPageProperty);
        assert_eq!(active(executor), block);
        assert_eq!(roots(executor, 20), ["today"]);
        assert!(executor.document.pages().all(|page| !page.dirty));
    };
    assert_no_effect(&mut executor, today);

    // A backlink row of another page on the journal day.
    executor.single_page_cursor_context = SinglePageCursorContext::Backlinks;
    set_selected_block(&mut executor, Some(note));
    assert_no_effect(&mut executor, note);

    stream(&mut executor, 20, 20);
    set_cursor(&mut executor, today, 0);
    assert_no_effect(&mut executor, today);
}

/// Today's page with a frontmatter line that links `target`, so the line is a
/// backlink row of that page.
fn linking_frontmatter(target: &str) -> (CommandExecutor, BlockId, BlockId, BlockId) {
    let mut document = Document::new();
    let older = add_day(&mut document, 19, &["older"])[0];
    let today = add_day(&mut document, 20, &["today"])[0];
    let line = document
        .add_property_block(&day_key(20), &format!("see:: [[{target}]]"))
        .expect("page");
    document.get_or_create_page("Alpha".to_string());
    let alpha = document.create_block_with_text("alpha");
    document.add_root_block_to_page(&PageKey::from_name("Alpha"), alpha);
    (executor(document, older), today, line, alpha)
}

fn select_backlink_row(executor: &mut CommandExecutor, block: BlockId) {
    executor.single_page_cursor_context = SinglePageCursorContext::Backlinks;
    set_selected_block(executor, Some(block));
}

#[test]
fn opening_a_frontmatter_backlink_source_lands_on_content() {
    let (mut executor, today, line, alpha) = linking_frontmatter("Alpha");
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Alpha"));
    select_backlink_row(&mut executor, line);
    assert_ne!(active(&executor), alpha);

    assert!(executor.open_backlink_source(day_key(20), line).success);

    assert_eq!(active(&executor), today);
}

#[test]
fn opening_a_frontmatter_self_backlink_source_lands_on_content() {
    let (mut executor, today, line, _) = linking_frontmatter("2025_12_20");
    single(&mut executor, 20);
    select_backlink_row(&mut executor, line);
    executor.save_current_view_state(0);

    assert!(executor.open_backlink_source(day_key(20), line).success);

    assert_eq!(active(&executor), today);
}

#[test]
fn jumping_to_a_frontmatter_block_lands_on_content() {
    let (mut executor, today, line, _) = linking_frontmatter("Alpha");
    run(
        &mut executor,
        Command::OpenPageAndJumpToBlock {
            page_key: day_key(20),
            block_id: line,
        },
    );
    assert_eq!(active(&executor), today);
}

/// An excerpt of the frontmatter line, opened from its backlink row on Alpha.
fn frontmatter_excerpt_from_backlinks() -> (CommandExecutor, BlockId) {
    let (mut executor, today, line, _) = linking_frontmatter("Alpha");
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Alpha"));
    select_backlink_row(&mut executor, line);
    run(&mut executor, Command::OpenBlockExcerpt);
    assert_eq!(active(&executor), line);
    (executor, today)
}

#[test]
fn navigating_back_to_a_frontmatter_excerpt_lands_on_content() {
    let (mut executor, today) = frontmatter_excerpt_from_backlinks();
    run(
        &mut executor,
        Command::OpenPageByName {
            query: "Alpha".into(),
        },
    );

    run(&mut executor, Command::NavigateBack);

    assert_eq!(executor.view_mode, ViewMode::single_page(day_key(20)));
    assert_eq!(active(&executor), today);
}

#[test]
fn navigating_forward_to_a_frontmatter_excerpt_lands_on_content() {
    let (mut executor, today) = frontmatter_excerpt_from_backlinks();
    run(&mut executor, Command::NavigateBack);

    run(&mut executor, Command::NavigateForward);

    assert_eq!(executor.view_mode, ViewMode::single_page(day_key(20)));
    assert_eq!(active(&executor), today);
}

#[test]
fn undo_keeps_the_cursor_on_a_frontmatter_excerpt_root() {
    let (mut executor, _, line, _) = linking_frontmatter("Alpha");
    executor.view_mode = ViewMode::block_excerpt(day_key(20), line);
    set_cursor(&mut executor, line, 0);
    run(&mut executor, Command::InsertText { text: "a".into() });

    for command in [Command::Undo, Command::Redo] {
        run(&mut executor, command.clone());
        assert_eq!(active(&executor), line, "{command:?}");
    }
}

#[test]
fn page_search_of_a_single_day_ignores_frontmatter() {
    let mut document = Document::new();
    let today = add_day(&mut document, 20, &["numbered"])[0];
    number(&mut document, 20);
    let mut executor = executor(document, today);
    single(&mut executor, 20);
    let mut search = crate::ui::page_search::PageSearchState::default();

    search.open(&mut executor);
    for c in "numbered".chars() {
        search.insert_char(c, &mut executor);
    }

    assert_eq!(search.match_count(), 1);
}

#[test]
fn a_normal_page_still_reaches_its_property_lines() {
    let mut document = Document::new();
    document.get_or_create_page("Note".to_string());
    let key = PageKey::from_name("Note");
    let body = document.create_block_with_text("body");
    document.add_root_block_to_page(&key, body);
    let line = document.add_property_block(&key, LINE).expect("page");
    let mut executor = executor(document, body);
    executor.view_mode = ViewMode::single_page(key.clone());

    run(&mut executor, Command::MoveUp);
    assert_eq!(active(&executor), line);

    set_cursor(&mut executor, body, 0);
    run(&mut executor, Command::DocumentHome);
    assert_eq!(active(&executor), line);

    set_selected_block(&mut executor, Some(body));
    run(&mut executor, Command::SelectPrevBlock);
    assert_eq!(active(&executor), line);

    set_cursor(&mut executor, body, 0);
    run(&mut executor, Command::GoToPageProperty);
    assert_eq!(active(&executor), line);
    let page: &Page = executor.document.get_page(&key).unwrap();
    assert_eq!(page.root_blocks, [line, body]);
}
