use crate::core::document::BlockId;
use std::rc::Rc;

use super::table_row_selection::TableRowSelection;
/// Severity level for status alerts surfaced to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAlertLevel {
    Warning,
    Error,
}

/// Persistent status alert payload shown in UI alert surfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusAlert {
    pub level: StatusAlertLevel,
    pub message: String,
}

/// Character-wise selection state (Edit mode only)
///
/// Represents a character selection within a single block using an anchor-based model.
/// The selection range is defined by the anchor (starting position) and the cursor
/// (ending position). The selection can be forward (cursor after anchor) or backward
/// (cursor before anchor).
///
/// See spec/20-editor-interaction.md §11.1 for details.
#[derive(Debug, Clone, PartialEq)]
pub struct CharSelection {
    /// Byte offset of the selection anchor in the current block
    pub anchor_offset: usize,
}

/// Multi-block selection state (Select mode only)
///
/// Represents a contiguous selection across multiple blocks using an anchor-based model.
/// The selection range includes the anchor block and all blocks between the anchor and
/// the current selection boundary.
///
/// See spec/20-editor-interaction.md §11.2 for details.
#[derive(Debug, Clone, PartialEq)]
pub struct MultiBlockSelection {
    /// Block ID of the selection anchor
    pub anchor_block_id: BlockId,
    /// Ordered list of selected blocks (includes anchor and range)
    pub selected_block_ids: Vec<BlockId>,
}

/// Editor interaction mode (tri-state with embedded data)
///
/// This enum represents the three possible editor states as defined in
/// spec/20-editor-interaction.md. Each mode has different interaction semantics
/// and available commands.
///
/// # Mode Transitions
///
/// - **Edit → Select**: `EnterSelectionMode` command
/// - **Select → Edit**: `EnterEditFromSelection` command (cursor placed at selected block)
/// - **Select → Select**: `SelectNextBlock`, `SelectPrevBlock` commands
/// - **Edit → Edit**: All text editing and navigation commands
///
/// # Invariants
///
/// - Only one mode is active at a time (enforced by enum)
/// - Edit mode always has a valid cursor
/// - Select mode may have no selection (None) or a selected block (Some)
/// - Visual mode is reserved for future use (not yet implemented)
///
/// # Examples
///
/// ```
/// use sinota::core::commands::EditorMode;
/// use sinota::core::cursor::Cursor;
/// use sinota::core::document::BlockId;
///
/// // Create Edit mode with cursor
/// let edit_mode = EditorMode::Edit {
///     cursor: Cursor::new(BlockId::new(), 0),
///     char_selection: None,
/// };
///
/// // Create Select mode with selection
/// let select_mode = EditorMode::Select {
///     selected_block: Some(BlockId::new()),
///     multi_block_selection: None,
///     table_row_selection: None,
/// };
///
/// // Check mode type
/// assert!(edit_mode.is_edit_mode());
/// assert!(select_mode.is_select_mode());
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum EditorMode {
    /// Edit mode: cursor is active, user can type and navigate
    ///
    /// In this mode:
    /// - Text editing commands are available (InsertText, DeleteBackward, etc.)
    /// - Cursor navigation commands work (MoveLeft, MoveRight, etc.)
    /// - Block operations work on the cursor's block (SplitBlock, Indent, etc.)
    /// - Character-wise selection is available (Shift+Arrow keys, v0.5)
    Edit {
        cursor: crate::core::cursor::Cursor,
        /// Character-wise selection state (None if no selection active)
        char_selection: Option<CharSelection>,
    },

    /// Select mode: a block is selected (or None for "no selection" state)
    /// and may optionally include multi-block selection state.
    ///
    /// In this mode:
    /// - Text editing commands are disabled
    /// - Block selection commands work (SelectNextBlock, SelectPrevBlock)
    /// - Block operations work on the selected block (DeleteSelectionSubtree, Indent, etc.)
    /// - Multi-block selection state is stored separately (v0.5)
    /// - None represents "no selection" state (initial state when entering Select mode)
    Select {
        selected_block: Option<BlockId>,
        /// Multi-block selection state (None if no multi-block selection active)
        multi_block_selection: Option<MultiBlockSelection>,
        /// Active table-row target (None if ordinary block selection is active)
        table_row_selection: Option<TableRowSelection>,
    },

    /// Visual mode: text selection with anchor and head (future use)
    ///
    /// Reserved for future implementation of visual text selection mode.
    /// Not currently used by any commands.
    Visual {
        anchor: crate::core::cursor::Cursor,
        head: crate::core::cursor::Cursor,
    },
}

