use super::{HeadingInfo, TaskStatus, TaskStatusInfo};

/// Detect heading markers at start of block; returns level and content start.
pub(super) fn detect_heading(text: &str) -> Option<HeadingInfo> {
    const H1: &str = "# ";
    const H2: &str = "## ";
    const H3: &str = "### ";
    const H4: &str = "#### ";

    if text.starts_with(H4) {
        Some(HeadingInfo {
            level: 4,
            content_start: H4.len(),
        })
    } else if text.starts_with(H3) {
        Some(HeadingInfo {
            level: 3,
            content_start: H3.len(),
        })
    } else if text.starts_with(H2) {
        Some(HeadingInfo {
            level: 2,
            content_start: H2.len(),
        })
    } else if text.starts_with(H1) {
        Some(HeadingInfo {
            level: 1,
            content_start: H1.len(),
        })
    } else {
        None
    }
}

/// Detect task status keyword at start of block.
pub(super) fn detect_task_status(text: &str) -> Option<TaskStatusInfo> {
    const TODO: &str = "TODO ";
    const DOING: &str = "DOING ";
    const DONE: &str = "DONE ";

    if text.starts_with(TODO) {
        Some(TaskStatusInfo {
            status: TaskStatus::Todo,
            content_start: TODO.len(),
        })
    } else if text.starts_with(DOING) {
        Some(TaskStatusInfo {
            status: TaskStatus::Doing,
            content_start: DOING.len(),
        })
    } else if text.starts_with(DONE) {
        Some(TaskStatusInfo {
            status: TaskStatus::Done,
            content_start: DONE.len(),
        })
    } else {
        None
    }
}

/// Detect an exact horizontal-rule block.
pub(super) fn detect_horizontal_rule(text: &str) -> bool {
    text == "---"
}
