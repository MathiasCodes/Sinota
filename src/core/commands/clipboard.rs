use crate::core::clipboard;
use crate::core::code_block::{CodeOccurrenceKind, code_occurrence_at_offset, code_occurrences};
use crate::core::commands::executor::CommandExecutor;
use crate::core::commands::{Command, CommandResult, EditorMode, InvalidationSet};
use crate::core::format::{end_before_numbering_line, single_bare_external_link_target};
use crate::core::logging::LogLevel;
use crate::core::markdown::parse_markdown_file;
use crate::core::markdown::serializer::leaves_fence_open;
use crate::core::persistence::{PersistenceError, content_root_dir_for_page, disconnected_folder};
use crate::log_event;
use rust_i18n::t;

mod frontmatter_paste;

const CLIPBOARD_INDENT_SPACES: usize = 4;

/// A command which has ended with an alert and changed nothing, so that no page
/// becomes dirty.
fn unchanged_document_result() -> CommandResult {
    CommandResult::success(InvalidationSet::new()).with_shared_document_mutation(false)
}

impl CommandExecutor {
    pub(super) fn execute_copy_selection(&mut self) -> CommandResult {
        let (block_id, start, end) = match self.current_edit_selection_range() {
            Ok(Some(range)) => range,
            Ok(None) => return CommandResult::success(InvalidationSet::new()),
            Err(result) => return result,
        };

        if start == end {
            return CommandResult::success(InvalidationSet::new());
        }

        let selected_text = match self.document.get_block(&block_id) {
            Some(block) => block.text.slice(start, end),
            None => return CommandResult::failure(),
        };

        if selected_text.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if let Err(error) = clipboard::set_text(&selected_text) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "copy_selection",
                "error" => error.message()
            );
        }

        CommandResult::success(InvalidationSet::new())
    }

    pub(super) fn execute_cut_selection(&mut self) -> CommandResult {
        let (block_id, start, end) = match self.current_edit_selection_range() {
            Ok(Some(range)) => range,
            Ok(None) => return CommandResult::success(InvalidationSet::new()),
            Err(result) => return result,
        };

        if start == end {
            return CommandResult::success(InvalidationSet::new());
        }

        let selected_text = match self.document.get_block(&block_id) {
            Some(block) => block.text.slice(start, end),
            None => return CommandResult::failure(),
        };

        if selected_text.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if let Err(error) = clipboard::set_text(&selected_text) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "cut_selection",
                "error" => error.message()
            );
            return CommandResult::success(InvalidationSet::new());
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };
        block.delete_text(start, end);
        self.wrap_cache.invalidate_block(block_id);

        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };
        cursor.byte_offset = start;
        cursor.clear_preferred_visual_x();
        *char_selection = None;

        self.record_transaction(Command::CutSelection, before_state, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);
        CommandResult::success(invalidations)
    }

    pub(super) fn execute_paste_from_clipboard(&mut self) -> CommandResult {
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &self.editor_mode
        else {
            return CommandResult::failure();
        };

        // Extract cursor info before potential mode mutation
        let block_id = cursor.block_id;
        let cursor_offset = cursor.byte_offset;
        let char_selection_clone = char_selection.clone();

        // Try clipboard image first (Initiative 88)
        if let Some(result) =
            self.try_paste_clipboard_image(block_id, cursor_offset, &char_selection_clone)
        {
            return result;
        }

        // Fall back to text paste (existing behavior)
        self.execute_paste_text(block_id, cursor_offset, &char_selection_clone)
    }

    pub(super) fn execute_copy_code_block_to_clipboard(&mut self) -> CommandResult {
        let (block_id, byte_offset) = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => (cursor.block_id, Some(cursor.byte_offset)),
            EditorMode::Select {
                selected_block: Some(block_id),
                multi_block_selection: None,
                ..
            } => (*block_id, None),
            _ => return CommandResult::failure(),
        };

        let text = match self.document.get_block(&block_id) {
            Some(block) => block.text.to_string(),
            None => return CommandResult::failure(),
        };

        let occurrences = code_occurrences(&text);
        let occurrence = byte_offset
            .and_then(|offset| code_occurrence_at_offset(&occurrences, &text, offset))
            .or_else(|| (occurrences.len() == 1).then(|| &occurrences[0]));
        let Some(occurrence) = occurrence else {
            self.set_status_warning(t!("clipboard.alert.no_code_snippet_at_cursor").to_string());
            return CommandResult::success(InvalidationSet::new());
        };

        let snippet_text = occurrence.payload(&text);
        if snippet_text.is_empty() {
            self.set_status_warning(t!("clipboard.alert.empty_code_snippet").to_string());
            return CommandResult::success(InvalidationSet::new());
        }

        if let Err(error) = clipboard::set_text(snippet_text) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "copy_code_block_to_clipboard",
                "error" => error.message()
            );
            self.set_status_error(format!(
                "{}: {}",
                t!("clipboard.alert.copy_code_block_failed"),
                error.message()
            ));
        }

        CommandResult::success(InvalidationSet::new())
    }

    /// Try to paste a clipboard image. Returns Some(result) if image was handled,
    /// None if no image in clipboard (caller should fall back to text paste).
    fn try_paste_clipboard_image(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
        char_selection: &Option<super::types::CharSelection>,
    ) -> Option<CommandResult> {
        // Check if we have workspace directory configured
        let workspace_dir = self.workspace_dir.as_ref()?;
        let assets_directory = self.persistence_config.assets_directory.clone();

        // Try to get image from clipboard. Nothing which only an image needs may
        // happen before, so that it cannot fail the paste of text.
        let image_data = match clipboard::get_image() {
            Ok(Some(data)) => data,
            Ok(None) => return None, // No image, fall back to text
            Err(e) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_IMAGE_CHECK",
                    "result" => "error checking for image",
                    "error" => e.message()
                );
                return None; // Error checking image, fall back to text
            }
        };

        log_event!(LogLevel::Info, "CLIPBOARD_IMAGE_PASTE",
            "width" => image_data.width.to_string(),
            "height" => image_data.height.to_string()
        );

        // Writing into the folder left behind would make it look connected.
        let disconnected = self
            .document
            .find_page_of_block(&block_id)
            .and_then(|page| {
                disconnected_folder(
                    &self.document,
                    page,
                    workspace_dir,
                    &self.persistence_config,
                )
            });
        if let Some(folder) = disconnected {
            let error = PersistenceError::Disconnected(folder);
            log_event!(LogLevel::Error, "CLIPBOARD_IMAGE_SAVE_FAILED",
                "error" => error.to_string()
            );
            self.set_status_error(format!("Failed to save image: {}", error));
            return Some(unchanged_document_result());
        }

        let assets_root = match self.document.find_page_of_block(&block_id) {
            Some(page) => match content_root_dir_for_page(page, workspace_dir) {
                Ok(root) => root,
                Err(e) => {
                    log_event!(LogLevel::Error, "CLIPBOARD_IMAGE_SAVE_FAILED",
                        "error" => e.to_string()
                    );
                    self.set_status_error(format!("Failed to resolve page asset root: {}", e));
                    return Some(unchanged_document_result());
                }
            },
            None => workspace_dir.to_path_buf(),
        };

        // Save image to assets directory
        let relative_path = match image_data.save_as_png(&assets_root, &assets_directory) {
            Ok(path) => path,
            Err(e) => {
                log_event!(LogLevel::Error, "CLIPBOARD_IMAGE_SAVE_FAILED",
                    "error" => e.message()
                );
                // Set status alert for user feedback
                self.set_status_error(format!("Failed to save image: {}", e.message()));
                return Some(unchanged_document_result());
            }
        };

        // Build Markdown image reference with default alt-text
        let markdown_image = format!("![image]({})", relative_path);

        // Save state BEFORE mutation
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let mut byte_offset = cursor_offset;

        // Handle selection if present (delete selected text first)
        if let Some(sel) = char_selection {
            let start = sel.anchor_offset.min(byte_offset);
            let end = sel.anchor_offset.max(byte_offset);

            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return Some(CommandResult::failure()),
            };
            block.delete_text(start, end);
            byte_offset = start;
        }

        // Insert Markdown image reference at cursor position
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return Some(CommandResult::failure()),
        };
        block.insert_text(byte_offset, &markdown_image);
        self.wrap_cache.invalidate_block(block_id);

        // Update cursor position and clear selection
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = byte_offset + markdown_image.len();
        cursor.clear_preferred_visual_x();
        if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
            *char_selection = None;
        }

        // Record transaction
        self.record_transaction(Command::PasteFromClipboard, before_state, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        log_event!(LogLevel::Info, "CLIPBOARD_IMAGE_PASTE_COMPLETE",
            "inserted" => markdown_image
        );

        Some(CommandResult::success(invalidations))
    }

    /// Execute text paste (existing behavior, extracted for clarity)
    fn execute_paste_text(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
        char_selection: &Option<super::types::CharSelection>,
    ) -> CommandResult {
        // Try HTML clipboard first to extract links
        let text = match Self::get_paste_text_with_html_fallback() {
            Ok(text) if !text.is_empty() => text,
            Ok(_) => match self.take_terminal_paste_payload() {
                Some(payload) => payload,
                None => return CommandResult::success(InvalidationSet::new()),
            },
            Err(error) => {
                log_event!(
                    LogLevel::Warn,
                    "CLIPBOARD_READ_FAILED",
                    "action" => "paste_selection",
                    "error" => error.message()
                );
                if let Some(payload) = self.take_terminal_paste_payload() {
                    payload
                } else {
                    self.set_status_error(format!("Paste failed: {}", error.message()));
                    return CommandResult::success(InvalidationSet::new());
                }
            }
        };

        let text = if let Some(sel) = char_selection {
            let start = sel.anchor_offset.min(cursor_offset);
            let end = sel.anchor_offset.max(cursor_offset);

            if start != end {
                if let Some(url) = single_bare_external_link_target(text.trim(), &self.link_schemes)
                {
                    let selected_text = match self.document.get_block(&block_id) {
                        Some(block) => block.text.slice(start, end),
                        None => return CommandResult::failure(),
                    };
                    format!("[{selected_text}]({url})")
                } else {
                    text
                }
            } else {
                text
            }
        } else {
            text
        };

        let has_selection = char_selection
            .as_ref()
            .is_some_and(|sel| sel.anchor_offset != cursor_offset);
        if !has_selection
            && let Some(result) = self.paste_blocks_in_edit_mode(block_id, cursor_offset, &text)
        {
            return result;
        }

        // Save state BEFORE mutation
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let mut byte_offset = cursor_offset;

        // Handle selection if present
        if let Some(sel) = char_selection {
            let start = sel.anchor_offset.min(byte_offset);
            let end = sel.anchor_offset.max(byte_offset);

            // Delete selected range
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.delete_text(start, end);
            byte_offset = start;
        }

        // Insert text at cursor position
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };
        block.insert_text(byte_offset, &text);
        self.wrap_cache.invalidate_block(block_id);

        // Update cursor position and clear selection
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = byte_offset + text.len();
        cursor.clear_preferred_visual_x();
        if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
            *char_selection = None;
        }

        // Record transaction with CORRECT command
        self.record_transaction(Command::PasteFromClipboard, before_state, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(super) fn execute_copy_block_selection(&mut self) -> CommandResult {
        let EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } = &self.editor_mode
        else {
            return CommandResult::failure();
        };

        if multi_block_selection.is_none()
            && let Some(selected_rows) = self.active_table_row_selection_text()
        {
            if selected_rows.is_empty() {
                return CommandResult::success(InvalidationSet::new());
            }

            if let Err(error) = clipboard::set_text(&selected_rows) {
                log_event!(
                    LogLevel::Warn,
                    "CLIPBOARD_WRITE_FAILED",
                    "action" => "copy_block_selection",
                    "error" => error.message()
                );
            }

            return CommandResult::success(InvalidationSet::new());
        }

        let selected_roots = match multi_block_selection {
            Some(selection) => self.selection_root_blocks(selection),
            None => selected_block.map(|id| vec![id]).unwrap_or_default(),
        };

        if selected_roots.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        let markdown = self.serialize_block_selection_to_markdown(&selected_roots);
        if markdown.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if let Err(error) = clipboard::set_text(&markdown) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "copy_block_selection",
                "error" => error.message()
            );
        }

        CommandResult::success(InvalidationSet::new())
    }

    pub(super) fn execute_cut_block_selection(&mut self) -> CommandResult {
        let EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } = &self.editor_mode
        else {
            return CommandResult::failure();
        };

        let selected_roots = match multi_block_selection {
            Some(selection) => self.selection_root_blocks(selection),
            None => selected_block.map(|id| vec![id]).unwrap_or_default(),
        };

        if selected_roots.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        let markdown = self.serialize_block_selection_to_markdown(&selected_roots);
        if markdown.is_empty() {
            return CommandResult::success(InvalidationSet::new());
        }

        if let Err(error) = clipboard::set_text(&markdown) {
            log_event!(
                LogLevel::Warn,
                "CLIPBOARD_WRITE_FAILED",
                "action" => "cut_block_selection",
                "error" => error.message()
            );
            return CommandResult::success(InvalidationSet::new());
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let result = if let Some(selection) = multi_block_selection {
            let view_order = self.blocks_in_view_order();
            let index_map: std::collections::HashMap<crate::core::document::BlockId, usize> =
                view_order
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(i, id)| (id, i))
                    .collect();
            let mut min_idx: Option<usize> = None;
            let mut max_idx: Option<usize> = None;
            for id in &selection.selected_block_ids {
                if let Some(&idx) = index_map.get(id) {
                    min_idx = Some(min_idx.map_or(idx, |current| current.min(idx)));
                    max_idx = Some(max_idx.map_or(idx, |current| current.max(idx)));
                }
            }

            let mut to_delete = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for &block_id in &selection.selected_block_ids {
                let mut subtree = Vec::new();
                self.collect_subtree(block_id, &mut subtree);
                for id in subtree {
                    if seen.insert(id) {
                        to_delete.push(id);
                    }
                }
            }
            let affected_pages = self.affected_pages_for_blocks(&selection.selected_block_ids);

            let mut fallback = None;
            if let (Some(min_idx), Some(max_idx)) = (min_idx, max_idx) {
                if max_idx + 1 < view_order.len() {
                    for id in view_order.iter().skip(max_idx + 1) {
                        if !seen.contains(id) {
                            fallback = Some(*id);
                            break;
                        }
                    }
                }
                if fallback.is_none() {
                    for id in view_order[..min_idx].iter().rev() {
                        if !seen.contains(id) {
                            fallback = Some(*id);
                            break;
                        }
                    }
                }
            }

            for bid in to_delete.iter().rev() {
                self.remove_block_from_document(*bid);
            }

            let recreated_blocks = self.ensure_pages_have_root_blocks(&affected_pages);

            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            for bid in to_delete {
                inv.add_block(bid);
            }
            for block_id in recreated_blocks {
                inv.add_block(block_id);
            }

            if fallback.is_none() {
                fallback = self.first_block_in_view();
            }
            self.editor_mode = EditorMode::Select {
                selected_block: fallback,
                multi_block_selection: None,
                table_row_selection: None,
            };

            CommandResult::success(inv)
        } else {
            let selected = selected_block.expect("selected_roots not empty implies selected block");

            let fallback = self
                .next_block_in_page(selected)
                .or_else(|| self.previous_block_in_page(selected));

            let (invalidations, recreated_blocks) =
                self.delete_block_subtree_without_record(selected);
            let fallback = fallback
                .or_else(|| recreated_blocks.first().copied())
                .or_else(|| self.first_block_in_view());

            self.editor_mode = EditorMode::Select {
                selected_block: fallback,
                multi_block_selection: None,
                table_row_selection: None,
            };
            CommandResult::success(invalidations)
        };

        if !result.success {
            return result;
        }

        self.record_transaction(Command::CutBlockSelection, before_state, before_mode);
        result
    }

    pub(super) fn execute_paste_blocks_from_clipboard(&mut self) -> CommandResult {
        let EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } = &self.editor_mode
        else {
            return CommandResult::failure();
        };

        let Some(reference_block) = *selected_block else {
            return CommandResult::success(InvalidationSet::new());
        };

        // Replace (not insert-after) when a single empty childless block is selected.
        let is_replaceable_empty = multi_block_selection.is_none()
            && self
                .document
                .get_block(&reference_block)
                .map(|b| b.text_content().is_empty() && b.children.is_empty())
                .unwrap_or(false);

        let selection_roots_for_replacement = multi_block_selection
            .as_ref()
            .map(|selection| self.selection_root_blocks(selection));

        let text = match clipboard::get_text() {
            Ok(text) if !text.is_empty() => clipboard::normalise_pasted_line_endings(text),
            Ok(_) => match self.take_terminal_paste_payload() {
                Some(payload) => payload,
                None => return CommandResult::success(InvalidationSet::new()),
            },
            Err(error) => {
                log_event!(
                    LogLevel::Warn,
                    "CLIPBOARD_READ_FAILED",
                    "action" => "paste_blocks",
                    "error" => error.message()
                );
                if let Some(payload) = self.take_terminal_paste_payload() {
                    payload
                } else {
                    self.set_status_error(format!("Paste failed: {}", error.message()));
                    return CommandResult::success(InvalidationSet::new());
                }
            }
        };

        let anchor = match &selection_roots_for_replacement {
            Some(roots) => roots.first().copied(),
            None => Some(reference_block),
        };
        if let Some(page_key) = anchor.and_then(|id| self.frontmatter_page_of(id)) {
            let replaced = match selection_roots_for_replacement {
                Some(roots) => roots,
                None if is_replaceable_empty => vec![reference_block],
                None => Vec::new(),
            };
            return self.paste_blocks_behind_frontmatter(&page_key, &replaced, &text);
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let mut invalidations = InvalidationSet::new();
        let mut inserted_blocks = Vec::new();

        if Self::clipboard_text_is_blocks(&text) {
            let parse_result = parse_markdown_file(&text);
            if parse_result.blocks.is_empty() {
                return CommandResult::success(InvalidationSet::new());
            }

            let mut first_root = None;
            if let Some(selection_roots) = selection_roots_for_replacement.as_ref() {
                if selection_roots.is_empty() {
                    return CommandResult::success(InvalidationSet::new());
                }
                let anchor = selection_roots[0];
                let parent_id = self
                    .document
                    .get_block(&anchor)
                    .and_then(|block| block.parent);
                let mut inserted_tail: Option<crate::core::document::BlockId> = None;
                for parsed in parse_result.blocks {
                    let root_id = self.create_block_tree_from_parsed(&parsed, &mut inserted_blocks);
                    let insert_result = if let Some(tail) = inserted_tail {
                        self.insert_block_after(root_id, tail, parent_id)
                    } else {
                        self.insert_block_before(root_id, anchor, parent_id)
                    };
                    if insert_result.is_err() {
                        return CommandResult::failure();
                    }
                    if first_root.is_none() {
                        first_root = Some(root_id);
                    }
                    inserted_tail = Some(root_id);
                }
            } else {
                let parent_id = self
                    .document
                    .get_block(&reference_block)
                    .and_then(|block| block.parent);

                match self.insert_parsed_blocks_after(
                    parse_result.blocks,
                    reference_block,
                    parent_id,
                    &mut inserted_blocks,
                ) {
                    Ok(first) => first_root = first,
                    Err(result) => return result,
                }
            }

            if let Some(selection_roots) = selection_roots_for_replacement.as_ref() {
                for root_id in selection_roots {
                    let mut to_delete = Vec::new();
                    self.collect_subtree(*root_id, &mut to_delete);
                    for block_id in to_delete.iter().rev() {
                        self.remove_block_from_document(*block_id);
                        self.wrap_cache.invalidate_block(*block_id);
                        invalidations.add_block(*block_id);
                    }
                }
                self.editor_mode = EditorMode::Select {
                    selected_block: first_root,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }

            if is_replaceable_empty {
                self.remove_block_from_document(reference_block);
                self.wrap_cache.invalidate_block(reference_block);
                invalidations.add_block(reference_block);
                self.editor_mode = EditorMode::Select {
                    selected_block: first_root,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }
        } else {
            let new_block_id = self.document.create_block_with_text(&text);
            if let Some(selection_roots) = selection_roots_for_replacement.as_ref() {
                if selection_roots.is_empty() {
                    return CommandResult::success(InvalidationSet::new());
                }
                let anchor = selection_roots[0];
                let parent_id = self.document.get_block(&anchor).and_then(|b| b.parent);
                if self
                    .insert_block_before(new_block_id, anchor, parent_id)
                    .is_err()
                {
                    return CommandResult::failure();
                }
                for root_id in selection_roots {
                    let mut to_delete = Vec::new();
                    self.collect_subtree(*root_id, &mut to_delete);
                    for block_id in to_delete.iter().rev() {
                        self.remove_block_from_document(*block_id);
                        self.wrap_cache.invalidate_block(*block_id);
                        invalidations.add_block(*block_id);
                    }
                }
                self.editor_mode = EditorMode::Select {
                    selected_block: Some(new_block_id),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            } else if is_replaceable_empty {
                let parent_id = self
                    .document
                    .get_block(&reference_block)
                    .and_then(|b| b.parent);
                if self
                    .insert_block_before(new_block_id, reference_block, parent_id)
                    .is_err()
                {
                    return CommandResult::failure();
                }
                self.remove_block_from_document(reference_block);
                self.wrap_cache.invalidate_block(reference_block);
                invalidations.add_block(reference_block);
                self.editor_mode = EditorMode::Select {
                    selected_block: Some(new_block_id),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            } else {
                self.document
                    .set_parent(&new_block_id, Some(reference_block));
            }
            inserted_blocks.push(new_block_id);
        }

        for block_id in &inserted_blocks {
            self.wrap_cache.invalidate_block(*block_id);
            invalidations.add_block(*block_id);
        }

        invalidations.add_viewport();

        self.record_transaction(Command::PasteBlocksFromClipboard, before_state, before_mode);

        CommandResult::success(invalidations)
    }

    /// Insert parsed block trees as siblings after `reference`, returning the
    /// first inserted root. Shared by Select-mode and Edit-mode paste.
    fn insert_parsed_blocks_after(
        &mut self,
        blocks: Vec<crate::core::markdown::parser::ParsedBlock>,
        reference: crate::core::document::BlockId,
        parent_id: Option<crate::core::document::BlockId>,
        inserted: &mut Vec<crate::core::document::BlockId>,
    ) -> Result<Option<crate::core::document::BlockId>, CommandResult> {
        let mut first_root = None;
        let mut reference = reference;
        for parsed in blocks {
            let root_id = self.create_block_tree_from_parsed(&parsed, inserted);
            if self
                .insert_block_after(root_id, reference, parent_id)
                .is_err()
            {
                return Err(CommandResult::failure());
            }
            first_root.get_or_insert(root_id);
            reference = root_id;
        }
        Ok(first_root)
    }

    /// Edit-mode block paste (spec 70 §5.4). Returns `None` when the text is
    /// not blocks and the caller should insert it as plain text.
    fn paste_blocks_in_edit_mode(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
        text: &str,
    ) -> Option<CommandResult> {
        if !Self::clipboard_text_is_blocks(text) {
            return None;
        }
        // Cursor on the content or a fence line of a fenced snippet: insert raw.
        let block_text = self.document.get_block(&block_id)?.text.to_string();
        let occurrences = code_occurrences(&block_text);
        if code_occurrence_at_offset(&occurrences, &block_text, cursor_offset)
            .is_some_and(|occurrence| occurrence.kind == CodeOccurrenceKind::Fenced)
        {
            return None;
        }
        let parse_result = parse_markdown_file(text);
        if parse_result.blocks.is_empty() {
            return None;
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let (parent_id, replace_empty) = {
            let block = self.document.get_block(&block_id)?;
            (
                block.parent,
                block.text_content().is_empty() && block.children.is_empty(),
            )
        };

        let frontmatter_page = self.frontmatter_page_of(block_id);
        let mut inserted_blocks = Vec::new();
        let mut behind_frontmatter = Vec::new();
        if frontmatter_page.is_some() {
            behind_frontmatter =
                self.create_block_trees_from_parsed(&parse_result.blocks, &mut inserted_blocks);
        } else if let Err(result) = self.insert_parsed_blocks_after(
            parse_result.blocks,
            block_id,
            parent_id,
            &mut inserted_blocks,
        ) {
            return Some(result);
        }
        let last_block = *inserted_blocks.last()?;

        let mut invalidations = InvalidationSet::new();
        if replace_empty {
            self.remove_block_from_document(block_id);
            self.wrap_cache.invalidate_block(block_id);
            invalidations.add_block(block_id);
        }
        // After the removal, so that the replaced line no longer counts.
        if let Some(page_key) = frontmatter_page
            && let Err(result) = self.insert_behind_frontmatter(&page_key, &behind_frontmatter)
        {
            return Some(result);
        }
        for id in &inserted_blocks {
            self.wrap_cache.invalidate_block(*id);
            invalidations.add_block(*id);
        }
        invalidations.add_viewport();

        let end = self
            .document
            .get_block(&last_block)
            .map(|b| end_before_numbering_line(&b.text_content()))
            .unwrap_or(0);
        self.editor_mode = EditorMode::Edit {
            cursor: crate::core::cursor::Cursor::new(last_block, end),
            char_selection: None,
        };

        let delta = self.block_set_diff_delta(&before_state);
        self.record_transaction_with_delta(Command::PasteFromClipboard, delta, before_mode);
        Some(CommandResult::success(invalidations))
    }

    fn delete_block_subtree_without_record(
        &mut self,
        block_id: crate::core::document::BlockId,
    ) -> (InvalidationSet, Vec<crate::core::document::BlockId>) {
        let mut to_delete = Vec::new();
        self.collect_subtree(block_id, &mut to_delete);
        let affected_pages = self.affected_pages_for_blocks(&to_delete);

        for bid in to_delete.iter().rev() {
            self.remove_block_from_document(*bid);
        }

        let recreated_blocks = self.ensure_pages_have_root_blocks(&affected_pages);

        self.wrap_cache.invalidate_block(block_id);
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        for bid in to_delete {
            inv.add_block(bid);
        }
        for &block_id in &recreated_blocks {
            inv.add_block(block_id);
        }

        (inv, recreated_blocks)
    }

    fn selection_root_blocks(
        &self,
        selection: &crate::core::commands::types::MultiBlockSelection,
    ) -> Vec<crate::core::document::BlockId> {
        let selected_set: std::collections::HashSet<crate::core::document::BlockId> =
            selection.selected_block_ids.iter().copied().collect();
        selection
            .selected_block_ids
            .iter()
            .copied()
            .filter(|block_id| !self.has_selected_ancestor(*block_id, &selected_set))
            .collect()
    }

    fn serialize_block_selection_to_markdown(
        &self,
        roots: &[crate::core::document::BlockId],
    ) -> String {
        let mut lines = Vec::new();
        for &block_id in roots {
            self.serialize_block_subtree(block_id, 0, &mut lines);
        }
        lines.join("\n")
    }

    fn serialize_block_subtree(
        &self,
        block_id: crate::core::document::BlockId,
        indent_level: usize,
        lines: &mut Vec<String>,
    ) {
        let Some(block) = self.document.get_block(&block_id) else {
            return;
        };

        let indent = " ".repeat(indent_level * CLIPBOARD_INDENT_SPACES);
        let continuation_indent = format!("{}  ", indent);

        let text = block.text_content();
        let mut parts = text.split('\n');
        let first_line = parts.next().unwrap_or_default();
        lines.push(format!("{}- {}", indent, first_line));

        for continuation in parts.clone() {
            if continuation.is_empty() {
                lines.push(continuation_indent.clone());
            } else {
                lines.push(format!("{}{}", continuation_indent, continuation));
            }
        }

        // An open snippet would turn the blocks pasted after this one into code.
        if !block.is_property_block() && leaves_fence_open(first_line, parts) {
            lines.push(format!("{}```", continuation_indent));
        }

        for &child_id in &block.children {
            self.serialize_block_subtree(child_id, indent_level + 1, lines);
        }
    }

    /// Take the non-empty terminal paste-event payload (spec §5.5) with
    /// normalised line endings (spec §5.3).
    fn take_terminal_paste_payload(&mut self) -> Option<String> {
        self.pending_terminal_paste_payload
            .take()
            .filter(|payload| !payload.is_empty())
            .map(clipboard::normalise_pasted_line_endings)
    }

    fn clipboard_text_is_blocks(text: &str) -> bool {
        let Some(first_line) = text.lines().find(|line| !line.trim().is_empty()) else {
            return false;
        };

        first_line.starts_with("- ") && first_line.trim_start() == first_line
    }

    fn create_block_tree_from_parsed(
        &mut self,
        parsed: &crate::core::markdown::parser::ParsedBlock,
        inserted: &mut Vec<crate::core::document::BlockId>,
    ) -> crate::core::document::BlockId {
        let block_id = self.document.create_block_with_text(&parsed.text);
        inserted.push(block_id);

        for child in &parsed.children {
            let child_id = self.create_block_tree_from_parsed(child, inserted);
            self.document.set_parent(&child_id, Some(block_id));
        }

        block_id
    }

    fn current_edit_selection_range(
        &self,
    ) -> Result<Option<(crate::core::document::BlockId, usize, usize)>, CommandResult> {
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &self.editor_mode
        else {
            return Err(CommandResult::failure());
        };

        let Some(selection) = char_selection else {
            return Ok(None);
        };

        let start = selection.anchor_offset.min(cursor.byte_offset);
        let end = selection.anchor_offset.max(cursor.byte_offset);

        Ok(Some((cursor.block_id, start, end)))
    }

    /// Get paste text, preferring HTML tables and links over plain text.
    ///
    /// This function checks for HTML clipboard content first. If HTML is present
    /// and contains a usable table, it converts the first table to Markdown. If
    /// HTML contains links (`<a href>` tags), it extracts them and converts to
    /// Markdown format. Otherwise, it falls back to plain text, with a TSV table
    /// conversion pass before plain text insertion.
    fn get_paste_text_with_html_fallback() -> Result<String, clipboard::ClipboardError> {
        log_event!(LogLevel::Debug, "CLIPBOARD_PASTE", "action" => "starting paste with HTML fallback");

        // Try to get HTML content first
        match clipboard::get_html() {
            Ok(Some(html)) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                    "step" => "got HTML content",
                    "html_len" => html.len().to_string(),
                    "html_preview" => html.chars().take(200).collect::<String>()
                );

                // If HTML contains a usable table, convert it to Markdown first.
                if let Some(markdown_text) = clipboard::extract_markdown_table_from_html(&html) {
                    log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                        "step" => "extracted table from HTML",
                        "result_len" => markdown_text.len().to_string(),
                        "result" => markdown_text.chars().take(200).collect::<String>()
                    );
                    return Ok(clipboard::normalise_pasted_line_endings(markdown_text));
                }

                // If HTML contains links, convert them to Markdown.
                if let Some(markdown_text) = clipboard::extract_links_from_html(&html) {
                    log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                        "step" => "extracted links from HTML",
                        "result_len" => markdown_text.len().to_string(),
                        "result" => markdown_text.chars().take(200).collect::<String>()
                    );
                    return Ok(clipboard::normalise_pasted_line_endings(markdown_text));
                } else {
                    log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                        "step" => "no table or links found in HTML, falling back to plain text"
                    );
                }
            }
            Ok(None) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                    "step" => "no HTML content available, using plain text"
                );
            }
            Err(e) => {
                log_event!(LogLevel::Warn, "CLIPBOARD_PASTE",
                    "step" => "error getting HTML",
                    "error" => format!("{}", e)
                );
            }
        }

        // Fall back to plain text
        log_event!(LogLevel::Debug, "CLIPBOARD_PASTE", "step" => "getting plain text");
        let result = clipboard::get_text_with_linux_cli_fallback()
            .map(clipboard::normalise_pasted_line_endings)
            .map(|text| clipboard::extract_markdown_table_from_tsv(&text).unwrap_or(text));
        if let Ok(ref text) = result {
            log_event!(LogLevel::Debug, "CLIPBOARD_PASTE",
                "step" => "got plain text",
                "len" => text.len().to_string()
            );
        }
        result
    }
}
