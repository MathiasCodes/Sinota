use super::super::*;
use crate::core::commands::test_helpers::set_cursor;
use crate::core::commands::types::CharSelection;
use crate::core::commands::types::{PropertyAutocompleteKind, TagAutocompleteState};
use crate::core::cursor::Cursor;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn detects_empty_query_after_double_bracket() {
    let block_id = BlockId::new();
    let text = "[[";
    let state = PageLinkAutocompleteState::detect(block_id, text, 2).unwrap();
    assert_eq!(state.block_id, block_id);
    assert_eq!(state.start_offset, 0);
    assert_eq!(state.query, "");
}

#[test]
fn detects_nearest_unclosed_entry() {
    let block_id = BlockId::new();
    let text = "one [[First]] two [[Second";
    let cursor = text.len();
    let state = PageLinkAutocompleteState::detect(block_id, text, cursor).unwrap();
    assert_eq!(state.start_offset, 18);
    assert_eq!(state.query, "Second");
}

#[test]
fn closes_when_entry_is_closed() {
    let block_id = BlockId::new();
    let text = "[[First]] tail";
    let cursor = text.len();
    let state = PageLinkAutocompleteState::detect(block_id, text, cursor);
    assert!(state.is_none());
}

#[test]
fn detects_entry_when_cursor_inside_before_close() {
    let block_id = BlockId::new();
    let text = "[[First]]";
    let cursor = 6;
    let state = PageLinkAutocompleteState::detect(block_id, text, cursor).unwrap();
    assert_eq!(state.start_offset, 0);
    assert_eq!(state.query, "Firs");
}

#[test]
fn opens_only_on_typed_double_bracket() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    assert!(executor.page_link_autocomplete.is_none());

    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    assert!(executor.page_link_autocomplete.is_some());
}

#[test]
fn does_not_open_on_cursor_move() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let cursor = executor.editor_mode.cursor().unwrap().clone();
    let block_id = cursor.block_id;
    {
        let block = executor.document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "[[alpha]]");
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 4;
    }
    executor.refresh_page_link_autocomplete();
    assert!(executor.page_link_autocomplete.is_none());
}

#[test]
fn does_not_open_with_active_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello World");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 6 }),
    };

    executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    assert!(executor.page_link_autocomplete.is_none());
}

#[test]
fn detects_empty_tag_query_after_hash() {
    let block_id = BlockId::new();
    let text = "#";
    let state = TagAutocompleteState::detect(block_id, text, 1).unwrap();
    assert_eq!(state.block_id, block_id);
    assert_eq!(state.start_offset, 0);
    assert_eq!(state.query, "");
}

#[test]
fn detects_tag_entry_with_unicode_query() {
    let block_id = BlockId::new();
    let text = "See #über";
    let cursor = text.len();
    let state = TagAutocompleteState::detect(block_id, text, cursor).unwrap();
    assert_eq!(state.start_offset, 4);
    assert_eq!(state.query, "über");
}

#[test]
fn tag_detection_requires_block_start_or_whitespace() {
    let block_id = BlockId::new();
    assert!(TagAutocompleteState::detect(block_id, "abc#tag", 7).is_none());
    assert!(TagAutocompleteState::detect(block_id, "#tag", 4).is_some());
    assert!(TagAutocompleteState::detect(block_id, "abc #tag", 8).is_some());
}

