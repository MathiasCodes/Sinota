// Public API for future features
#![allow(dead_code)]

// Table detection and layout transformation helpers for renderer.
//
// Responsibilities:
// - Detect Markdown pipe-table segments inside one block (line-based, block-local)
// - Apply table-aware display transformation while preserving mapping roundtrips

mod mapping;
mod paint;
mod parsing;

use crate::core::config::TableConfig;
use crate::core::format::DisplayMapping;
use std::ops::Range;

pub(crate) use paint::fit_rendered_column_widths;
pub use parsing::analyze_table_segments;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlignment {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableRowRole {
    Header,
    Delimiter,
    Body,
    Border,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCell {
    /// Byte range in block text for this cell (trimmed, no surrounding spaces).
    pub byte_range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// Role of this row inside a table segment.
    pub role: TableRowRole,
    /// Byte range in block text for this logical line (without trailing newline).
    pub byte_range: Range<usize>,
    /// Cells in source order.
    pub cells: Vec<TableCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSegment {
    /// Byte range in block text covered by this table segment.
    pub byte_range: Range<usize>,
    /// Header row metadata.
    pub header: TableRow,
    /// Delimiter row metadata.
    pub delimiter: TableRow,
    /// Body rows metadata (at least one row when segment exists).
    pub body_rows: Vec<TableRow>,
    /// Per-column alignment derived from delimiter row.
    pub alignments: Vec<TableAlignment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableAnalysis {
    /// Recognized table segments in this block text.
    pub segments: Vec<TableSegment>,
}

/// Apply table-aware layout transformation to an existing display mapping.
///
/// This keeps mapping roundtrips stable by rebuilding `display_to_raw` and
/// `raw_to_display` after line-level table formatting.
pub fn apply_table_layout_to_mapping(
    raw_text: &str,
    mapping: &DisplayMapping,
    table_config: &TableConfig,
    available_width: usize,
) -> DisplayMapping {
    mapping::apply_table_layout_to_mapping(raw_text, mapping, table_config, available_width)
}
