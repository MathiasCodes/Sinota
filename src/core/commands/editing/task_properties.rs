//! Lossless source-text transformations for task property commands.

use crate::core::commands::executor::CommandExecutor;
use crate::core::commands::types::{Command, CommandResult, InvalidationSet};
use crate::core::document::{BlockId, PageKey};
use crate::core::format::{
    DueDateSyntax, TaskPriority, end_before_numbering_line, parse_task_metadata,
};
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskPropertyEdit {
    Due(Option<NaiveDate>),
    Priority(TaskPriority),
}

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_set_task_due(
        &mut self,
        page: PageKey,
        block: BlockId,
        date: Option<NaiveDate>,
        original: String,
    ) -> CommandResult {
        self.execute_task_property_edit(page, block, original, TaskPropertyEdit::Due(date))
    }

    pub(in crate::core::commands) fn execute_set_task_priority(
        &mut self,
        page: PageKey,
        block: BlockId,
        priority: TaskPriority,
        original: String,
    ) -> CommandResult {
        self.execute_task_property_edit(page, block, original, TaskPropertyEdit::Priority(priority))
    }

    fn execute_task_property_edit(
        &mut self,
        page: PageKey,
        block_id: BlockId,
        original: String,
        edit: TaskPropertyEdit,
    ) -> CommandResult {
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        if !matches!(
            self.view_mode,
            crate::core::view_mode::ViewMode::TasksOverview { .. }
        ) || self.selected_tasks_overview_source() != Some((page.clone(), block_id))
            || self.document.find_page_of_block(&block_id).map(|p| &p.key) != Some(&page)
            || block.text.to_string() != original
            || parse_task_metadata(&original).is_none()
        {
            return CommandResult::failure();
        }
        let Some(updated) = edit_task_property(&original, edit) else {
            return CommandResult::failure();
        };
        if updated == original {
            return CommandResult::failure();
        }
        let command = match edit {
            TaskPropertyEdit::Due(due_date) => Command::SetTaskDue {
                source_page: page,
                source_block: block_id,
                due_date,
                original_text: original.clone(),
            },
            TaskPropertyEdit::Priority(priority) => Command::SetTaskPriority {
                source_page: page,
                source_block: block_id,
                priority,
                original_text: original.clone(),
            },
        };
        let before = self.document.clone();
        let mode = self.editor_mode.clone();
        let block = self
            .document
            .get_block_mut(&block_id)
            .expect("validated source block");
        block.text = crate::core::text::TextBuffer::from_str(&updated);
        block.increment_revision();
        self.wrap_cache.invalidate_block(block_id);
        self.record_transaction(command, before, mode);
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);
        CommandResult::success(invalidations)
    }
}

