// Public API for future features
#![allow(dead_code)]

// Inline markup parser for minimal formatting
//
// This module implements a one-pass, non-recursive parser for inline markup
// as specified in spec/60-content-formatting.md.
//
// Supported markup:
// - *italic*
// - **bold**
// - `code`
// - #highlight#
// - [[page link]]
// - ((block-id))
// - https://example.com, mailto:..., max@example.com (bare external links)
// - [text](target) (Markdown links with external URI, [[page]], or ((block-id)) targets)
//
// Detection of external links depends on the recognised link schemes, which
// callers pass explicitly as a `LinkSchemeTable`.
// - ![alt](path) (Markdown image syntax)

use crate::core::commands::InvalidationSet;
use crate::core::config::{LinkSchemeTable, LinkTargetMarkerVisibilityConfig};
use crate::core::document::BlockId;
use crate::core::query_block::QueryBlock;

/// Target of a link detected under cursor
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// Page link: [[Project Notes]] or [text]([[Project Notes]])
    PageLink(String),
    /// Block reference: ((550e8400-e29b-41d4-a716-446655440000)) or [text]((block-id))
    BlockRef(BlockId),
    /// External link with its target URI: https://example.com,
    /// mailto:max@example.com (also for a bare max@example.com) or the
    /// target of [text](external URI)
    HttpLink(String),
    /// Logseq video embed: {{video https://example.com/video}}
    Video(String),
}

/// Style for a text span
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanStyle {
    /// Plain text (no formatting)
    Plain,
    /// Italic text: *text*
    Italic,
    /// Bold text: **text**
    Bold,
    /// Combined bold + italic text: ***text***
    BoldItalic,
    /// Inline code: `code`
    Code,
    /// Highlight: #text#
    Highlight,
    /// Tag token: #tag
    Tag,
    /// Page link: [[Project Notes]] or [text]([[Project Notes]])
    PageLink,
    /// Block reference: ((block-id)) or [text]((block-id))
    BlockRef,
    /// External link (§4.4.2): https://example.com, mailto:a@example.com,
    /// a@example.com or [text](external URI)
    ExternalLink,
    /// Logseq-style video macro: {{video https://example.com}}
    VideoEmbed,
    /// Markdown image: ![alt](path)
    Image,
    /// Heading level 1-4 (block-level)
    Heading(u8),
}

/// A styled span over a byte range in the text
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Start byte offset (inclusive)
    pub start_byte: usize,
    /// End byte offset (exclusive)
    pub end_byte: usize,
    /// Style to apply to this span
    pub style: SpanStyle,
}

