// Following external links of any scheme (spec/65-link-navigation.md §2.3,
// §2.4, N7a, N7b)

use crate::core::commands::link_open::launched_urls;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::{LinkSchemeTable, LinksConfig};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

const ONENOTE_TARGET: &str =
    "onenote:https://d.docs.live.net/x/Notes.one#Meeting&section-id={A}&end";

fn with_onenote() -> LinkSchemeTable {
    LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table
}

fn executor_with_text(text: &str, cursor_offset: usize) -> (CommandExecutor, PageKey, BlockId) {
    let mut document = Document::new();
    let page_key = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let block_id = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&page_key, block_id));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, cursor_offset),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());
    (executor, page_key, block_id)
}

fn follow_link_at(executor: &mut CommandExecutor, block_id: BlockId, offset: usize) {
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, offset),
        char_selection: None,
    };
    let result = executor.execute(Command::FollowLink);
    assert!(result.success);
}

#[test]
fn n7a_follow_bare_email_and_mailto_hands_mailto_uri_to_launcher() {
    let text = "Write to max@example.com or mailto:team@example.com?subject=Hi";
    let (mut executor, page_key, block_id) = executor_with_text(text, 0);
    launched_urls::take();

    follow_link_at(&mut executor, block_id, text.find("max@").unwrap() + 3);
    follow_link_at(&mut executor, block_id, text.find("mailto:").unwrap() + 8);

    assert_eq!(
        launched_urls::take(),
        vec![
            "mailto:max@example.com".to_string(),
            "mailto:team@example.com?subject=Hi".to_string(),
        ]
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
    assert!(executor.status_alert().is_none());
}

#[test]
fn n7b_follow_configured_scheme_markdown_link_hands_full_uri_to_launcher() {
    let text = format!("[Meeting]({ONENOTE_TARGET})");
    let (mut executor, page_key, block_id) = executor_with_text(&text, 0);
    executor.set_link_schemes(with_onenote());
    launched_urls::take();

    follow_link_at(&mut executor, block_id, 3);

    assert_eq!(launched_urls::take(), vec![ONENOTE_TARGET.to_string()]);
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}

#[test]
fn n7b_without_configured_scheme_only_embedded_https_is_a_link() {
    let text = format!("[Meeting]({ONENOTE_TARGET})");
    let (mut executor, _, block_id) = executor_with_text(&text, 0);
    launched_urls::take();

    follow_link_at(&mut executor, block_id, 3);
    assert!(launched_urls::take().is_empty());

    follow_link_at(&mut executor, block_id, text.find("https://").unwrap() + 3);
    assert_eq!(
        launched_urls::take(),
        vec![ONENOTE_TARGET["onenote:".len()..].to_string()]
    );
}

#[test]
fn reference_pane_execution_of_external_scheme_link_is_silent_noop() {
    let text = "Call tel:+49301234567 or max@example.com";
    let (mut executor, _, block_id) = executor_with_text(text, 0);
    launched_urls::take();

    for offset in [
        text.find("tel:").unwrap() + 5,
        text.find("max@").unwrap() + 3,
    ] {
        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, offset),
            char_selection: None,
        };
        let result = executor.execute(Command::OpenActionableTargetInReferencePane);
        assert!(result.success);
        assert!(executor.pane_state.reference().is_none());
        assert!(executor.status_alert().is_none());
    }
    assert!(launched_urls::take().is_empty());
}

#[test]
fn indexed_link_opening_over_mixed_page_email_and_tel_links() {
    let text = "See [[Page A]], max@example.com and tel:+49301234567";
    let (mut executor, page_key, block_id) = executor_with_text(text, 0);
    let target_key = PageKey::from_name("Page A");
    executor.document.get_or_create_page("Page A".to_string());
    let target_block = executor.document.create_block();
    assert!(
        executor
            .document
            .add_root_block_to_page(&target_key, target_block)
    );
    let select_source = |executor: &mut CommandExecutor| {
        executor.view_mode = ViewMode::single_page(page_key.clone());
        executor.editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        };
    };
    launched_urls::take();

    for index in [1, 2] {
        select_source(&mut executor);
        let result = executor.execute(Command::OpenLinkAtIndex { index });
        assert!(result.success);
        assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    }
    assert_eq!(
        launched_urls::take(),
        vec![
            "mailto:max@example.com".to_string(),
            "tel:+49301234567".to_string(),
        ]
    );

    select_source(&mut executor);
    assert!(
        executor
            .execute(Command::OpenLinkAtIndex { index: 0 })
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
    assert!(launched_urls::take().is_empty());
}

#[test]
fn launcher_failure_for_configured_scheme_shows_failed_to_open_url() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.handle_http_link_open_result(
        ONENOTE_TARGET,
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no application registered for scheme",
        )),
    );

    assert!(result.success);
    let alert = executor.status_alert().expect("error alert should be set");
    assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
    assert_eq!(alert.message, "Failed to open URL");
}