/// Return changed source text only when the target field is safe to edit.
pub(super) fn edit_task_property(text: &str, edit: TaskPropertyEdit) -> Option<String> {
    let metadata = parse_task_metadata(text)?;
    let (key, invalid, value) = match edit {
        TaskPropertyEdit::Due(date) => {
            if metadata.due_error.is_some() {
                return None;
            }
            let value = date.map(|date| {
                let iso = date.format("%Y-%m-%d").to_string();
                match metadata.due_syntax {
                    Some(DueDateSyntax::Linked) => format!("[[{iso}]]"),
                    _ => iso,
                }
            });
            ("due", metadata.due_error, value)
        }
        TaskPropertyEdit::Priority(priority) => {
            if metadata.priority_error.is_some() {
                return None;
            }
            let value = match priority {
                TaskPriority::High => "high",
                TaskPriority::Normal => "normal",
                TaskPriority::Low => "low",
            };
            ("priority", metadata.priority_error, Some(value.to_string()))
        }
    };
    if invalid.is_some() {
        return None;
    }

    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut fenced = false;
    let mut target = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        let trimmed = line.trim();
        if fenced {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(true, trimmed);
            continue;
        }
        if trimmed.starts_with("```") {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(false, trimmed);
            continue;
        }
        if let Some((actual, tail)) = trimmed.split_once("::")
            && actual.eq_ignore_ascii_case(key)
            && (tail.is_empty() || tail.starts_with(' '))
        {
            target = Some(index);
            break;
        }
    }

    match (target, value) {
        (Some(index), Some(value)) => {
            let line = &lines[index];
            let indent_len = line.len() - line.trim_start().len();
            let indent = &line[..indent_len];
            let trimmed = line.trim_start();
            let (spelling, tail) = trimmed.split_once("::")?;
            if !tail.is_empty() && !tail.starts_with(' ') {
                return None;
            }
            let spacing_len = tail.len() - tail.trim_start().len();
            let spacing = &tail[..spacing_len];
            let trailing = &tail[tail.trim_end().len()..];
            if key == "due"
                && metadata.due_date
                    == match edit {
                        TaskPropertyEdit::Due(date) => date,
                        _ => None,
                    }
            {
                return None;
            }
            if key == "priority"
                && metadata.priority
                    == match edit {
                        TaskPropertyEdit::Priority(priority) => Some(priority),
                        _ => None,
                    }
            {
                return None;
            }
            lines[index] = format!("{indent}{spelling}::{spacing}{value}{trailing}");
        }
        (Some(index), None) => {
            lines.remove(index);
        }
        (None, Some(value)) => {
            // An absent normal priority is already the effective value.
            if key == "priority" && value == "normal" {
                return None;
            }
            let insert_at = {
                let mut in_fence = false;
                let mut before_unclosed_fence = None;
                for (index, line) in lines.iter().enumerate().skip(1) {
                    let trimmed = line.trim();
                    if !in_fence && trimmed.starts_with("```") {
                        in_fence = true;
                        before_unclosed_fence = Some(index);
                    } else if in_fence {
                        in_fence =
                            crate::core::markdown::parser::structure::update_fenced_code_state(
                                true, trimmed,
                            );
                        if !in_fence {
                            before_unclosed_fence = None;
                        }
                    }
                }
                if in_fence {
                    before_unclosed_fence
                } else {
                    None
                }
            };
            // A trailing numbering line stays the last line.
            let index = insert_at.unwrap_or_else(|| {
                if end_before_numbering_line(text) < text.len() {
                    lines.len() - 1
                } else {
                    lines.len()
                }
            });
            lines.insert(index, format!("{key}:: {value}"));
        }
        (None, None) => return None,
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::CommandExecutor;
    use crate::core::cursor::Cursor;
    use crate::core::document::Document;
    use crate::core::index::LinkIndex;
    use std::{cell::RefCell, rc::Rc};

    fn executor_for_text(text: &str) -> (CommandExecutor, PageKey, BlockId) {
        let mut document = Document::new();
        let page = PageKey::from_name("source");
        document.get_or_create_page("source".to_string());
        let block = document.create_block_with_text(text);
        document.add_root_block_to_page(&page, block);
        document.clear_all_dirty_flags();
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(block, 0), index, 1000);
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(block),
            multi_block_selection: None,
            table_row_selection: None,
        });
        (executor, page, block)
    }

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn due_edits_preserve_style_and_other_source_lines() {
        assert_eq!(
            edit_task_property(
                "TODO item\n  Due::  [[2026-10-27]]\nother:: keep",
                TaskPropertyEdit::Due(Some(date("2026-10-28")))
            )
            .as_deref(),
            Some("TODO item\n  Due::  [[2026-10-28]]\nother:: keep")
        );
        assert_eq!(
            edit_task_property(
                "TODO item\nother:: keep",
                TaskPropertyEdit::Due(Some(date("2026-10-27")))
            )
            .as_deref(),
            Some("TODO item\nother:: keep\ndue:: 2026-10-27")
        );
        assert_eq!(
            edit_task_property(
                "TODO item\ndue:: 2026-10-27\nother:: keep",
                TaskPropertyEdit::Due(None)
            )
            .as_deref(),
            Some("TODO item\nother:: keep")
        );
    }

    #[test]
    fn priority_preserves_key_and_unchanged_absence_is_noop() {
        assert_eq!(
            edit_task_property(
                "TODO item\n  Priority::  low\nother",
                TaskPropertyEdit::Priority(TaskPriority::High)
            )
            .as_deref(),
            Some("TODO item\n  Priority::  high\nother")
        );
        assert_eq!(
            edit_task_property(
                "TODO item",
                TaskPropertyEdit::Priority(TaskPriority::Normal)
            ),
            None
        );
    }

    #[test]
    fn ambiguous_field_blocks_only_its_own_edit() {
        let text = "TODO item\ndue:: 2026-10-27\nDUE:: 2026-10-28\npriority:: low";
        assert_eq!(edit_task_property(text, TaskPropertyEdit::Due(None)), None);
        assert_eq!(
            edit_task_property(text, TaskPropertyEdit::Priority(TaskPriority::High)).unwrap(),
            "TODO item\ndue:: 2026-10-27\nDUE:: 2026-10-28\npriority:: high"
        );
    }

    #[test]
    fn fenced_properties_remain_literal() {
        assert_eq!(
            edit_task_property(
                "TODO item\n```\ndue:: literal\n```",
                TaskPropertyEdit::Due(Some(date("2026-10-27")))
            )
            .unwrap(),
            "TODO item\n```\ndue:: literal\n```\ndue:: 2026-10-27"
        );
    }

    #[test]
    fn add_before_open_fence_preserves_metadata_interpretation_and_trailing_spaces() {
        assert_eq!(
            edit_task_property(
                "TODO fenced\n```rust\ncode",
                TaskPropertyEdit::Due(Some(date("2026-10-27")))
            )
            .as_deref(),
            Some("TODO fenced\ndue:: 2026-10-27\n```rust\ncode")
        );
        assert_eq!(
            edit_task_property(
                "TODO x\n  DUE:: 2026-10-27   ",
                TaskPropertyEdit::Due(Some(date("2026-10-28")))
            )
            .as_deref(),
            Some("TODO x\n  DUE:: 2026-10-28   ")
        );
        assert_eq!(
            edit_task_property(
                "TODO x\n priority:: high  ",
                TaskPropertyEdit::Priority(TaskPriority::Low)
            )
            .as_deref(),
            Some("TODO x\n priority:: low  ")
        );
        assert_eq!(
            edit_task_property(
                "TODO x\ndue:: 2026-10-27   ",
                TaskPropertyEdit::Due(Some(date("2026-10-27")))
            ),
            None
        );
        assert_eq!(
            edit_task_property(
                "TODO x\npriority:: high  ",
                TaskPropertyEdit::Priority(TaskPriority::High)
            ),
            None
        );
    }

    #[test]
    fn executor_set_due_priority_and_undo_redo() {
        let (mut executor, page, block) =
            executor_for_text("TODO item\ndue:: [[2026-10-27]]\npriority:: low");
        let original = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: page.clone(),
                    source_block: block,
                    due_date: Some(date("2026-10-28")),
                    original_text: original.clone()
                })
                .success
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item\ndue:: [[2026-10-28]]\npriority:: low"
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            original
        );
        assert!(executor.execute(Command::Redo).success);
        let source = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            executor
                .execute(Command::SetTaskPriority {
                    source_page: page,
                    source_block: block,
                    priority: TaskPriority::High,
                    original_text: source
                })
                .success
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item\ndue:: [[2026-10-28]]\npriority:: high"
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item\ndue:: [[2026-10-28]]\npriority:: low"
        );
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item\ndue:: [[2026-10-28]]\npriority:: high"
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item\ndue:: [[2026-10-28]]\npriority:: low"
        );
    }

    #[test]
    fn executor_rejects_stale_wrong_page_duplicate_and_deleted_source() {
        let (mut executor, page, block) =
            executor_for_text("TODO item\ndue:: 2026-10-27\npriority:: low");
        let source = "TODO item\ndue:: 2026-10-27\npriority:: low".to_string();
        assert!(
            !executor
                .execute(Command::SetTaskDue {
                    source_page: page.clone(),
                    source_block: block,
                    due_date: None,
                    original_text: "stale".into()
                })
                .success
        );
        assert!(
            !executor
                .execute(Command::SetTaskDue {
                    source_page: PageKey::from_name("wrong"),
                    source_block: block,
                    due_date: None,
                    original_text: source.clone()
                })
                .success
        );
        assert!(
            !executor
                .execute(Command::SetTaskDue {
                    source_page: page.clone(),
                    source_block: block,
                    due_date: None,
                    original_text: "TODO item\ndue:: 2026-10-27\nDUE:: 2026-10-28".into()
                })
                .success
        );
        executor.document.remove_root_block(&block);
        executor.document.remove_block(&block);
        assert!(
            !executor
                .execute(Command::SetTaskPriority {
                    source_page: page,
                    source_block: block,
                    priority: TaskPriority::High,
                    original_text: source
                })
                .success
        );
    }

    #[test]
    fn executor_remove_due_and_noop_do_not_record_unwanted_history() {
        let (mut executor, page, block) = executor_for_text("TODO item\ndue:: 2026-10-27   ");
        let original = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            !executor
                .execute(Command::SetTaskDue {
                    source_page: page.clone(),
                    source_block: block,
                    due_date: Some(date("2026-10-27")),
                    original_text: original.clone()
                })
                .success
        );
        assert_eq!(executor.undo_stack_len(), 0);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            original
        );
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
        assert!(!executor.document.get_page(&page).unwrap().dirty);
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: page,
                    source_block: block,
                    due_date: None,
                    original_text: original,
                })
                .success
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO item"
        );
    }

    #[test]
    fn executor_adds_properties_before_unclosed_fence_as_task_metadata() {
        let (mut executor, page, block) = executor_for_text("TODO fenced\n```rust\ncode");
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: page.clone(),
                    source_block: block,
                    due_date: Some(date("2026-10-27")),
                    original_text: "TODO fenced\n```rust\ncode".into(),
                })
                .success
        );
        let source = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert_eq!(source, "TODO fenced\ndue:: 2026-10-27\n```rust\ncode");
        assert_eq!(
            parse_task_metadata(&source).unwrap().due_date,
            Some(date("2026-10-27"))
        );
        assert!(
            executor
                .collect_tasks_overview_projection()
                .iter()
                .any(|row| row.source_block_id() == Some(block))
        );
        assert!(
            executor
                .execute(Command::SetTaskPriority {
                    source_page: page,
                    source_block: block,
                    priority: TaskPriority::High,
                    original_text: source,
                })
                .success
        );
        let updated = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert_eq!(
            updated,
            "TODO fenced\ndue:: 2026-10-27\npriority:: high\n```rust\ncode"
        );
        assert_eq!(
            parse_task_metadata(&updated).unwrap().priority,
            Some(TaskPriority::High)
        );
        assert_eq!(executor.undo_stack_len(), 2);
    }

    #[test]
    fn executor_priority_noops_preserve_text_revision_dirty_and_history() {
        let (mut executor, page, block) = executor_for_text("TODO default priority");
        let result = executor.execute(Command::SetTaskPriority {
            source_page: page.clone(),
            source_block: block,
            priority: TaskPriority::Normal,
            original_text: "TODO default priority".into(),
        });
        assert!(!result.success);
        assert!(result.invalidations.invalidations.is_empty());
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO default priority"
        );
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
        assert!(!executor.document.get_page(&page).unwrap().dirty);
        assert_eq!(executor.undo_stack_len(), 0);

        let (mut executor, page, block) = executor_for_text("TODO explicit\npriority:: high  ");
        let result = executor.execute(Command::SetTaskPriority {
            source_page: page.clone(),
            source_block: block,
            priority: TaskPriority::High,
            original_text: "TODO explicit\npriority:: high  ".into(),
        });
        assert!(!result.success);
        assert!(result.invalidations.invalidations.is_empty());
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
        assert!(!executor.document.get_page(&page).unwrap().dirty);
        assert_eq!(executor.undo_stack_len(), 0);
    }

    #[test]
    fn matching_invalid_or_duplicate_priority_rejects_but_due_edit_remains_available() {
        for source in [
            "TODO invalid\ndue:: 2026-10-27\npriority:: medium",
            "TODO duplicate\ndue:: 2026-10-27\npriority:: high\nPRIORITY:: low",
        ] {
            let (mut executor, page, block) = executor_for_text(source);
            let result = executor.execute(Command::SetTaskPriority {
                source_page: page.clone(),
                source_block: block,
                priority: TaskPriority::Low,
                original_text: source.to_string(),
            });
            assert!(!result.success);
            assert!(result.invalidations.invalidations.is_empty());
            assert_eq!(
                executor
                    .document
                    .get_block(&block)
                    .unwrap()
                    .text
                    .to_string(),
                source
            );
            assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
            assert!(!executor.document.get_page(&page).unwrap().dirty);
            assert_eq!(executor.undo_stack_len(), 0);

            assert!(
                executor
                    .execute(Command::SetTaskDue {
                        source_page: page.clone(),
                        source_block: block,
                        due_date: Some(date("2026-10-28")),
                        original_text: source.to_string(),
                    })
                    .success
            );
            assert_eq!(executor.document.get_block(&block).unwrap().revision, 1);
            assert!(executor.document.get_page(&page).unwrap().dirty);
            assert!(
                executor
                    .document
                    .get_block(&block)
                    .unwrap()
                    .text
                    .to_string()
                    .contains("due:: 2026-10-28")
            );
        }
    }

    #[test]
    fn successful_edit_reports_block_invalidation_and_mutates_source() {
        let (mut executor, page, block) = executor_for_text("TODO revision");
        let result = executor.execute(Command::SetTaskPriority {
            source_page: page.clone(),
            source_block: block,
            priority: TaskPriority::High,
            original_text: "TODO revision".into(),
        });
        assert!(result.success);
        assert!(
            result
                .invalidations
                .invalidations
                .contains(&crate::core::commands::Invalidation::Block(block))
        );
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 1);
        assert!(executor.document.get_page(&page).unwrap().dirty);
        assert_eq!(executor.undo_stack_len(), 1);
    }

    #[test]
    fn cockpit_command_cannot_edit_a_different_selected_source_task() {
        let (mut executor, page, selected) = executor_for_text("TODO selected");
        let other = executor.document.create_block_with_text("TODO other");
        executor.document.add_root_block_to_page(&page, other);
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(selected),
            multi_block_selection: None,
            table_row_selection: None,
        });
        assert!(
            !executor
                .execute(Command::SetTaskDue {
                    source_page: page,
                    source_block: other,
                    due_date: Some(date("2026-10-27")),
                    original_text: "TODO other".into(),
                })
                .success
        );
        assert_eq!(
            executor
                .document
                .get_block(&other)
                .unwrap()
                .text
                .to_string(),
            "TODO other"
        );
    }

    #[test]
    fn commands_reject_after_leaving_cockpit_and_for_unprojected_sources() {
        let (mut executor, page, block) = executor_for_text("TODO source");
        assert!(
            executor
                .execute(Command::OpenTaskSourceFromSelection)
                .success
        );
        let result = executor.execute(Command::SetTaskDue {
            source_page: page.clone(),
            source_block: block,
            due_date: Some(date("2026-10-27")),
            original_text: "TODO source".into(),
        });
        assert!(!result.success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO source"
        );
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
        assert!(result.invalidations.invalidations.is_empty());
        assert_eq!(executor.undo_stack_len(), 0);

        let (mut executor, page, block) = executor_for_text("DONE hidden");
        let result = executor.execute(Command::SetTaskPriority {
            source_page: page.clone(),
            source_block: block,
            priority: TaskPriority::High,
            original_text: "DONE hidden".into(),
        });
        assert!(!result.success);
        assert_eq!(executor.document.get_block(&block).unwrap().revision, 0);
        assert_eq!(executor.undo_stack_len(), 0);

        let container = executor.document.create_block_with_text("template:: Tasks");
        executor.document.add_root_block_to_page(&page, container);
        let nested = executor
            .document
            .create_block_with_text("TODO template task");
        executor.document.set_parent(&nested, Some(container));
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(nested),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let result = executor.execute(Command::SetTaskDue {
            source_page: page,
            source_block: nested,
            due_date: Some(date("2026-10-27")),
            original_text: "TODO template task".into(),
        });
        assert!(!result.success);
        assert_eq!(executor.document.get_block(&nested).unwrap().revision, 0);
        assert_eq!(executor.undo_stack_len(), 0);
    }

    #[test]
    fn due_reordering_keeps_selected_source_across_edit_undo_and_redo() {
        let reference = chrono::Local::now().date_naive();
        let earlier = reference + chrono::Duration::days(2);
        let later = reference + chrono::Duration::days(5);
        let page = PageKey::from_name("source");
        let mut document = Document::new();
        document.get_or_create_page("source".into());
        let late = document.create_block_with_text(&format!("TODO late\ndue:: {later}"));
        let early = document.create_block_with_text(&format!("TODO early\ndue:: {earlier}"));
        document.add_root_block_to_page(&page, late);
        document.add_root_block_to_page(&page, early);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(late, 0),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(crate::core::commands::EditorMode::Select {
            selected_block: Some(late),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let source = executor.document.get_block(&late).unwrap().text.to_string();
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: page,
                    source_block: late,
                    due_date: Some(earlier - chrono::Duration::days(1)),
                    original_text: source,
                })
                .success
        );
        assert_eq!(
            executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect::<Vec<_>>(),
            vec![late, early]
        );
        assert_eq!(executor.selected_block(), Some(late));
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect::<Vec<_>>(),
            vec![early, late]
        );
        assert_eq!(executor.selected_block(), Some(late));
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(
            executor
                .collect_tasks_overview_projection()
                .iter()
                .filter_map(|row| row.source_block_id())
                .collect::<Vec<_>>(),
            vec![late, early]
        );
        assert_eq!(executor.selected_block(), Some(late));
    }

    #[test]
    fn linked_due_backlinks_track_move_undo_redo_remove_and_persistence() {
        use crate::core::config::AppConfig;
        use crate::core::persistence::{load_document, save_page};

        let workspace = tempfile::tempdir().unwrap();
        let (mut executor, source_page, block) =
            executor_for_text("TODO linked\ndue:: [[2026-10-27]]");
        let journal_27 = PageKey::from_name("2026_10_27");
        let journal_28 = PageKey::from_name("2026_10_28");
        assert_eq!(
            executor.link_index.borrow().get_page_backlinks(&journal_27),
            vec![block]
        );
        let config = AppConfig::default();
        save_page(
            &mut executor.document,
            &source_page,
            workspace.path(),
            &config,
        )
        .unwrap();
        let initially_loaded = load_document(workspace.path(), &config).unwrap();
        let initially_loaded_block =
            initially_loaded.get_page(&source_page).unwrap().root_blocks[0];
        assert_eq!(
            initially_loaded
                .get_block(&initially_loaded_block)
                .unwrap()
                .text
                .to_string(),
            "TODO linked\ndue:: [[2026-10-27]]"
        );
        let mut initially_loaded_index = LinkIndex::new();
        initially_loaded_index.rebuild_from_document(&initially_loaded);
        assert_eq!(
            initially_loaded_index.get_page_backlinks(&journal_27),
            vec![initially_loaded_block]
        );

        let initial = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: source_page.clone(),
                    source_block: block,
                    due_date: Some(date("2026-10-28")),
                    original_text: initial,
                })
                .success
        );
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal_27)
                .is_empty()
        );
        assert_eq!(
            executor.link_index.borrow().get_page_backlinks(&journal_28),
            vec![block]
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor.link_index.borrow().get_page_backlinks(&journal_27),
            vec![block]
        );
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal_28)
                .is_empty()
        );
        assert!(executor.execute(Command::Redo).success);
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal_27)
                .is_empty()
        );
        assert_eq!(
            executor.link_index.borrow().get_page_backlinks(&journal_28),
            vec![block]
        );
        save_page(
            &mut executor.document,
            &source_page,
            workspace.path(),
            &config,
        )
        .unwrap();
        let redone_loaded = load_document(workspace.path(), &config).unwrap();
        let redone_loaded_block = redone_loaded.get_page(&source_page).unwrap().root_blocks[0];
        assert_eq!(
            redone_loaded
                .get_block(&redone_loaded_block)
                .unwrap()
                .text
                .to_string(),
            "TODO linked\ndue:: [[2026-10-28]]"
        );
        let mut redone_loaded_index = LinkIndex::new();
        redone_loaded_index.rebuild_from_document(&redone_loaded);
        assert!(
            redone_loaded_index
                .get_page_backlinks(&journal_27)
                .is_empty()
        );
        assert_eq!(
            redone_loaded_index.get_page_backlinks(&journal_28),
            vec![redone_loaded_block]
        );

        let current = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: source_page.clone(),
                    source_block: block,
                    due_date: None,
                    original_text: current,
                })
                .success
        );
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal_28)
                .is_empty()
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor.link_index.borrow().get_page_backlinks(&journal_28),
            vec![block]
        );
        assert!(executor.execute(Command::Redo).success);
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal_28)
                .is_empty()
        );

        let config = AppConfig::default();
        save_page(
            &mut executor.document,
            &source_page,
            workspace.path(),
            &config,
        )
        .unwrap();
        let loaded = load_document(workspace.path(), &config).unwrap();
        let loaded_block = loaded.get_page(&source_page).unwrap().root_blocks[0];
        assert_eq!(
            loaded.get_block(&loaded_block).unwrap().text.to_string(),
            "TODO linked"
        );
        let mut loaded_index = LinkIndex::new();
        loaded_index.rebuild_from_document(&loaded);
        assert!(loaded_index.get_page_backlinks(&journal_27).is_empty());
        assert!(loaded_index.get_page_backlinks(&journal_28).is_empty());
    }

    #[test]
    fn plain_due_never_creates_journal_backlinks_after_save_and_reload() {
        use crate::core::config::AppConfig;
        use crate::core::persistence::{load_document, save_page};

        let workspace = tempfile::tempdir().unwrap();
        let (mut executor, source_page, block) = executor_for_text("TODO plain\ndue:: 2026-10-27");
        let journal = PageKey::from_name("2026_10_27");
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal)
                .is_empty()
        );
        let current = executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string();
        assert!(
            executor
                .execute(Command::SetTaskDue {
                    source_page: source_page.clone(),
                    source_block: block,
                    due_date: Some(date("2026-10-28")),
                    original_text: current,
                })
                .success
        );
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal)
                .is_empty()
        );
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO plain\ndue:: 2026-10-28"
        );
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO plain\ndue:: 2026-10-27"
        );
        assert!(
            executor
                .link_index
                .borrow()
                .get_page_backlinks(&journal)
                .is_empty()
        );
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block)
                .unwrap()
                .text
                .to_string(),
            "TODO plain\ndue:: 2026-10-28"
        );
        let config = AppConfig::default();
        save_page(
            &mut executor.document,
            &source_page,
            workspace.path(),
            &config,
        )
        .unwrap();
        let loaded = load_document(workspace.path(), &config).unwrap();
        let loaded_block = loaded.get_page(&source_page).unwrap().root_blocks[0];
        assert_eq!(
            loaded.get_block(&loaded_block).unwrap().text.to_string(),
            "TODO plain\ndue:: 2026-10-28"
        );
        let mut loaded_index = LinkIndex::new();
        loaded_index.rebuild_from_document(&loaded);
        assert!(loaded_index.get_page_backlinks(&journal).is_empty());
        assert!(
            loaded_index
                .get_page_backlinks(&PageKey::from_name("2026_10_28"))
                .is_empty()
        );
    }
}
