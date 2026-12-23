// Public API for future features
#![allow(dead_code)]

// Wrap module
//
// Responsibilities:
// - Compute visual-line wrapping for a block given wrap_width and revision
// - Provide mappings: byte_offset -> (visual_line, x) and (visual_line, x) -> byte_offset
//
// Primary spec:
// - spec/40-rendering-pipeline.md

use crate::core::cache::RenderTextVariant;
use crate::core::document::BlockId;
use crate::core::format::{DisplayMapping, ResolvedBlockRef};
#[cfg(feature = "perf")]
use crate::{perf_wrap_cache_hit, perf_wrap_cache_miss, perf_wrap_reflow};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod block_refs;
mod line_breaking;

/// A single wrapped row within a block
#[derive(Debug, Clone, PartialEq)]
pub struct WrappedRow {
    /// Starting byte offset in the block's text
    pub start_byte: usize,

    /// Ending byte offset (exclusive)
    pub end_byte: usize,
}

impl WrappedRow {
    /// Create a new wrapped row
    pub fn new(start_byte: usize, end_byte: usize) -> Self {
        WrappedRow {
            start_byte,
            end_byte,
        }
    }
}

/// Wrapped representation of a block's text
#[derive(Debug, Clone)]
pub struct WrappedBlock {
    /// The block ID
    pub block_id: BlockId,

    /// Revision of the block when wrapped
    pub revision: u64,

    /// Width used for wrapping
    pub wrap_width: usize,

    /// Columns the rows are narrower than `wrap_width`. It is not part of the
    /// cache key, so whoever reuses cached rows compares it.
    pub inset: usize,

    /// Line count of the code snippet whose decoration is part of `inset`.
    /// Whoever reuses cached rows derives the expected decoration from it.
    pub code_total_lines: Option<usize>,

    /// Hash of the display text with block references resolved and of the
    /// start and end of each reference in it; `None` for text without
    /// references. Referenced blocks change without a new revision of this
    /// one, so whoever reuses cached rows compares it.
    pub resolved_text_hash: Option<u64>,

    /// Render mode (raw vs display)
    pub render_mode: RenderMode,

    /// Snapshot of the wrapped text (for mapping calculations) — raw for focused, display for non-focused
    pub text: String,

    /// Display mapping (only present for NonFocusedDisplay)
    pub display_mapping: Option<DisplayMapping>,

    /// Block references resolved in the text the display mapping is built
    /// from, in the order of the text.
    pub resolved_refs: Vec<ResolvedBlockRef>,

    /// Visual lines (rows) after wrapping
    pub rows: Vec<WrappedRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderMode {
    FocusedRaw,
    NonFocusedDisplay,
}

#[derive(Debug, Clone)]
pub struct RenderError {
    pub block_id: BlockId,
    pub revision: u64,
    pub reason: String,
}

impl RenderError {
    pub fn new(block_id: BlockId, revision: u64, reason: impl Into<String>) -> Self {
        RenderError {
            block_id,
            revision,
            reason: reason.into(),
        }
    }
}

pub type RenderResult<T> = Result<T, RenderError>;

fn validate_wrapped_rows(
    block_id: BlockId,
    revision: u64,
    text: &str,
    rows: &[WrappedRow],
) -> RenderResult<()> {
    let mut previous_end = 0;

    for (index, row) in rows.iter().enumerate() {
        if row.start_byte > row.end_byte {
            return Err(RenderError::new(
                block_id,
                revision,
                format!(
                    "wrapped row {index} has inverted range {}..{}",
                    row.start_byte, row.end_byte
                ),
            ));
        }
        if row.start_byte > text.len() || row.end_byte > text.len() {
            return Err(RenderError::new(
                block_id,
                revision,
                format!(
                    "wrapped row {index} range {}..{} exceeds text length {}",
                    row.start_byte,
                    row.end_byte,
                    text.len()
                ),
            ));
        }
        if !text.is_char_boundary(row.start_byte) || !text.is_char_boundary(row.end_byte) {
            return Err(RenderError::new(
                block_id,
                revision,
                format!(
                    "wrapped row {index} range {}..{} is not on UTF-8 boundaries",
                    row.start_byte, row.end_byte
                ),
            ));
        }
        if index > 0 && row.start_byte < previous_end {
            return Err(RenderError::new(
                block_id,
                revision,
                format!(
                    "wrapped row {index} range {}..{} is non-monotonic after byte {previous_end}",
                    row.start_byte, row.end_byte
                ),
            ));
        }

        previous_end = row.end_byte;
    }

    Ok(())
}

impl WrappedBlock {
    /// Create a new wrapped block
    pub fn new(
        block_id: BlockId,
        revision: u64,
        wrap_width: usize,
        render_mode: RenderMode,
    ) -> Self {
        WrappedBlock {
            block_id,
            revision,
            wrap_width,
            inset: 0,
            code_total_lines: None,
            resolved_text_hash: None,
            render_mode,
            text: String::new(),
            display_mapping: None,
            resolved_refs: Vec::new(),
            rows: Vec::new(),
        }
    }

