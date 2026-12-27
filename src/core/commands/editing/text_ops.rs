use super::super::executor::CommandExecutor;
use super::super::transaction::{BlockStructureOp, TransactionDelta};
use super::super::types::{Command, CommandResult, EditorMode, InvalidationSet};
use crate::core::commands::fence_line_break;
use crate::core::config::SmartQuotes;
use crate::core::document::PageKey;
use crate::core::format::{end_before_numbering_line, text_to_merge_into};

impl CommandExecutor {
    fn capture_text_edit_delta(
        &self,
        block_id: crate::core::document::BlockId,
        old_offset: usize,
    ) -> TransactionDelta {
        let old_text = self
            .document
            .get_block(&block_id)
            .map(|b| b.text.clone())
            .unwrap_or_default();

        TransactionDelta::TextEdit {
            block_id,
            old_text,
            old_offset,
        }
    }

    pub(in crate::core::commands) fn execute_insert_text(&mut self, text: String) -> CommandResult {
        let mut auto_pair = auto_pair_chars(&text);
        let selection_wrap = selection_wrap_chars(&text);

        if self.editor_mode.has_char_selection()
            && let Some((start, end)) = self.editor_mode.get_selection_range()
            && start == end
        {
            self.editor_mode.clear_char_selection();
        }

        // Excluded contexts (`spec/190` §5) fall through to the straight
        // `"` or `'` behaviour of `spec/20-editor-interaction.md` §4.7 below.
        if (text == "\"" || text == "'")
            && self.smart_quotes != SmartQuotes::Off
            && !self.cursor_in_quote_excluded_context()
        {
            return self.execute_smart_quote_insert(text);
        }

        if self.editor_mode.has_char_selection()
            && let Some((opener, closer)) = selection_wrap
        {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);
            let before_mode = self.editor_mode.clone();
            let delta = self.capture_text_edit_delta(block_id, byte_offset);

            if !self.wrap_active_selection_without_recording(opener, closer) {
                return CommandResult::failure();
            }

            self.record_transaction_with_delta(Command::InsertText { text }, delta, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(block_id);
            return CommandResult::success(invalidations);
        }

        if !self.editor_mode.has_char_selection()
            && let Some(closer) = auto_pair_closer_char(&text)
        {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

            let next_offset = {
                let block = match self.document.get_block(&block_id) {
                    Some(b) => b,
                    None => return CommandResult::failure(),
                };
                let text = block.text_content().to_string();
                let bytes = text.as_bytes();
                if byte_offset >= bytes.len() || bytes[byte_offset] != closer as u8 {
                    None
                } else {
                    block.text.grapheme_step_right(byte_offset)
                }
            };

            if let Some(next_offset) = next_offset {
                let before_mode = self.editor_mode.clone();
                let delta = self.capture_text_edit_delta(block_id, byte_offset);

                let cursor = self.editor_mode.cursor_mut().unwrap();
                cursor.byte_offset = next_offset;
                cursor.clear_preferred_visual_x();
                self.record_transaction_with_delta(
                    Command::InsertText { text: text.clone() },
                    delta,
                    before_mode,
                );

                let mut invalidations = InvalidationSet::new();
                invalidations.add_block(block_id);

                return CommandResult::success(invalidations);
            }
        }

        if let Some((opener, _closer)) = auto_pair
            && opener == '`'
            && !self.editor_mode.has_char_selection()
            && self.cursor_prev_char_is_backtick()
        {
            auto_pair = None;
        }

        // `spec/20` §4.7: `'` pairs only at an opening position; elsewhere it
        // is inserted alone (apostrophes, `&'a`).
        if let Some((opener, _closer)) = auto_pair
            && opener == '\''
            && !self.editor_mode.has_char_selection()
            && {
                // A preceding `'` is not an opening position (unlike the
                // smart-quote `"` rule, which treats `c == opener` as one).
                let prev = self.cursor_prev_char();
                prev == Some('\'') || !is_quote_opening_position(prev, &[opener])
            }
        {
            auto_pair = None;
        }

        if let Some((opener, closer)) = auto_pair {
            if self.editor_mode.has_char_selection() {
                let cursor = match self.editor_mode.cursor() {
                    Some(c) => c,
                    None => return CommandResult::failure(),
                };
                let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);
                let before_mode = self.editor_mode.clone();
                let delta = self.capture_text_edit_delta(block_id, byte_offset);

                if !self.wrap_active_selection_without_recording(opener, closer) {
                    return CommandResult::failure();
                }

                self.record_transaction_with_delta(
                    Command::InsertText { text },
                    delta,
                    before_mode,
                );

                let mut invalidations = InvalidationSet::new();
                invalidations.add_block(block_id);
                return CommandResult::success(invalidations);
            }
            return self.execute_auto_pair_insert(opener, closer, text, false);
        }

        // CHAR-04: Check for active character selection
        // If selection is active, replace selected text instead of inserting
        if self.editor_mode.has_char_selection() {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);
            let before_mode = self.editor_mode.clone();
            let delta = self.capture_text_edit_delta(block_id, byte_offset);

            if !self.replace_active_selection_without_recording(&text) {
                return CommandResult::failure();
            }

            self.record_transaction_with_delta(Command::InsertText { text }, delta, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(block_id);
            return CommandResult::success(invalidations);
        }

