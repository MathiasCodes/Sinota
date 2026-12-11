use super::*;

impl ReplayEngine {
    pub fn verify_assertion(&self, assertion: &Assertion) -> Result<(), String> {
        match assertion {
            // Visual/Rendering assertions
            Assertion::BufferContains {
                text,
                position,
                case_sensitive,
            } => self.verify_buffer_contains(text, *position, *case_sensitive),
            Assertion::CursorAt { x, y } => self.verify_cursor_at(*x, *y),
            Assertion::VisualLineCount { count } => self.verify_visual_line_count(*count),
            Assertion::BlockVisibleAt { block_index, row } => {
                self.verify_block_visible_at(*block_index, *row)
            }

            // Mode and Page assertions
            Assertion::ModeIs { mode } => self.verify_mode_is(mode),
            Assertion::PageIs { page } => self.verify_page_is(page),

            // Block structure assertions
            Assertion::BlockCount { count } => self.verify_block_count(*count),

            // Block content assertions
            Assertion::BlockTextIs { block_index, text } => {
                self.verify_block_text_is(*block_index, text)
            }
            Assertion::BlockTextContains { block_index, text } => {
                self.verify_block_text_contains(*block_index, text)
            }

            // Block hierarchy assertions
            Assertion::BlockParentIs {
                block_index,
                parent_index,
            } => self.verify_block_parent_is(*block_index, *parent_index),
            Assertion::BlockChildCount { block_index, count } => {
                self.verify_block_child_count(*block_index, *count)
            }
            Assertion::BlockDepth { block_index, depth } => {
                self.verify_block_depth(*block_index, *depth)
            }

            // Cursor position assertions
            Assertion::CursorBlockIndex { index } => self.verify_cursor_block_index(*index),
            Assertion::CursorBlockTextIs { text } => self.verify_cursor_block_text_is(text),
            Assertion::CursorByteOffset { offset } => self.verify_cursor_byte_offset(*offset),

            // Selection assertions
            Assertion::SelectedBlockIndex { index } => self.verify_selected_block_index(*index),
            Assertion::HasCharSelection { expected } => self.verify_has_char_selection(*expected),
        }
    }

    /// Verify that buffer contains text at position
    fn verify_buffer_contains(
        &self,
        text: &str,
        position: (u16, u16),
        case_sensitive: bool,
    ) -> Result<(), String> {
        let (buffer, _cursor_pos) = self.render_to_buffer();
        let (col, row) = position;

        // Check if position is within buffer bounds
        if row >= buffer.area.height || col >= buffer.area.width {
            return Err(format!(
                "BufferContains assertion failed: Position ({}, {}) is out of bounds ({}x{})",
                col, row, buffer.area.width, buffer.area.height
            ));
        }

        // Extract text from buffer starting at position
        // Count Unicode characters, not bytes
        let char_count = text.chars().count();
        let mut actual_text = String::new();
        for i in 0..char_count {
            let x = col + i as u16;
            if x >= buffer.area.width {
                break;
            }
            actual_text.push_str(buffer[(x, row)].symbol());
        }

        // Compare text (case-sensitive or not)
        let matches = if case_sensitive {
            actual_text == text
        } else {
            actual_text.to_lowercase() == text.to_lowercase()
        };

        if !matches {
            return Err(format!(
                "BufferContains assertion failed at position ({}, {}):\n  Expected: {:?}\n  Actual: {:?}",
                col, row, text, actual_text
            ));
        }

        Ok(())
    }

    /// Verify cursor position in terminal
    fn verify_cursor_at(&self, x: u16, y: u16) -> Result<(), String> {
        let (_buffer, cursor_pos) = self.render_to_buffer();

        match cursor_pos {
            Some((actual_x, actual_y)) => {
                if actual_x != x || actual_y != y {
                    return Err(format!(
                        "CursorAt assertion failed:\n  Expected: ({}, {})\n  Actual: ({}, {})",
                        x, y, actual_x, actual_y
                    ));
                }
                Ok(())
            }
            None => Err(format!(
                "CursorAt assertion failed: No cursor position available (expected ({}, {}))",
                x, y
            )),
        }
    }