    /// Wrap the provided render text into visual lines for this block.
    pub fn from_text(
        block_id: BlockId,
        revision: u64,
        wrap_width: usize,
        render_mode: RenderMode,
        text: &str,
        display_mapping: Option<DisplayMapping>,
    ) -> RenderResult<Self> {
        #[cfg(feature = "perf")]
        perf_wrap_reflow!();
        let rows = wrap_text(text, wrap_width);
        validate_wrapped_rows(block_id, revision, text, &rows)?;
        Ok(WrappedBlock {
            block_id,
            revision,
            wrap_width,
            inset: 0,
            code_total_lines: None,
            resolved_text_hash: None,
            render_mode,
            text: text.to_string(),
            display_mapping,
            resolved_refs: Vec::new(),
            rows,
        })
    }

    /// Wrap `text` narrower by `inset` columns while keeping `wrap_width` as
    /// the cache width. Callouts, numbered items and code-block decorations
    /// reserve their columns this way, so renderer, commands and click mapping
    /// find the same cache entry.
    pub fn from_text_inset(
        block_id: BlockId,
        revision: u64,
        wrap_width: usize,
        inset: usize,
        render_mode: RenderMode,
        text: &str,
        display_mapping: Option<DisplayMapping>,
    ) -> RenderResult<Self> {
        let mut wrapped = Self::from_text(
            block_id,
            revision,
            wrap_width.saturating_sub(inset).max(1),
            render_mode,
            text,
            display_mapping,
        )?;
        wrapped.wrap_width = wrap_width;
        wrapped.inset = inset;
        Ok(wrapped)
    }

    /// Convert byte offset to (visual_line, x) position
    /// Input offset is raw offset; display mode converts via DisplayMapping.
    pub fn byte_offset_to_visual_pos(&self, raw_offset: usize) -> RenderResult<(usize, usize)> {
        let (text_offset, text_ref) = match self.render_mode {
            RenderMode::FocusedRaw => (raw_offset, self.text.as_str()),
            RenderMode::NonFocusedDisplay => {
                let mapping = self
                    .display_mapping
                    .as_ref()
                    .expect("display mapping required for display mode");
                let display_off = *mapping
                    .raw_to_display
                    .get(raw_offset)
                    .unwrap_or(&mapping.display_text.len());
                (display_off, mapping.display_text.as_str())
            }
        };

        if text_offset > text_ref.len() {
            return Err(RenderError::new(
                self.block_id,
                self.revision,
                format!("byte_offset_to_visual_pos out of range: {}", text_offset),
            ));
        }

        let text_len = text_ref.len();
        let text_bytes = text_ref.as_bytes();

        // Pick the row whose half-open byte range contains the offset.
        // Special cases:
        // - Offset at a newline byte maps to the preceding row
        // - Offset at end-of-text maps to the last row
        let mut line_idx = self.rows.len().saturating_sub(1);
        for (idx, row) in self.rows.iter().enumerate() {
            if text_offset < row.start_byte {
                continue;
            }

            if text_offset < row.end_byte {
                line_idx = idx;
                break;
            }

            if text_offset == row.end_byte {
                let is_last_row = idx + 1 == self.rows.len();
                let is_newline_byte = text_offset < text_len && text_bytes[text_offset] == b'\n';
                if is_last_row || is_newline_byte {
                    line_idx = idx;
                    break;
                }
                // Otherwise, prefer the next row that starts at this offset (soft wrap boundary)
            }
        }

        if self.rows.is_empty() {
            return Err(RenderError::new(
                self.block_id,
                self.revision,
                "no rows available for mapping",
            ));
        }

        let row = &self.rows[line_idx];
        let clamped_offset = text_offset.max(row.start_byte);
        let slice = &text_ref[row.start_byte..clamped_offset];
        let x = UnicodeWidthStr::width(slice);
        Ok((line_idx, x))
    }

