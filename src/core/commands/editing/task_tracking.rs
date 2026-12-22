use super::super::executor::CommandExecutor;
use super::super::types::{
    Command, CommandFailureReason, CommandResult, EditorMode, InvalidationSet,
};
use crate::core::format::{
    TaskStatus, TimeTracking, TimeTrackingState, detect_task_status, end_before_numbering_line,
};
use chrono::{Offset, TimeZone};

#[derive(Clone, Copy)]
pub(in crate::core::commands) enum TaskTrackingAction {
    Start,
    Pause,
    Finish,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_task_tracking_action(
        &mut self,
        action: TaskTrackingAction,
    ) -> CommandResult {
        let cockpit = matches!(
            self.view_mode,
            crate::core::view_mode::ViewMode::TasksOverview { .. }
        );
        let target = if cockpit && matches!(self.editor_mode, EditorMode::Select { .. }) {
            self.selected_tasks_overview_source()
        } else {
            let block_id = match &self.editor_mode {
                EditorMode::Edit { cursor, .. } => cursor.block_id,
                EditorMode::Select {
                    selected_block: Some(block_id),
                    ..
                } => *block_id,
                _ => return CommandResult::failure(),
            };
            self.is_active_editable_content_source(block_id)
                .then(|| {
                    self.document
                        .find_page_of_block(&block_id)
                        .map(|page| (page.key.clone(), block_id))
                })
                .flatten()
        };
        let Some((page, block_id)) = target else {
            return CommandResult::failure();
        };
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        let original = block.text.to_string();
        if self.document.find_page_of_block(&block_id).map(|p| &p.key) != Some(&page) {
            return CommandResult::failure();
        }
        let Some(status) = detect_task_status(&original).map(|s| s.status) else {
            return CommandResult::failure();
        };
        let now = (self.now_fn)();
        let tracking = TimeTracking::parse(&original);
        let state = if tracking.intervals.is_empty() && tracking.error.is_none() {
            TimeTrackingState::Absent
        } else {
            tracking.evaluate(now)
        };
        let open = match state {
            TimeTrackingState::Valid { open, .. } => open,
            TimeTrackingState::Absent => false,
            TimeTrackingState::Invalid(_) => {
                return CommandResult::failure_with_reason(
                    CommandFailureReason::InvalidTaskTrackingData,
                );
            }
        };
        let mut lines: Vec<String> = original.split('\n').map(str::to_owned).collect();
        let mut inserted_at = None;
        let mut inserted_len = 0;
        let mut shift_at_insertion_boundary = true;
        match action {
            TaskTrackingAction::Start => {
                if open {
                    return CommandResult::failure();
                }
                let stamp = local_stamp(now);
                // A trailing numbering line stays the last line.
                let insert = unclosed_fence_index(&lines).unwrap_or_else(|| {
                    if end_before_numbering_line(&original) < original.len() {
                        lines.len() - 1
                    } else {
                        lines.len()
                    }
                });
                let time_line = format!("time:: {stamp}");
                inserted_at = Some(if insert == lines.len() {
                    shift_at_insertion_boundary = false;
                    original.len()
                } else {
                    lines.iter().take(insert).map(|line| line.len() + 1).sum()
                });
                inserted_len = time_line.len() + 1;
                lines.insert(insert, time_line);
                if status != TaskStatus::Doing {
                    replace_status(&mut lines, "DOING");
                }
            }
            TaskTrackingAction::Pause => {
                if status != TaskStatus::Doing || !open {
                    return CommandResult::failure();
                }
                let Some(interval) = tracking.intervals.iter().find(|i| i.end.is_none()) else {
                    return CommandResult::failure();
                };
                let line_start = lines
                    .iter()
                    .take(interval.line)
                    .map(|line| line.len() + 1)
                    .sum::<usize>();
                let Some(line) = lines.get_mut(interval.line) else {
                    return CommandResult::failure();
                };
                inserted_at = Some(line_start + line.len());
                let closing = format!(" / {}", local_stamp(now));
                inserted_len = closing.len();
                line.push_str(&closing);
            }
            TaskTrackingAction::Finish => {
                if status != TaskStatus::Doing
                    || tracking.intervals.is_empty() && tracking.error.is_none()
                {
                    return CommandResult::failure();
                }
                if open {
                    let Some(interval) = tracking.intervals.iter().find(|i| i.end.is_none()) else {
                        return CommandResult::failure();
                    };
                    let line_start = lines
                        .iter()
                        .take(interval.line)
                        .map(|line| line.len() + 1)
                        .sum::<usize>();
                    let Some(line) = lines.get_mut(interval.line) else {
                        return CommandResult::failure();
                    };
                    inserted_at = Some(line_start + line.len());
                    let closing = format!(" / {}", local_stamp(now));
                    inserted_len = closing.len();
                    line.push_str(&closing);
                }
                replace_status(&mut lines, "DONE");
            }
        }
        let updated = lines.join("\n");
        if updated == original {
            return CommandResult::failure();
        }
        let before = self.document.clone();
        let mode = self.editor_mode.clone();
        let old_prefix_len = detect_task_status(&original)
            .map(|info| info.content_start)
            .unwrap_or(0);
        let new_prefix_len = detect_task_status(&updated)
            .map(|info| info.content_start)
            .unwrap_or(0);
        let old_status = self
            .document
            .get_block(&block_id)
            .and_then(|block| crate::core::format::detect_task_status(&block.text.to_string()))
            .map(|info| info.status);
        let new_status = crate::core::format::detect_task_status(&updated).map(|info| info.status);
        let mut fold_state_changed = false;

        {
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.text = crate::core::text::TextBuffer::from_str(&updated);
            block.increment_revision();
            if self.task_status_auto_fold && !block.children.is_empty() {
                let target_collapsed = match (old_status, new_status) {
                    (
                        Some(crate::core::format::TaskStatus::Doing),
                        Some(crate::core::format::TaskStatus::Done),
                    ) => Some(true),
                    (Some(crate::core::format::TaskStatus::Done), None) => Some(false),
                    _ => None,
                };
                if let Some(target) = target_collapsed
                    && block.collapsed != target
                {
                    block.collapsed = target;
                    fold_state_changed = true;
                }
            }
        }
        self.wrap_cache.invalidate_block(block_id);
        if let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
            && cursor.block_id == block_id
        {
            cursor.byte_offset = remap_task_tracking_offset(
                cursor.byte_offset,
                old_prefix_len,
                new_prefix_len,
                inserted_at,
                inserted_len,
                shift_at_insertion_boundary,
            );
            cursor.clear_preferred_visual_x();
            if let Some(selection) = char_selection {
                selection.anchor_offset = remap_task_tracking_offset(
                    selection.anchor_offset,
                    old_prefix_len,
                    new_prefix_len,
                    inserted_at,
                    inserted_len,
                    shift_at_insertion_boundary,
                );
            }
        }
        let command = match action {
            TaskTrackingAction::Start => Command::StartTaskTracking,
            TaskTrackingAction::Pause => Command::PauseTaskTracking,
            TaskTrackingAction::Finish => Command::FinishTaskTracking,
        };
        self.record_transaction(command, before, mode);
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);
        if fold_state_changed {
            invalidations.add_viewport();
        }
        CommandResult::success(invalidations)
    }
}