    /// Verify number of visual lines in rendered output
    fn verify_visual_line_count(&self, expected_count: usize) -> Result<(), String> {
        let (buffer, _cursor_pos) = self.render_to_buffer();

        // Count non-empty lines in buffer
        let mut actual_count = 0;
        for y in 0..buffer.area.height {
            let mut has_content = false;
            for x in 0..buffer.area.width {
                if buffer[(x, y)].symbol() != " " {
                    has_content = true;
                    break;
                }
            }
            if has_content {
                actual_count += 1;
            }
        }

        if actual_count != expected_count {
            return Err(format!(
                "VisualLineCount assertion failed:\n  Expected: {}\n  Actual: {}",
                expected_count, actual_count
            ));
        }

        Ok(())
    }

    /// Verify a block is visible at a specific terminal row
    fn verify_block_visible_at(&self, block_index: usize, expected_row: u16) -> Result<(), String> {
        let (buffer, _cursor_pos) = self.render_to_buffer();

        // Get the block
        let block_id = self.get_block_by_index(block_index)?;
        let block = self
            .executor
            .document
            .get_block(&block_id)
            .ok_or_else(|| format!("Block {} not found", block_index))?;

        // Get first few characters of block text to search for
        let search_text = block.text.to_string();
        let search_prefix = if search_text.len() > 10 {
            &search_text[..10]
        } else {
            &search_text
        };

        // Search for block text at expected row
        if expected_row >= buffer.area.height {
            return Err(format!(
                "BlockVisibleAt assertion failed: Row {} is out of bounds (height: {})",
                expected_row, buffer.area.height
            ));
        }

        // Extract text from expected row
        let mut row_text = String::new();
        for x in 0..buffer.area.width {
            row_text.push_str(buffer[(x, expected_row)].symbol());
        }
        let row_text = row_text.trim();

        // Check if block text appears at this row
        if !row_text.contains(search_prefix) {
            return Err(format!(
                "BlockVisibleAt assertion failed for block {}:\n  Expected block text to start at row {}\n  Block text: {:?}\n  Row content: {:?}",
                block_index, expected_row, search_prefix, row_text
            ));
        }

        Ok(())
    }

    /// Verify editor mode
    pub(super) fn verify_mode_is(&self, mode: &str) -> Result<(), String> {
        let actual_mode = match self.executor.editor_mode() {
            EditorMode::Edit { .. } => "Edit",
            EditorMode::Select { .. } => "Select",
            EditorMode::Visual { .. } => "Visual",
        };

        if actual_mode != mode {
            return Err(format!(
                "ModeIs assertion failed:\n  Expected: {}\n  Actual: {}",
                mode, actual_mode
            ));
        }

        Ok(())
    }

    /// Verify current page
    fn verify_page_is(&self, page: &str) -> Result<(), String> {
        let current_page_key = match &self.executor.view_mode {
            ViewMode::SinglePage(page_key) => page_key,
            ViewMode::JournalStream { .. } => {
                return Err("PageIs assertion not supported in JournalStream mode".to_string());
            }
            ViewMode::TasksOverview { .. } => {
                return Err("PageIs assertion not supported in TasksOverview mode".to_string());
            }
            ViewMode::NamespaceTarget { .. } => {
                return Err("PageIs assertion not supported in NamespaceTarget mode".to_string());
            }
            ViewMode::TagTarget { .. } => {
                return Err("PageIs assertion not supported in TagTarget mode".to_string());
            }
            ViewMode::PropertyKeyTarget { .. } => {
                return Err("PageIs assertion not supported in PropertyKeyTarget mode".to_string());
            }
            ViewMode::PropertyValueTarget { .. } => {
                return Err(
                    "PageIs assertion not supported in PropertyValueTarget mode".to_string()
                );
            }
            ViewMode::BlockExcerpt { source_page, .. } => source_page,
        };

        // Compare using canonical page keys (case-insensitive)
        let expected_key = PageKey::from_name(page);
        if current_page_key != &expected_key {
            return Err(format!(
                "PageIs assertion failed:\n  Expected: {}\n  Actual: {}",
                page,
                current_page_key.as_str()
            ));
        }

        Ok(())
    }