impl Span {
    /// Create a new span
    pub fn new(start_byte: usize, end_byte: usize, style: SpanStyle) -> Self {
        Self {
            start_byte,
            end_byte,
            style,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingInfo {
    pub level: u8,
    pub content_start: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskStatusInfo {
    pub status: TaskStatus,
    pub content_start: usize,
}

/// Fixed callout kinds (`spec/60-content-formatting.md` §3.4B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// Callout marker detected at block start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalloutInfo {
    pub kind: CalloutKind,
    /// Byte offset where the content starts (after `<KEYWORD>: `)
    pub content_start: usize,
}

/// Cached parse result for a block at a specific revision
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedBlock {
    /// Block the spans belong to
    pub block_id: BlockId,
    /// Revision when the spans were generated
    pub revision: u64,
    /// Optional heading information
    pub heading: Option<HeadingInfo>,
    /// Optional task status information (`TODO `, `DOING `, `DONE ` at block start)
    pub task_status: Option<TaskStatusInfo>,
    /// Optional callout marker (`NOTE: `, `TIP: `, ... at block start)
    pub callout: Option<CalloutInfo>,
    /// True when the full block text is exactly `---`
    pub horizontal_rule: bool,
    /// Query block metadata when the block uses the recognized `{{query ...}}` container
    pub query_block: Option<QueryBlock>,
    /// Parsed inline spans (heading metadata is stored separately)
    pub spans: Vec<Span>,
}

impl ParsedBlock {
    pub fn new(
        block_id: BlockId,
        revision: u64,
        heading: Option<HeadingInfo>,
        spans: Vec<Span>,
    ) -> Self {
        Self {
            block_id,
            revision,
            heading,
            task_status: None,
            callout: None,
            horizontal_rule: false,
            query_block: None,
            spans,
        }
    }
}

/// Cache key for formatted spans
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FormatCacheKey {
    block_id: BlockId,
    revision: u64,
    variant: crate::core::cache::RenderTextVariant,
}

impl crate::core::cache::CacheKey for FormatCacheKey {
    fn block_id(&self) -> BlockId {
        self.block_id
    }
}

/// Cache for inline markup parsing keyed by (block_id, revision)
///
/// The recognised link schemes are not part of the key: the configuration is
/// read once at startup and fixed for the whole run, so every parse in one
/// cache uses the same `LinkSchemeTable`.
#[derive(Debug, Default)]
pub struct FormatCache {
    cache: crate::core::cache::BlockCache<FormatCacheKey, ParsedBlock>,
    time_tracking: std::collections::HashMap<BlockId, (u64, TimeTracking)>,
    #[cfg(test)]
    time_tracking_parse_count: usize,
    #[cfg(test)]
    time_tracking_source_conversion_count: usize,
    #[cfg(test)]
    time_tracking_cache_maintenance_steps: usize,
}

impl FormatCache {
    /// Create an empty cache
    pub fn new() -> Self {
        Self {
            cache: crate::core::cache::BlockCache::new(),
            time_tracking: std::collections::HashMap::new(),
            #[cfg(test)]
            time_tracking_parse_count: 0,
            #[cfg(test)]
            time_tracking_source_conversion_count: 0,
            #[cfg(test)]
            time_tracking_cache_maintenance_steps: 0,
        }
    }

    /// Parse and cache read-only time metadata by source identity and revision.
    pub fn get_or_parse_time_tracking(
        &mut self,
        block_id: BlockId,
        revision: u64,
        source_text: impl FnOnce() -> String,
    ) -> TimeTracking {
        let cached = self.time_tracking.get(&block_id);
        #[cfg(test)]
        {
            self.time_tracking_cache_maintenance_steps += 1;
        }
        if let Some((cached_revision, tracking)) = cached
            && *cached_revision == revision
        {
            return tracking.clone();
        }

        let text = source_text();
        #[cfg(test)]
        {
            self.time_tracking_source_conversion_count += 1;
            self.time_tracking_parse_count += 1;
            self.time_tracking_cache_maintenance_steps += 1;
        }
        let tracking = TimeTracking::parse(&text);
        self.time_tracking
            .insert(block_id, (revision, tracking.clone()));
        tracking
    }

    #[cfg(test)]
    pub fn time_tracking_parse_count(&self) -> usize {
        self.time_tracking_parse_count
    }

    #[cfg(test)]
    pub fn time_tracking_source_conversion_count(&self) -> usize {
        self.time_tracking_source_conversion_count
    }

    #[cfg(test)]
    pub fn time_tracking_cache_maintenance_steps(&self) -> usize {
        self.time_tracking_cache_maintenance_steps
    }

    /// Get cached spans if present
    pub fn get(&self, block_id: BlockId, revision: u64) -> Option<&ParsedBlock> {
        let key = FormatCacheKey {
            block_id,
            revision,
            variant: crate::core::cache::RenderTextVariant::Source,
        };
        self.cache.get(&key)
    }

    /// Get cached spans or parse and insert when missing.
    ///
    /// On a new revision, stale entries for the block are removed to keep the cache
    /// aligned with the latest block text.
    pub fn get_or_parse(
        &mut self,
        block_id: BlockId,
        revision: u64,
        text: &str,
        schemes: &LinkSchemeTable,
    ) -> &ParsedBlock {
        self.get_or_parse_variant(
            block_id,
            revision,
            crate::core::cache::RenderTextVariant::Source,
            text,
            schemes,
        )
    }

    /// Like [`Self::get_or_parse`], for the given presentation variant of the
    /// block text. Entries of other variants at the same revision are kept.
    pub fn get_or_parse_variant(
        &mut self,
        block_id: BlockId,
        revision: u64,
        variant: crate::core::cache::RenderTextVariant,
        text: &str,
        schemes: &LinkSchemeTable,
    ) -> &ParsedBlock {
        let key = FormatCacheKey {
            block_id,
            revision,
            variant,
        };

        if !self.cache.contains_key(&key) {
            // Drop stale revisions for this block to enforce (block_id, revision) freshness
            self.cache
                .retain(|cached| cached.block_id != block_id || cached.revision == revision);

            let parsed = parse_block_format(block_id, revision, text, schemes);
            self.cache.insert(key.clone(), parsed);
        }

        self.cache.get(&key).expect("cache entry must exist")
    }

    /// Remove all cached entries for a block
    pub fn invalidate_block(&mut self, block_id: BlockId) {
        self.cache.invalidate_block(block_id);
        self.time_tracking.remove(&block_id);
    }

    /// Clear the entire cache
    pub fn clear(&mut self) {
        self.cache.clear();
        self.time_tracking.clear();
    }

    /// Apply an invalidation set (typically from command execution).
    /// Currently responds to `Invalidation::Block` by removing cached spans
    /// for the affected block, ensuring stale parses are not reused after
    /// text mutations.
    pub fn apply_invalidations(&mut self, invalidations: &InvalidationSet) {
        for inv in &invalidations.invalidations {
            if let crate::core::commands::Invalidation::Block(block_id) = inv {
                self.invalidate_block(*block_id);
            }
        }
    }
}

mod block_analysis;
mod display_mapping;
mod external_link;
mod inline;
mod list_numbering;
mod markdown_link;
mod task_metadata;
mod time_tracking;

#[allow(unused_imports)]
pub use list_numbering::{
    NUMBERING_LINE, add_numbering_line, effective_numbering_line, end_before_numbering_line,
    list_property_line, number_marker_width, number_prefix, number_prefix_width,
    numbering_line_range, remove_numbering_lines, text_to_merge_into, without_numbering_line,
};
#[allow(unused_imports)]
pub use task_metadata::{
    DueDateSyntax, ParsedTaskMetadata, TaskMetadataError, TaskPriority, parse_task_metadata,
};
#[allow(unused_imports)]
pub use time_tracking::{
    RoundedDuration, TimeInterval, TimeTracking, TimeTrackingError, TimeTrackingState,
};

/// Parse a block for heading + inline markup and return ParsedBlock
pub fn parse_block_format(
    block_id: BlockId,
    revision: u64,
    text: &str,
    schemes: &LinkSchemeTable,
) -> ParsedBlock {
    let heading = detect_heading(text);
    let task_status = detect_task_status(text);
    let horizontal_rule = detect_horizontal_rule(text);
    let query_block = crate::core::query_block::analyze_query_block(text);
    let spans = parse_inline_markup(text, schemes);
    let mut parsed = ParsedBlock::new(block_id, revision, heading, spans);
    parsed.task_status = task_status;
    parsed.callout = detect_callout(text);
    parsed.horizontal_rule = horizontal_rule;
    parsed.query_block = query_block;
    parsed
}

/// Detect heading markers at start of block; returns level and content start
pub fn detect_heading(text: &str) -> Option<HeadingInfo> {
    block_analysis::detect_heading(text)
}

/// Detect task status keyword at start of block.
///
/// Recognized prefixes:
/// - `TODO `
/// - `DOING `
/// - `DONE `
pub fn detect_task_status(text: &str) -> Option<TaskStatusInfo> {
    block_analysis::detect_task_status(text)
}

/// Detect a callout marker at block start.
///
/// Recognized prefixes: `NOTE: `, `TIP: `, `IMPORTANT: `, `WARNING: `,
/// `CAUTION: ` (exact, uppercase, at byte offset 0).
pub fn detect_callout(text: &str) -> Option<CalloutInfo> {
    block_analysis::detect_callout(text)
}

/// Detect exact horizontal rule marker.
///
/// Returns true only when the entire block is exactly `---`.
pub fn detect_horizontal_rule(text: &str) -> bool {
    block_analysis::detect_horizontal_rule(text)
}

/// Parse inline markup spans in a single block of text.
///
/// This parser is tolerant: if closing markers are missing, text is left plain.
/// Markers are returned as part of each span range.
///
/// Supported styles:
/// - `*italic*`
/// - `**bold**`
/// - `` `code` ``
/// - `#highlight#`
/// - `#tag`
/// - `[[Page Name]]`
/// - `((block-id))`
/// - bare external links (`https://...`, `mailto:...`, `max@example.com`, ...)
/// - `[text](external URI)`
/// - `[text]([[Page Name]])`
/// - `[text](((block-id)))`
/// - `![alt](path)`
///
/// # Examples
/// ```
/// use sinota::core::config::LinkSchemeTable;
/// use sinota::core::format::{parse_inline_markup, SpanStyle};
///
/// let text = "See **bold** and *italic*";
/// let spans = parse_inline_markup(text, &LinkSchemeTable::default());
/// assert_eq!(spans.len(), 2);
/// assert_eq!(spans[0].style, SpanStyle::Bold);
/// assert_eq!(spans[1].style, SpanStyle::Italic);
/// ```
pub fn parse_inline_markup(text: &str, schemes: &LinkSchemeTable) -> Vec<Span> {
    inline::parse_inline_markup(text, schemes)
}

/// Extract canonical lowercase tag key from a tag span.
///
/// Returns `None` when the span is not a tag or has invalid bounds.
pub fn extract_tag_key(text: &str, span: &Span) -> Option<String> {
    inline::extract_tag_key(text, span)
}

/// Detect link target under cursor.
///
/// Returns `Some(LinkTarget)` when cursor is inside a link span,
/// otherwise returns `None`.
///
/// Priority when overlapping syntax is possible:
/// 1. Markdown target type (`[text](...)`)
/// 2. Block reference
/// 3. Page link
/// 4. External link
///
/// # Examples
/// ```
/// use sinota::core::config::LinkSchemeTable;
/// use sinota::core::format::{detect_link_at_cursor, LinkTarget};
///
/// let text = "See [[Project Notes]]";
/// let link = detect_link_at_cursor(text, 8, &LinkSchemeTable::default());
/// assert!(matches!(link, Some(LinkTarget::PageLink(_))));
/// ```
pub fn detect_link_at_cursor(
    text: &str,
    cursor_offset: usize,
    schemes: &LinkSchemeTable,
) -> Option<LinkTarget> {
    inline::detect_link_at_cursor(text, cursor_offset, schemes)
}

/// Find first link in a block of text in reading order.
///
/// Uses the same link parsing logic as `detect_link_at_cursor`.
/// Priority for first encountered link is:
/// 1. Block reference
/// 2. Page link
/// 3. External link (lowest priority)
///
/// # Examples
/// ```
/// use sinota::core::config::LinkSchemeTable;
/// use sinota::core::format::{find_first_link_in_block, LinkTarget};
///
/// let text = "See [[Page A]] and [docs](https://example.com)";
/// let link = find_first_link_in_block(text, &LinkSchemeTable::default());
/// assert!(matches!(link, Some(LinkTarget::PageLink(_))));
/// ```
pub fn find_first_link_in_block(text: &str, schemes: &LinkSchemeTable) -> Option<LinkTarget> {
    inline::find_first_link_in_block(text, schemes)
}

/// Find all links in a block of text in ascending byte-offset order.
///
/// Links are returned in the same logical order as rendered/parsed content.
pub fn find_links_in_block(text: &str, schemes: &LinkSchemeTable) -> Vec<LinkTarget> {
    inline::find_links_in_block(text, schemes)
}

/// Target URI when `text` is exactly one bare external link and nothing else
/// (`spec/70-clipboard-integration.md` §5.1); `mailto:` followed by the
/// address for a bare e-mail address. Detection uses the same rules and
/// scheme table as rendering. Callers trim surrounding whitespace.
pub fn single_bare_external_link_target(text: &str, schemes: &LinkSchemeTable) -> Option<String> {
    inline::single_bare_external_link_target(text, schemes)
}

/// Find Markdown image targets (`![alt](path)`) in a block.
pub fn find_markdown_image_targets_in_block(text: &str, schemes: &LinkSchemeTable) -> Vec<String> {
    parse_inline_markup(text, schemes)
        .into_iter()
        .filter(|span| span.style == SpanStyle::Image)
        .filter_map(|span| inline::extract_markdown_image_target(text, &span))
        .collect()
}

/// Find the rendered labels for all links in a block in ascending byte-offset order.
///
/// For Markdown links, this returns the visible display text from `[...]`.
/// If the label is empty (`[](target)`), it falls back to the rendered target text.
pub fn find_link_labels_in_block(text: &str, schemes: &LinkSchemeTable) -> Vec<String> {
    inline::find_link_labels_in_block(text, schemes)
}

/// Mapping between raw text and display text when markers are hidden (non-focused blocks)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayMapping {
    pub display_text: String,
    pub display_to_raw: Vec<usize>,
    pub raw_to_display: Vec<usize>,
    pub display_spans: Vec<DisplaySpan>,
    pub display_images: Vec<DisplayImage>,
}

/// Span over display coordinates
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySpan {
    pub start: usize,
    pub end: usize,
    pub style: SpanStyle,
}

impl DisplaySpan {
    pub fn new(start: usize, end: usize, style: SpanStyle) -> Self {
        Self { start, end, style }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayImage {
    pub start: usize,
    pub end: usize,
    pub target: String,
}

impl DisplayImage {
    pub fn new(start: usize, end: usize, target: String) -> Self {
        Self { start, end, target }
    }
}

/// Information about a resolved block reference
#[derive(Debug, Clone)]
pub struct ResolvedBlockRef {
    /// Start position in the source text before resolution.
    pub source_start: usize,
    /// End position in the source text before resolution.
    pub source_end: usize,
    /// Start position in the resolved text
    pub start: usize,
    /// End position in the resolved text
    pub end: usize,
}

/// Resolve block references in text
///
/// Replaces `((block-id))` with the referenced block's text.
/// If block is not found, replaces with `[Block not found]`.
///
/// Returns the resolved text and a list of resolved block reference positions.
/// This function is called before parsing for non-focused blocks.
pub fn resolve_block_refs_in_text<F>(text: &str, resolver: F) -> (String, Vec<ResolvedBlockRef>)
where
    F: Fn(&BlockId) -> Option<String>,
{
    resolve_block_refs_in_text_with_visibility(
        text,
        resolver,
        &LinkTargetMarkerVisibilityConfig::default(),
    )
}

/// Resolve block references in text with configurable marker visibility.
pub fn resolve_block_refs_in_text_with_visibility<F>(
    text: &str,
    resolver: F,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> (String, Vec<ResolvedBlockRef>)
where
    F: Fn(&BlockId) -> Option<String>,
{
    display_mapping::resolve_block_refs_in_text(text, resolver, marker_visibility.block_ref)
}

/// Build DisplayMapping from raw text and parsed block (markers hidden)
///
/// If `resolved_refs` is provided, adds BlockRef spans for the resolved block references.
/// If `show_link_symbols` is true, external links are prefixed with the
/// built-in scheme symbol (`spec/60-content-formatting.md` §4.4.2) plus a
/// trailing space; otherwise no scheme symbols are inserted.
pub fn build_display_mapping(
    raw_text: &str,
    parsed: &ParsedBlock,
    resolved_refs: Option<&[ResolvedBlockRef]>,
    show_link_symbols: bool,
) -> DisplayMapping {
    build_display_mapping_with_video_symbol(raw_text, parsed, resolved_refs, show_link_symbols, "▶")
}

/// Build DisplayMapping from raw text and parsed block (markers hidden)
///
/// Same as `build_display_mapping`, but takes the scheme symbols from
/// `link_schemes` and allows configuring the symbol shown for video links and
/// Logseq-style `{{video ...}}` macros in non-focused mode.
pub fn build_display_mapping_with_symbols(
    raw_text: &str,
    parsed: &ParsedBlock,
    resolved_refs: Option<&[ResolvedBlockRef]>,
    link_schemes: &LinkSchemeTable,
    video_embed_symbol: &str,
) -> DisplayMapping {
    build_display_mapping_with_options(
        raw_text,
        parsed,
        resolved_refs,
        link_schemes,
        video_embed_symbol,
        &LinkTargetMarkerVisibilityConfig::default(),
    )
}

/// Build DisplayMapping from raw text and parsed block (markers hidden by
/// default, except where overridden by marker visibility config).
pub fn build_display_mapping_with_options(
    raw_text: &str,
    parsed: &ParsedBlock,
    resolved_refs: Option<&[ResolvedBlockRef]>,
    link_schemes: &LinkSchemeTable,
    video_embed_symbol: &str,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> DisplayMapping {
    display_mapping::build_display_mapping(
        raw_text,
        parsed,
        resolved_refs,
        Some(link_schemes),
        video_embed_symbol,
        marker_visibility,
    )
}

/// Build DisplayMapping from raw text and parsed block (markers hidden)
///
/// Same as `build_display_mapping`, but allows configuring the symbol shown for
/// video links and Logseq-style `{{video ...}}` macros in non-focused mode.
pub fn build_display_mapping_with_video_symbol(
    raw_text: &str,
    parsed: &ParsedBlock,
    resolved_refs: Option<&[ResolvedBlockRef]>,
    show_link_symbols: bool,
    video_embed_symbol: &str,
) -> DisplayMapping {
    display_mapping::build_display_mapping(
        raw_text,
        parsed,
        resolved_refs,
        show_link_symbols.then(LinkSchemeTable::built_in),
        video_embed_symbol,
        &LinkTargetMarkerVisibilityConfig::default(),
    )
}

#[cfg(test)]
mod tests;
