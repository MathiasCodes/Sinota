use crate::core::commands::helpers::structure::outdent_block_one_level_line_stable;
use crate::core::document::{BlockId, Document};
use crate::core::format::end_before_numbering_line;
use crate::core::text::TextBuffer;
use crate::core::view_mode::ViewMode;

use super::super::executor::CommandExecutor;
use super::super::types::{Command, CommandResult, EditorMode, Invalidation, InvalidationSet};
use super::table_detection::{
    is_cursor_inside_markdown_table_segment, looks_like_markdown_table_candidate,
};

impl CommandExecutor {
    pub(in crate::core::commands) fn outdent_block_internal(
        &mut self,
        block_id: BlockId,
    ) -> CommandResult {
        if !outdent_block_one_level_line_stable(&mut self.document, block_id) {
            return CommandResult::failure();
        }

        let mut invalidations = InvalidationSet::new();
        invalidations.add(Invalidation::Viewport);
        CommandResult::success(invalidations)
    }
    /// Takes back the changes of an Enter that records no transaction.
    fn restore_before_split(
        &mut self,
        block_id: BlockId,
        before_state: Document,
        before_mode: EditorMode,
    ) {
        self.document = before_state;
        self.editor_mode = before_mode;
        self.wrap_cache.invalidate_block(block_id);
    }

    /// The selected range Enter deletes before it splits `block_id`. A block
    /// that is already blank keeps Enter's empty-block behaviour.
    fn selection_replaced_by_enter(&self, block_id: BlockId) -> Option<(usize, usize)> {
        let (start, end) = self.editor_mode.get_selection_range()?;
        let text = self.document.get_block(&block_id)?.text_content();
        let blank = text[..end_before_numbering_line(&text)].trim().is_empty();
        (start < end && !blank).then_some((start, end))
    }