    /// Verify block count on current page
    fn verify_block_count(&self, expected_count: usize) -> Result<(), String> {
        let page_key = match &self.executor.view_mode {
            ViewMode::SinglePage(page_key) => page_key,
            ViewMode::JournalStream { .. } => {
                return Err("BlockCount assertion not supported in JournalStream mode".to_string());
            }
            ViewMode::TasksOverview { .. } => {
                return Err("BlockCount assertion not supported in TasksOverview mode".to_string());
            }
            ViewMode::NamespaceTarget { .. } => {
                return Err(
                    "BlockCount assertion not supported in NamespaceTarget mode".to_string()
                );
            }
            ViewMode::TagTarget { .. } => {
                return Err("BlockCount assertion not supported in TagTarget mode".to_string());
            }
            ViewMode::PropertyKeyTarget { .. } => {
                return Err(
                    "BlockCount assertion not supported in PropertyKeyTarget mode".to_string(),
                );
            }
            ViewMode::PropertyValueTarget { .. } => {
                return Err(
                    "BlockCount assertion not supported in PropertyValueTarget mode".to_string(),
                );
            }
            ViewMode::BlockExcerpt { source_page, .. } => source_page,
        };

        let page = self
            .executor
            .document
            .get_page(page_key)
            .ok_or_else(|| format!("Page '{}' not found", page_key.as_str()))?;
        let actual_count = page.root_blocks.len();

        if actual_count != expected_count {
            // Debug: Print all blocks with their text
            let mut debug_info = String::from("\n  Root blocks:\n");
            for (i, block_id) in page.root_blocks.iter().enumerate() {
                if let Some(block) = self.executor.document.get_block(block_id) {
                    let text = block.text.to_string();
                    let text_preview = if text.len() > 30 {
                        format!("{}...", &text[..30])
                    } else {
                        text
                    };
                    debug_info.push_str(&format!(
                        "    [{}] {:?} = {:?}\n",
                        i, block_id, text_preview
                    ));
                }
            }

            return Err(format!(
                "BlockCount assertion failed:\n  Expected: {}\n  Actual: {}{}",
                expected_count, actual_count, debug_info
            ));
        }

        Ok(())
    }

    // ===== Helper: Get blocks in depth-first order =====

    /// Get all blocks on current page in depth-first traversal order
    /// Returns Vec of (block_id, depth) tuples
    fn get_blocks_depth_first(&self) -> Result<Vec<(BlockId, usize)>, String> {
        let page_key = match &self.executor.view_mode {
            ViewMode::SinglePage(page_key) => page_key,
            ViewMode::JournalStream { .. } => {
                return Err("Block assertions not supported in JournalStream mode".to_string());
            }
            ViewMode::TasksOverview { .. } => {
                return Err("Block assertions not supported in TasksOverview mode".to_string());
            }
            ViewMode::NamespaceTarget { .. } => {
                return Err("Block assertions not supported in NamespaceTarget mode".to_string());
            }
            ViewMode::TagTarget { .. } => {
                return Err("Block assertions not supported in TagTarget mode".to_string());
            }
            ViewMode::PropertyKeyTarget { .. } => {
                return Err("Block assertions not supported in PropertyKeyTarget mode".to_string());
            }
            ViewMode::PropertyValueTarget { .. } => {
                return Err(
                    "Block assertions not supported in PropertyValueTarget mode".to_string()
                );
            }
            ViewMode::BlockExcerpt { source_page, .. } => source_page,
        };

        let page = self
            .executor
            .document
            .get_page(page_key)
            .ok_or_else(|| format!("Page '{}' not found", page_key.as_str()))?;

        let mut result = Vec::new();
        let mut stack: Vec<(BlockId, usize)> =
            page.root_blocks.iter().rev().map(|&id| (id, 0)).collect();

        while let Some((block_id, depth)) = stack.pop() {
            result.push((block_id, depth));

            // Add children in reverse order so they're processed in correct order
            if let Some(block) = self.executor.document.get_block(&block_id) {
                for &child_id in block.children.iter().rev() {
                    stack.push((child_id, depth + 1));
                }
            }
        }

        Ok(result)
    }