/// Active page-link autocomplete state (Edit mode only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkAutocompleteState {
    pub block_id: BlockId,
    pub start_offset: usize,
    pub query: String,
}

impl PageLinkAutocompleteState {
    /// Detect active page-link entry for the given text/cursor.
    ///
    /// Returns the closest unclosed `[[` to the left of the cursor, if any.
    pub fn detect(block_id: BlockId, text: &str, cursor_offset: usize) -> Option<Self> {
        let start_offset = find_unclosed_page_link_start(text, cursor_offset)?;
        let query_start = start_offset + 2;
        let query_end = cursor_offset.min(text.len());
        if query_end < query_start {
            return None;
        }
        let query = text.get(query_start..query_end)?.to_string();
        Some(PageLinkAutocompleteState {
            block_id,
            start_offset,
            query,
        })
    }
}

/// Active tag autocomplete state (Edit mode only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagAutocompleteState {
    pub block_id: BlockId,
    pub start_offset: usize,
    pub query: String,
}

impl TagAutocompleteState {
    /// Detect active tag entry for the given text/cursor.
    ///
    /// Returns the closest active `#tag` entry to the left of the cursor, if any.
    pub fn detect(block_id: BlockId, text: &str, cursor_offset: usize) -> Option<Self> {
        let start_offset = find_active_tag_start(text, cursor_offset)?;
        let query_start = start_offset + '#'.len_utf8();
        let query_end = cursor_offset.min(text.len());
        if query_end < query_start {
            return None;
        }
        let query = text.get(query_start..query_end)?.to_string();
        Some(TagAutocompleteState {
            block_id,
            start_offset,
            query,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyAutocompleteKind {
    Key,
    Value,
}

/// Active page-property autocomplete state (Edit mode only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyAutocompleteState {
    pub block_id: BlockId,
    pub kind: PropertyAutocompleteKind,
    pub replace_start: usize,
    pub replace_end: usize,
    pub query: String,
    pub property_key: Option<String>,
    pub prefix: bool,
}

impl PropertyAutocompleteState {
    /// Detect active property-key or property-value entry for the given text/cursor.
    pub fn detect(block_id: BlockId, text: &str, cursor_offset: usize) -> Option<Self> {
        let cursor_offset = cursor_offset.min(text.len());
        if !text.is_char_boundary(cursor_offset) {
            return None;
        }

        if text.starts_with("::") && cursor_offset >= 2 {
            let query_end = cursor_offset.min(text.len());
            let query = text.get(2..query_end)?;
            if !query.chars().any(char::is_whitespace) && !query.contains(':') {
                return Some(PropertyAutocompleteState {
                    block_id,
                    kind: PropertyAutocompleteKind::Key,
                    replace_start: 0,
                    replace_end: query_end,
                    query: query.to_string(),
                    property_key: None,
                    prefix: true,
                });
            }
        }

        let delimiter = text.find("::");
        if let Some(delimiter_idx) = delimiter {
            if cursor_offset <= delimiter_idx {
                let key_text = text.get(..delimiter_idx)?;
                if key_text.chars().any(char::is_whitespace) {
                    return None;
                }
                return Some(PropertyAutocompleteState {
                    block_id,
                    kind: PropertyAutocompleteKind::Key,
                    replace_start: 0,
                    replace_end: delimiter_idx,
                    query: text.get(..cursor_offset)?.to_string(),
                    property_key: None,
                    prefix: false,
                });
            }

            let key = text.get(..delimiter_idx)?.trim().to_string();
            if key.is_empty() {
                return None;
            }

            let mut value_start = delimiter_idx + 2;
            while value_start < text.len()
                && text
                    .get(value_start..)
                    .and_then(|tail| tail.chars().next())
                    .is_some_and(char::is_whitespace)
            {
                value_start += text[value_start..].chars().next()?.len_utf8();
            }

            if cursor_offset < value_start {
                return None;
            }

            let (replace_start, replace_end) =
                if key.eq_ignore_ascii_case("tags") || key.eq_ignore_ascii_case("alias") {
                    let value_text = text.get(value_start..)?;
                    let cursor_in_value = cursor_offset.saturating_sub(value_start);
                    let segment_start_rel = value_text[..cursor_in_value]
                        .rfind(',')
                        .map(|idx| idx + 1)
                        .unwrap_or(0);
                    let segment_end_rel = value_text[cursor_in_value..]
                        .find(',')
                        .map(|idx| cursor_in_value + idx)
                        .unwrap_or(value_text.len());

                    let mut start = value_start + segment_start_rel;
                    while start < text.len()
                        && text[start..]
                            .chars()
                            .next()
                            .is_some_and(char::is_whitespace)
                    {
                        start += text[start..].chars().next()?.len_utf8();
                    }
                    let mut end = value_start + segment_end_rel;
                    while end > start
                        && text[..end]
                            .chars()
                            .next_back()
                            .is_some_and(char::is_whitespace)
                    {
                        end -= text[..end].chars().next_back()?.len_utf8();
                    }
                    (start, end)
                } else {
                    (value_start, text.len())
                };

            let query_end = cursor_offset.min(replace_end);
            let query = if query_end >= replace_start {
                text.get(replace_start..query_end)?.to_string()
            } else {
                String::new()
            };

            return Some(PropertyAutocompleteState {
                block_id,
                kind: PropertyAutocompleteKind::Value,
                replace_start,
                replace_end,
                query,
                property_key: Some(key),
                prefix: false,
            });
        }

        if text.chars().take(cursor_offset).any(char::is_whitespace) {
            return None;
        }

        Some(PropertyAutocompleteState {
            block_id,
            kind: PropertyAutocompleteKind::Key,
            replace_start: 0,
            replace_end: text.len(),
            query: text.get(..cursor_offset)?.to_string(),
            property_key: None,
            prefix: false,
        })
    }
}

/// Active content-block key prefix session, scoped to one logical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentBlockKeyAutocompleteState {
    pub block_id: BlockId,
    pub line_start: usize,
    pub replace_end: usize,
    pub query: String,
    pub line_snapshot: String,
    pub key_pool: Rc<[String]>,
    pub workspace_generation: u64,
    pub invalidated: bool,
}

impl ContentBlockKeyAutocompleteState {
    pub fn detect(block_id: BlockId, text: &str, cursor_offset: usize) -> Option<Self> {
        if cursor_offset > text.len() || !text.is_char_boundary(cursor_offset) {
            return None;
        }
        let line_start = text[..cursor_offset]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let line_prefix = text.get(line_start..cursor_offset)?;
        let query = line_prefix.strip_prefix("::")?;
        if query.contains(':') || query.chars().any(char::is_whitespace) {
            return None;
        }
        let mut fenced = false;
        for line in text[..line_start].split('\n') {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, line);
        }
        if fenced || line_prefix.starts_with(char::is_whitespace) {
            return None;
        }
        let line_end = text[cursor_offset..]
            .find('\n')
            .map_or(text.len(), |offset| cursor_offset + offset);
        if line_end != cursor_offset {
            return None;
        }
        Some(Self {
            block_id,
            line_start,
            replace_end: cursor_offset,
            query: query.to_owned(),
            line_snapshot: text[line_start..line_end].to_owned(),
            key_pool: Rc::from([]),
            workspace_generation: 0,
            invalidated: false,
        })
    }
}

fn find_unclosed_page_link_start(text: &str, cursor_offset: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut last_open: Option<usize> = None;
    let limit = cursor_offset.min(bytes.len());
    let mut i = 0;
    while i + 1 < limit {
        if bytes[i] == b'[' && bytes[i + 1] == b'[' {
            last_open = Some(i);
            i += 2;
            continue;
        }
        if bytes[i] == b']' && bytes[i + 1] == b']' {
            last_open = None;
            i += 2;
            continue;
        }
        i += 1;
    }
    last_open
}

fn find_active_tag_start(text: &str, cursor_offset: usize) -> Option<usize> {
    let limit = cursor_offset.min(text.len());
    if !text.is_char_boundary(limit) {
        return None;
    }

    let mut last_start = None;
    for (idx, ch) in text.char_indices() {
        if idx >= limit {
            break;
        }
        if ch != '#' {
            continue;
        }
        if !is_valid_tag_start(text, idx) {
            continue;
        }
        let body_start = idx + ch.len_utf8();
        if body_start > limit || !text.is_char_boundary(body_start) {
            continue;
        }

        let mut end = body_start;
        for (rel_idx, body_ch) in text[body_start..].char_indices() {
            if !is_tag_body_char(body_ch) {
                break;
            }
            end = body_start + rel_idx + body_ch.len_utf8();
        }

        if end >= limit {
            last_start = Some(idx);
        }
    }

    last_start
}

fn is_valid_tag_start(text: &str, hash_idx: usize) -> bool {
    if hash_idx == 0 {
        return true;
    }
    text[..hash_idx]
        .chars()
        .next_back()
        .is_some_and(char::is_whitespace)
}

fn is_tag_body_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-'
}