    /// Convert (visual_line, x) position to raw byte offset
    pub fn visual_pos_to_byte_offset(&self, visual_line: usize, x: usize) -> RenderResult<usize> {
        if self.rows.is_empty() {
            return Err(RenderError::new(
                self.block_id,
                self.revision,
                "no rows available for visual mapping",
            ));
        }

        if visual_line >= self.rows.len() {
            return Err(RenderError::new(
                self.block_id,
                self.revision,
                format!(
                    "visual line {} out of bounds {}",
                    visual_line,
                    self.rows.len()
                ),
            ));
        }

        let row = &self.rows[visual_line];
        let text_ref = match self.render_mode {
            RenderMode::FocusedRaw => self.text.as_str(),
            RenderMode::NonFocusedDisplay => self
                .display_mapping
                .as_ref()
                .map(|m| m.display_text.as_str())
                .unwrap_or(self.text.as_str()),
        };

        let row_text = &text_ref[row.start_byte..row.end_byte];
        let mut accum_width = 0;
        for (byte_idx, grapheme) in row_text.grapheme_indices(true) {
            let g_width = UnicodeWidthStr::width(grapheme);
            if accum_width + g_width > x {
                let display_offset = row.start_byte + byte_idx;
                return self.display_to_raw(display_offset);
            }
            accum_width += g_width;
        }

        // Snap to end of row if x beyond row width
        self.display_to_raw(row.end_byte)
    }

    fn display_to_raw(&self, display_offset: usize) -> RenderResult<usize> {
        match self.render_mode {
            RenderMode::FocusedRaw => Ok(display_offset),
            RenderMode::NonFocusedDisplay => {
                let mapping = self
                    .display_mapping
                    .as_ref()
                    .expect("display mapping required for display mode");
                let fallback = mapping.display_text.len();
                Ok(mapping
                    .display_to_raw
                    .get(display_offset)
                    .copied()
                    .unwrap_or(*mapping.display_to_raw.last().unwrap_or(&fallback)))
            }
        }
    }
}

/// Cache key for wrapped blocks
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct WrapCacheKey {
    block_id: BlockId,
    wrap_width: usize,
    revision: u64,
    render_mode: RenderMode,
    freshness: u64,
    variant: RenderTextVariant,
}

impl crate::core::cache::CacheKey for WrapCacheKey {
    fn block_id(&self) -> BlockId {
        self.block_id
    }
}

const MAX_WRAP_CACHE_ENTRIES: usize = 16_384;

/// Cache for wrapped block representations
#[derive(Debug, Clone)]
pub struct WrapCache {
    cache: crate::core::cache::BlockCache<WrapCacheKey, WrappedBlock>,
}

impl WrapCache {
    /// Create a new empty wrap cache
    pub fn new() -> Self {
        WrapCache {
            cache: crate::core::cache::BlockCache::with_capacity_limit(MAX_WRAP_CACHE_ENTRIES),
        }
    }

