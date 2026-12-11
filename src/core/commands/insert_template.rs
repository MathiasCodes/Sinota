use crate::core::commands::executor::CommandExecutor;
use crate::core::commands::{Command, CommandResult, EditorMode, InvalidationSet, TemplateOutcome};
use crate::core::document::{Block, BlockId, PageKey};
use crate::core::templates::{TemplateReference, discover_templates, template_name};
use crate::core::view_mode::{ViewMode, parse_journal_date};
use chrono::NaiveDate;

impl CommandExecutor {
    pub(super) fn execute_apply_template(&mut self, reference: TemplateReference) -> CommandResult {
        if !matches!(
            self.view_mode,
            ViewMode::SinglePage(_)
                | ViewMode::JournalStream { .. }
                | ViewMode::BlockExcerpt { .. }
        ) {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        }
        let selected = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select {
                selected_block: Some(id),
                multi_block_selection: None,
                table_row_selection: _,
            } => Some(*id),
            _ => None,
        };
        let Some(active) = selected else {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        };
        let Some(active_block) = self.document.get_block(&active) else {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        };
        if active_block.is_property_block() {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        }
        let Some(page_key) = self
            .document
            .find_page_of_block(&active)
            .map(|p| p.key.clone())
        else {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        };
        let owns_active_block = match &self.view_mode {
            ViewMode::SinglePage(view_page) => {
                page_key == *view_page
                    && self.single_page_cursor_context
                        != crate::core::view_mode::SinglePageCursorContext::Backlinks
            }
            ViewMode::JournalStream { .. } => !matches!(
                self.stream_cursor_context,
                crate::core::view_mode::StreamCursorContext::Backlinks { .. }
            ),
            ViewMode::BlockExcerpt {
                source_page,
                root_block_id,
            } => {
                page_key == *source_page
                    && is_within_excerpt(&self.document, *root_block_id, active)
            }
            _ => false,
        };
        if !owns_active_block {
            return template_warning(TemplateOutcome::IneligibleActiveBlock);
        }
        let templates = discover_templates(&self.document);
        let Some(template) = templates.into_iter().find(|t| {
            t.reference.source_page == reference.source_page
                && t.reference.ordinal == reference.ordinal
                && t.reference.name.eq_ignore_ascii_case(&reference.name)
        }) else {
            return template_warning(TemplateOutcome::UnresolvedReference);
        };

        // Snapshot the entire source subtree before touching the target; target may be within it.
        let mut source = Vec::new();
        if let Some(container) = self.document.get_block(&template.container) {
            for child in &container.children {
                self.snapshot_template_subtree(*child, None, &mut source);
            }
        }
        if source.is_empty() {
            return template_warning(TemplateOutcome::EmptyTemplate);
        }

        let excerpt_root = matches!(self.view_mode, ViewMode::BlockExcerpt { root_block_id, .. } if root_block_id == active);
        let replace = !excerpt_root
            && active_block.text_content().trim().is_empty()
            && active_block.children.is_empty()
            && !active_block.is_permanent();
        let parent = if excerpt_root {
            Some(active)
        } else {
            active_block.parent
        };
        let before = self.document.clone();
        let before_mode = self.editor_mode.clone();
        let date = self
            .document
            .get_page(&page_key)
            .filter(|page| matches!(page.origin, crate::core::document::PageOrigin::LocalJournal))
            .and_then(|page| parse_journal_date(page.key.as_str()))
            .unwrap_or_else(|| self.today_date());
        let (inserted, cursor_target, invalid_placeholder) =
            self.materialize_template_snapshot(&source, date);
        if inserted.is_empty() {
            self.document = before;
            return template_warning(TemplateOutcome::EmptyTemplate);
        }

