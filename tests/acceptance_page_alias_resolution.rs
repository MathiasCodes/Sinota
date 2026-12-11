use sinota::core::autocomplete::{PageLinkSuggestionKind, page_link_suggestions_with_meta};
use sinota::core::commands::{Command, CommandExecutor, EditorMode, StatusAlertLevel};
use sinota::core::cursor::Cursor;
use sinota::core::document::PageKey;
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use sinota::ui::quick_open::{QuickOpenResult, QuickOpenState};
use std::cell::RefCell;
use std::rc::Rc;

fn create_executor() -> CommandExecutor {
    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000)
}

#[test]
fn acceptance_ar8_open_page_by_alias() {
    let mut executor = create_executor();
    let target_key = PageKey::from_name("Project Phoenix");
    executor
        .document
        .get_or_create_page("Project Phoenix".to_string());
    executor
        .document
        .add_property_block(&target_key, "alias:: Alpha");

    let result = executor.execute(Command::OpenPageByName {
        query: "Alpha".to_string(),
    });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    let page = executor.document.get_page(&target_key).unwrap();
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert_eq!(cursor.block_id, page.root_blocks[0]);
}

#[test]
fn acceptance_ar8_follow_link_resolves_alias_target() {
    let mut executor = create_executor();

    let target_key = PageKey::from_name("Project Phoenix");
    executor
        .document
        .get_or_create_page("Project Phoenix".to_string());
    executor
        .document
        .add_property_block(&target_key, "alias:: Alpha");

    let default_key = PageKey::from_name("default");
    let source_block = executor
        .document
        .get_page(&default_key)
        .unwrap()
        .root_blocks[0];
    executor
        .document
        .get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, "[[Alpha]]");
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(source_block, 2),
        char_selection: None,
    });

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn acceptance_ar8_quick_open_returns_alias_hits() {
    let mut executor = create_executor();
    let target_key = PageKey::from_name("Project Phoenix");
    executor
        .document
        .get_or_create_page("Project Phoenix".to_string());
    executor
        .document
        .add_property_block(&target_key, "alias:: Alpha");

    let mut state = QuickOpenState::new(20);
    state.open(&executor.document);
    state.set_input("Alpha".to_string(), &executor.document);

    assert!(!state.results.is_empty());
    match &state.results[0] {
        QuickOpenResult::Page { display_name, .. } => assert_eq!(display_name, "Project Phoenix"),
        _ => panic!("expected page result"),
    }
}

#[test]
fn acceptance_ar8_autocomplete_returns_alias_hits() {
    let mut executor = create_executor();
    let target_key = PageKey::from_name("Project Phoenix");
    executor
        .document
        .get_or_create_page("Project Phoenix".to_string());
    executor
        .document
        .add_property_block(&target_key, "alias:: Alpha");

    let result = page_link_suggestions_with_meta(&executor.document, "Alpha");

    assert!(!result.suggestions.is_empty());
    let existing_titles: Vec<&str> = result
        .suggestions
        .iter()
        .filter(|s| s.kind != PageLinkSuggestionKind::CreateNew)
        .map(|s| s.title.as_str())
        .collect();
    assert!(existing_titles.contains(&"Alpha"));
    assert!(existing_titles.contains(&"Project Phoenix"));
}

#[test]
fn acceptance_ar8_conflict_warning_and_tiebreak_are_deterministic() {
    let mut executor = create_executor();

    let alpha_key = PageKey::from_name("Alpha Page");
    executor
        .document
        .get_or_create_page("Alpha Page".to_string());
    executor
        .document
        .add_property_block(&alpha_key, "alias:: Shared");

    let beta_key = PageKey::from_name("Beta Page");
    executor
        .document
        .get_or_create_page("Beta Page".to_string());
    executor
        .document
        .add_property_block(&beta_key, "alias:: Shared");

    let result = executor.execute(Command::OpenPageByName {
        query: "Shared".to_string(),
    });
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha_key));

    let warning = executor.status_alert().expect("warning should be present");
    assert_eq!(warning.level, StatusAlertLevel::Warning);
    assert_eq!(
        warning.message.as_str(),
        "Ambiguous page match for 'Shared': opening 'Alpha Page'"
    );
}

#[test]
fn acceptance_ar8_journal_aliases_are_excluded_from_lookup() {
    let mut executor = create_executor();
    let journal_key = PageKey::from_name("2026_02_11");
    executor
        .document
        .get_or_create_page_with_key(journal_key.clone(), "2026-02-11".to_string());
    executor
        .document
        .add_property_block(&journal_key, "alias:: Shared");

    let result = executor.execute(Command::OpenPageByName {
        query: "Shared".to_string(),
    });
    assert!(result.success);

    let expected_created_key = PageKey::from_name("Shared");
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(expected_created_key.clone())
    );
    assert_ne!(executor.view_mode, ViewMode::single_page(journal_key));
    assert!(executor.status_alert().is_none());
}