    /// Number of cached entries (primarily for testing/diagnostics)
    pub fn len(&self) -> usize {
        self.cache.len()
    }

    /// Check if the cache is empty
    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }

    /// Get a wrapped block from cache, or None if not cached
    pub fn get(
        &self,
        block_id: BlockId,
        wrap_width: usize,
        revision: u64,
        render_mode: RenderMode,
    ) -> Option<&WrappedBlock> {
        self.get_with_freshness(
            block_id,
            wrap_width,
            revision,
            render_mode,
            0,
            RenderTextVariant::Source,
        )
    }

    /// Get a wrapped block from cache with an additional freshness
    /// discriminator and the text variant the entry was wrapped from.
    pub fn get_with_freshness(
        &self,
        block_id: BlockId,
        wrap_width: usize,
        revision: u64,
        render_mode: RenderMode,
        freshness: u64,
        variant: RenderTextVariant,
    ) -> Option<&WrappedBlock> {
        let key = WrapCacheKey {
            block_id,
            wrap_width,
            revision,
            render_mode,
            freshness,
            variant,
        };
        let hit = self.cache.get(&key);
        #[cfg(feature = "perf")]
        {
            if hit.is_some() {
                perf_wrap_cache_hit!();
            } else {
                perf_wrap_cache_miss!();
            }
        }
        hit
    }

    /// Insert a wrapped block into the cache
    pub fn insert(&mut self, wrapped: WrappedBlock) {
        self.insert_with_freshness(wrapped, 0, RenderTextVariant::Source);
    }

    /// Insert a wrapped block with an additional freshness discriminator and
    /// the text variant it was wrapped from.
    pub fn insert_with_freshness(
        &mut self,
        wrapped: WrappedBlock,
        freshness: u64,
        variant: RenderTextVariant,
    ) {
        let key = WrapCacheKey {
            block_id: wrapped.block_id,
            wrap_width: wrapped.wrap_width,
            revision: wrapped.revision,
            render_mode: wrapped.render_mode,
            freshness,
            variant,
        };
        self.cache.insert(key, wrapped);
    }

    /// Invalidate all entries for a specific block
    pub fn invalidate_block(&mut self, block_id: BlockId) {
        self.cache.invalidate_block(block_id);
    }

    /// Note a wrap-width change.
    ///
    /// Width-specific entries stay cached and are naturally bypassed because
    /// `wrap_width` is part of the cache key.
    pub fn invalidate_width_change(&mut self) {
        // No eager clear needed: width is encoded into the cache key.
    }

    /// Clear the entire cache
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Invalidate only the blocks affected by a focus change (previous and new focus).
    pub fn invalidate_focus_change(
        &mut self,
        previous_focus: Option<BlockId>,
        new_focus: Option<BlockId>,
    ) {
        if let Some(prev) = previous_focus {
            self.invalidate_block(prev);
        }
        if let Some(cur) = new_focus {
            self.invalidate_block(cur);
        }
    }

    /// Apply an invalidation set from command execution.
    ///
    /// This method interprets the invalidation hints:
    /// - `Block(id)` → invalidate that specific block's cache entries
    /// - `Viewport` → clear entire cache (structure changed)
    /// - `Layout` → keep width-keyed entries and let new-width entries populate lazily
    ///
    /// Returns the number of invalidations applied for instrumentation.
    pub fn apply_invalidations(
        &mut self,
        invalidations: &crate::core::commands::InvalidationSet,
    ) -> usize {
        use crate::core::commands::Invalidation;

        let mut count = 0;
        for inv in &invalidations.invalidations {
            match inv {
                Invalidation::Block(block_id) => {
                    self.invalidate_block(*block_id);
                    count += 1;
                }
                Invalidation::Viewport | Invalidation::Layout => {
                    if matches!(inv, Invalidation::Viewport) {
                        self.clear();
                    }
                    count += 1;
                }
            }
        }
        count
    }
}