fn remap_task_tracking_offset(
    old_offset: usize,
    old_prefix_len: usize,
    new_prefix_len: usize,
    inserted_at: Option<usize>,
    inserted_len: usize,
    shift_at_insertion_boundary: bool,
) -> usize {
    let mut mapped = if old_offset <= old_prefix_len {
        old_offset.min(new_prefix_len)
    } else {
        new_prefix_len + (old_offset - old_prefix_len)
    };
    if let Some(insertion) = inserted_at {
        let insertion = if insertion <= old_prefix_len {
            insertion.min(new_prefix_len)
        } else {
            new_prefix_len + (insertion - old_prefix_len)
        };
        if mapped > insertion || (shift_at_insertion_boundary && mapped == insertion) {
            mapped = mapped.saturating_add(inserted_len);
        }
    }
    mapped
}

fn local_stamp(now: chrono::DateTime<chrono::Utc>) -> String {
    let offset = chrono::Local
        .offset_from_utc_datetime(&now.naive_utc())
        .fix();
    now.with_timezone(&offset)
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

fn replace_status(lines: &mut [String], status: &str) {
    if let Some(info) = lines.first().and_then(|text| detect_task_status(text)) {
        let text = &lines[0];
        lines[0] = format!("{status} {}", &text[info.content_start..]);
    }
}

fn unclosed_fence_index(lines: &[String]) -> Option<usize> {
    let mut fenced = false;
    let mut opening = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        let trimmed = line.trim();
        if !fenced && trimmed.starts_with("```") {
            fenced = true;
            opening = Some(index);
        } else if fenced
            && !crate::core::markdown::parser::structure::update_fenced_code_state(true, trimmed)
        {
            fenced = false;
            opening = None;
        }
    }
    if fenced { opening } else { None }
}