#[test]
fn opens_tag_autocomplete_only_on_typed_hash_at_valid_start() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    executor.disable_tag_autocomplete();
    executor.execute(Command::InsertText {
        text: "a".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn does_not_open_tag_autocomplete_on_cursor_move() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let cursor = executor.editor_mode.cursor().unwrap().clone();
    let block_id = cursor.block_id;
    {
        let block = executor.document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "#alpha");
    }
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 3;
    }
    executor.refresh_tag_autocomplete();
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn does_not_open_tag_autocomplete_with_active_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "Hello World");

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 11),
        char_selection: Some(CharSelection { anchor_offset: 6 }),
    };

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn second_hash_closes_tag_autocomplete_after_insertion() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    executor.execute(Command::InsertText {
        text: "tag".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn typing_space_closes_tag_autocomplete_when_cursor_leaves_span() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "tag".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    executor.execute(Command::InsertText {
        text: " ".to_string(),
    });
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn detects_property_key_query_without_delimiter() {
    let block_id = BlockId::new();
    let state = PropertyAutocompleteState::detect(block_id, "sta", 3).unwrap();
    assert_eq!(state.kind, PropertyAutocompleteKind::Key);
    assert_eq!(state.replace_start, 0);
    assert_eq!(state.replace_end, 3);
    assert_eq!(state.query, "sta");
}

#[test]
fn detects_property_value_query_for_generic_property() {
    let block_id = BlockId::new();
    let text = "status:: act";
    let state = PropertyAutocompleteState::detect(block_id, text, text.len()).unwrap();
    assert_eq!(state.kind, PropertyAutocompleteKind::Value);
    assert_eq!(state.property_key.as_deref(), Some("status"));
    assert_eq!(state.query, "act");
}

#[test]
fn detects_property_value_query_for_comma_separated_tag_segment() {
    let block_id = BlockId::new();
    let text = "tags:: alpha, pro";
    let state = PropertyAutocompleteState::detect(block_id, text, text.len()).unwrap();
    assert_eq!(state.kind, PropertyAutocompleteKind::Value);
    assert_eq!(state.property_key.as_deref(), Some("tags"));
    assert_eq!(state.query, "pro");
    assert_eq!(&text[state.replace_start..state.replace_end], "pro");
}

#[test]
fn property_autocomplete_does_not_open_on_cursor_move_alone() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    let property_id = executor
        .document
        .add_property_block(&page_key, "status:: act")
        .unwrap();
    set_cursor(&mut executor, property_id, "status:: act".len());

    executor.refresh_property_autocomplete();
    assert!(executor.property_autocomplete.is_none());
}

#[test]
fn property_autocomplete_opens_after_typing_at_line_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    let property_id = executor
        .document
        .add_property_block(&page_key, "sta")
        .unwrap();
    set_cursor(&mut executor, property_id, 3);

    let result = executor.execute(Command::InsertText {
        text: "t".to_string(),
    });
    assert!(result.success);
    assert!(executor.property_autocomplete.is_some());
}

#[test]
fn frontmatter_prefix_opens_only_on_second_colon_and_survives_query_typing() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".into());
    let id = executor.document.add_property_block(&page, "").unwrap();
    set_cursor(&mut executor, id, 0);
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.property_autocomplete.is_none());
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(
        executor
            .property_autocomplete
            .as_ref()
            .is_some_and(|state| state.prefix)
    );
    executor.execute(Command::InsertText { text: "sta".into() });
    assert_eq!(
        executor.property_autocomplete.as_ref().unwrap().query,
        "sta"
    );
}

#[test]
fn escaped_frontmatter_prefix_stays_suppressed_while_query_is_typed() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".into());
    let id = executor.document.add_property_block(&page, "").unwrap();
    set_cursor(&mut executor, id, 0);
    for text in [":", ":"] {
        executor.execute(Command::InsertText { text: text.into() });
    }
    executor.disable_property_autocomplete();
    executor.refresh_property_autocomplete();
    assert!(executor.property_autocomplete.is_none());
    executor.execute(Command::InsertText { text: "sta".into() });
    assert!(executor.property_autocomplete.is_none());
}

#[test]
fn frontmatter_prefix_completion_is_unavailable_on_journal_pages() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = crate::core::document::PageKey::from_name("2026_10_30");
    let mut journal = crate::core::document::Page::new("2026_10_30".into());
    journal.origin = crate::core::document::PageOrigin::LocalJournal;
    executor.document.insert_page(journal);
    let id = executor.document.add_property_block(&page, "").unwrap();
    set_cursor(&mut executor, id, 0);
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.property_autocomplete.is_none());
}

fn content_key_executor(text: &str) -> (CommandExecutor, BlockId) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Content keys");
    executor.document.get_or_create_page("Content keys".into());
    let block_id = executor.document.create_block_with_text(text);
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    executor.view_mode = crate::core::view_mode::ViewMode::SinglePage(page_key);
    set_cursor(&mut executor, block_id, text.len());
    (executor, block_id)
}

#[test]
fn content_key_prefix_opens_on_second_colon_and_tracks_query() {
    let (mut executor, block_id) = content_key_executor("");
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.content_block_key_autocomplete.is_none());
    executor.execute(Command::InsertText { text: ":".into() });
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert_eq!(state.block_id, block_id);
    assert_eq!(
        (state.line_start, state.replace_end, state.query.as_str()),
        (0, 2, "")
    );
    executor.execute(Command::InsertText { text: "sta".into() });
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert_eq!(
        (state.line_start, state.replace_end, state.query.as_str()),
        (0, 5, "sta")
    );
}

#[test]
fn content_key_continuation_offsets_are_byte_correct_after_unicode_line() {
    let (mut executor, _) = content_key_executor("é\n");
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: "sta".into() });
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert_eq!(
        (state.line_start, state.replace_end, state.query.as_str()),
        (3, 8, "sta")
    );
}

#[test]
fn content_key_prefix_rejects_mid_prose_indented_and_fenced_lines() {
    for initial in ["prose", " ", "```\n"] {
        let (mut executor, _) = content_key_executor(initial);
        executor.execute(Command::InsertText { text: ":".into() });
        executor.execute(Command::InsertText { text: ":".into() });
        assert!(
            executor.content_block_key_autocomplete.is_none(),
            "initial: {initial:?}"
        );
    }
}