    /// Get block ID by index in depth-first traversal
    fn get_block_by_index(&self, index: usize) -> Result<BlockId, String> {
        let blocks = self.get_blocks_depth_first()?;
        blocks.get(index).map(|(id, _)| *id).ok_or_else(|| {
            format!(
                "Block index {} out of range (total: {})",
                index,
                blocks.len()
            )
        })
    }

    // ===== Block Content Assertions =====

    /// Verify exact text content of a block
    fn verify_block_text_is(&self, block_index: usize, expected_text: &str) -> Result<(), String> {
        let block_id = self.get_block_by_index(block_index)?;
        let block = self
            .executor
            .document
            .get_block(&block_id)
            .ok_or_else(|| format!("Block {} not found", block_index))?;

        let actual_text = block.text.to_string();

        if actual_text != expected_text {
            return Err(format!(
                "BlockTextIs assertion failed at index {}:\n  Expected: {:?}\n  Actual: {:?}",
                block_index, expected_text, actual_text
            ));
        }

        Ok(())
    }

    /// Verify block contains substring
    fn verify_block_text_contains(
        &self,
        block_index: usize,
        expected_text: &str,
    ) -> Result<(), String> {
        let block_id = self.get_block_by_index(block_index)?;
        let block = self
            .executor
            .document
            .get_block(&block_id)
            .ok_or_else(|| format!("Block {} not found", block_index))?;

        let actual_text = block.text.to_string();

        if !actual_text.contains(expected_text) {
            return Err(format!(
                "BlockTextContains assertion failed at index {}:\n  Expected to contain: {:?}\n  Actual text: {:?}",
                block_index, expected_text, actual_text
            ));
        }

        Ok(())
    }

    // ===== Block Hierarchy Assertions =====

    /// Verify block's parent
    fn verify_block_parent_is(
        &self,
        block_index: usize,
        expected_parent_index: Option<usize>,
    ) -> Result<(), String> {
        let blocks = self.get_blocks_depth_first()?;
        let block_id = blocks
            .get(block_index)
            .map(|(id, _)| *id)
            .ok_or_else(|| format!("Block index {} out of range", block_index))?;

        let block = self
            .executor
            .document
            .get_block(&block_id)
            .ok_or_else(|| format!("Block {} not found", block_index))?;

        let actual_parent_id = block.parent;

        // Convert expected parent index to BlockId
        let expected_parent_id = match expected_parent_index {
            Some(idx) => Some(
                blocks
                    .get(idx)
                    .map(|(id, _)| *id)
                    .ok_or_else(|| format!("Parent index {} out of range", idx))?,
            ),
            None => None,
        };

        if actual_parent_id != expected_parent_id {
            let actual_str = match actual_parent_id {
                Some(id) => {
                    // Find index of parent
                    blocks
                        .iter()
                        .position(|(bid, _)| *bid == id)
                        .map(|i| format!("Some({})", i))
                        .unwrap_or_else(|| format!("Some(<unknown {:?}>)", id))
                }
                None => "None".to_string(),
            };

            return Err(format!(
                "BlockParentIs assertion failed at index {}:\n  Expected: {:?}\n  Actual: {}",
                block_index, expected_parent_index, actual_str
            ));
        }

        Ok(())
    }

    /// Verify number of direct children
    fn verify_block_child_count(
        &self,
        block_index: usize,
        expected_count: usize,
    ) -> Result<(), String> {
        let block_id = self.get_block_by_index(block_index)?;
        let block = self
            .executor
            .document
            .get_block(&block_id)
            .ok_or_else(|| format!("Block {} not found", block_index))?;

        let actual_count = block.children.len();

        if actual_count != expected_count {
            return Err(format!(
                "BlockChildCount assertion failed at index {}:\n  Expected: {}\n  Actual: {}",
                block_index, expected_count, actual_count
            ));
        }

        Ok(())
    }

