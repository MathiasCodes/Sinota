use super::*;
use crate::core::document::BlockId;
use crate::core::logging::test_support::{init_test_logging, read_log};

// ===== Navigation errors for missing blocks (spec 11 §4.1, §5 AC2) =====

/// Return the `NAVIGATION_ERROR` entries of the shared test log for `block_id`.
fn navigation_errors_for(block_id: BlockId) -> Vec<String> {
    let log_path = init_test_logging();
    let block_field = format!("block={:?} ", block_id);
    read_log(&log_path)
        .lines()
        .filter(|line| line.contains("NAVIGATION_ERROR") && line.contains(&block_field))
        .map(String::from)
        .collect()
}

fn new_executor() -> CommandExecutor {
    init_test_logging();
    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000)
}

fn page_key_of(executor: &CommandExecutor, block_id: BlockId) -> PageKey {
    executor
        .document
        .find_page_of_block(&block_id)
        .unwrap()
        .key
        .clone()
}

fn assert_skipped(missing: BlockId, context: &str) {
    let entries = navigation_errors_for(missing);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(
        entries[0].contains(&format!("context={context}")),
        "{entries:?}"
    );
    assert!(entries[0].contains("action=skipped"), "{entries:?}");
}

#[test]
fn next_block_in_page_skips_missing_first_child() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let missing = BlockId::new();
    executor
        .document
        .get_block_mut(&root)
        .unwrap()
        .children
        .push(missing);
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(root));

    assert_eq!(executor.next_block_in_page(root), Some(child));
    assert_skipped(missing, "next_block_in_page.child");
}

#[test]
fn next_block_in_page_with_only_missing_children_falls_back() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let page_key = page_key_of(&executor, root);
    let missing = BlockId::new();
    executor
        .document
        .get_block_mut(&root)
        .unwrap()
        .children
        .push(missing);
    let sibling = executor.document.create_block_with_text("sibling");
    executor.document.add_root_block_to_page(&page_key, sibling);

    assert_eq!(executor.next_block_in_page(root), Some(sibling));
    assert_skipped(missing, "next_block_in_page.child");

    let lone = new_executor();
    let lone_root = cursor_block_id(&lone);
    let mut lone = lone;
    let missing_only = BlockId::new();
    lone.document
        .get_block_mut(&lone_root)
        .unwrap()
        .children
        .push(missing_only);
    assert_eq!(lone.next_block_in_page(lone_root), None);
}

#[test]
fn next_block_in_page_skips_missing_sibling_between_valid_siblings() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let first = executor.document.create_block_with_text("first");
    let missing = BlockId::new();
    let last = executor.document.create_block_with_text("last");
    executor.document.set_parent(&first, Some(root));
    executor
        .document
        .get_block_mut(&root)
        .unwrap()
        .children
        .push(missing);
    executor.document.set_parent(&last, Some(root));

    assert_eq!(executor.next_block_in_page(first), Some(last));
    assert_skipped(missing, "next_block_in_page.sibling");
    assert_eq!(executor.previous_block_in_page(last), Some(first));
}

#[test]
fn next_block_in_page_skips_missing_root() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let page_key = page_key_of(&executor, root);
    let missing = BlockId::new();
    executor
        .document
        .get_page_mut(&page_key)
        .unwrap()
        .root_blocks
        .push(missing);
    let last = executor.document.create_block_with_text("last");
    executor.document.add_root_block_to_page(&page_key, last);

    assert_eq!(executor.next_block_in_page(root), Some(last));
    assert_skipped(missing, "next_block_in_page.root");
}

#[test]
fn next_block_in_page_with_only_missing_roots_returns_none() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let page_key = page_key_of(&executor, root);
    let missing = BlockId::new();
    executor
        .document
        .get_page_mut(&page_key)
        .unwrap()
        .root_blocks
        .push(missing);

    assert_eq!(executor.next_block_in_page(root), None);
    assert_skipped(missing, "next_block_in_page.root");
}

#[test]
fn next_block_in_stream_skips_missing_first_root_of_next_day() {
    use crate::core::view_mode::{DateRange, ViewMode};

    let mut executor = new_executor();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let key_20 = PageKey::from_name(&crate::core::journal::format_journal_filename(date_20));
    let key_21 = PageKey::from_name(&crate::core::journal::format_journal_filename(date_21));
    executor
        .document
        .get_or_create_page(crate::core::journal::format_journal_filename(date_20));
    executor
        .document
        .get_or_create_page(crate::core::journal::format_journal_filename(date_21));
    let block_21 = executor.document.create_block_with_text("day 21");
    executor.document.add_root_block_to_page(&key_21, block_21);
    let missing = BlockId::new();
    executor
        .document
        .get_page_mut(&key_20)
        .unwrap()
        .root_blocks
        .push(missing);
    let block_20 = executor.document.create_block_with_text("day 20");
    executor.document.add_root_block_to_page(&key_20, block_20);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date_21,
        loaded_range: DateRange::new(date_20, date_21),
    };

    assert_eq!(executor.next_block_in_stream(block_21), Some(block_20));
    assert_skipped(missing, "next_block_in_stream.root");
    assert_eq!(executor.previous_block_in_stream(block_20), Some(block_21));
}