#[test]
fn content_key_prefix_does_not_open_before_existing_line_suffix() {
    let (mut executor, block_id) = content_key_executor("Existing suffix");
    set_cursor(&mut executor, block_id, 0);
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.content_block_key_autocomplete.is_none());
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "::Existing suffix"
    );
}

#[test]
fn content_key_session_closes_when_cursor_moves() {
    let (mut executor, _) = content_key_executor("");
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.content_block_key_autocomplete.is_some());
    executor.execute(Command::MoveLeft);
    assert!(executor.content_block_key_autocomplete.is_none());
}

fn content_key_ready_for_command() -> (CommandExecutor, BlockId) {
    let (mut executor, block_id) = content_key_executor("");
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    assert!(executor.content_block_key_autocomplete.is_some());
    (executor, block_id)
}

fn assert_content_key_command_rejected(mut executor: CommandExecutor, block_id: BlockId) {
    let before = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let undo_before = executor.undo_stack_len();
    let result = executor.execute(Command::InsertContentBlockKeyAutocomplete {
        replacement: "template".into(),
    });
    assert!(
        !result.success,
        "unexpectedly accepted source text: {before:?}"
    );
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        before
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn content_key_command_rejects_ineligible_sources_selections_and_stale_text() {
    let (mut executor, block_id) = content_key_ready_for_command();
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .block_type = crate::core::document::BlockType::Property;
    assert_content_key_command_rejected(executor, block_id);

    let (mut executor, block_id) = content_key_ready_for_command();
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(
        crate::core::document::PageKey::from_name("Other page"),
    );
    assert_content_key_command_rejected(executor, block_id);

    let (mut executor, block_id) = content_key_ready_for_command();
    let state = executor.content_block_key_autocomplete.clone().unwrap();
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 2),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    };
    executor.content_block_key_autocomplete = Some(state);
    assert_content_key_command_rejected(executor, block_id);

    let (mut executor, block_id) = content_key_ready_for_command();
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str("::changed");
    assert_content_key_command_rejected(executor, block_id);

    let (mut executor, block_id) = content_key_ready_for_command();
    executor.execute(Command::MoveLeft);
    let state = crate::core::commands::ContentBlockKeyAutocompleteState {
        block_id,
        line_start: 0,
        replace_end: 2,
        query: String::new(),
        line_snapshot: "::".into(),
        key_pool: std::rc::Rc::from([]),
        workspace_generation: executor.document.workspace_generation(),
        invalidated: false,
    };
    executor.content_block_key_autocomplete = Some(state);
    assert_content_key_command_rejected(executor, block_id);
}

#[test]
fn content_key_command_rejects_wrong_journal_day_and_virtual_views() {
    use chrono::NaiveDate;
    let (mut executor, _block_id) = content_key_ready_for_command();
    let date = NaiveDate::from_ymd_opt(2026, 10, 30).unwrap();
    let other = date.succ_opt().unwrap();
    let journal_key = crate::core::document::PageKey::from_name("2026_10_30");
    let mut journal = crate::core::document::Page::new("2026_10_30".into());
    journal.origin = crate::core::document::PageOrigin::LocalJournal;
    executor.document.insert_page(journal);
    let journal_block = executor.document.create_block_with_text("::");
    executor
        .document
        .add_root_block_to_page(&journal_key, journal_block);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(journal_key.clone());
    set_cursor(&mut executor, journal_block, 2);
    executor.content_block_key_autocomplete =
        Some(crate::core::commands::ContentBlockKeyAutocompleteState {
            block_id: journal_block,
            line_start: 0,
            replace_end: 2,
            query: String::new(),
            line_snapshot: "::".into(),
            key_pool: std::rc::Rc::from([]),
            workspace_generation: executor.document.workspace_generation(),
            invalidated: false,
        });
    executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
        anchor_date: other,
        loaded_range: crate::core::view_mode::DateRange::single(other),
    };
    assert_content_key_command_rejected(executor, journal_block);

    let (mut executor, block_id) = content_key_ready_for_command();
    executor.view_mode = crate::core::view_mode::ViewMode::TasksOverview {
        page_title: "Tasks".into(),
    };
    assert_content_key_command_rejected(executor, block_id);

    let (mut executor, block_id) = content_key_ready_for_command();
    let page = executor
        .document
        .find_page_of_block(&block_id)
        .unwrap()
        .key
        .clone();
    executor.view_mode = crate::core::view_mode::ViewMode::BlockExcerpt {
        source_page: page,
        root_block_id: block_id,
    };
    assert_content_key_command_rejected(executor, block_id);
}
