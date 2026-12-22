// Renderer module
//
// Responsibilities:
// - Collect blocks in viewport neighborhood
// - Build visual row list from wrapped blocks
// - Render to ratatui Frame with cursor placement
//
// Primary spec:
// - spec/40-rendering-pipeline.md

mod code_block;
mod helpers;
mod highlight_cache;
pub(crate) mod mermaid;
pub(crate) mod page;
mod prefix;
mod stream;
mod table;
mod task_table;
mod types;
mod viewport;

#[cfg(test)]
mod mermaid_cell_tests;

// Re-export public API (only what's used outside this module)
#[allow(unused_imports)]
pub use code_block::{
    CodeBlockDetection, CodeBlockRole, CodeBlockState, detect_code_block_state, extract_language,
};
#[allow(unused_imports)]
pub use highlight_cache::SyntaxHighlightCache;
pub use page::PageViewportWidget;
pub use prefix::BlockPrefix;

pub use stream::StreamViewportWidget;
pub(crate) use table::fit_rendered_column_widths;
#[allow(unused_imports)]
pub use table::{
    TableAlignment, TableAnalysis, TableCell, TableRow, TableRowRole, TableSegment,
    analyze_table_segments, apply_table_layout_to_mapping,
};
pub use viewport::ViewportRenderer;
pub(crate) use viewport::wrap_detail_with_spans;
// Mouse coordinate mapping helpers (MOUSE-5)
pub use helpers::{
    page_visual_row_context, page_visual_row_to_document_position, screen_to_page_visual_row_index,
    screen_to_stream_visual_row_index, stream_visual_row_context,
    stream_visual_row_to_document_position,
};

// Internal re-exports for tests (pub(crate) makes them visible to ui::tests)
// These are used via wildcard imports in test files, so the compiler doesn't see them as "used"
#[allow(unused_imports)]
pub(crate) use types::{
    DateHeaderRow, InlineImagePlacement, PageHeaderRow, PageVisualRow, QuoteRowKind, SELECTION_BG,
    StreamVisualRow, TaskTableCell, TaskTableColumns, VisualRow, VisualRowKind, VisualSpan,
};
#[allow(unused_imports)]
pub(crate) use viewport::ViewportWidget;
#[cfg(test)]
pub(crate) use viewport::{CockpitLayout, CockpitTableLayout};

// Note: ViewportRenderer, ViewportWidget, StreamViewportWidget, and PageViewportWidget
// have been moved to separate modules (viewport.rs, stream.rs, page.rs)
