//! Logging of page validation warnings (spec/11-data-integrity.md §3.3).

use std::fs;

use tempfile::TempDir;

use super::*;
use crate::core::config::AppConfig;
use crate::core::logging::test_support::{init_test_logging, read_log};

/// Log lines with the `VALIDATION_WARNING` event for `page_key`.
///
/// The global test log is shared by all tests, so entries are selected by a
/// page key that is unique to the calling test.
fn validation_lines_for(page_key: &PageKey) -> Vec<String> {
    let log_path = init_test_logging();
    let page_field = format!("page={}", page_key.as_str());
    read_log(&log_path)
        .lines()
        .filter(|line| line.contains(" VALIDATION_WARNING "))
        .filter(|line| line.split(' ').any(|field| field == page_field))
        .map(str::to_string)
        .collect()
}

fn unique_page_key(prefix: &str) -> PageKey {
    PageKey::from_name(&format!("{}-{}", prefix, BlockId::new()))
}

fn assert_fields(line: &str, expected: &[String]) {
    let fields: Vec<&str> = line.split(' ').collect();
    for field in expected {
        assert!(
            fields.contains(&field.as_str()),
            "missing `{}` in log line: {}",
            field,
            line
        );
    }
}

#[test]
fn test_log_validation_report_writes_one_entry_per_warning_variant() {
    init_test_logging();
    let page_key = unique_page_key("validation-log-variants");
    let root_id = BlockId::new();
    let parent_id = BlockId::new();
    let missing_child_id = BlockId::new();
    let cycle_parent_id = BlockId::new();
    let cycle_child_id = BlockId::new();
    let inconsistent_id = BlockId::new();
    let expected_parent_id = BlockId::new();
    let orphan_id = BlockId::new();

    let mut report = ValidationReport::new();
    report.add_warning(ValidationWarning::MissingRootBlock {
        page_key: page_key.clone(),
        block_id: root_id,
    });
    report.add_warning(ValidationWarning::MissingChild {
        parent_id,
        child_id: missing_child_id,
    });
    report.add_warning(ValidationWarning::CircularChildReference {
        parent_id: cycle_parent_id,
        child_id: cycle_child_id,
    });
    report.add_warning(ValidationWarning::InconsistentParent {
        block_id: inconsistent_id,
        expected: Some(expected_parent_id),
        actual: None,
    });
    report.add_warning(ValidationWarning::OrphanedBlock {
        block_id: orphan_id,
    });

    log_validation_report(&page_key, &report);

    let lines = validation_lines_for(&page_key);
    assert_eq!(
        lines.len(),
        5,
        "expected one entry per warning: {:?}",
        lines
    );
    let page = format!("page={}", page_key.as_str());

    assert_fields(
        &lines[0],
        &[
            "type=missing_root_block".to_string(),
            page.clone(),
            format!("block={}", root_id),
            "action=removed_from_root_blocks".to_string(),
        ],
    );
    assert_fields(
        &lines[1],
        &[
            "type=missing_child".to_string(),
            page.clone(),
            format!("parent={}", parent_id),
            format!("child={}", missing_child_id),
            "action=removed_from_children".to_string(),
        ],
    );
    assert_fields(
        &lines[2],
        &[
            "type=circular_child_reference".to_string(),
            page.clone(),
            format!("parent={}", cycle_parent_id),
            format!("child={}", cycle_child_id),
            "action=removed_from_children".to_string(),
        ],
    );
    assert_fields(
        &lines[3],
        &[
            "type=inconsistent_parent".to_string(),
            page.clone(),
            format!("block={}", inconsistent_id),
            format!("expected={}", expected_parent_id),
            "actual=none".to_string(),
            "action=none".to_string(),
        ],
    );
    assert_fields(
        &lines[4],
        &[
            "type=orphaned_block".to_string(),
            page,
            format!("block={}", orphan_id),
            "action=none".to_string(),
        ],
    );
}

#[test]
fn test_log_validation_report_without_warnings_writes_nothing() {
    init_test_logging();
    let page_key = unique_page_key("validation-log-empty");

    log_validation_report(&page_key, &ValidationReport::new());

    assert!(validation_lines_for(&page_key).is_empty());
}

#[test]
fn test_load_document_valid_page_writes_no_validation_warning() {
    init_test_logging();
    let workspace = TempDir::new().unwrap();
    let pages_dir = workspace.path().join("pages");
    fs::create_dir_all(&pages_dir).unwrap();
    let page_key = unique_page_key("validation-log-load");
    fs::write(
        pages_dir.join(format!("{}.md", page_key.as_str())),
        "- Parent\n  - Child\n- Sibling\n",
    )
    .unwrap();

    let doc = load_document(workspace.path(), &AppConfig::default()).unwrap();

    assert!(doc.get_page(&page_key).is_some());
    assert!(validation_lines_for(&page_key).is_empty());
}
