use super::super::executor::CommandExecutor;
use super::super::types::{Command, CommandResult, EditorMode, InvalidationSet};
use chrono::{Offset, TimeZone};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_cycle_task_status(&mut self) -> CommandResult {
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let (target_block_id, cursor_offset, char_selection) = match &self.editor_mode {
            EditorMode::Edit {
                cursor,
                char_selection,
            } => (
                cursor.block_id,
                Some(cursor.byte_offset),
                char_selection.clone(),
            ),
            EditorMode::Select {
                selected_block: Some(block_id),
                ..
            } => (*block_id, None, None),
            _ => return CommandResult::failure(),
        };

        let target_is_active = if matches!(
            self.view_mode,
            crate::core::view_mode::ViewMode::TasksOverview { .. }
        ) {
            matches!(self.editor_mode, EditorMode::Select { .. })
                && self
                    .selected_tasks_overview_source()
                    .is_some_and(|(_, selected)| selected == target_block_id)
        } else {
            self.is_active_editable_content_source(target_block_id)
        };
        if !target_is_active {
            return CommandResult::failure();
        }

        let (new_text, old_prefix_len, new_prefix_len, was_empty, inserted_at, inserted_len) = {
            let block = match self.document.get_block(&target_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let block_text = block.text.to_string();
            let was_empty = block_text.is_empty();
            let now = (self.now_fn)();
            let Some((new_text, old_prefix_len, new_prefix_len, inserted_at, inserted_len)) =
                cycle_task_status_text(&block_text, now)
            else {
                let invalid_doing_tracking = crate::core::format::detect_task_status(&block_text)
                    .is_some_and(|status| status.status == crate::core::format::TaskStatus::Doing)
                    && !matches!(
                        crate::core::format::TimeTracking::parse(&block_text).evaluate(now),
                        crate::core::format::TimeTrackingState::Valid { .. }
                    );
                return if invalid_doing_tracking {
                    CommandResult::failure_with_reason(
                        super::super::types::CommandFailureReason::InvalidTaskTrackingData,
                    )
                } else {
                    CommandResult::failure()
                };
            };
            (
                new_text,
                old_prefix_len,
                new_prefix_len,
                was_empty,
                inserted_at,
                inserted_len,
            )
        };

        let old_status = self
            .document
            .get_block(&target_block_id)
            .and_then(|block| crate::core::format::detect_task_status(&block.text.to_string()))
            .map(|info| info.status);
        let new_status = crate::core::format::detect_task_status(&new_text).map(|info| info.status);
        let mut fold_state_changed = false;

        {
            let block = match self.document.get_block_mut(&target_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.text = crate::core::text::TextBuffer::from_str(&new_text);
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
        self.wrap_cache.invalidate_block(target_block_id);

        if let EditorMode::Edit {
            cursor,
            char_selection: mode_selection,
        } = &mut self.editor_mode
            && cursor.block_id == target_block_id
        {
            if let Some(old_offset) = cursor_offset {
                cursor.byte_offset = remap_cycle_task_status_offset(
                    old_offset,
                    old_prefix_len,
                    new_prefix_len,
                    new_text.len(),
                    was_empty,
                    inserted_at,
                    inserted_len,
                );
                cursor.clear_preferred_visual_x();
            }

            *mode_selection =
                char_selection.map(|selection| crate::core::commands::types::CharSelection {
                    anchor_offset: remap_cycle_task_status_offset(
                        selection.anchor_offset,
                        old_prefix_len,
                        new_prefix_len,
                        new_text.len(),
                        was_empty,
                        inserted_at,
                        inserted_len,
                    ),
                });
        }

        self.record_transaction(Command::CycleTaskStatus, before_state, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(target_block_id);
        if fold_state_changed {
            invalidations.add_viewport();
        }
        CommandResult::success(invalidations)
    }
}

fn remap_cycle_task_status_offset(
    old_offset: usize,
    old_prefix_len: usize,
    new_prefix_len: usize,
    new_text_len: usize,
    was_empty: bool,
    inserted_at: Option<usize>,
    inserted_len: usize,
) -> usize {
    if was_empty && old_offset == 0 && new_prefix_len > 0 {
        return new_prefix_len.min(new_text_len);
    }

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
        if mapped >= insertion {
            mapped = mapped.saturating_add(inserted_len);
        }
    }
    mapped.min(new_text_len)
}

fn cycle_task_status_text(
    text: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<(String, usize, usize, Option<usize>, usize)> {
    use crate::core::format::TaskStatus;

    let current_status = crate::core::format::detect_task_status(text);
    let old_prefix_len = current_status.map(|s| s.content_start).unwrap_or(0);
    let suffix = &text[old_prefix_len..];

    let next_prefix = match current_status.map(|s| s.status) {
        None => "TODO ",
        Some(TaskStatus::Todo) => "DOING ",
        Some(TaskStatus::Doing) => "DONE ",
        Some(TaskStatus::Done) => "",
    };

    let mut suffix = suffix.to_owned();
    let mut inserted_at = None;
    let mut inserted_len = 0;
    if current_status.is_some_and(|status| status.status == TaskStatus::Doing) {
        let tracking = crate::core::format::TimeTracking::parse(text);
        let open = if tracking.intervals.is_empty() && tracking.error.is_none() {
            false
        } else {
            let crate::core::format::TimeTrackingState::Valid { open, .. } = tracking.evaluate(now)
            else {
                return None;
            };
            open
        };
        if open {
            let interval = tracking
                .intervals
                .iter()
                .find(|interval| interval.end.is_none())?;
            let offset = chrono::Local
                .offset_from_utc_datetime(&now.naive_utc())
                .fix();
            let end = now.with_timezone(&offset).format("%Y-%m-%dT%H:%M:%S%:z");
            let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
            let line_start = lines
                .iter()
                .take(interval.line)
                .map(|line| line.len() + 1)
                .sum::<usize>();
            let line = lines.get_mut(interval.line)?;
            inserted_at = Some(line_start + line.len());
            let closing = format!(" / {end}");
            inserted_len = closing.len();
            line.push_str(&closing);
            suffix = lines.join("\n")[old_prefix_len..].to_owned();
        }
    }

    let mut new_text = String::with_capacity(next_prefix.len() + suffix.len());
    new_text.push_str(next_prefix);
    new_text.push_str(&suffix);
    Some((
        new_text,
        old_prefix_len,
        next_prefix.len(),
        inserted_at,
        inserted_len,
    ))
}
