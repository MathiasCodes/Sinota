// Public API for future features
#![allow(dead_code)]

// Markdown parser - Block detection and hierarchy construction
//
// Implements tolerant parsing of Markdown files with `key:: value` block properties.
//
// Key rules:
// - Lines starting with `-` + space are blocks (takes precedence)
// - Other lines are continuation lines (indentation irrelevant)
// - Indentation: tabs (preferred), 2 spaces, or 4 spaces
// - Properties: `key::` syntax (not part of block text)

use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Indentation style detected in a file
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentStyle {
    Tab,
    TwoSpaces,
    FourSpaces,
    /// Any space-based indent width not covered by the named variants (e.g. 3, 5, 6 spaces).
    Custom(usize),
}

impl IndentStyle {
    /// Get the width in characters for this indent style
    pub fn width(&self) -> usize {
        match self {
            IndentStyle::Tab => 1,
            IndentStyle::TwoSpaces => 2,
            IndentStyle::FourSpaces => 4,
            IndentStyle::Custom(n) => *n,
        }
    }

    /// Get the string representation for this indent style
    pub fn as_str(&self) -> String {
        match self {
            IndentStyle::Tab => "\t".to_string(),
            IndentStyle::TwoSpaces => "  ".to_string(),
            IndentStyle::FourSpaces => "    ".to_string(),
            IndentStyle::Custom(n) => " ".repeat(*n),
        }
    }
}

/// Result of parsing a Markdown file
#[derive(Debug)]
pub struct ParseResult {
    pub blocks: Vec<ParsedBlock>,
    pub warnings: Vec<ParseWarning>,
    /// Frontmatter lines extracted from the file (lossless)
    /// These are all lines before the first block line.
    pub frontmatter: Vec<String>,
    /// UUIDs of `id::` values that occurred more than once within the file;
    /// one entry per later occurrence that was made temporary.
    pub duplicate_ids: Vec<uuid::Uuid>,
}

/// A parsed block with metadata and hierarchy
#[derive(Debug, Clone)]
pub struct ParsedBlock {
    pub id: Uuid,
    pub text: String,
    pub indent_level: usize,
    pub properties: HashMap<String, String>,
    pub line_number: usize,
    pub children: Vec<ParsedBlock>,
    /// Whether this is a property block (frontmatter metadata)
    pub is_property: bool,
}

impl ParsedBlock {
    /// Create a new ParsedBlock with a temporary UUID
    pub fn new(text: String, indent_level: usize, line_number: usize) -> Self {
        ParsedBlock {
            id: Uuid::new_v4(),
            text,
            indent_level,
            properties: HashMap::new(),
            line_number,
            children: Vec::new(),
            is_property: false,
        }
    }
}

/// Warning generated during parsing
#[derive(Debug, Clone)]
pub struct ParseWarning {
    pub line_number: usize,
    pub message: String,
}

mod frontmatter;
mod references;
mod repairs;
pub(crate) mod structure;
use frontmatter::FrontmatterPolicy;

/// Detect the indentation style used in a file
///
/// Scans the first 10 blocks to determine consistent indentation.
/// Prefers tabs, then 2 spaces, then 4 spaces.
/// Returns Tab if inconsistent or no blocks found.
pub fn detect_indentation_width(lines: &[&str]) -> IndentStyle {
    structure::detect_indentation_width(lines)
}

/// Parse a block line and extract the text after the bullet
///
/// Returns Some(text) if the line is a block (starts with `-` + space or just `-`),
/// None otherwise.
///
/// Tolerant parsing: Accepts both `- ` (dash + space) and `-` (dash without space).
/// This handles empty blocks where users may omit the trailing space.
pub fn parse_block_line(line: &str) -> Option<String> {
    structure::parse_block_line(line)
}

/// Calculate the indentation level of a line
///
/// Tolerant: accepts tabs, 2 spaces, or 4 spaces.
/// Rounds to nearest valid level if indentation is invalid.
pub fn calculate_indent_level(line: &str, style: IndentStyle) -> usize {
    structure::calculate_indent_level(line, style)
}

/// Build a hierarchy of blocks from a flat list of blocks with indent levels
///
/// This function takes a flat list of blocks (each with an indent level) and
/// constructs a tree structure by tracking the indent stack.
///
/// Algorithm:
/// - Maintain a stack of (indent_level, path_to_block) pairs
/// - For each block:
///   - If indent increases: add as child of previous block
///   - If indent decreases: pop stack to find correct parent
///   - If indent same: add as sibling (same parent)
pub fn build_hierarchy(flat_blocks: Vec<ParsedBlock>) -> Vec<ParsedBlock> {
    structure::build_hierarchy(flat_blocks)
}

/// Parse a property line and extract key-value pair
///
/// Property lines follow the pattern: `key:: value`
/// Returns Some((key, value)) if the line is a property, None otherwise.
///
/// Examples:
/// - `id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31` → Some(("id", "7932eb1d-027d-4df5-a4eb-54b2e98bbf31"))
/// - `collapsed:: true` → Some(("collapsed", "true"))
/// - `Not a property` → None
pub fn parse_property_line(line: &str) -> Option<(String, String)> {
    structure::parse_property_line(line)
}

/// Parse lines into blocks with multi-line support
///
/// This function processes lines and builds ParsedBlock structures with:
/// - Block detection (lines starting with `-` + space)
/// - Continuation lines (lines NOT starting with `-` + space)
/// - Property parsing (lines matching `key::` pattern)
/// - Empty line preservation
///
/// Returns a flat list of blocks with indent levels (hierarchy built separately).
pub fn parse_lines_into_blocks(
    lines: &[&str],
    style: IndentStyle,
) -> (Vec<ParsedBlock>, Vec<ParseWarning>) {
    structure::parse_lines_into_blocks(lines, style, false)
}