    pub(in crate::core::commands) fn execute_split_block(&mut self) -> CommandResult {
        let (current_block_id, mut byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        // Selected text is deleted first and the block is split at the
        // selection start, both in one transaction
        // (`spec/20-editor-interaction.md` §11.1).
        let selection = self.selection_replaced_by_enter(current_block_id);
        let replaces_selection = selection.is_some();
        if let Some((start, end)) = selection {
            let Some(block) = self.document.get_block_mut(&current_block_id) else {
                return CommandResult::failure();
            };
            block.delete_text(start, end);
            self.wrap_cache.invalidate_block(current_block_id);

            byte_offset = start;
            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset = start;
            cursor.clear_preferred_visual_x();
            self.editor_mode.clear_char_selection();
        }

        // With the cursor before a trailing numbering line, Enter splits the
        // body as if the line were absent; the line stays with this block
        // (`spec/194-numbered-lists.md` §6).
        let (body, numbering_suffix) = match self.document.get_block(&current_block_id) {
            Some(block) => {
                let mut body = block.text_content();
                let end = end_before_numbering_line(&body);
                let suffix = if byte_offset <= end {
                    body.split_off(end)
                } else {
                    String::new()
                };
                (body, suffix)
            }
            None => return CommandResult::failure(),
        };

        // TBL-7: Enter inside a recognized table segment should insert a
        // line break in the same block instead of splitting block structure.
        let split_inside_table_segment = looks_like_markdown_table_candidate(&body)
            && is_cursor_inside_markdown_table_segment(&body, byte_offset);

        if split_inside_table_segment {
            {
                let block = match self.document.get_block_mut(&current_block_id) {
                    Some(b) => b,
                    None => return CommandResult::failure(),
                };
                block.insert_text(byte_offset, "\n");
            }

            self.wrap_cache.invalidate_block(current_block_id);

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset += 1;
            cursor.clear_preferred_visual_x();
            self.editor_mode.clear_char_selection();

            self.record_transaction(Command::SplitBlock, before_state, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(current_block_id);
            return CommandResult::success(invalidations);
        }

        // Get the current block's text length, parent, and whether it's a property block
        let (
            text_len,
            parent_id,
            is_property,
            is_heading,
            is_empty_property,
            is_empty_non_property,
            can_outdent,
            has_children,
        ) = {
            let block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let is_property = block.is_property_block();
            let is_heading = crate::core::format::detect_heading(&body).is_some();
            // A block that the selection has just emptied is split.
            let is_empty = !replaces_selection && body.trim().is_empty();
            let is_empty_property = is_property && is_empty;
            let is_empty_non_property = !is_property && is_empty;
            let can_outdent = block.parent.and_then(|parent_id| {
                self.document.get_block(&parent_id).map(|parent| {
                    parent.parent.is_some()
                        || self.document.find_page_of_block(&parent_id).is_some()
                })
            });
            (
                body.len(),
                block.parent,
                is_property,
                is_heading,
                is_empty_property,
                is_empty_non_property,
                can_outdent.unwrap_or(false),
                !block.children.is_empty(),
            )
        };

        if is_empty_property {
            let page_key = match self.document.find_page_of_block(&current_block_id) {
                Some(page) => page.key.clone(),
                None => return CommandResult::failure(),
            };

            let first_content_id = self.document.get_page(&page_key).and_then(|page| {
                page.root_blocks.iter().find_map(|id| {
                    self.document.get_block(id).and_then(|block| {
                        if block.is_property_block() {
                            None
                        } else {
                            Some(*id)
                        }
                    })
                })
            });

            let content_id = match first_content_id {
                Some(id) => id,
                None => {
                    let new_block_id = self.document.create_block();
                    self.document
                        .add_root_block_to_page(&page_key, new_block_id);
                    new_block_id
                }
            };

            // Remove the empty property block (property blocks are root blocks)
            self.document.remove_root_block(&current_block_id);
            self.document.remove_block(&current_block_id);
            self.wrap_cache.invalidate_block(current_block_id);
            self.wrap_cache.invalidate_block(content_id);

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.block_id = content_id;
            cursor.byte_offset = 0;
            cursor.clear_preferred_visual_x();
            self.editor_mode.clear_char_selection();

            self.record_transaction(Command::SplitBlock, before_state, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(current_block_id);
            invalidations.add_block(content_id);
            invalidations.add(Invalidation::Viewport);

            return CommandResult::success(invalidations);
        }

        let is_direct_excerpt_root_child = matches!(
            &self.view_mode,
            ViewMode::BlockExcerpt { root_block_id, .. }
                if self
                    .document
                    .get_block(&current_block_id)
                    .is_some_and(|block| block.parent == Some(*root_block_id))
        );

        if is_empty_non_property && can_outdent && is_direct_excerpt_root_child {
            return CommandResult::success(InvalidationSet::new());
        }

        if is_empty_non_property && can_outdent {
            let mut result = self.outdent_block_internal(current_block_id);
            if !result.success {
                return result;
            }

            self.drop_char_selection(current_block_id, &mut result.invalidations);
            self.record_transaction(Command::SplitBlock, before_state, before_mode);

            return result;
        }

        // Determine split behavior based on cursor position
        enum SplitMode {
            AtStart,
            AtEnd,
            InMiddle { left: String, right: String },
        }

        let split_mode = if byte_offset == 0 {
            SplitMode::AtStart
        } else if byte_offset >= text_len {
            SplitMode::AtEnd
        } else {
            // Split in middle: split text between blocks
            let left = format!("{}{numbering_suffix}", &body[..byte_offset]);
            let right = body[byte_offset..].to_string();
            SplitMode::InMiddle { left, right }
        };

        let split_on_excerpt_root = matches!(
            &self.view_mode,
            ViewMode::BlockExcerpt { root_block_id, .. } if *root_block_id == current_block_id
        );

        if split_on_excerpt_root {
            match &split_mode {
                SplitMode::AtEnd => {}
                SplitMode::AtStart | SplitMode::InMiddle { .. } => {
                    // Enter does nothing here, so the selection stays.
                    self.restore_before_split(current_block_id, before_state, before_mode);
                    return CommandResult::success(InvalidationSet::new());
                }
            }
        }

        // Create the new block
        // For property blocks, create a new empty property block
        let new_block_id = if is_property {
            use crate::core::document::Block;
            let new_block = Block::new_property("");
            let id = new_block.id;
            self.document.insert_block_with_id(new_block);
            id
        } else {
            self.document.create_block()
        };

        // Set up the blocks based on split position
        match split_mode {
            SplitMode::AtStart => {
                // Split at start: new block goes above (before current block)
                // New block is empty, current block keeps its text

                // Insert new block before current block
                if self
                    .insert_block_before(new_block_id, current_block_id, parent_id)
                    .is_err()
                {
                    self.restore_before_split(current_block_id, before_state, before_mode);
                    return CommandResult::failure();
                }

                if text_len > 0 {
                    // Move cursor to start of new block
                    let cursor = self.editor_mode.cursor_mut().unwrap();
                    cursor.block_id = new_block_id;
                    cursor.byte_offset = 0;
                    cursor.clear_preferred_visual_x();
                }
            }

            SplitMode::AtEnd => {
                // Split at end: new block goes below (after current block)
                // Current block keeps its text, new block is empty

                let should_insert_as_child = split_on_excerpt_root
                    || has_children
                    || (!is_property && is_heading && self.auto_indent_after_heading_enter);

                if should_insert_as_child {
                    // Insert new block as first child of current block
                    {
                        let current_block = match self.document.get_block_mut(&current_block_id) {
                            Some(b) => b,
                            None => return CommandResult::failure(),
                        };
                        current_block.children.insert(0, new_block_id);
                    }
                    {
                        let new_block = match self.document.get_block_mut(&new_block_id) {
                            Some(b) => b,
                            None => return CommandResult::failure(),
                        };
                        new_block.parent = Some(current_block_id);
                    }
                } else {
                    // Insert new block after current block
                    if self
                        .insert_block_after(new_block_id, current_block_id, parent_id)
                        .is_err()
                    {
                        self.restore_before_split(current_block_id, before_state, before_mode);
                        return CommandResult::failure();
                    }
                }

                // Move cursor to start of new block
                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = new_block_id;
                cursor.byte_offset = 0;
                cursor.clear_preferred_visual_x();

                if is_property {
                    self.arm_property_autocomplete_at_line_end(new_block_id, 0);
                }
            }

            SplitMode::InMiddle { left, right } => {
                // Split in middle: split text
                // Current block gets left text, new block gets right text

                // REFACTOR2-01: For property blocks, prefix with ":: " if we have content
                let right_text = if is_property {
                    if right.is_empty() {
                        String::new()
                    } else {
                        format!(":: {}", right)
                    }
                } else {
                    right
                };

                // Update current block's text
                let current_block = self.document.get_block_mut(&current_block_id).unwrap();
                current_block.text = TextBuffer::from_str(&left);
                current_block.increment_revision();

                // Set new block's text
                let new_block = self.document.get_block_mut(&new_block_id).unwrap();
                new_block.text = TextBuffer::from_str(&right_text);

                // Insert new block after current block
                if self
                    .insert_block_after(new_block_id, current_block_id, parent_id)
                    .is_err()
                {
                    self.restore_before_split(current_block_id, before_state, before_mode);
                    return CommandResult::failure();
                }

                // Move cursor to start of new block
                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.block_id = new_block_id;
                cursor.byte_offset = if is_property && !right_text.is_empty() {
                    3
                } else {
                    0
                };
                cursor.clear_preferred_visual_x();
            }
        }

        self.editor_mode.clear_char_selection();

        // Record transaction
        self.record_transaction(Command::SplitBlock, before_state, before_mode);

        self.wrap_cache.invalidate_block(current_block_id);
        self.wrap_cache.invalidate_block(new_block_id);

        // Invalidate both blocks
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(current_block_id);
        invalidations.add_block(new_block_id);
        invalidations.add(Invalidation::Viewport); // Structure changed

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_merge_with_previous(&mut self) -> CommandResult {
        use super::super::types::EditorMode;
        use super::super::{Command, Invalidation, InvalidationSet};

        // Get current block ID from cursor
        let current_block_id = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            _ => return CommandResult::failure(), // Only works in Edit mode
        };

        // Find the previous sibling
        let prev_block_id = match self.find_previous_sibling(current_block_id) {
            Some(id) => id,
            None => return CommandResult::failure(), // No previous sibling - no-op
        };

        // Check if both blocks are property blocks
        let (current_is_property, prev_is_property) = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let prev_block = match self.document.get_block(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            (
                current_block.is_property_block(),
                prev_block.is_property_block(),
            )
        };

        // Only merge if both are property blocks
        if !current_is_property || !prev_is_property {
            return CommandResult::failure();
        }

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        // Get the VALUE from the current block (after ":: ") and check if previous block's value is empty
        // REFACTOR2-01: Property blocks now store complete line "key:: value", so we need to extract value
        let (current_value, prev_text_len, prev_value_empty) = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let prev_block = match self.document.get_block(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            // Extract value from current block (text after ":: ")
            let current_text = current_block.text.to_string();
            let current_value = if let Some(pos) = current_text.find("::") {
                // Skip ":: " (3 bytes: 2 for "::" + 1 for space)
                current_text[pos + 2..].trim_start().to_string()
            } else {
                // Fallback: use entire text if no "::" found
                current_text
            };

            // Check if previous block's value is empty (only has "key:: " with no value)
            let prev_text = prev_block.text.to_string();
            let prev_value_empty = if let Some(pos) = prev_text.find("::") {
                prev_text[pos + 2..].trim().is_empty()
            } else {
                prev_text.trim().is_empty()
            };

            (current_value, prev_block.text.len_bytes(), prev_value_empty)
        };

        // Append current block's VALUE to previous block with separator
        // If previous block value is empty, don't add separator
        {
            let prev_block = match self.document.get_block_mut(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            if !prev_value_empty {
                // Previous block has a value, add separator (comma + space) before appending
                prev_block.insert_text(prev_text_len, ", ");
                prev_block.insert_text(prev_text_len + 2, &current_value);
            } else {
                // Previous block value is empty, just append without separator
                prev_block.insert_text(prev_text_len, &current_value);
            }
        }

        // Remove the current block from the document
        // Property blocks are always root blocks
        self.document.remove_root_block(&current_block_id);
        self.document.remove_block(&current_block_id);
        self.wrap_cache.invalidate_block(prev_block_id);
        self.wrap_cache.invalidate_block(current_block_id);

        // Move cursor to the merge boundary
        // If previous block value was empty, cursor goes to where value starts (after "key:: ")
        // Otherwise, cursor goes after the separator (", ")
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = prev_block_id;
        cursor.byte_offset = if !prev_value_empty {
            prev_text_len + 2 // After ", "
        } else {
            prev_text_len // After "key:: " (where value was inserted)
        };
        cursor.clear_preferred_visual_x();
        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(current_block_id, &mut invalidations);

        // Record transaction
        self.record_transaction(Command::MergeWithPrevious, before_state, before_mode);

        // Invalidate the previous block and viewport (structure changed)
        invalidations.add_block(prev_block_id);
        invalidations.add(Invalidation::Viewport); // Structure changed

        CommandResult::success(invalidations)
    }
}