impl Default for WrapCache {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Word-Aware Line Breaking Helpers (Initiative 22, WLB-1)
// ============================================================================

/// Check if a character is a CJK (Chinese, Japanese, Korean) character.
///
/// CJK characters can break between any two characters (no word boundaries needed).
///
/// Supported ranges:
/// - `\u{4E00}..=\u{9FFF}` — CJK Unified Ideographs
/// - `\u{3040}..=\u{309F}` — Hiragana
/// - `\u{30A0}..=\u{30FF}` — Katakana
/// - `\u{AC00}..=\u{D7AF}` — Hangul Syllables
///
/// See: spec/40-rendering-pipeline.md section 4.2a.6
fn is_cjk_char(c: char) -> bool {
    line_breaking::is_cjk_char(c)
}

/// Check if a character is a non-breaking space.
///
/// Non-breaking spaces prevent line breaks at their position.
///
/// Supported characters:
/// - `\u{00A0}` — Non-breaking space (NBSP)
/// - `\u{202F}` — Narrow no-break space (NNBSP)
/// - `\u{2060}` — Word joiner (WJ)
///
/// See: spec/40-rendering-pipeline.md section 4.2a.4
fn is_non_breaking_space(c: char) -> bool {
    line_breaking::is_non_breaking_space(c)
}

// ============================================================================
// Whitespace Handling (WLB-2)
// ============================================================================

/// Skip trailing whitespace starting from the given byte position.
///
/// Returns the byte position of the first non-whitespace character after `pos`,
/// or the end of the text if only whitespace remains.
///
/// Non-breaking spaces are NOT skipped (they are not considered whitespace for line breaking).
///
/// See: spec/40-rendering-pipeline.md section 4.2a.3
fn skip_trailing_whitespace(text: &str, pos: usize) -> usize {
    line_breaking::skip_trailing_whitespace(text, pos)
}

/// Skip leading whitespace before the given byte position without crossing a lower bound.
///
/// Returns the first byte position at or after `lower_bound` that is not part of
/// the removable whitespace immediately before `pos`.
///
/// Non-breaking spaces are NOT skipped (they are not considered whitespace for line breaking).
///
/// See: spec/40-rendering-pipeline.md section 4.2a.3
fn skip_leading_whitespace(text: &str, pos: usize, lower_bound: usize) -> usize {
    line_breaking::skip_leading_whitespace(text, pos, lower_bound)
}

// ============================================================================
// Text Wrapping
// ============================================================================

/// Wrap plain text into rows of byte ranges using word-aware line breaking.
///
/// This function implements the word-aware line breaking algorithm specified in
/// spec/40-rendering-pipeline.md section 4.2a.
///
/// Breaking strategy:
/// 1. Primary: Break at word boundaries (whitespace)
/// 2. CJK: Allow breaks between CJK characters
/// 3. Fallback: If a single word exceeds wrap_width, break at grapheme boundaries
///
/// See: spec/40-rendering-pipeline.md section 4.2a
fn wrap_text(text: &str, wrap_width: usize) -> Vec<WrappedRow> {
    line_breaking::wrap_text(text, wrap_width)
}

fn display_width(text: &str) -> usize {
    line_breaking::display_width(text)
}

/// Find the next word boundary starting from the given byte position.
///
/// This function implements word boundary detection for the word-aware line breaking algorithm.
///
/// Rules:
/// - For CJK characters: each character is its own "word" (can break between any two)
/// - For Latin text: use whitespace as word boundaries
/// - For whitespace: group consecutive whitespace together
/// - Non-breaking spaces are treated as part of the word (not whitespace)
///
/// See: spec/40-rendering-pipeline.md section 4.2a.2
fn find_word_boundary(text: &str, start: usize) -> usize {
    line_breaking::find_word_boundary(text, start)
}

#[cfg(test)]
mod tests;