/// Build a map of all blocks by their UUID
///
/// Recursively scans all blocks and their children, creating a map from UUID to ParsedBlock.
/// This is used for looking up blocks by their ID during repair operations.
pub fn build_block_map(blocks: &[ParsedBlock]) -> HashMap<Uuid, &ParsedBlock> {
    references::build_block_map(blocks)
}

/// Extract all block references from a ParsedBlock tree
///
/// Recursively scans all blocks and their children for ((block-id)) references.
/// Returns a set of all referenced block IDs (as UUID strings).
pub fn extract_block_references(blocks: &[ParsedBlock]) -> HashSet<String> {
    references::extract_block_references(blocks)
}

/// Parse block references from text
///
/// Extracts all ((block-id)) patterns from the text.
/// Returns a vector of block ID strings (not validated as UUIDs).
fn parse_block_refs_from_text(text: &str) -> Vec<String> {
    references::parse_block_refs_from_text(text)
}

/// Repair missing IDs in referenced blocks
///
/// This function implements the MD-E2 repair strategy:
/// - For each block reference ((block-id)), check if the referenced block exists
/// - If the block exists but has no `id::` property, assign a new permanent ID
/// - If the block doesn't exist, add a warning (orphaned reference)
///
/// Returns a vector of warnings generated during repair.
pub fn repair_missing_ids(blocks: &mut [ParsedBlock]) -> Vec<ParseWarning> {
    repairs::repair_missing_ids(blocks)
}

/// Detect and repair duplicate block IDs (MD-E3)
///
/// Scans all blocks for duplicate `id::` properties.
/// If a duplicate is found:
/// - First occurrence keeps its ID
/// - Second occurrence gets a new UUID
/// - Warning is logged with block text preview
///
/// Returns vector of warnings for duplicate IDs.
fn repair_duplicate_ids(blocks: &mut [ParsedBlock]) -> Vec<ParseWarning> {
    repairs::repair_duplicate_ids(blocks)
}

/// Parse a comma-separated property value into a list of strings
///
/// This function splits a value by commas and trims whitespace around each value.
/// Preserves `/`, `\`, and spaces within values.
///
/// Example: "project/alpha, work\ttasks, personal note" -> ["project/alpha", "work\ttasks", "personal note"]
pub fn parse_property_list(value: &str) -> Vec<String> {
    structure::parse_property_list(value)
}

/// Extract frontmatter from lines before the first block
///
/// Frontmatter consists of all lines before the first line starting with `- `
/// (bullet + space). Lines are preserved as-is (including empty/invalid lines).
///
/// Returns (frontmatter_lines, first_block_line_index)
/// - frontmatter_lines: Vec of raw lines
/// - first_block_line_index: Index of the first block line (or lines.len() if no blocks)
fn extract_frontmatter(lines: &[&str], policy: FrontmatterPolicy) -> (Vec<String>, usize) {
    frontmatter::extract_frontmatter(lines, policy)
}

/// Parse a complete Markdown file into a hierarchy of blocks
///
/// This is the main entry point for parsing Markdown files.
/// It orchestrates all parsing steps:
/// 1. Extract frontmatter (properties before first block)
/// 2. Detect indentation style
/// 3. Parse lines into flat blocks (with multi-line support)
/// 4. Build hierarchy from indent levels
/// 5. Detect and repair duplicate IDs (MD-E3)
/// 6. Repair missing IDs in referenced blocks (MD-E2)
/// 7. Handle errors and generate warnings
///
/// Returns ParseResult with root blocks, frontmatter, and any warnings.
pub fn parse_markdown_file(content: &str) -> ParseResult {
    parse_markdown_file_with_policy(content, FrontmatterPolicy::Lossless)
}

pub fn parse_markdown_file_for_normal_page(content: &str) -> ParseResult {
    parse_markdown_file_with_policy(content, FrontmatterPolicy::NormalPageConservative)
}

fn parse_markdown_file_with_policy(content: &str, policy: FrontmatterPolicy) -> ParseResult {
    let lines: Vec<&str> = content.lines().collect();

    if lines.is_empty() {
        return ParseResult {
            blocks: Vec::new(),
            warnings: Vec::new(),
            frontmatter: Vec::new(),
            duplicate_ids: Vec::new(),
        };
    }

    let (frontmatter, first_block_idx) = extract_frontmatter(&lines, policy);
    let block_lines = &lines[first_block_idx..];
    let indent_style = detect_indentation_width(block_lines);
    let suppress_first_implicit_root_warning =
        matches!(policy, FrontmatterPolicy::NormalPageConservative)
            && block_lines
                .first()
                .is_some_and(|line| line.trim_start().starts_with('#'));
    let (flat_blocks, mut warnings) = structure::parse_lines_into_blocks(
        block_lines,
        indent_style,
        suppress_first_implicit_root_warning,
    );
    let mut root_blocks = build_hierarchy(flat_blocks);

    let (duplicate_warnings, duplicate_ids) =
        repairs::repair_duplicate_ids_collect(&mut root_blocks);
    warnings.extend(duplicate_warnings);

    let repair_warnings = repair_missing_ids(&mut root_blocks);
    warnings.extend(repair_warnings);

    ParseResult {
        blocks: root_blocks,
        warnings,
        frontmatter,
        duplicate_ids,
    }
}
#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