#[test]
fn move_up_with_missing_parent_keeps_cursor_and_logs_parent_id() {
    let mut executor = new_executor();
    let child = executor.document.create_block_with_text("child");
    let missing_parent = BlockId::new();
    executor.document.get_block_mut(&child).unwrap().parent = Some(missing_parent);
    set_cursor(&mut executor, child, 0);

    let result = executor.execute(Command::MoveUp);

    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), child);
    let entries = navigation_errors_for(missing_parent);
    assert!(
        entries
            .iter()
            .any(|e| e.contains("context=previous_block_in_page.parent")
                && e.contains("action=no_target")),
        "{entries:?}"
    );
}

#[test]
fn next_block_in_page_logs_missing_parent() {
    let mut executor = new_executor();
    let child = executor.document.create_block();
    let missing_parent = BlockId::new();
    executor.document.get_block_mut(&child).unwrap().parent = Some(missing_parent);

    assert_eq!(executor.next_block_in_page(child), None);

    let entries = navigation_errors_for(missing_parent);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].contains("context=next_block_in_page.parent"));
    assert!(entries[0].contains("action=no_target"));
}

#[test]
fn page_navigation_logs_missing_current_block() {
    let executor = new_executor();
    let missing = BlockId::new();

    assert_eq!(executor.previous_block_in_page(missing), None);
    assert_eq!(executor.next_block_in_page(missing), None);
    assert_eq!(
        executor.next_block_in_stream_with_virtual_sections(missing),
        None
    );

    let entries = navigation_errors_for(missing);
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert!(entries[0].contains("context=previous_block_in_page.current"));
    assert!(entries[1].contains("context=next_block_in_page.current"));
    assert!(entries[2].contains("context=next_block_in_stream_with_virtual_sections.current"));
    assert!(entries.iter().all(|e| e.contains("action=no_target")));
}

#[test]
fn deepest_last_descendant_skips_missing_last_child() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(root));
    let missing = BlockId::new();
    executor
        .document
        .get_block_mut(&root)
        .unwrap()
        .children
        .push(missing);

    assert_eq!(executor.deepest_last_descendant(root), Some(child));
    assert_skipped(missing, "deepest_last_descendant.child");
}

#[test]
fn deepest_last_descendant_with_only_missing_children_returns_block() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let missing = BlockId::new();
    executor
        .document
        .get_block_mut(&root)
        .unwrap()
        .children
        .push(missing);

    assert_eq!(executor.deepest_last_descendant(root), Some(root));
}

#[test]
fn previous_block_in_page_logs_block_not_listed_in_parent() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let child = executor.document.create_block();
    // Parent link without the matching entry in the parent's children.
    executor.document.get_block_mut(&child).unwrap().parent = Some(root);

    assert_eq!(executor.previous_block_in_page(child), None);

    let entries = navigation_errors_for(child);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].contains("context=previous_block_in_page.parent_children"));
}

#[test]
fn block_without_page_is_not_logged() {
    let mut executor = new_executor();
    let orphan = executor.document.create_block();

    assert_eq!(executor.previous_block_in_page(orphan), None);
    assert_eq!(executor.next_block_in_page(orphan), None);

    assert!(navigation_errors_for(orphan).is_empty());
}

#[test]
fn consistent_document_navigation_logs_no_navigation_error() {
    let mut executor = new_executor();
    let root = cursor_block_id(&executor);
    let page_key = page_key_of(&executor, root);
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(root));
    let sibling = executor.document.create_block_with_text("sibling");
    executor.document.add_root_block_to_page(&page_key, sibling);

    assert_eq!(executor.next_block_in_page(root), Some(child));
    assert_eq!(executor.next_block_in_page(child), Some(sibling));
    assert_eq!(executor.next_block_in_page(sibling), None);
    assert_eq!(executor.previous_block_in_page(sibling), Some(child));
    assert_eq!(executor.previous_block_in_page(child), Some(root));
    assert_eq!(executor.previous_block_in_page(root), None);
    set_cursor(&mut executor, root, 0);
    for command in [Command::MoveDown, Command::MoveDown, Command::MoveUp] {
        assert!(executor.execute(command).success);
    }

    for block_id in [root, child, sibling] {
        assert!(navigation_errors_for(block_id).is_empty());
    }
}