    /// Verify indentation depth
    fn verify_block_depth(&self, block_index: usize, expected_depth: usize) -> Result<(), String> {
        let blocks = self.get_blocks_depth_first()?;
        let (_block_id, actual_depth) = blocks
            .get(block_index)
            .ok_or_else(|| format!("Block index {} out of range", block_index))?;

        if *actual_depth != expected_depth {
            return Err(format!(
                "BlockDepth assertion failed at index {}:\n  Expected: {}\n  Actual: {}",
                block_index, expected_depth, actual_depth
            ));
        }

        Ok(())
    }

    // ===== Cursor Position Assertions =====

    /// Verify which block the cursor is in (Edit mode only)
    fn verify_cursor_block_index(&self, expected_index: usize) -> Result<(), String> {
        let cursor = match self.executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => {
                return Err("CursorBlockIndex assertion requires Edit mode".to_string());
            }
        };

        let blocks = self.get_blocks_depth_first()?;
        let actual_index = blocks
            .iter()
            .position(|(id, _)| *id == cursor.block_id)
            .ok_or_else(|| format!("Cursor block {:?} not found in page", cursor.block_id))?;

        if actual_index != expected_index {
            return Err(format!(
                "CursorBlockIndex assertion failed:\n  Expected: {}\n  Actual: {}",
                expected_index, actual_index
            ));
        }

        Ok(())
    }

    fn verify_cursor_block_text_is(&self, expected_text: &str) -> Result<(), String> {
        let cursor = match self.executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => {
                return Err("CursorBlockTextIs assertion requires Edit mode".to_string());
            }
        };

        let actual_text = self
            .executor
            .document
            .get_block(&cursor.block_id)
            .ok_or_else(|| format!("Cursor block {:?} not found", cursor.block_id))?
            .text_content()
            .to_string();

        if actual_text != expected_text {
            return Err(format!(
                "CursorBlockTextIs assertion failed:\n  Expected: {:?}\n  Actual: {:?}",
                expected_text, actual_text
            ));
        }

        Ok(())
    }

    /// Verify cursor's byte offset within its block (Edit mode only)
    fn verify_cursor_byte_offset(&self, expected_offset: usize) -> Result<(), String> {
        let cursor = match self.executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => cursor,
            _ => {
                return Err("CursorByteOffset assertion requires Edit mode".to_string());
            }
        };

        let actual_offset = cursor.byte_offset;

        if actual_offset != expected_offset {
            return Err(format!(
                "CursorByteOffset assertion failed:\n  Expected: {}\n  Actual: {}",
                expected_offset, actual_offset
            ));
        }

        Ok(())
    }

    // ===== Selection Assertions =====

    /// Verify which block is selected (Select mode only)
    fn verify_selected_block_index(&self, expected_index: usize) -> Result<(), String> {
        let selected_block_id = match self.executor.editor_mode() {
            EditorMode::Select { selected_block, .. } => selected_block,
            _ => {
                return Err("SelectedBlockIndex assertion requires Select mode".to_string());
            }
        };

        let selected_block_id = selected_block_id
            .ok_or_else(|| "SelectedBlockIndex assertion failed: No block selected".to_string())?;

        let blocks = self.get_blocks_depth_first()?;
        let actual_index = blocks
            .iter()
            .position(|(id, _)| *id == selected_block_id)
            .ok_or_else(|| format!("Selected block {:?} not found in page", selected_block_id))?;

        if actual_index != expected_index {
            return Err(format!(
                "SelectedBlockIndex assertion failed:\n  Expected: {}\n  Actual: {}",
                expected_index, actual_index
            ));
        }

        Ok(())
    }

    /// Verify character selection exists (Edit mode only)
    fn verify_has_char_selection(&self, expected: bool) -> Result<(), String> {
        let has_selection = match self.executor.editor_mode() {
            EditorMode::Edit { char_selection, .. } => char_selection.is_some(),
            _ => {
                return Err("HasCharSelection assertion requires Edit mode".to_string());
            }
        };

        if has_selection != expected {
            return Err(format!(
                "HasCharSelection assertion failed:\n  Expected: {}\n  Actual: {}",
                expected, has_selection
            ));
        }

        Ok(())
    }
}
