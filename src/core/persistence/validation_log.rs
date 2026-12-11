//! Logging of page validation warnings (spec 11 §3.3).

use crate::core::document::{BlockId, PageKey};
use crate::core::logging::LogLevel;

use super::{ValidationReport, ValidationWarning};

/// Event type written for every validation warning.
pub(crate) const VALIDATION_WARNING_EVENT: &str = "VALIDATION_WARNING";

/// Write one `VALIDATION_WARNING` entry per warning in `report`.
///
/// `page_key` is the key of the page the report belongs to. A report without
/// warnings writes nothing.
pub(crate) fn log_validation_report(page_key: &PageKey, report: &ValidationReport) {
    for warning in report.warnings() {
        log_validation_warning(page_key, warning);
    }
}

fn log_validation_warning(page_key: &PageKey, warning: &ValidationWarning) {
    let page = page_key.as_str();
    match warning {
        ValidationWarning::MissingRootBlock { block_id, .. } => crate::log_event!(
            LogLevel::Warn,
            VALIDATION_WARNING_EVENT,
            "type" => "missing_root_block",
            "page" => page,
            "block" => block_id,
            "action" => "removed_from_root_blocks"
        ),
        ValidationWarning::MissingChild {
            parent_id,
            child_id,
        } => crate::log_event!(
            LogLevel::Warn,
            VALIDATION_WARNING_EVENT,
            "type" => "missing_child",
            "page" => page,
            "parent" => parent_id,
            "child" => child_id,
            "action" => "removed_from_children"
        ),
        ValidationWarning::CircularChildReference {
            parent_id,
            child_id,
        } => crate::log_event!(
            LogLevel::Warn,
            VALIDATION_WARNING_EVENT,
            "type" => "circular_child_reference",
            "page" => page,
            "parent" => parent_id,
            "child" => child_id,
            "action" => "removed_from_children"
        ),
        ValidationWarning::InconsistentParent {
            block_id,
            expected,
            actual,
        } => crate::log_event!(
            LogLevel::Warn,
            VALIDATION_WARNING_EVENT,
            "type" => "inconsistent_parent",
            "page" => page,
            "block" => block_id,
            "expected" => optional_block(expected),
            "actual" => optional_block(actual),
            "action" => "none"
        ),
        ValidationWarning::OrphanedBlock { block_id } => crate::log_event!(
            LogLevel::Warn,
            VALIDATION_WARNING_EVENT,
            "type" => "orphaned_block",
            "page" => page,
            "block" => block_id,
            "action" => "none"
        ),
    }
}

fn optional_block(block_id: &Option<BlockId>) -> String {
    match block_id {
        Some(id) => id.to_string(),
        None => "none".to_string(),
    }
}