impl EditorMode {
    /// Let cursor and selection follow a block whose ID changed.
    pub(crate) fn replace_block_id(&mut self, old: BlockId, new: BlockId) {
        let swap = |id: &mut BlockId| {
            if *id == old {
                *id = new;
            }
        };
        match self {
            EditorMode::Edit { cursor, .. } => swap(&mut cursor.block_id),
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                table_row_selection,
            } => {
                if let Some(id) = selected_block {
                    swap(id);
                }
                if let Some(selection) = multi_block_selection {
                    swap(&mut selection.anchor_block_id);
                    selection.selected_block_ids.iter_mut().for_each(swap);
                }
                if let Some(id) = table_row_selection
                    .as_mut()
                    .and_then(|selection| selection.source_block_id.as_mut())
                {
                    swap(id);
                }
            }
            EditorMode::Visual { anchor, head } => {
                swap(&mut anchor.block_id);
                swap(&mut head.block_id);
            }
        }
    }

    /// Get a reference to the cursor if in Edit mode
    ///
    /// Returns `Some(&cursor)` if in Edit mode, `None` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::EditorMode;
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let mode = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 5),
    ///     char_selection: None,
    /// };
    ///
    /// assert!(mode.cursor().is_some());
    /// assert_eq!(mode.cursor().unwrap().byte_offset, 5);
    /// ```
    pub fn cursor(&self) -> Option<&crate::core::cursor::Cursor> {
        match self {
            EditorMode::Edit { cursor, .. } => Some(cursor),
            _ => None,
        }
    }

    /// Get a mutable reference to the cursor if in Edit mode
    ///
    /// Returns `Some(&mut cursor)` if in Edit mode, `None` otherwise.
    /// Use this to modify cursor position in Edit mode.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::EditorMode;
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let mut mode = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 0),
    ///     char_selection: None,
    /// };
    ///
    /// if let Some(cursor) = mode.cursor_mut() {
    ///     cursor.byte_offset = 10;
    /// }
    ///
    /// assert_eq!(mode.cursor().unwrap().byte_offset, 10);
    /// ```
    pub fn cursor_mut(&mut self) -> Option<&mut crate::core::cursor::Cursor> {
        match self {
            EditorMode::Edit { cursor, .. } => Some(cursor),
            _ => None,
        }
    }

    /// Get the selected block if in Select mode
    ///
    /// Returns the selected block ID if in Select mode with a selection,
    /// `None` if in Select mode with no selection or in any other mode.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::EditorMode;
    /// use sinota::core::document::BlockId;
    ///
    /// let block_id = BlockId::new();
    /// let mode = EditorMode::Select {
    ///     selected_block: Some(block_id),
    ///     multi_block_selection: None,
    ///     table_row_selection: None,
    /// };
    ///
    /// assert_eq!(mode.selected_block(), Some(block_id));
    /// ```
    pub fn selected_block(&self) -> Option<BlockId> {
        match self {
            EditorMode::Select { selected_block, .. } => *selected_block,
            _ => None,
        }
    }

    /// Check if in Edit mode
    ///
    /// Returns `true` if the mode is `EditorMode::Edit`, `false` otherwise.
    pub fn is_edit_mode(&self) -> bool {
        matches!(self, EditorMode::Edit { .. })
    }

    /// Check if in Select mode
    ///
    /// Returns `true` if the mode is `EditorMode::Select`, `false` otherwise.
    pub fn is_select_mode(&self) -> bool {
        matches!(self, EditorMode::Select { .. })
    }

    /// Check if in Visual mode
    ///
    /// Returns `true` if the mode is `EditorMode::Visual`, `false` otherwise.
    /// Note: Visual mode is not yet implemented.
    pub fn is_visual_mode(&self) -> bool {
        matches!(self, EditorMode::Visual { .. })
    }

    /// Get the cursor's block ID if in Edit mode
    ///
    /// Returns `Some(block_id)` if in Edit mode, `None` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::EditorMode;
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let block_id = BlockId::new();
    /// let mode = EditorMode::Edit {
    ///     cursor: Cursor::new(block_id, 5),
    ///     char_selection: None,
    /// };
    ///
    /// assert_eq!(mode.cursor_block_id(), Some(block_id));
    /// ```
    pub fn cursor_block_id(&self) -> Option<BlockId> {
        match self {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            _ => None,
        }
    }

    /// Get the cursor's block ID if in Edit mode, panic otherwise
    ///
    /// # Panics
    /// Panics if not in Edit mode.
    ///
    /// Use this when you know the mode must be Edit (e.g., in Edit-only commands).
    pub fn cursor_block_id_or_panic(&self) -> BlockId {
        match self {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            _ => panic!("Not in Edit mode"),
        }
    }

    /// Get the cursor's byte offset if in Edit mode
    ///
    /// Returns `Some(byte_offset)` if in Edit mode, `None` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::EditorMode;
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let mode = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 42),
    ///     char_selection: None,
    /// };
    ///
    /// assert_eq!(mode.cursor_byte_offset(), Some(42));
    /// ```
    pub fn cursor_byte_offset(&self) -> Option<usize> {
        match self {
            EditorMode::Edit { cursor, .. } => Some(cursor.byte_offset),
            _ => None,
        }
    }

    // ===== Character Selection Helpers (v0.5, Initiative 32, CHAR-04) =====

    /// Check if character selection is active in Edit mode
    ///
    /// Returns `true` if in Edit mode with an active character selection, `false` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::types::{CharSelection, EditorMode};
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let mode_with_selection = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 5),
    ///     char_selection: Some(CharSelection { anchor_offset: 0 }),
    /// };
    ///
    /// let mode_without_selection = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 5),
    ///     char_selection: None,
    /// };
    ///
    /// assert!(mode_with_selection.has_char_selection());
    /// assert!(!mode_without_selection.has_char_selection());
    /// ```
    pub fn has_char_selection(&self) -> bool {
        match self {
            EditorMode::Edit { char_selection, .. } => char_selection.is_some(),
            _ => false,
        }
    }

    /// Get the character selection range (sorted) if active
    ///
    /// Returns `Some((start, end))` with start <= end if in Edit mode with active selection.
    /// Returns `None` if not in Edit mode or no selection is active.
    ///
    /// The range is always sorted (start <= end) regardless of selection direction.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::types::{CharSelection, EditorMode};
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// // Forward selection (anchor before cursor)
    /// let mode_forward = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 10),
    ///     char_selection: Some(CharSelection { anchor_offset: 5 }),
    /// };
    /// assert_eq!(mode_forward.get_selection_range(), Some((5, 10)));
    ///
    /// // Backward selection (anchor after cursor)
    /// let mode_backward = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 5),
    ///     char_selection: Some(CharSelection { anchor_offset: 10 }),
    /// };
    /// assert_eq!(mode_backward.get_selection_range(), Some((5, 10)));
    /// ```
    pub fn get_selection_range(&self) -> Option<(usize, usize)> {
        match self {
            EditorMode::Edit {
                cursor,
                char_selection: Some(sel),
            } => {
                let start = sel.anchor_offset.min(cursor.byte_offset);
                let end = sel.anchor_offset.max(cursor.byte_offset);
                Some((start, end))
            }
            _ => None,
        }
    }

    /// Clear character selection in Edit mode
    ///
    /// Sets `char_selection` to `None` if in Edit mode. No-op in other modes.
    ///
    /// # Examples
    ///
    /// ```
    /// use sinota::core::commands::types::{CharSelection, EditorMode};
    /// use sinota::core::cursor::Cursor;
    /// use sinota::core::document::BlockId;
    ///
    /// let mut mode = EditorMode::Edit {
    ///     cursor: Cursor::new(BlockId::new(), 5),
    ///     char_selection: Some(CharSelection { anchor_offset: 0 }),
    /// };
    ///
    /// assert!(mode.has_char_selection());
    /// mode.clear_char_selection();
    /// assert!(!mode.has_char_selection());
    /// ```
    pub fn clear_char_selection(&mut self) {
        if let EditorMode::Edit { char_selection, .. } = self {
            *char_selection = None;
        }
    }

    // ===== Multi-Block Selection Helpers (v0.5, Initiative 32, SEL-6) =====

    /// Check if multi-block selection is active in Select mode
    ///
    /// Returns `true` if in Select mode with an active multi-block selection, `false` otherwise.
    pub fn has_multi_block_selection(&self) -> bool {
        matches!(
            self,
            EditorMode::Select {
                multi_block_selection: Some(_),
                ..
            }
        )
    }

    /// Get the selected blocks if multi-block selection is active
    ///
    /// Returns an empty slice if not in Select mode or no multi-block selection is active.
    pub fn get_selected_blocks(&self) -> &[BlockId] {
        match self {
            EditorMode::Select {
                multi_block_selection: Some(selection),
                ..
            } => selection.selected_block_ids.as_slice(),
            _ => &[],
        }
    }

    /// Set multi-block selection in Select mode
    ///
    /// Sets the anchor and selected block list. Also updates `selected_block` to the anchor.
    pub fn set_multi_block_selection(&mut self, anchor: BlockId, blocks: Vec<BlockId>) {
        if let EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } = self
        {
            *selected_block = Some(anchor);
            *multi_block_selection = Some(MultiBlockSelection {
                anchor_block_id: anchor,
                selected_block_ids: blocks,
            });
            *table_row_selection = None;
        }
    }

    /// Clear multi-block selection in Select mode
    ///
    /// Sets `multi_block_selection` to `None` if in Select mode. No-op in other modes.
    pub fn clear_multi_block_selection(&mut self) {
        if let EditorMode::Select {
            multi_block_selection,
            table_row_selection,
            ..
        } = self
        {
            *multi_block_selection = None;
            *table_row_selection = None;
        }
    }

    pub fn table_row_selection(&self) -> Option<&TableRowSelection> {
        match self {
            EditorMode::Select {
                table_row_selection: Some(selection),
                ..
            } => Some(selection),
            _ => None,
        }
    }

    pub fn clear_table_row_selection(&mut self) {
        if let EditorMode::Select {
            table_row_selection,
            ..
        } = self
        {
            *table_row_selection = None;
        }
    }

    pub fn set_table_row_selection(&mut self, selection: TableRowSelection) {
        if let EditorMode::Select {
            multi_block_selection,
            table_row_selection,
            ..
        } = self
        {
            *multi_block_selection = None;
            *table_row_selection = Some(selection);
        }
    }

    /// Resolve the destination editor mode when the user navigates to a new
    /// view target without a stored ViewState, per spec §2.3.1 (c) — carry-over.
    ///
    /// - `Edit` source → `Edit` on `target_block` at offset `0` with no
    ///   character selection.
    /// - `Select` source → `Select` with `target_block` selected and no
    ///   multi-block or table-row selection.
    /// - `Visual` source → collapses to plain `Select` with `target_block`
    ///   selected (Visual is a Select substate; it does not carry across
    ///   navigation).
    ///
    /// Callers that must force Edit (spec §2.3.1 (b)) or force Select
    /// (spec §2.3.1 (a)) must build the destination mode directly instead
    /// of using this helper.
    pub fn carry_over_to(&self, target_block: BlockId) -> EditorMode {
        match self {
            EditorMode::Edit { .. } => EditorMode::Edit {
                cursor: crate::core::cursor::Cursor::new(target_block, 0),
                char_selection: None,
            },
            EditorMode::Select { .. } | EditorMode::Visual { .. } => EditorMode::Select {
                selected_block: Some(target_block),
                multi_block_selection: None,
                table_row_selection: None,
            },
        }
    }
}
