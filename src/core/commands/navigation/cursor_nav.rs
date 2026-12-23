use crate::core::format::end_before_numbering_line;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};

#[cfg(feature = "perf")]
use crate::core::perf::MoveNavTimer;

use super::super::executor::CommandExecutor;
use super::super::types::{CommandResult, EditorMode, InvalidationSet};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_move_left(&mut self) -> CommandResult {
        let selection_cleared =
            if let crate::core::commands::EditorMode::Edit { char_selection, .. } =
                &mut self.editor_mode
            {
                char_selection.take().is_some()
            } else {
                false
            };

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };

        let mut invalidations = InvalidationSet::new();

        if byte_offset > 0 {
            // Move within the block by one grapheme to the left
            let Some(prev) = block.text.grapheme_step_left(byte_offset) else {
                return CommandResult::failure();
            };
            let (_line, x) = match self.visual_pos_for(block_id, prev) {
                Some(pos) => pos,
                None => return CommandResult::failure(),
            };

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.block_id = block_id;
            cursor.byte_offset = prev;
            cursor.set_preferred_visual_x(x);
            if selection_cleared {
                invalidations.add_block(block_id);
            }
            return CommandResult::success(invalidations);
        }

        // At start of block: jump to previous block end if it exists
        let Some(prev_block_id) = self.previous_block_in_page(block_id) else {
            if selection_cleared {
                invalidations.add_block(block_id);
            }
            return CommandResult::success(invalidations);
        };
        let Some(prev_block) = self.document.get_block(&prev_block_id) else {
            return CommandResult::failure();
        };
        let new_offset = end_before_numbering_line(&prev_block.text_content());
        let (_line, x) = match self.visual_pos_for(prev_block_id, new_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = prev_block_id;
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(x);
        if selection_cleared {
            invalidations.add_block(prev_block_id);
        }
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_move_right(&mut self) -> CommandResult {
        let selection_cleared =
            if let crate::core::commands::EditorMode::Edit { char_selection, .. } =
                &mut self.editor_mode
            {
                char_selection.take().is_some()
            } else {
                false
            };

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let Some(block) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        let len = block.text.len_bytes();

        let mut invalidations = InvalidationSet::new();

        if byte_offset < len {
            // Move within the block by one grapheme to the right
            let Some(next) = block.text.grapheme_step_right(byte_offset) else {
                return CommandResult::failure();
            };
            let (_line, x) = match self.visual_pos_for(block_id, next) {
                Some(pos) => pos,
                None => return CommandResult::failure(),
            };

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.block_id = block_id;
            cursor.byte_offset = next;
            cursor.set_preferred_visual_x(x);
            if selection_cleared {
                invalidations.add_block(block_id);
            }
            return CommandResult::success(invalidations);
        }

        // At end of block: jump to next block start if it exists
        let Some(next_block_id) = self.next_block_in_page(block_id) else {
            if selection_cleared {
                invalidations.add_block(block_id);
            }
            return CommandResult::success(invalidations);
        };
        let new_offset = 0;
        let (_line, x) = match self.visual_pos_for(next_block_id, new_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = next_block_id;
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(x);
        if selection_cleared {
            invalidations.add_block(next_block_id);
        }
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_move_up(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = MoveNavTimer::new();

        let selection_cleared =
            if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
                char_selection.take().is_some()
            } else {
                false
            };

        let mut invalidations = InvalidationSet::new();

        let (block_id, byte_offset, preferred_visual_x) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (
                cursor.block_id,
                cursor.byte_offset,
                cursor.preferred_visual_x,
            )
        };
        if selection_cleared {
            invalidations.add_block(block_id);
        }

        let current_wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        let (current_line, current_x) = match current_wrapped.byte_offset_to_visual_pos(byte_offset)
        {
            Ok(pos) => pos,
            Err(_) => return CommandResult::failure(),
        };
        let preferred_x = preferred_visual_x.unwrap_or(current_x);

        if current_line > 0 {
            let target_line = current_line - 1;
            let new_offset =
                match current_wrapped.visual_pos_to_byte_offset(target_line, preferred_x) {
                    Ok(v) => v,
                    Err(_) => return CommandResult::failure(),
                };
            let (_, actual_x) = match current_wrapped.byte_offset_to_visual_pos(new_offset) {
                Ok(v) => v,
                Err(_) => return CommandResult::failure(),
            };

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.move_vertical(new_offset, actual_x);
            return CommandResult::success(invalidations);
        }

        // Use stream navigation in JournalStream mode, otherwise page navigation
        // With virtual section support for backlinks
        let prev_target = match &self.view_mode {
            ViewMode::JournalStream { .. } => self
                .previous_stream_nav_target_with_virtual_sections(
                    block_id,
                    &self.stream_cursor_context,
                )
                .map(|target| {
                    (
                        target.block_id,
                        self.single_page_cursor_context,
                        target.context,
                    )
                }),
            ViewMode::SinglePage(_) => self
                .previous_block_with_virtual_sections(block_id, self.single_page_cursor_context)
                .map(|target| {
                    (
                        target.block_id,
                        target.context,
                        self.stream_cursor_context.clone(),
                    )
                }),
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => {
                self.previous_block_in_page(block_id).map(|block_id| {
                    (
                        block_id,
                        SinglePageCursorContext::MainContent,
                        StreamCursorContext::MainContent,
                    )
                })
            }
            ViewMode::BlockExcerpt { .. } => self
                .previous_block_with_virtual_sections(
                    block_id,
                    SinglePageCursorContext::MainContent,
                )
                .map(|target| {
                    (
                        target.block_id,
                        target.context,
                        StreamCursorContext::MainContent,
                    )
                }),
        };

        let Some((prev_block_id, next_single_page_context, next_stream_context)) = prev_target
        else {
            return CommandResult::success(invalidations);
        };

        let prev_wrapped = match self.wrap_block_for(prev_block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        let target_line = prev_wrapped.rows.len().saturating_sub(1);
        let new_offset = match prev_wrapped.visual_pos_to_byte_offset(target_line, preferred_x) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let (_, actual_x) = match prev_wrapped.byte_offset_to_visual_pos(new_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        let enters_backlinks = next_single_page_context == SinglePageCursorContext::Backlinks
            || matches!(next_stream_context, StreamCursorContext::Backlinks { .. });
        if enters_backlinks {
            self.editor_mode = EditorMode::Select {
                selected_block: Some(prev_block_id),
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.single_page_cursor_context = next_single_page_context;
            self.stream_cursor_context = next_stream_context;
            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            return CommandResult::success(inv);
        }

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.move_vertical_to_block(prev_block_id, new_offset, actual_x);
        self.single_page_cursor_context = next_single_page_context;
        self.stream_cursor_context = next_stream_context;

        // Note: Stream extension check removed from here (PERF-OPT-2)
        // Now handled centrally in main.rs after command execution

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_move_down(&mut self) -> CommandResult {
        #[cfg(feature = "perf")]
        let _timer = MoveNavTimer::new();

        let selection_cleared =
            if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
                char_selection.take().is_some()
            } else {
                false
            };

        let mut invalidations = InvalidationSet::new();

        let (block_id, byte_offset, preferred_visual_x) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (
                cursor.block_id,
                cursor.byte_offset,
                cursor.preferred_visual_x,
            )
        };
        if selection_cleared {
            invalidations.add_block(block_id);
        }

        let current_wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        let (current_line, current_x) = match current_wrapped.byte_offset_to_visual_pos(byte_offset)
        {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let preferred_x = preferred_visual_x.unwrap_or(current_x);

        if current_line + 1 < current_wrapped.rows.len() {
            let target_line = current_line + 1;
            let new_offset =
                match current_wrapped.visual_pos_to_byte_offset(target_line, preferred_x) {
                    Ok(v) => v,
                    Err(_) => return CommandResult::failure(),
                };
            let (_, actual_x) = match current_wrapped.byte_offset_to_visual_pos(new_offset) {
                Ok(v) => v,
                Err(_) => return CommandResult::failure(),
            };

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.move_vertical(new_offset, actual_x);
            return CommandResult::success(invalidations);
        }

        // Use stream navigation in JournalStream mode, otherwise page navigation
        // With virtual section support for backlinks
        let next_target = match &self.view_mode {
            ViewMode::JournalStream { .. } => self
                .next_stream_nav_target_with_virtual_sections(block_id, &self.stream_cursor_context)
                .map(|target| {
                    (
                        target.block_id,
                        self.single_page_cursor_context,
                        target.context,
                    )
                }),
            ViewMode::SinglePage(_) => self
                .next_block_with_virtual_sections(block_id, self.single_page_cursor_context)
                .map(|target| {
                    (
                        target.block_id,
                        target.context,
                        self.stream_cursor_context.clone(),
                    )
                }),
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => {
                self.next_block_in_page(block_id).map(|block_id| {
                    (
                        block_id,
                        SinglePageCursorContext::MainContent,
                        StreamCursorContext::MainContent,
                    )
                })
            }
            ViewMode::BlockExcerpt { .. } => self
                .next_block_with_virtual_sections(block_id, SinglePageCursorContext::MainContent)
                .map(|target| {
                    (
                        target.block_id,
                        target.context,
                        StreamCursorContext::MainContent,
                    )
                }),
        };

        let Some((next_block_id, next_single_page_context, next_stream_context)) = next_target
        else {
            return CommandResult::success(invalidations);
        };

        let next_wrapped = match self.wrap_block_for(next_block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };

        let new_offset = match next_wrapped.visual_pos_to_byte_offset(0, preferred_x) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let (_, actual_x) = match next_wrapped.byte_offset_to_visual_pos(new_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        let enters_backlinks = next_single_page_context == SinglePageCursorContext::Backlinks
            || matches!(next_stream_context, StreamCursorContext::Backlinks { .. });
        if enters_backlinks {
            self.editor_mode = EditorMode::Select {
                selected_block: Some(next_block_id),
                multi_block_selection: None,
                table_row_selection: None,
            };
            self.single_page_cursor_context = next_single_page_context;
            self.stream_cursor_context = next_stream_context;
            let mut inv = InvalidationSet::new();
            inv.add_viewport();
            return CommandResult::success(inv);
        }

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.move_vertical_to_block(next_block_id, new_offset, actual_x);
        self.single_page_cursor_context = next_single_page_context;
        self.stream_cursor_context = next_stream_context;

        // Note: Stream extension check removed from here (PERF-OPT-2)
        // Now handled centrally in main.rs after command execution

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_home(&mut self) -> CommandResult {
        let selection_cleared =
            if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
                if char_selection.is_some() {
                    *char_selection = None;
                    true
                } else {
                    false
                }
            } else {
                false
            };

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let invalidations = InvalidationSet::new();

        let wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };
        let (line, _x) = match wrapped.byte_offset_to_visual_pos(byte_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let new_offset = match wrapped.visual_pos_to_byte_offset(line, 0) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(0);
        if selection_cleared {
            let mut inv = invalidations;
            inv.add_block(block_id);
            return CommandResult::success(inv);
        }
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_end(&mut self) -> CommandResult {
        let selection_cleared =
            if let EditorMode::Edit { char_selection, .. } = &mut self.editor_mode {
                if char_selection.is_some() {
                    *char_selection = None;
                    true
                } else {
                    false
                }
            } else {
                false
            };

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let invalidations = InvalidationSet::new();

        let wrapped = match self.wrap_block_for(block_id) {
            Ok(w) => w,
            Err(_) => return CommandResult::failure(),
        };
        let (line, _x) = match wrapped.byte_offset_to_visual_pos(byte_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        // move to last grapheme of that visual line
        let new_offset = match wrapped.visual_pos_to_byte_offset(line, usize::MAX) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };
        let (_, x) = match wrapped.byte_offset_to_visual_pos(new_offset) {
            Ok(v) => v,
            Err(_) => return CommandResult::failure(),
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(x);
        if selection_cleared {
            let mut inv = invalidations;
            inv.add_block(block_id);
            return CommandResult::success(inv);
        }
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_document_home(&mut self) -> CommandResult {
        let block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(block_id, &mut invalidations);

        let Some(page) = self.document.find_page_of_block(&block_id) else {
            return CommandResult::failure();
        };
        let Some(&first_root) = self.document.displayed_root_blocks(page).first() else {
            return CommandResult::failure();
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = first_root;
        cursor.byte_offset = 0;
        cursor.set_preferred_visual_x(0);
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_document_end(&mut self) -> CommandResult {
        let current_block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(current_block_id, &mut invalidations);

        let Some(page) = self.document.find_page_of_block(&current_block_id) else {
            return CommandResult::failure();
        };
        let Some(&last_root) = self.document.displayed_root_blocks(page).last() else {
            return CommandResult::failure();
        };

        let Some(last_block) = self.deepest_last_descendant(last_root) else {
            return CommandResult::failure();
        };

        let Some(block) = self.document.get_block(&last_block) else {
            return CommandResult::failure();
        };
        // Inside the block the cursor moves to its very end; coming from
        // another block it stays before a numbering line.
        let new_offset = if last_block == current_block_id {
            block.text.len_bytes()
        } else {
            end_before_numbering_line(&block.text_content())
        };
        let (_line, x) = match self.visual_pos_for(last_block, new_offset) {
            Some(pos) => pos,
            None => return CommandResult::failure(),
        };

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = last_block;
        cursor.byte_offset = new_offset;
        cursor.set_preferred_visual_x(x);
        CommandResult::success(invalidations)
    }
}