        let mut invalidations = InvalidationSet::new();
        let insert_at = if excerpt_root {
            self.document
                .get_block(&active)
                .map(|block| block.children.len())
                .unwrap_or(0)
        } else if replace {
            let active_parent = self
                .document
                .get_block(&active)
                .and_then(|block| block.parent);
            self.template_sibling_index(active, active_parent, &page_key)
                .unwrap_or(0)
        } else {
            self.template_sibling_index(active, parent, &page_key)
                .map(|index| index + 1)
                .unwrap_or(0)
        };
        if let Some(parent_id) = parent {
            if self.document.get_block(&parent_id).is_none() {
                self.document = before;
                return template_warning(TemplateOutcome::IneligibleActiveBlock);
            }
            for id in &inserted {
                self.document.set_parent(id, Some(parent_id));
            }
            if let Some(block) = self.document.get_block_mut(&parent_id) {
                block.children.retain(|id| !inserted.contains(id));
                for (offset, id) in inserted.iter().enumerate() {
                    block.children.insert(insert_at + offset, *id);
                }
            }
        } else {
            if self.document.get_page(&page_key).is_none() {
                self.document = before;
                return template_warning(TemplateOutcome::IneligibleActiveBlock);
            }
            for id in &inserted {
                self.document.add_root_block_to_page(&page_key, *id);
            }
            if let Some(page) = self.document.get_page_mut(&page_key) {
                page.root_blocks.retain(|id| !inserted.contains(id));
                for (offset, id) in inserted.iter().enumerate() {
                    page.root_blocks.insert(insert_at + offset, *id);
                }
            }
        }
        if replace {
            self.document.remove_root_block(&active);
            self.remove_block_from_document(active);
            invalidations.add_block(active);
        }
        for id in &inserted {
            invalidations.add_block(*id);
            self.wrap_cache.invalidate_block(*id);
        }
        invalidations.add_viewport();
        invalidations.add_page(page_key);
        if let Some((block_id, offset)) = cursor_target {
            self.editor_mode = EditorMode::Edit {
                cursor: crate::core::cursor::Cursor::new(
                    block_id,
                    offset.min(
                        self.document
                            .get_block(&block_id)
                            .map(|b| b.text.len_bytes())
                            .unwrap_or(0),
                    ),
                ),
                char_selection: None,
            };
        } else {
            self.editor_mode = EditorMode::Select {
                selected_block: inserted.first().copied(),
                multi_block_selection: None,
                table_row_selection: None,
            };
        }
        self.record_transaction(
            Command::ApplyTemplate {
                template: reference,
            },
            before,
            before_mode,
        );
        let result = CommandResult::success(invalidations);
        if invalid_placeholder {
            result.with_template_outcome(TemplateOutcome::InvalidPlaceholder)
        } else {
            result
        }
    }

    fn snapshot_template_subtree(
        &self,
        id: BlockId,
        parent: Option<usize>,
        out: &mut Vec<(Block, Option<usize>)>,
    ) {
        let Some(block) = self.document.get_block(&id) else {
            return;
        };
        let index = out.len();
        let mut snapshot = block.clone();
        snapshot.id = BlockId::new();
        snapshot.id_type = crate::core::document::BlockIdType::Temporary;
        snapshot.parent = None;
        snapshot.children.clear();
        snapshot.collapsed = false;
        out.push((snapshot, parent));
        for child in &block.children {
            self.snapshot_template_subtree(*child, Some(index), out);
        }
    }

    fn materialize_template_snapshot(
        &mut self,
        source: &[(Block, Option<usize>)],
        date: NaiveDate,
    ) -> (Vec<BlockId>, Option<(BlockId, usize)>, bool) {
        let mut ids = Vec::with_capacity(source.len());
        let mut root_ids = Vec::new();
        let mut first_cursor = None;
        let mut warned = false;
        for (original, source_parent) in source {
            let id = self.document.create_block_with_text("");
            ids.push(id);
            if source_parent.is_none() {
                root_ids.push(id);
            }
            let transformed = transform_text(
                &original.text_content(),
                date,
                &mut first_cursor,
                id,
                &mut warned,
            );
            let cursor_offset = first_cursor
                .filter(|(cursor_block, _)| *cursor_block == id)
                .map(|(_, offset)| offset);
            let (text, adjusted_cursor) =
                remove_template_lines_and_adjust_cursor(&transformed, cursor_offset);
            if let (true, Some(offset)) = (
                first_cursor.is_some_and(|(cursor_block, _)| cursor_block == id),
                adjusted_cursor,
            ) {
                first_cursor = Some((id, offset));
            }
            if let Some(block) = self.document.get_block_mut(&id) {
                block.text = crate::core::text::TextBuffer::from_str(&text);
            }
            if let Some(parent_id) =
                source_parent.and_then(|parent_index| ids.get(parent_index).copied())
            {
                if let Some(block) = self.document.get_block_mut(&id) {
                    block.parent = Some(parent_id);
                }
                if let Some(block) = self.document.get_block_mut(&parent_id) {
                    block.children.push(id);
                }
            }
        }
        (root_ids, first_cursor, warned)
    }

    fn template_sibling_index(
        &self,
        id: BlockId,
        parent: Option<BlockId>,
        page: &PageKey,
    ) -> Option<usize> {
        if let Some(parent) = parent {
            self.document
                .get_block(&parent)?
                .children
                .iter()
                .position(|child| *child == id)
        } else {
            self.document
                .get_page(page)?
                .root_blocks
                .iter()
                .position(|root| *root == id)
        }
    }
}