        self.insert_text_at_cursor(&text, text.clone(), false)
    }

    /// Insert `inserted` at the cursor and record the transaction for the
    /// typed `recorded` text (which may differ, e.g. a typographic quote
    /// inserted for a typed `"`). With `coalescing_barrier` the transaction
    /// never coalesces with neighbouring inserts.
    fn insert_text_at_cursor(
        &mut self,
        inserted: &str,
        recorded: String,
        coalescing_barrier: bool,
    ) -> CommandResult {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

        let before_mode = self.editor_mode.clone();
        let generation_before_insert = self.document.workspace_generation();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        {
            // Get the current block and insert text
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            // For property blocks, the cursor byte_offset is already in the value text,
            // not in the display text. No adjustment needed.
            block.insert_text(byte_offset, inserted);
            self.wrap_cache.invalidate_block(block_id);
        }

        // Advance cursor by the length of inserted text
        let cursor_offset = {
            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset += inserted.len();
            cursor.clear_preferred_visual_x();
            cursor.byte_offset
        };
        self.arm_property_autocomplete_at_line_end(block_id, cursor_offset);
        if inserted == "#" {
            self.arm_tag_autocomplete_for_hash(block_id, cursor_offset);
        }
        self.arm_content_block_key_autocomplete(
            block_id,
            cursor_offset,
            inserted,
            generation_before_insert,
        );
        self.record_transaction_with_delta_and_barrier(
            Command::InsertText { text: recorded },
            delta,
            before_mode,
            coalescing_barrier,
        );

        // Invalidate the block
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// Typing `"` or `'` with `editor.smart_quotes` active (`spec/190` §3).
    fn execute_smart_quote_insert(&mut self, text: String) -> CommandResult {
        let straight = if text == "'" { '\'' } else { '"' };
        let (Some((double_opener, double_closer)), Some((single_opener, single_closer))) =
            (self.smart_quotes.pair(), self.smart_quotes.single_pair())
        else {
            return CommandResult::failure();
        };
        let (opener, closer) = if straight == '"' {
            (double_opener, double_closer)
        } else {
            (single_opener, single_closer)
        };

        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

        // §3.3: wrap a character selection and keep it. §4: the straight
        // wrap is the first undo step, the typographic replacement the second.
        if self.editor_mode.has_char_selection() {
            let before_mode = self.editor_mode.clone();
            let delta = self.capture_text_edit_delta(block_id, byte_offset);

            if !self.wrap_active_selection_without_recording(straight, straight) {
                return CommandResult::failure();
            }

            self.record_transaction_with_delta_and_barrier(
                Command::InsertText { text: text.clone() },
                delta,
                before_mode,
                true,
            );

            let Some((start, end)) = self.active_selection_range().map(|(_, s, e)| (s, e)) else {
                return CommandResult::failure();
            };
            // The straight quotes sit directly before and after the selection.
            self.replace_straight_quotes(block_id, &[(start - 1, opener), (end, closer)], text);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(block_id);
            return CommandResult::success(invalidations);
        }

        let (next_char, prev_char, open_single_quotation) = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let content = block.text_content();
            let byte_offset = byte_offset.min(content.len());
            if !content.is_char_boundary(byte_offset) {
                return CommandResult::failure();
            }
            let before = &content[..byte_offset];
            let line = &before[before.rfind('\n').map_or(0, |index| index + 1)..];
            let count = |c: char| line.chars().filter(|&x| x == c).count();
            (
                content[byte_offset..].chars().next(),
                before.chars().next_back(),
                count(single_opener) > count(single_closer),
            )
        };

        // §3.2 (1): skip over the closer or a straight quote.
        if let Some(next) = next_char
            && (next == closer || next == straight)
        {
            let before_mode = self.editor_mode.clone();
            let delta = self.capture_text_edit_delta(block_id, byte_offset);

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset = byte_offset + next.len_utf8();
            cursor.clear_preferred_visual_x();
            self.record_transaction_with_delta(Command::InsertText { text }, delta, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(block_id);
            return CommandResult::success(invalidations);
        }

        // §3.2 (2): opening position inserts opener and closer.
        if is_quote_opening_position(prev_char, &[double_opener, single_opener]) {
            let result = self.execute_auto_pair_insert(straight, straight, text.clone(), true);
            if !result.success {
                return result;
            }
            let Some(cursor_offset) = self.editor_mode.cursor().map(|c| c.byte_offset) else {
                return CommandResult::failure();
            };
            // The straight pair surrounds the cursor.
            self.replace_straight_quotes(
                block_id,
                &[(cursor_offset - 1, opener), (cursor_offset, closer)],
                text,
            );
            return result;
        }

        // §3.2 (3): otherwise insert the closer only; for `'` the single
        // closer or the apostrophe (§3.5).
        let inserted = if straight == '\'' && !open_single_quotation {
            self.smart_quotes.apostrophe().unwrap_or(closer)
        } else {
            closer
        };
        let result = self.insert_text_at_cursor(&straight.to_string(), text.clone(), true);
        if !result.success {
            return result;
        }
        let Some(cursor_offset) = self.editor_mode.cursor().map(|c| c.byte_offset) else {
            return CommandResult::failure();
        };
        self.replace_straight_quotes(block_id, &[(cursor_offset - 1, inserted)], text);
        result
    }

    /// Second undo step of a smart-quote replacement (`spec/190` §4): replace
    /// the straight `"` or `'` at each byte offset (ascending) with the given
    /// character. Cursor and selection keep their position relative to the
    /// text. The transaction never coalesces with neighbouring inserts.
    fn replace_straight_quotes(
        &mut self,
        block_id: crate::core::document::BlockId,
        replacements: &[(usize, char)],
        text: String,
    ) {
        let before_mode = self.editor_mode.clone();
        let cursor_offset = self
            .editor_mode
            .cursor()
            .map(|c| c.byte_offset)
            .unwrap_or_default();
        let delta = self.capture_text_edit_delta(block_id, cursor_offset);

        if let Some(block) = self.document.get_block_mut(&block_id) {
            for &(offset, replacement) in replacements.iter().rev() {
                block.delete_text(offset, offset + 1);
                block.insert_text(offset, &replacement.to_string());
            }
        }
        self.wrap_cache.invalidate_block(block_id);

        let shift = |position: usize| -> usize {
            position
                + replacements
                    .iter()
                    .filter(|(offset, _)| position > *offset)
                    .map(|(_, replacement)| replacement.len_utf8() - 1)
                    .sum::<usize>()
        };
        if let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        {
            cursor.byte_offset = shift(cursor.byte_offset);
            cursor.clear_preferred_visual_x();
            if let Some(selection) = char_selection {
                selection.anchor_offset = shift(selection.anchor_offset);
            }
        }

        self.record_transaction_with_delta_and_barrier(
            Command::InsertText { text },
            delta,
            before_mode,
            true,
        );
    }

    fn active_selection_range(&self) -> Option<(crate::core::document::BlockId, usize, usize)> {
        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &self.editor_mode
        else {
            return None;
        };

        let sel = char_selection.as_ref()?;
        let start = sel.anchor_offset.min(cursor.byte_offset);
        let end = sel.anchor_offset.max(cursor.byte_offset);
        Some((cursor.block_id, start, end))
    }

    fn replace_active_selection_without_recording(&mut self, text: &str) -> bool {
        let (block_id, start, end) = match self.active_selection_range() {
            Some(range) => range,
            None => return false,
        };

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return false,
        };

        block.delete_text(start, end);
        block.insert_text(start, text);
        self.wrap_cache.invalidate_block(block_id);

        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return false;
        };

        cursor.byte_offset = start + text.len();
        cursor.clear_preferred_visual_x();
        *char_selection = None;
        true
    }

    fn wrap_active_selection_without_recording(&mut self, opener: char, closer: char) -> bool {
        let (block_id, start, end) = match self.active_selection_range() {
            Some(range) => range,
            None => return false,
        };

        if start == end {
            return false;
        }

        let opener_len = opener.len_utf8();
        let opener_str = opener.to_string();
        let closer_str = closer.to_string();

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return false,
        };

        block.insert_text(start, &opener_str);
        block.insert_text(end + opener_len, &closer_str);
        self.wrap_cache.invalidate_block(block_id);

        let EditorMode::Edit {
            cursor,
            char_selection,
        } = &mut self.editor_mode
        else {
            return false;
        };

        cursor.byte_offset += opener_len;
        cursor.clear_preferred_visual_x();
        if let Some(sel) = char_selection {
            sel.anchor_offset += opener_len;
        }
        true
    }

    fn execute_auto_pair_insert(
        &mut self,
        opener: char,
        closer: char,
        text: String,
        coalescing_barrier: bool,
    ) -> CommandResult {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        let opener_len = opener.len_utf8();
        let mut pair = String::with_capacity(opener_len + closer.len_utf8());
        pair.push(opener);
        pair.push(closer);

        {
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            block.insert_text(byte_offset, &pair);
            self.wrap_cache.invalidate_block(block_id);
        }

        let cursor_offset = {
            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset += opener_len;
            cursor.clear_preferred_visual_x();
            cursor.byte_offset
        };

        if opener == '[' {
            self.arm_page_link_autocomplete_for_double_bracket(block_id, cursor_offset);
        }

        self.record_transaction_with_delta_and_barrier(
            Command::InsertText { text },
            delta,
            before_mode,
            coalescing_barrier,
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    fn arm_page_link_autocomplete_for_double_bracket(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
    ) {
        if cursor_offset < 2 {
            self.page_link_autocomplete_allowed = None;
            return;
        }

        let block = match self.document.get_block(&block_id) {
            Some(block) => block,
            None => {
                self.page_link_autocomplete_allowed = None;
                return;
            }
        };

        let text = block.text_content();
        let bytes = text.as_bytes();
        if cursor_offset <= bytes.len()
            && bytes[cursor_offset - 2] == b'['
            && bytes[cursor_offset - 1] == b'['
        {
            let start_offset = cursor_offset - 2;
            self.page_link_autocomplete_allowed = Some((block_id, start_offset));
            if let Some((disabled_block, disabled_start)) = self.page_link_autocomplete_disabled
                && disabled_block == block_id
                && disabled_start == start_offset
            {
                self.page_link_autocomplete_disabled = None;
            }
        } else {
            self.page_link_autocomplete_allowed = None;
        }
    }

    fn arm_tag_autocomplete_for_hash(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
    ) {
        if cursor_offset < 1 {
            self.tag_autocomplete_allowed = None;
            return;
        }

        let block = match self.document.get_block(&block_id) {
            Some(block) => block,
            None => {
                self.tag_autocomplete_allowed = None;
                return;
            }
        };

        let text = block.text_content().to_string();
        let hash_start = cursor_offset - '#'.len_utf8();
        if !text.is_char_boundary(hash_start) || !text.is_char_boundary(cursor_offset) {
            self.tag_autocomplete_allowed = None;
            return;
        }

        let Some("#") = text.get(hash_start..cursor_offset) else {
            self.tag_autocomplete_allowed = None;
            return;
        };

        let valid_start = if hash_start == 0 {
            true
        } else {
            text[..hash_start]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace)
        };

        if valid_start {
            self.tag_autocomplete_allowed = Some((block_id, hash_start));
            if let Some((disabled_block, disabled_start)) = self.tag_autocomplete_disabled
                && disabled_block == block_id
                && disabled_start == hash_start
            {
                self.tag_autocomplete_disabled = None;
            }
        } else {
            self.tag_autocomplete_allowed = None;
        }
    }

    pub(in crate::core::commands) fn arm_property_autocomplete_at_line_end(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
    ) {
        let block = match self.document.get_block(&block_id) {
            Some(block) => block,
            None => {
                self.property_autocomplete_allowed = None;
                return;
            }
        };

        if !block.is_property_block() {
            self.property_autocomplete_allowed = None;
            return;
        }

        let text = block.text_content().to_string();
        if text == ":" {
            self.property_autocomplete_allowed = None;
            return;
        }
        if cursor_offset != text.len() {
            self.property_autocomplete_allowed = None;
            return;
        }

        if let Some(state) =
            crate::core::commands::PropertyAutocompleteState::detect(block_id, &text, cursor_offset)
        {
            if state.prefix
                && self.property_autocomplete_disabled
                    == Some((state.block_id, state.kind, state.replace_start))
            {
                self.property_autocomplete_allowed = None;
                return;
            }
            self.property_autocomplete_allowed =
                Some((state.block_id, state.kind, state.replace_start));
            if !state.prefix {
                let disabled = self.property_autocomplete_disabled;
                if disabled == Some((state.block_id, state.kind, state.replace_start)) {
                    self.property_autocomplete_disabled = None;
                }
            }
        } else {
            self.property_autocomplete_allowed = None;
        }
    }

    fn arm_content_block_key_autocomplete(
        &mut self,
        block_id: crate::core::document::BlockId,
        cursor_offset: usize,
        inserted: &str,
        generation_before_insert: u64,
    ) {
        let Some(block) = self.document.get_block(&block_id) else {
            self.content_block_key_autocomplete = None;
            return;
        };
        if !self.is_active_editable_content_source(block_id)
            || self.editor_mode.has_char_selection()
        {
            self.content_block_key_autocomplete = None;
            return;
        }
        let text = block.text_content();
        let Some(state) = crate::core::commands::ContentBlockKeyAutocompleteState::detect(
            block_id,
            &text,
            cursor_offset,
        ) else {
            self.content_block_key_autocomplete = None;
            return;
        };
        let generation = self.document.workspace_generation();
        let triggered = inserted == ":" && state.query.is_empty();
        let previous = self.content_block_key_autocomplete.as_ref();
        let continuing = previous.is_some_and(|previous| {
            !previous.invalidated
                && previous.workspace_generation == generation_before_insert
                && previous.block_id == block_id
                && previous.line_start == state.line_start
                && previous.replace_end + inserted.len() == cursor_offset
                && state.query == format!("{}{}", previous.query, inserted)
                && state.line_snapshot == format!("{}{}", previous.line_snapshot, inserted)
        });
        self.content_block_key_autocomplete = if triggered {
            let mut state = state;
            state.key_pool = crate::core::autocomplete::content_block_keys(&self.document);
            state.workspace_generation = generation;
            Some(state)
        } else if continuing {
            let mut state = state;
            let previous = previous.expect("continuing session has previous state");
            state.key_pool = previous.key_pool.clone();
            state.workspace_generation = generation;
            Some(state)
        } else {
            None
        };
        if self.content_block_key_autocomplete.is_some() {
            self.property_autocomplete = None;
            self.property_autocomplete_allowed = None;
        }
    }

    /// Character before the cursor; `None` at a block start.
    fn cursor_prev_char(&self) -> Option<char> {
        let cursor = self.editor_mode.cursor()?;
        let content = self.document.get_block(&cursor.block_id)?.text_content();
        let offset = cursor.byte_offset.min(content.len());
        content.get(..offset)?.chars().next_back()
    }

    fn cursor_prev_char_is_backtick(&self) -> bool {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return false,
        };
        if cursor.byte_offset == 0 {
            return false;
        }
        let block = match self.document.get_block(&cursor.block_id) {
            Some(b) => b,
            None => return false,
        };
        let text = block.text_content().to_string();
        let bytes = text.as_bytes();
        cursor.byte_offset <= bytes.len() && bytes[cursor.byte_offset - 1] == b'`'
    }

    pub(in crate::core::commands) fn execute_insert_page_link(
        &mut self,
        title: String,
    ) -> CommandResult {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

        let state = match &self.page_link_autocomplete {
            Some(state) if state.block_id == block_id => state,
            _ => return CommandResult::failure(),
        };

        let start = state.start_offset;
        let end = byte_offset;
        if start > end {
            return CommandResult::failure();
        }

        let has_closing = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let text = block.text_content().to_string();
            let bytes = text.as_bytes();
            byte_offset + 1 < bytes.len()
                && bytes[byte_offset] == b']'
                && bytes[byte_offset + 1] == b']'
        };

        let replacement = if has_closing {
            format!("[[{title}")
        } else {
            format!("[[{title}]]")
        };

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(start, end);
        block.insert_text(start, &replacement);
        self.wrap_cache.invalidate_block(block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = if has_closing {
            start + replacement.len() + 2
        } else {
            start + replacement.len()
        };
        cursor.clear_preferred_visual_x();

        self.record_transaction_with_delta(Command::InsertPageLink { title }, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_insert_tag_autocomplete(
        &mut self,
        tag: String,
    ) -> CommandResult {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let (block_id, byte_offset) = (cursor.block_id, cursor.byte_offset);

        let state = match &self.tag_autocomplete {
            Some(state) if state.block_id == block_id => state,
            _ => return CommandResult::failure(),
        };

        let start = state.start_offset + '#'.len_utf8();
        let end = byte_offset;
        if start > end {
            return CommandResult::failure();
        }

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(start, end);
        block.insert_text(start, &tag);
        self.wrap_cache.invalidate_block(block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = start + tag.len();
        cursor.clear_preferred_visual_x();

        self.record_transaction_with_delta(
            Command::InsertTagAutocomplete { tag },
            delta,
            before_mode,
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_insert_property_autocomplete(
        &mut self,
        replacement: String,
    ) -> CommandResult {
        let cursor = match self.editor_mode.cursor() {
            Some(c) => c,
            None => return CommandResult::failure(),
        };
        let block_id = cursor.block_id;

        let state = match &self.property_autocomplete {
            Some(state) if state.block_id == block_id => state,
            _ => return CommandResult::failure(),
        };
        let state = state.clone();
        let Some(source) = self.document.get_block(&block_id) else {
            return CommandResult::failure();
        };
        if !source.is_property_block() {
            return CommandResult::failure();
        }
        let Some(owner) = self.document.find_page_of_block(&block_id) else {
            return CommandResult::failure();
        };
        if owner.key.is_journal()
            || matches!(
                owner.origin,
                crate::core::document::PageOrigin::LocalJournal
            )
            || !owner.root_blocks.contains(&block_id)
            || self.current_view_target()
                != crate::core::view_state::ViewTarget::SinglePage(owner.key.clone())
        {
            return CommandResult::failure();
        }
        let (replace_start, replace_end, prefix) =
            (state.replace_start, state.replace_end, state.prefix);
        let text = match self.document.get_block(&block_id) {
            Some(block) => block.text_content(),
            None => return CommandResult::failure(),
        };
        if replace_start > replace_end
            || replace_end > text.len()
            || !text.is_char_boundary(replace_start)
            || !text.is_char_boundary(replace_end)
            || (prefix
                && !text
                    .get(..replace_end)
                    .is_some_and(|span| span.starts_with("::")))
        {
            return CommandResult::failure();
        }
        if crate::core::commands::PropertyAutocompleteState::detect(
            block_id,
            &text,
            cursor.byte_offset,
        )
        .as_ref()
            != Some(&state)
        {
            return CommandResult::failure();
        }

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, cursor.byte_offset);

        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(replace_start, replace_end);
        block.insert_text(replace_start, &replacement);
        self.wrap_cache.invalidate_block(block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = replace_start + replacement.len();
        cursor.clear_preferred_visual_x();

        self.clear_property_autocomplete();

        self.record_transaction_with_delta(
            Command::InsertPropertyAutocomplete {
                replacement: replacement.clone(),
            },
            delta,
            before_mode,
        );

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_insert_content_block_key_autocomplete(
        &mut self,
        replacement: String,
    ) -> CommandResult {
        let Some(cursor) = self.editor_mode.cursor().cloned() else {
            return CommandResult::failure();
        };
        let Some(state) = self.content_block_key_autocomplete.clone() else {
            return CommandResult::failure();
        };
        if self.editor_mode.has_char_selection()
            || state.block_id != cursor.block_id
            || cursor.byte_offset != state.replace_end
            || state.invalidated
            || state.workspace_generation != self.document.workspace_generation()
        {
            return CommandResult::failure();
        }
        let Some(block) = self.document.get_block(&cursor.block_id) else {
            return CommandResult::failure();
        };
        if !self.is_active_editable_content_source(cursor.block_id) {
            return CommandResult::failure();
        }
        let text = block.text_content();
        let Some(current) = crate::core::commands::ContentBlockKeyAutocompleteState::detect(
            cursor.block_id,
            &text,
            cursor.byte_offset,
        ) else {
            return CommandResult::failure();
        };
        let current_line = text
            .get(state.line_start..)
            .and_then(|tail| tail.find('\n').map_or(Some(tail), |end| tail.get(..end)));
        if current.block_id != state.block_id
            || current.line_start != state.line_start
            || current.replace_end != state.replace_end
            || current.query != state.query
            || current.line_snapshot != state.line_snapshot
            || current_line != Some(state.line_snapshot.as_str())
            || state.line_start > state.replace_end
            || !text.is_char_boundary(state.line_start)
            || !text.is_char_boundary(state.replace_end)
        {
            return CommandResult::failure();
        }
        let first_line = state.line_start == 0;
        let first = text.lines().next().unwrap_or_default();
        let task = ["TODO ", "DOING ", "DONE "]
            .iter()
            .any(|prefix| first.starts_with(prefix));
        let candidates = crate::core::autocomplete::content_block_key_suggestions_from_pool(
            &state.key_pool,
            &state.query,
            first_line,
            task,
        );
        let current_workspace_candidates =
            crate::core::autocomplete::content_block_key_suggestions_from_pool(
                &crate::core::autocomplete::content_block_keys(&self.document),
                &state.query,
                first_line,
                task,
            );
        if !candidates.contains(&replacement)
            || !current_workspace_candidates.contains(&replacement)
        {
            return CommandResult::failure();
        }
        let inserted = format!("{replacement}:: ");
        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(cursor.block_id, cursor.byte_offset);
        let block = self.document.get_block_mut(&cursor.block_id).unwrap();
        block.delete_text(state.line_start, state.replace_end);
        block.insert_text(state.line_start, &inserted);
        self.wrap_cache.invalidate_block(cursor.block_id);
        self.editor_mode.cursor_mut().unwrap().byte_offset = state.line_start + inserted.len();
        self.editor_mode
            .cursor_mut()
            .unwrap()
            .clear_preferred_visual_x();
        self.content_block_key_autocomplete = None;
        self.record_transaction_with_delta(
            Command::InsertContentBlockKeyAutocomplete { replacement },
            delta,
            before_mode,
        );
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(cursor.block_id);
        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_delete_backward(&mut self) -> CommandResult {
        // CHAR-04: Check for active character selection
        // If selection is active, delete selected text instead of single character
        if self.editor_mode.has_char_selection() {
            return self.execute_delete_selection();
        }

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // Check if we're at the start of the block
        if byte_offset == 0 {
            // At block start - merge with previous block (C5)
            return self.execute_merge_at_block_start();
        }

        // Find the previous grapheme boundary
        let prev_offset = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            match block.text.grapheme_step_left(byte_offset) {
                Some(offset) => offset,
                None => return CommandResult::failure(), // Shouldn't happen since we checked byte_offset != 0
            }
        };

        let smart_quotes = [self.smart_quotes.pair(), self.smart_quotes.single_pair()];
        let auto_pair_delete = self.document.get_block(&block_id).and_then(|block| {
            let next_offset = block.text.grapheme_step_right(byte_offset)?;
            let text = block.text_content();
            let opener = text.get(prev_offset..byte_offset)?.chars().next()?;
            let closer = auto_pair_matching_closer(opener, smart_quotes)?;
            let next_char = text.get(byte_offset..next_offset)?.chars().next()?;
            if next_char == closer {
                Some(next_offset)
            } else {
                None
            }
        });

        if let Some(next_offset) = auto_pair_delete {
            let before_mode = self.editor_mode.clone();
            let delta = self.capture_text_edit_delta(block_id, byte_offset);

            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            block.delete_text(prev_offset, next_offset);
            self.wrap_cache.invalidate_block(block_id);

            let cursor = self.editor_mode.cursor_mut().unwrap();
            cursor.byte_offset = prev_offset;
            cursor.clear_preferred_visual_x();
            self.record_transaction_with_delta(Command::DeleteBackward, delta, before_mode);

            let mut invalidations = InvalidationSet::new();
            invalidations.add_block(block_id);

            return CommandResult::success(invalidations);
        }

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        // Get mutable block and delete the grapheme
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(prev_offset, byte_offset);
        self.wrap_cache.invalidate_block(block_id);

        // Move cursor to the deletion point
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = prev_offset;
        cursor.clear_preferred_visual_x();
        // Record transaction
        self.record_transaction_with_delta(Command::DeleteBackward, delta, before_mode);

        // Invalidate the block
        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_delete_forward(&mut self) -> CommandResult {
        // CHAR-04: Check for active character selection
        // If selection is active, delete selected text instead of single character
        if self.editor_mode.has_char_selection() {
            return self.execute_delete_selection();
        }

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        let (text_len, body_end) = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            (
                block.text.len_bytes(),
                end_before_numbering_line(&block.text_content()),
            )
        };

        // If at end of block, or before a trailing numbering line, attempt
        // merge with next sibling
        if byte_offset >= text_len || byte_offset == body_end {
            return self.execute_merge_at_block_end();
        }

        // Find next grapheme boundary
        let next_offset = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };

            match block.text.grapheme_step_right(byte_offset) {
                Some(offset) => offset,
                None => return CommandResult::failure(), // Shouldn't happen since byte_offset < len
            }
        };

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        // Delete grapheme forward
        let block = match self.document.get_block_mut(&block_id) {
            Some(b) => b,
            None => return CommandResult::failure(),
        };

        block.delete_text(byte_offset, next_offset);
        self.wrap_cache.invalidate_block(block_id);

        // Cursor stays at same logical position
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.clear_preferred_visual_x();
        // Record transaction
        self.record_transaction_with_delta(Command::DeleteForward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// True when characters are selected; an anchor at the cursor selects none.
    fn has_selected_text(&self) -> bool {
        self.editor_mode
            .get_selection_range()
            .is_some_and(|(start, end)| start < end)
    }

    pub(in crate::core::commands) fn execute_delete_word_backward(&mut self) -> CommandResult {
        // With selected text the word variants delete that and no further word
        if self.has_selected_text() {
            return self.execute_delete_selection();
        }

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // If at start of block, merge with previous then delete into merged text
        if byte_offset == 0 {
            return self.execute_delete_word_backward_merge();
        }

        let text = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.text.to_string()
        };

        let start = match self.delete_word_backward_start(&text, byte_offset) {
            Some(s) => s,
            None => return CommandResult::failure(),
        };
        let end = if self.is_whitespace_at(&text, byte_offset) {
            self.whitespace_run_end(&text, byte_offset)
                .unwrap_or(byte_offset)
        } else {
            byte_offset
        };

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        // Delete range
        {
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.delete_text(start, end);
        }

        self.wrap_cache.invalidate_block(block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = start;
        cursor.clear_preferred_visual_x();
        self.editor_mode.clear_char_selection();
        self.record_transaction_with_delta(Command::DeleteWordBackward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    pub(in crate::core::commands) fn execute_delete_word_forward(&mut self) -> CommandResult {
        if self.has_selected_text() {
            return self.execute_delete_selection();
        }

        let (block_id, byte_offset) = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            (cursor.block_id, cursor.byte_offset)
        };

        // At end of block, or before a trailing numbering line: merge with
        // next then delete into merged text
        let (text_len, body_end) = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            (
                block.text.len_bytes(),
                end_before_numbering_line(&block.text_content()),
            )
        };

        if byte_offset >= text_len || byte_offset == body_end {
            return self.execute_delete_word_forward_merge();
        }

        let mut text = {
            let block = match self.document.get_block(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.text.to_string()
        };
        // Before a trailing numbering line, the deletion never reaches it.
        if byte_offset < body_end {
            text.truncate(body_end);
        }

        let (start, end) = match self.delete_word_forward_range(&text, byte_offset) {
            Some(r) => r,
            None => return CommandResult::failure(),
        };

        let before_mode = self.editor_mode.clone();
        let delta = self.capture_text_edit_delta(block_id, byte_offset);

        // Delete range
        {
            let block = match self.document.get_block_mut(&block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            block.delete_text(start, end);
        }

        self.wrap_cache.invalidate_block(block_id);

        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.byte_offset = start;
        cursor.clear_preferred_visual_x();
        self.editor_mode.clear_char_selection();
        self.record_transaction_with_delta(Command::DeleteWordForward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(block_id);

        CommandResult::success(invalidations)
    }

    /// Delete word backward when at block start: merge with previous block then delete to prior word boundary.
    fn execute_delete_word_backward_merge(&mut self) -> CommandResult {
        let current_block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let prev_block_id = match self.find_previous_sibling(current_block_id) {
            Some(id) => id,
            None => return CommandResult::failure(),
        };

        if !self.can_merge_blocks(prev_block_id, current_block_id) {
            return CommandResult::failure();
        }

        let before_mode = self.editor_mode.clone();

        // Fetch texts and lengths
        let (current_text, merge_point, merged_text) = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let prev_block = match self.document.get_block(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let mut merged = prev_block.text.to_string();
            let merge_point = end_before_numbering_line(&merged);
            let current_text = current_block.text.to_string();
            let incoming = text_to_merge_into(&merged, &current_text).to_string();
            merged.insert_str(merge_point, &incoming);
            (incoming, merge_point, merged)
        };

        // Compute delete start in merged text at merge boundary position
        let delete_start = match self.delete_word_backward_start(&merged_text, merge_point) {
            Some(s) => s,
            None => return CommandResult::failure(),
        };
        // The texts that remain after the deletion decide on the line break
        let line_break = fence_line_break(&merged_text[..delete_start], &current_text);
        let merged_text_after = format!(
            "{}{}{}",
            &merged_text[..delete_start],
            line_break,
            &merged_text[merge_point..]
        );

        let delta = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let prev_block = match self.document.get_block(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let deleted_index_in_parent = current_block.parent.and_then(|parent_id| {
                self.document.get_block(&parent_id).and_then(|parent| {
                    parent
                        .children
                        .iter()
                        .position(|&id| id == current_block_id)
                })
            });
            let page_key = self
                .document
                .find_page_of_block(&current_block_id)
                .map(|p| p.key.clone())
                .unwrap_or_else(|| PageKey::from_name("unknown"));

            TransactionDelta::BlockStructure {
                operation: BlockStructureOp::UndoMerge {
                    merged_block_id: prev_block_id,
                    deleted_block: current_block.clone(),
                    merged_text_before: prev_block.text_content(),
                    merged_text_after,
                    merged_offset_before: merge_point,
                    page_key,
                    deleted_index_in_parent,
                },
            }
        };

        // Apply merge
        {
            let prev_block = match self.document.get_block_mut(&prev_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            prev_block.insert_text(merge_point, &format!("{line_break}{current_text}"));
            prev_block.delete_text(delete_start, merge_point);
        }

        if self
            .move_children_to_merged_block(prev_block_id, current_block_id, None)
            .is_none()
        {
            return CommandResult::failure();
        }

        // Remove current block
        // If it's a root block, also remove from page.root_blocks
        let is_root_block = self
            .document
            .get_block(&current_block_id)
            .map(|b| b.parent.is_none())
            .unwrap_or(false);

        if is_root_block {
            self.document.remove_root_block(&current_block_id);
        }

        self.document.remove_block(&current_block_id);
        self.wrap_cache.invalidate_block(prev_block_id);
        self.wrap_cache.invalidate_block(current_block_id);

        // Cursor at deletion start in prev block
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = prev_block_id;
        cursor.byte_offset = delete_start;
        cursor.clear_preferred_visual_x();
        let mut invalidations = InvalidationSet::new();
        self.drop_char_selection(current_block_id, &mut invalidations);
        // Record transaction
        self.record_transaction_with_delta(Command::DeleteWordBackward, delta, before_mode);

        invalidations.add_block(prev_block_id);
        invalidations.add_viewport();

        CommandResult::success(invalidations)
    }

    /// Delete word forward when at block end: merge with next block then delete into merged text.
    fn execute_delete_word_forward_merge(&mut self) -> CommandResult {
        let current_block_id = {
            let cursor = match self.editor_mode.cursor() {
                Some(c) => c,
                None => return CommandResult::failure(),
            };
            cursor.block_id
        };

        let next_block_id = match self.find_next_sibling(current_block_id) {
            Some(id) => id,
            None => {
                // No successor → no-op success
                return CommandResult::success(InvalidationSet::new());
            }
        };

        if !self.can_merge_blocks(current_block_id, next_block_id) {
            return CommandResult::failure();
        }

        let before_mode = self.editor_mode.clone();

        // Fetch texts
        let (current_text, next_text) = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let next_block = match self.document.get_block(&next_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let current_text = current_block.text.to_string();
            let next_text = next_block.text.to_string();
            let incoming = text_to_merge_into(&current_text, &next_text).to_string();
            (current_text, incoming)
        };

        // A trailing numbering line is set aside, so word deletion cannot
        // reach into it.
        let merge_point = end_before_numbering_line(&current_text);
        let mut merged = current_text[..merge_point].to_string();
        merged.push_str(&next_text);

        let (start, end) = match self.delete_word_forward_range(&merged, merge_point) {
            Some(r) => r,
            None => return CommandResult::success(InvalidationSet::new()),
        };
        // The texts that remain after the deletion decide on the line break,
        // which puts the merge point, and so the cursor, behind it
        let line_break = fence_line_break(&merged[..start], &merged[end..]);
        let merged_text_after = format!(
            "{}{}{}{}",
            &merged[..start],
            line_break,
            &merged[end..],
            &current_text[merge_point..]
        );

        let delta = {
            let current_block = match self.document.get_block(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let next_block = match self.document.get_block(&next_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            let deleted_index_in_parent = next_block.parent.and_then(|parent_id| {
                self.document
                    .get_block(&parent_id)
                    .and_then(|parent| parent.children.iter().position(|&id| id == next_block_id))
            });
            let page_key = self
                .document
                .find_page_of_block(&next_block_id)
                .map(|p| p.key.clone())
                .unwrap_or_else(|| PageKey::from_name("unknown"));

            TransactionDelta::BlockStructure {
                operation: BlockStructureOp::UndoMerge {
                    merged_block_id: current_block_id,
                    deleted_block: next_block.clone(),
                    merged_text_before: current_block.text_content(),
                    merged_text_after,
                    merged_offset_before: merge_point,
                    page_key,
                    deleted_index_in_parent,
                },
            }
        };

        // Apply merge: current block becomes merged text with deletion applied
        {
            let current_block = match self.document.get_block_mut(&current_block_id) {
                Some(b) => b,
                None => return CommandResult::failure(),
            };
            current_block.insert_text(merge_point, &next_text);
            current_block.delete_text(start, end);
            current_block.insert_text(start, line_break);
        }

        if self
            .move_children_to_merged_block(current_block_id, next_block_id, None)
            .is_none()
        {
            return CommandResult::failure();
        }

        // Remove next block
        // If it's a root block, also remove from page.root_blocks
        let is_root_block = self
            .document
            .get_block(&next_block_id)
            .map(|b| b.parent.is_none())
            .unwrap_or(false);

        if is_root_block {
            self.document.remove_root_block(&next_block_id);
        }

        self.document.remove_block(&next_block_id);
        self.wrap_cache.invalidate_block(current_block_id);
        self.wrap_cache.invalidate_block(next_block_id);

        // Cursor at deletion start (merge boundary)
        let cursor = self.editor_mode.cursor_mut().unwrap();
        cursor.block_id = current_block_id;
        cursor.byte_offset = start + line_break.len();
        cursor.clear_preferred_visual_x();
        self.editor_mode.clear_char_selection();
        // Record transaction
        self.record_transaction_with_delta(Command::DeleteWordForward, delta, before_mode);

        let mut invalidations = InvalidationSet::new();
        invalidations.add_block(current_block_id);
        invalidations.add_viewport();

        CommandResult::success(invalidations)
    }
}

fn auto_pair_chars(text: &str) -> Option<(char, char)> {
    let mut chars = text.chars();
    let opener = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let closer = match opener {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' => '"',
        '\'' => '\'',
        '`' => '`',
        _ => return None,
    };
    Some((opener, closer))
}

fn auto_pair_closer_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let closer = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    match closer {
        ')' | ']' | '}' | '"' | '\'' | '`' => Some(closer),
        _ => None,
    }
}

/// `spec/190-typographic-quotes.md` §3.1: whether the character before the
/// cursor (`None` at a block or logical line start) makes it an opening
/// position.
fn is_quote_opening_position(prev_char: Option<char>, openers: &[char]) -> bool {
    match prev_char {
        None => true,
        Some(c) => c.is_whitespace() || matches!(c, '(' | '[' | '{') || openers.contains(&c),
    }
}

/// Matching closer for Backspace pair deletion. `smart_quotes` are the active
/// style's `(opener, closer)` pairs, if any (`spec/190-typographic-quotes.md`
/// §3.4).
fn auto_pair_matching_closer(
    opener: char,
    smart_quotes: [Option<(char, char)>; 2],
) -> Option<char> {
    for (smart_opener, smart_closer) in smart_quotes.into_iter().flatten() {
        if opener == smart_opener {
            return Some(smart_closer);
        }
    }
    match opener {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        _ => None,
    }
}

fn selection_wrap_chars(text: &str) -> Option<(char, char)> {
    auto_pair_chars(text).or_else(|| if text == "*" { Some(('*', '*')) } else { None })
}
