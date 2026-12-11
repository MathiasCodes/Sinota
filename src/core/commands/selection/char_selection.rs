use crate::core::commands::types::{CharSelection, MultiBlockSelection};
use crate::core::commands::{Command, CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::view_mode::ViewMode;

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_extend_selection_left(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Get block
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };

        // Check if we're at block start
        if current_offset == 0 {
            // At block start - no-op
            return CommandResult::success(InvalidationSet::new());
        }

        // Move cursor left by one grapheme
        let Some(prev_offset) = block.text.grapheme_step_left(current_offset) else {
            return CommandResult::failure();
        };

        // Update preferred_visual_x
        let (_line, x) = match self.visual_pos_for(block_id, prev_offset) {
            Some(pos) => pos,
            None => {
                return CommandResult::failure();
            }
        };

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor
        cursor.byte_offset = prev_offset;
        cursor.set_preferred_visual_x(x);

        // Invalidate the block for rendering
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        CommandResult::success(inv)
    }

    /// Extend character selection right by one grapheme (Shift+→)
    ///
    /// CHAR-02: Character selection extension commands
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor right
    /// - If selection exists: Move cursor right (extends or shrinks selection)
    /// - Stops at block end (no-op if already at end)
    pub(in crate::core::commands) fn execute_extend_selection_right(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Get block
        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };

        let block_len = block.text.len_bytes();

        // Check if we're at block end
        if current_offset >= block_len {
            // At block end - no-op
            return CommandResult::success(InvalidationSet::new());
        }

        // Move cursor right by one grapheme
        let Some(next_offset) = block.text.grapheme_step_right(current_offset) else {
            return CommandResult::failure();
        };

        // Update preferred_visual_x
        let (_line, x) = match self.visual_pos_for(block_id, next_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor
        cursor.byte_offset = next_offset;
        cursor.set_preferred_visual_x(x);

        // Invalidate the block for rendering
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        CommandResult::success(inv)
    }

    /// Extend character selection to line start (Shift+Home)
    ///
    /// CHAR-02: Character selection extension commands
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor to line start
    /// - If selection exists: Move cursor to line start (extends or shrinks selection)
    /// - Uses visual line wrapping to determine line start
    pub(in crate::core::commands) fn execute_extend_selection_home(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Calculate line start offset (same logic as execute_home)
        let wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };
        let (line, _x) = match wrapped.byte_offset_to_visual_pos(current_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let new_offset = match wrapped.visual_pos_to_byte_offset(line, 0) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        // If already at line start, no-op
        if new_offset == current_offset {
            return CommandResult::success(InvalidationSet::new());
        }

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor to line start
        cursor.byte_offset = new_offset;
        cursor.clear_preferred_visual_x();

        // Invalidate the block for rendering
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        CommandResult::success(inv)
    }

    /// Extend character selection to line end (Shift+End)
    ///
    /// CHAR-02: Character selection extension commands
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor to line end
    /// - If selection exists: Move cursor to line end (extends or shrinks selection)
    /// - Uses visual line wrapping to determine line end
    pub(in crate::core::commands) fn execute_extend_selection_end(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Calculate line end offset (same logic as execute_end)
        let wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };
        let (line, _x) = match wrapped.byte_offset_to_visual_pos(current_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        // Move to last grapheme of that visual line
        let new_offset = match wrapped.visual_pos_to_byte_offset(line, usize::MAX) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let (_, x) = match wrapped.byte_offset_to_visual_pos(new_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        // If already at line end, no-op
        if new_offset == current_offset {
            return CommandResult::success(InvalidationSet::new());
        }

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor to line end
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(x);

        // Invalidate the block for rendering
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        CommandResult::success(inv)
    }

    /// Extend character selection up by one visual line (Shift+↑)
    ///
    /// CHAR-02: Character selection extension commands
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor up
    /// - If selection exists: Move cursor up (extends or shrinks selection)
    /// - Uses preferred_visual_x for column positioning
    /// - Crossing block boundary triggers mode transition (CHAR-03, deferred)
    pub(in crate::core::commands) fn execute_extend_selection_up(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset, preferred_visual_x) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (
                cursor.block_id,
                cursor.byte_offset,
                cursor.preferred_visual_x,
            )
        };

        // Get wrapped block
        let current_wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        // Get current visual position
        let (current_line, current_x) =
            match current_wrapped.byte_offset_to_visual_pos(current_offset) {
                Ok(pos) => pos,
                Err(_) => return CommandResult::failure(),
            };

        // Try to move up within the same block
        if current_line > 0 {
            // Move up one visual line within the block
            let target_x = preferred_visual_x.unwrap_or(current_x);
            let new_offset =
                match current_wrapped.visual_pos_to_byte_offset(current_line - 1, target_x) {
                    Ok(offset) => offset,
                    Err(_) => return CommandResult::failure(),
                };

            // Get actual x position after move
            let (_line, actual_x) = match current_wrapped.byte_offset_to_visual_pos(new_offset) {
                Ok(pos) => pos,
                Err(_) => return CommandResult::failure(),
            };

            // Update editor mode
            let EditorMode::Edit {
                cursor,
                char_selection,
            } = &mut self.editor_mode
            else {
                return CommandResult::failure();
            };

            // If no selection exists, set anchor at current position
            if char_selection.is_none() {
                *char_selection = Some(CharSelection {
                    anchor_offset: current_offset,
                });
            }

            // Move cursor
            cursor.byte_offset = new_offset;
            cursor.set_preferred_visual_x(actual_x);

            // Invalidate the block for rendering
            let mut inv = InvalidationSet::new();
            inv.add_block(block_id);
            return CommandResult::success(inv);
        }

        // At first visual line of block - crossing block boundary
        // CHAR-03: Mode transition to Select mode

        // Find previous block (depends on view mode)
        let prev_block_id = match &self.view_mode {
            ViewMode::JournalStream { .. } => self.previous_block_in_stream(block_id),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => self.previous_block_in_page(block_id),
        };

        let Some(prev_block_id) = prev_block_id else {
            // No previous block - no-op
            return CommandResult::success(InvalidationSet::new());
        };

        // Switch to Select mode with both blocks selected (CHAR-03)
        // Per spec §11.3: "Both blocks (start block and target block) become selected"
        // The anchor block is the original block (where we started)
        self.editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: Some(MultiBlockSelection {
                anchor_block_id: block_id,
                selected_block_ids: vec![prev_block_id, block_id],
            }),
            table_row_selection: None,
        };

        // Invalidate viewport for mode change
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    /// Extend character selection down by one visual line (Shift+↓)
    ///
    /// CHAR-02: Character selection extension commands
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor down
    /// - If selection exists: Move cursor down (extends or shrinks selection)
    /// - Uses preferred_visual_x for column positioning
    /// - Crossing block boundary triggers mode transition (CHAR-03, deferred)
    pub(in crate::core::commands) fn execute_extend_selection_down(&mut self) -> CommandResult {
        // Extract values from editor mode
        let (block_id, current_offset, preferred_visual_x) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (
                cursor.block_id,
                cursor.byte_offset,
                cursor.preferred_visual_x,
            )
        };

        // Get wrapped block
        let current_wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        // Get current visual position
        let (current_line, current_x) =
            match current_wrapped.byte_offset_to_visual_pos(current_offset) {
                Ok(pos) => pos,
                Err(_) => return CommandResult::failure(),
            };

        // Try to move down within the same block
        if current_line + 1 < current_wrapped.rows.len() {
            // Move down one visual line within the block
            let target_x = preferred_visual_x.unwrap_or(current_x);
            let new_offset =
                match current_wrapped.visual_pos_to_byte_offset(current_line + 1, target_x) {
                    Ok(offset) => offset,
                    Err(_) => return CommandResult::failure(),
                };

            // Get actual x position after move
            let (_line, actual_x) = match current_wrapped.byte_offset_to_visual_pos(new_offset) {
                Ok(pos) => pos,
                Err(_) => return CommandResult::failure(),
            };

            // Update editor mode
            let EditorMode::Edit {
                cursor,
                char_selection,
            } = &mut self.editor_mode
            else {
                return CommandResult::failure();
            };

            // If no selection exists, set anchor at current position
            if char_selection.is_none() {
                *char_selection = Some(CharSelection {
                    anchor_offset: current_offset,
                });
            }

            // Move cursor
            cursor.byte_offset = new_offset;
            cursor.set_preferred_visual_x(actual_x);

            // Invalidate the block for rendering
            let mut inv = InvalidationSet::new();
            inv.add_block(block_id);
            return CommandResult::success(inv);
        }

        // At last visual line of block - crossing block boundary
        // CHAR-03: Mode transition to Select mode

        // Find next block (depends on view mode)
        let next_block_id = match &self.view_mode {
            ViewMode::JournalStream { .. } => self.next_block_in_stream(block_id),
            ViewMode::SinglePage(_)
            | ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => self.next_block_in_page(block_id),
        };

        let Some(next_block_id) = next_block_id else {
            // No next block - no-op
            return CommandResult::success(InvalidationSet::new());
        };

        // Switch to Select mode with both blocks selected (CHAR-03)
        // Per spec §11.3: "Both blocks (start block and target block) become selected"
        // The anchor block is the original block (where we started)
        self.editor_mode = EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: Some(MultiBlockSelection {
                anchor_block_id: block_id,
                selected_block_ids: vec![block_id, next_block_id],
            }),
            table_row_selection: None,
        };

        // Invalidate viewport for mode change
        let mut inv = InvalidationSet::new();
        inv.add_viewport();
        CommandResult::success(inv)
    }

    /// Delete selected characters (Delete or Backspace with active selection)
    ///
    /// CHAR-04: Delete & Replace Operations
    ///
    /// Behavior:
    /// - Delete the selected character range
    /// - Move cursor to selection start
    /// - Clear selection after operation
    /// - No-op if not in Edit mode or no selection is active
    pub(in crate::core::commands) fn execute_delete_selection(&mut self) -> CommandResult {
        // Get selection range
        let (block_id, start, end) = {
            let EditorMode::Edit {
                cursor,
                char_selection,
            } = &self.editor_mode
            else {
                return CommandResult::failure();
            };

            let Some(sel) = char_selection else {
                // No selection - no-op
                return CommandResult::success(InvalidationSet::new());
            };

            let start = sel.anchor_offset.min(cursor.byte_offset);
            let end = sel.anchor_offset.max(cursor.byte_offset);

            (cursor.block_id, start, end)
        };

        // If selection is empty (start == end), no-op
        if start == end {
            return CommandResult::success(InvalidationSet::new());
        }

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        // Get mutable block and delete the selected range
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(start, end);
        self.wrap_cache.invalidate_block(block_id);

        // Move cursor to selection start and clear selection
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

        // Record transaction
        self.record_transaction(Command::DeleteSelection, before_state, before_mode);

        // Invalidate the block
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// Replace selected characters with new text (typing with active selection)
    ///
    /// CHAR-04: Delete & Replace Operations
    ///
    /// Behavior:
    /// - Delete the selected character range
    /// - Insert new text at selection start
    /// - Move cursor to end of inserted text
    /// - Clear selection after operation
    /// - No-op if not in Edit mode or no selection is active
    pub(in crate::core::commands) fn execute_replace_selection(
        &mut self,
        text: String,
    ) -> CommandResult {
        // Get selection range
        let (block_id, start, end) = {
            let EditorMode::Edit {
                cursor,
                char_selection,
            } = &self.editor_mode
            else {
                return CommandResult::failure();
            };

            let Some(sel) = char_selection else {
                // No selection - no-op (caller should use InsertText instead)
                return CommandResult::failure();
            };

            let start = sel.anchor_offset.min(cursor.byte_offset);
            let end = sel.anchor_offset.max(cursor.byte_offset);

            (cursor.block_id, start, end)
        };

        // Save state for transaction BEFORE making any changes
        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        // Get mutable block, delete selected range, and insert new text
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(start, end);
        block.insert_text(start, &text);
        self.wrap_cache.invalidate_block(block_id);

        // Move cursor to end of inserted text and clear selection
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        cursor.byte_offset = start + text.len();
        cursor.clear_preferred_visual_x();
        *char_selection = None;

        // Record transaction
        self.record_transaction(
            Command::ReplaceSelection { text },
            before_state,
            before_mode,
        );

        // Invalidate the block
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// Wrap selected characters with opener/closer (auto-pairing with active selection)
    pub(in crate::core::commands) fn execute_wrap_selection(
        &mut self,
        opener: char,
        closer: char,
    ) -> CommandResult {
        let (block_id, start, end) = {
            let EditorMode::Edit {
                cursor,
                char_selection,
            } = &self.editor_mode
            else {
                return CommandResult::failure();
            };

            let Some(sel) = char_selection else {
                return CommandResult::failure();
            };

            let start = sel.anchor_offset.min(cursor.byte_offset);
            let end = sel.anchor_offset.max(cursor.byte_offset);

            (cursor.block_id, start, end)
        };

        if start == end {
            return CommandResult::failure();
        }

        let before_state = self.document.clone();
        let before_mode = self.editor_mode.clone();

        let opener_len = opener.len_utf8();
        let opener_str = opener.to_string();
        let closer_str = closer.to_string();

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.insert_text(start, &opener_str);
        block.insert_text(end + opener_len, &closer_str);
        self.wrap_cache.invalidate_block(block_id);

        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        cursor.byte_offset += opener_len;
        cursor.clear_preferred_visual_x();
        if let Some(sel) = char_selection {
            sel.anchor_offset += opener_len;
        }

        self.record_transaction(
            Command::InsertText { text: opener_str },
            before_state,
            before_mode,
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// Extend character selection left by one word (Shift+Ctrl+←)
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor left by word
    /// - If selection exists: Move cursor left by word (extends or shrinks selection)
    /// - Can cross block boundaries
    pub(in crate::core::commands) fn execute_extend_selection_word_left(
        &mut self,
    ) -> CommandResult {
        use super::super::navigation::WordNavResult;

        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Use helper to find target position
        let nav_result = self.find_word_left(block_id, current_offset);

        // Determine target block and offset
        let (target_block_id, target_offset) = match nav_result {
            WordNavResult::WithinBlock { offset } => (block_id, offset),
            WordNavResult::CrossBlock {
                block_id: target_block_id,
                offset,
            } => (target_block_id, offset),
            WordNavResult::NoMove => {
                // At document start - no-op
                return CommandResult::success(InvalidationSet::new());
            }
        };

        // Update preferred_visual_x
        let (_line, x) = match self.visual_pos_for(target_block_id, target_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor
        cursor.block_id = target_block_id;
        cursor.byte_offset = target_offset;
        cursor.set_preferred_visual_x(x);

        // Invalidate affected blocks
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        if target_block_id != block_id {
            inv.add_block(target_block_id);
        }
        CommandResult::success(inv)
    }

    /// Extend character selection right by one word (Shift+Ctrl+→)
    ///
    /// Behavior:
    /// - If no selection exists: Set anchor at current cursor, move cursor right by word
    /// - If selection exists: Move cursor right by word (extends or shrinks selection)
    /// - Can cross block boundaries
    pub(in crate::core::commands) fn execute_extend_selection_word_right(
        &mut self,
    ) -> CommandResult {
        use super::super::navigation::WordNavResult;

        // Extract values from editor mode
        let (block_id, current_offset) = {
            let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
                return CommandResult::failure();
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Use helper to find target position
        let nav_result = self.find_word_right(block_id, current_offset);

        // Determine target block and offset
        let (target_block_id, target_offset) = match nav_result {
            WordNavResult::WithinBlock { offset } => (block_id, offset),
            WordNavResult::CrossBlock {
                block_id: target_block_id,
                offset,
            } => (target_block_id, offset),
            WordNavResult::NoMove => {
                // At document end - no-op
                return CommandResult::success(InvalidationSet::new());
            }
        };

        // Update preferred_visual_x
        let (_line, x) = match self.visual_pos_for(target_block_id, target_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        // Update editor mode
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return CommandResult::failure();
        };

        // If no selection exists, set anchor at current position
        if char_selection.is_none() {
            *char_selection = Some(CharSelection {
                anchor_offset: current_offset,
            });
        }

        // Move cursor
        cursor.block_id = target_block_id;
        cursor.byte_offset = target_offset;
        cursor.set_preferred_visual_x(x);

        // Invalidate affected blocks
        let mut inv = InvalidationSet::new();
        inv.add_block(block_id);
        if target_block_id != block_id {
            inv.add_block(target_block_id);
        }
        CommandResult::success(inv)
    }
}