fn transform_text(
    text: &str,
    date: NaiveDate,
    first_cursor: &mut Option<(BlockId, usize)>,
    block_id: BlockId,
    warned: &mut bool,
) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<%") {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find("%>") else {
            if let Some(next_start) = rest[2..].find("<%") {
                let next_start = next_start + 2;
                output.push_str(&rest[..next_start]);
                rest = &rest[next_start..];
                *warned = true;
                continue;
            }
            output.push_str(rest);
            *warned = true;
            return output;
        };
        if let Some(next_start) = rest[2..end].find("<%") {
            let next_start = next_start + 2;
            output.push_str(&rest[..next_start]);
            rest = &rest[next_start..];
            *warned = true;
            continue;
        }
        let token = &rest[2..end];
        let parsed = token.trim();
        let replacement = if parsed == "cursor" {
            Some(String::new())
        } else if parsed.starts_with("cursor") {
            // Cursor accepts no argument, even when whitespace precedes a colon.
            None
        } else if let Some(after_name) = parsed.strip_prefix("date") {
            let after_name = after_name.trim_start();
            if after_name.is_empty() {
                Some(date.format("%Y-%m-%d").to_string())
            } else if let Some(fmt) = after_name.strip_prefix(':') {
                let fmt = fmt.trim();
                if fmt.is_empty()
                    || chrono::format::StrftimeItems::new(fmt)
                        .any(|item| matches!(item, chrono::format::Item::Error))
                {
                    None
                } else {
                    Some(date.format(fmt).to_string())
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(value) = replacement {
            if parsed == "cursor" && first_cursor.is_none() {
                *first_cursor = Some((block_id, output.len()));
            }
            output.push_str(&value);
        } else {
            output.push_str(&rest[..end + 2]);
            *warned = true;
        }
        rest = &rest[end + 2..];
    }
    output.push_str(rest);
    output
}

fn remove_template_lines_and_adjust_cursor(
    text: &str,
    cursor_offset: Option<usize>,
) -> (String, Option<usize>) {
    let mut output = String::with_capacity(text.len());
    let mut removed_before_cursor = 0;
    let mut source_offset = 0;
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        if fenced || content.trim_start().starts_with("```") {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, content);
            output.push_str(line);
        } else if template_name(content).is_none() {
            output.push_str(line);
        } else if cursor_offset.is_some_and(|offset| source_offset < offset) {
            removed_before_cursor += line.len();
        }
        source_offset += line.len();
    }
    let adjusted = cursor_offset.map(|offset| offset.saturating_sub(removed_before_cursor));
    (output, adjusted)
}

fn is_within_excerpt(
    document: &crate::core::document::Document,
    root: BlockId,
    block: BlockId,
) -> bool {
    let mut current = Some(block);
    while let Some(id) = current {
        if id == root {
            return true;
        }
        current = document.get_block(&id).and_then(|item| item.parent);
    }
    false
}

fn template_warning(outcome: TemplateOutcome) -> CommandResult {
    CommandResult::success(InvalidationSet::new())
        .with_shared_document_mutation(false)
        .with_template_outcome(outcome)
}
