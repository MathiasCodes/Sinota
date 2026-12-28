// Public API for future features
#![allow(dead_code)]

//! Markdown Serializer
//!
//! Converts block hierarchy to Markdown format with normalization.
//!
//! Phase MD-B: Markdown Serializer (Headless)
//! - MD-B1: Block tree traversal (depth-first)
//! - MD-B2: Block formatting (bullets, tabs, continuation lines)
//! - MD-B3: Property serialization (permanent IDs only)
//! - MD-B4: File writing with buffering

use crate::core::markdown::parser::ParsedBlock;
use crate::core::markdown::parser::structure::{parse_block_line, update_fenced_code_state};
use std::collections::HashMap;

/// Serialized block with formatting information
#[derive(Debug, Clone, PartialEq)]
pub struct SerializedBlock {
    /// Block text (first line only, without bullet)
    pub text: String,
    /// Indentation level (0 = root)
    pub indent_level: usize,
    /// Properties to serialize (e.g., id::)
    pub properties: HashMap<String, String>,
    /// Continuation lines (for multi-line blocks)
    pub continuation_lines: Vec<String>,
    /// Whether this is a property block (frontmatter metadata)
    pub is_property: bool,
}

impl SerializedBlock {
    /// Create a new serialized block
    pub fn new(text: String, indent_level: usize) -> Self {
        Self {
            text,
            indent_level,
            properties: HashMap::new(),
            continuation_lines: Vec::new(),
            is_property: false,
        }
    }
}

/// Traverse block tree in depth-first order
///
/// This function walks the block hierarchy and generates a flat list
/// of SerializedBlock structs in the correct order for serialization.
///
/// Traversal order:
/// 1. Process current block
/// 2. Process children recursively (depth-first)
/// 3. Process siblings
///
/// Returns a flat list of blocks with indentation levels.
pub fn traverse_blocks(blocks: &[ParsedBlock]) -> Vec<SerializedBlock> {
    let mut result = Vec::new();
    traverse_blocks_recursive(blocks, 0, &mut result);
    result
}

/// Recursive helper for depth-first traversal
fn traverse_blocks_recursive(
    blocks: &[ParsedBlock],
    indent_level: usize,
    result: &mut Vec<SerializedBlock>,
) {
    for block in blocks {
        // Split block text into first line and continuation lines
        let lines: Vec<&str> = block.text.split('\n').collect();
        let first_line = lines.first().map(|s| s.to_string()).unwrap_or_default();
        let continuation_lines: Vec<String> = lines.iter().skip(1).map(|s| s.to_string()).collect();

        // Create serialized block
        let mut serialized = SerializedBlock::new(first_line, indent_level);
        serialized.continuation_lines = continuation_lines;
        serialized.is_property = block.is_property;

        // Copy properties from parsed block
        // Note: Only properties with values are copied (e.g., id::)
        // Temporary IDs are not in the properties HashMap, so they won't be serialized
        serialized.properties = block.properties.clone();

        result.push(serialized);

        // Recursively process children
        if !block.children.is_empty() {
            traverse_blocks_recursive(&block.children, indent_level + 1, result);
        }
    }
}

/// Format a serialized block as Markdown
///
/// This function converts a SerializedBlock into Markdown format with normalization:
/// - Property blocks: written as `key:: value` (no bullet point)
/// - Content blocks: always use `-` bullet with single space
/// - Always uses 4 spaces per indentation level for blocks
/// - Properties written after the block text, or before its first `- ` line outside
///   a snippet, with block indentation + 2 spaces
/// - Continuation lines indented with block indentation + 2 spaces
/// - Empty lines within block text written as blank lines with block indentation + 2 spaces
/// - An open fenced snippet is closed after the last text line
/// - Line endings normalized to `\n` (LF)
///
/// Property order:
/// - `id::` first (if present)
/// - Other properties alphabetically
///
/// Returns a vector of lines (without trailing newlines).
pub fn format_block(block: &SerializedBlock) -> Vec<String> {
    let mut lines = Vec::new();

    // Generate indentation for the block (4 spaces per level)
    let block_indent = "    ".repeat(block.indent_level);

    // Continuation line indentation: block indentation + 2 spaces
    let continuation_indent = format!("{}  ", block_indent);

    // First line: property blocks have no bullet, content blocks have bullet
    let first_line = if block.is_property {
        // Property block: just the text (e.g., "tags:: project, work")
        format!("{}{}", block_indent, block.text)
    } else {
        // Content block: indentation + bullet + space + text
        format!("{}- {}", block_indent, block.text)
    };
    lines.push(first_line);

    // Continuation lines: block indentation + 2 spaces
    for continuation in &block.continuation_lines {
        if continuation.is_empty() {
            // Empty line: block indentation + 2 spaces
            lines.push(continuation_indent.clone());
        } else {
            // Non-empty continuation line: block indentation + 2 spaces + text
            lines.push(format!("{}{}", continuation_indent, continuation));
        }
    }

    // While a snippet is open, the reader takes all following blocks as its code
    // content, so the written file closes it (spec/95-persistence.md §9.4).
    // Page properties are read without fence rules.
    let continuations = block.continuation_lines.iter().map(String::as_str);
    if leaves_fence_open(&block.text, continuations) && !block.is_property {
        lines.push(format!("{}```", continuation_indent));
    }

    // Metadata follows the text the reader assigns to this block, so that
    // metadata-shaped text cannot override it. A `- ` line starts a new block,
    // which would take over metadata written behind it (§9.3).
    let metadata: Vec<String> = ["id", "collapsed"]
        .iter()
        .filter_map(|key| {
            let value = block.properties.get(*key)?;
            Some(format!("{}{}:: {}", continuation_indent, key, value))
        })
        .collect();
    let position = if block.is_property {
        None
    } else {
        first_new_block_line(&block.text, &block.continuation_lines)
    };
    // `lines` starts with the first line, which is not a continuation line.
    let position = position.map_or(lines.len(), |index| index + 1);
    lines.splice(position..position, metadata);

    lines
}

/// Position of the first of the continuation lines which the reader takes as
/// the start of a new block.
fn first_new_block_line(first_line: &str, continuation_lines: &[String]) -> Option<usize> {
    let mut open = update_fenced_code_state(false, first_line);
    for (index, line) in continuation_lines.iter().enumerate() {
        if !open && parse_block_line(line).is_some() {
            return Some(index);
        }
        open = update_fenced_code_state(open, line);
    }
    None
}

/// Whether the text of a block, given as its first and further lines, leaves a
/// fenced snippet open once written. Outside a snippet the reader takes a `- `
/// continuation line as a new block, so a fence can follow the bullet.
pub fn leaves_fence_open<'a>(
    first_line: &str,
    continuation_lines: impl IntoIterator<Item = &'a str>,
) -> bool {
    continuation_lines.into_iter().fold(
        update_fenced_code_state(false, first_line),
        |open, line| match parse_block_line(line) {
            Some(block_text) if !open => update_fenced_code_state(false, &block_text),
            _ => update_fenced_code_state(open, line),
        },
    )
}

/// Whether `line` opens or closes a fenced snippet
/// (`spec/60-content-formatting.md` §3.4.2).
pub fn is_fence_line(line: &str) -> bool {
    update_fenced_code_state(false, line)
}

/// Format multiple blocks as Markdown
///
/// Convenience function to format a list of blocks.
/// Returns a vector of lines (without trailing newlines).
pub fn format_blocks(blocks: &[SerializedBlock]) -> Vec<String> {
    let mut lines = Vec::new();
    for block in blocks {
        lines.extend(format_block(block));
    }
    lines
}

/// Serialize parsed blocks to Markdown string
///
/// This is the main entry point for serialization.
/// It orchestrates all serialization steps:
/// 1. Traverse block hierarchy (depth-first)
/// 2. Format blocks as Markdown
/// 3. Insert blank line between properties and content blocks
/// 4. Join lines with newlines
/// 5. Add final newline at end
///
/// REFACTOR-07: Properties are now stored as special blocks and serialized
/// as part of the block hierarchy.
///
/// Returns a complete Markdown document as a string.
pub fn serialize_to_markdown(blocks: &[ParsedBlock]) -> String {
    let mut lines = Vec::new();

    // Traverse blocks in depth-first order
    let serialized = traverse_blocks(blocks);

    // Format each block as Markdown, inserting blank line between properties and content
    let mut last_was_property = false;
    for (i, block) in serialized.iter().enumerate() {
        // Insert blank line between last property block and first content block
        if i > 0 && last_was_property && !block.is_property {
            lines.push(String::new());
        }

        lines.extend(format_block(block));
        last_was_property = block.is_property;
    }

    // Join lines with newlines and add final newline
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}

// REFACTOR-07: serialize_frontmatter() function removed
// Properties are now stored as special blocks and serialized as part of the block hierarchy
// The frontmatter serialization is now handled in persistence.rs

/// Write parsed blocks to a Markdown file
///
/// Uses buffered I/O for performance.
/// Ensures final newline at end of file.
///
/// Returns Ok(()) on success, or an I/O error.
pub fn write_markdown_file(blocks: &[ParsedBlock], path: &std::path::Path) -> std::io::Result<()> {
    use std::fs::File;
    use std::io::{BufWriter, Write};

    // Serialize to string
    let content = serialize_to_markdown(blocks);

    // Write to file with buffering
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    writer.write_all(content.as_bytes())?;
    writer.flush()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_traverse_blocks_empty() {
        let blocks: Vec<ParsedBlock> = Vec::new();
        let result = traverse_blocks(&blocks);
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_traverse_blocks_single_root() {
        let block = ParsedBlock::new("Root block".to_string(), 0, 1);
        let blocks = vec![block];

        let result = traverse_blocks(&blocks);

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "Root block");
        assert_eq!(result[0].indent_level, 0);
    }

    #[test]
    fn test_traverse_blocks_with_children() {
        let mut root = ParsedBlock::new("Root".to_string(), 0, 1);
        root.children
            .push(ParsedBlock::new("Child 1".to_string(), 1, 2));
        root.children
            .push(ParsedBlock::new("Child 2".to_string(), 1, 3));

        let blocks = vec![root];
        let result = traverse_blocks(&blocks);

        assert_eq!(result.len(), 3);
        assert_eq!(result[0].text, "Root");
        assert_eq!(result[0].indent_level, 0);
        assert_eq!(result[1].text, "Child 1");
        assert_eq!(result[1].indent_level, 1);
        assert_eq!(result[2].text, "Child 2");
        assert_eq!(result[2].indent_level, 1);
    }

    #[test]
    fn test_traverse_blocks_depth_first_order() {
        let mut root1 = ParsedBlock::new("Root 1".to_string(), 0, 1);
        let mut child1_1 = ParsedBlock::new("Child 1.1".to_string(), 1, 2);
        child1_1
            .children
            .push(ParsedBlock::new("Grandchild 1.1.1".to_string(), 2, 3));
        root1.children.push(child1_1);
        root1
            .children
            .push(ParsedBlock::new("Child 1.2".to_string(), 1, 4));

        let mut root2 = ParsedBlock::new("Root 2".to_string(), 0, 5);
        root2
            .children
            .push(ParsedBlock::new("Child 2.1".to_string(), 1, 6));

        let blocks = vec![root1, root2];
        let result = traverse_blocks(&blocks);

        assert_eq!(result.len(), 6);
        assert_eq!(result[0].text, "Root 1");
        assert_eq!(result[0].indent_level, 0);
        assert_eq!(result[1].text, "Child 1.1");
        assert_eq!(result[1].indent_level, 1);
        assert_eq!(result[2].text, "Grandchild 1.1.1");
        assert_eq!(result[2].indent_level, 2);
        assert_eq!(result[3].text, "Child 1.2");
        assert_eq!(result[3].indent_level, 1);
        assert_eq!(result[4].text, "Root 2");
        assert_eq!(result[4].indent_level, 0);
        assert_eq!(result[5].text, "Child 2.1");
        assert_eq!(result[5].indent_level, 1);
    }

    // MD-B2: Block Formatting Tests

    #[test]
    fn test_format_block_simple() {
        let block = SerializedBlock::new("Simple block".to_string(), 0);
        let lines = format_block(&block);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "- Simple block");
    }

    #[test]
    fn test_format_block_with_indentation() {
        let block = SerializedBlock::new("Indented block".to_string(), 2);
        let lines = format_block(&block);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "        - Indented block"); // 2 levels * 4 spaces = 8 spaces
    }

    #[test]
    fn test_format_block_with_continuation_lines() {
        let mut block = SerializedBlock::new("First line".to_string(), 0);
        block.continuation_lines.push("Second line".to_string());
        block.continuation_lines.push("Third line".to_string());

        let lines = format_block(&block);

        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "- First line");
        assert_eq!(lines[1], "  Second line"); // Root level: 0 tabs + 2 spaces
        assert_eq!(lines[2], "  Third line");
    }

    #[test]
    fn test_format_block_with_empty_continuation_line() {
        let mut block = SerializedBlock::new("First line".to_string(), 0);
        block.continuation_lines.push("Second line".to_string());
        block.continuation_lines.push("".to_string());
        block.continuation_lines.push("Fourth line".to_string());

        let lines = format_block(&block);

        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "- First line");
        assert_eq!(lines[1], "  Second line"); // Root level: 0 tabs + 2 spaces
        assert_eq!(lines[2], "  "); // Empty line: 0 tabs + 2 spaces
        assert_eq!(lines[3], "  Fourth line");
    }

    #[test]
    fn test_format_block_indented_with_continuation() {
        let mut block = SerializedBlock::new("Parent block".to_string(), 1);
        block.continuation_lines.push("Continuation".to_string());

        let lines = format_block(&block);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "    - Parent block"); // Level 1: 4 spaces
        assert_eq!(lines[1], "      Continuation"); // Level 1: 4 spaces + 2 spaces
    }

    #[test]
    fn test_format_blocks_multiple() {
        let block1 = SerializedBlock::new("Block 1".to_string(), 0);
        let mut block2 = SerializedBlock::new("Block 2".to_string(), 1);
        block2.continuation_lines.push("Continuation".to_string());

        let blocks = vec![block1, block2];
        let lines = format_blocks(&blocks);

        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "- Block 1");
        assert_eq!(lines[1], "    - Block 2"); // Level 1: 4 spaces
        assert_eq!(lines[2], "      Continuation"); // Level 1: 4 spaces + 2 spaces
    }

    #[test]
    fn test_format_block_empty_text() {
        let block = SerializedBlock::new("".to_string(), 0);
        let lines = format_block(&block);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "- ");
    }

    // MD-B3: Property Serialization Tests

    #[test]
    fn test_format_block_with_id_property() {
        let mut block = SerializedBlock::new("Block with ID".to_string(), 0);
        block.properties.insert(
            "id".to_string(),
            "7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string(),
        );

        let lines = format_block(&block);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "- Block with ID");
        assert_eq!(lines[1], "  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31");
    }

    #[test]
    fn test_format_block_with_multiple_properties() {
        let mut block = SerializedBlock::new("Block with properties".to_string(), 0);
        block
            .properties
            .insert("id".to_string(), "abc-123".to_string());
        block
            .properties
            .insert("collapsed".to_string(), "true".to_string());
        let lines = format_block(&block);

        // Metadata order is id:: then collapsed::, after block text.
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "- Block with properties");
        assert_eq!(lines[1], "  id:: abc-123");
        assert_eq!(lines[2], "  collapsed:: true");
    }

    #[test]
    fn test_format_block_text_before_properties() {
        let mut block = SerializedBlock::new("First line".to_string(), 0);
        block
            .properties
            .insert("id".to_string(), "xyz-789".to_string());
        block.continuation_lines.push("Second line".to_string());

        let lines = format_block(&block);

        // Metadata comes after the block's continuation text.
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "- First line");
        assert_eq!(lines[1], "  Second line");
        assert_eq!(lines[2], "  id:: xyz-789"); // Root level: 0 tabs + 2 spaces
    }

    #[test]
    fn test_format_block_no_properties() {
        let block = SerializedBlock::new("Block without properties".to_string(), 0);

        let lines = format_block(&block);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "- Block without properties");
    }

    #[test]
    fn test_continuation_line_indentation_logseq_compatible() {
        // CB-0: Test continuation line indentation
        // Continuation lines should be indented with block indentation + 2 spaces

        // Root level (indent_level = 0)
        let mut root_block = SerializedBlock::new("Root line 1".to_string(), 0);
        root_block
            .continuation_lines
            .push("Root line 2".to_string());

        let root_lines = format_block(&root_block);
        assert_eq!(root_lines.len(), 2);
        assert_eq!(root_lines[0], "- Root line 1");
        assert_eq!(root_lines[1], "  Root line 2"); // 0 spaces + 2 spaces

        // Child level (indent_level = 1)
        let mut child_block = SerializedBlock::new("Child line 1".to_string(), 1);
        child_block
            .continuation_lines
            .push("Child line 2".to_string());

        let child_lines = format_block(&child_block);
        assert_eq!(child_lines.len(), 2);
        assert_eq!(child_lines[0], "    - Child line 1"); // 4 spaces
        assert_eq!(child_lines[1], "      Child line 2"); // 4 spaces + 2 spaces

        // Grandchild level (indent_level = 2)
        let mut grandchild_block = SerializedBlock::new("Grandchild line 1".to_string(), 2);
        grandchild_block
            .continuation_lines
            .push("Grandchild line 2".to_string());

        let grandchild_lines = format_block(&grandchild_block);
        assert_eq!(grandchild_lines.len(), 2);
        assert_eq!(grandchild_lines[0], "        - Grandchild line 1"); // 8 spaces
        assert_eq!(grandchild_lines[1], "          Grandchild line 2"); // 8 spaces + 2 spaces
    }

    #[test]
    fn test_traverse_blocks_preserves_properties() {
        let mut block = ParsedBlock::new("Block with ID".to_string(), 0, 1);
        block
            .properties
            .insert("id".to_string(), "test-id-123".to_string());

        let blocks = vec![block];
        let result = traverse_blocks(&blocks);

        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0].properties.get("id"),
            Some(&"test-id-123".to_string())
        );
    }

    // MD-B4: Complete Serializer Integration Tests

    #[test]
    fn test_serialize_to_markdown_empty() {
        let blocks: Vec<ParsedBlock> = Vec::new();
        let result = serialize_to_markdown(&blocks);

        assert_eq!(result, "");
    }

    #[test]
    fn test_serialize_to_markdown_simple() {
        let block1 = ParsedBlock::new("First block".to_string(), 0, 1);
        let block2 = ParsedBlock::new("Second block".to_string(), 0, 2);

        let blocks = vec![block1, block2];
        let result = serialize_to_markdown(&blocks);

        assert_eq!(result, "- First block\n- Second block\n");
    }

    #[test]
    fn test_serialize_to_markdown_with_hierarchy() {
        let mut root = ParsedBlock::new("Root".to_string(), 0, 1);
        root.children
            .push(ParsedBlock::new("Child 1".to_string(), 1, 2));
        root.children
            .push(ParsedBlock::new("Child 2".to_string(), 1, 3));

        let blocks = vec![root];
        let result = serialize_to_markdown(&blocks);

        assert_eq!(result, "- Root\n    - Child 1\n    - Child 2\n"); // 4 spaces per level
    }

    #[test]
    fn test_serialize_to_markdown_with_properties_and_continuation() {
        let mut block = ParsedBlock::new("First line\nSecond line".to_string(), 0, 1);
        block
            .properties
            .insert("id".to_string(), "abc-123".to_string());

        let blocks = vec![block];
        let result = serialize_to_markdown(&blocks);

        // Metadata comes after continuation text.
        assert_eq!(result, "- First line\n  Second line\n  id:: abc-123\n");
    }

    #[test]
    fn test_write_markdown_file() {
        use std::fs;

        let mut block = ParsedBlock::new("Test block".to_string(), 0, 1);
        block
            .properties
            .insert("id".to_string(), "test-123".to_string());

        let blocks = vec![block];

        // Write to temp file
        let temp_dir = tempfile::TempDir::new().unwrap();
        let temp_file = temp_dir.path().join("sinota_test_serialize.md");

        let result = write_markdown_file(&blocks, &temp_file);
        assert!(result.is_ok());

        // Read back and verify
        let content = fs::read_to_string(&temp_file).unwrap();
        assert_eq!(content, "- Test block\n  id:: test-123\n");

        // Cleanup
        let _ = fs::remove_file(&temp_file);
    }

    // QI-7: Code Snippet Indentation Preservation Tests

    #[test]
    fn test_serialize_code_snippet_with_indentation() {
        // Test: Serializer should preserve indentation in continuation lines
        // This test verifies that the serializer correctly writes code snippets
        // with their indentation intact.

        let mut block = SerializedBlock::new("Code:".to_string(), 0);
        block.continuation_lines.push("```rust".to_string());
        block.continuation_lines.push("fn main() {".to_string());
        block
            .continuation_lines
            .push("    println!(\"Hello\");".to_string());
        block.continuation_lines.push("}".to_string());
        block.continuation_lines.push("```".to_string());

        let lines = format_block(&block);

        // Verify structure
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0], "- Code:");
        assert_eq!(lines[1], "  ```rust");
        assert_eq!(lines[2], "  fn main() {");
        assert_eq!(lines[3], "      println!(\"Hello\");"); // 2 spaces (structural) + 4 spaces (content)
        assert_eq!(lines[4], "  }");
        assert_eq!(lines[5], "  ```");

        // Verify indentation is preserved
        assert!(
            lines[3].contains("    println!"),
            "4-space indentation should be preserved in serialized output"
        );
    }

    #[test]
    fn test_serialize_nested_code_snippet_with_indentation() {
        // Test: Nested block (indent_level > 0) with code snippet
        // Structural indentation should be block indent + 2 spaces
        // Content indentation should be preserved on top of that

        let mut block = SerializedBlock::new("Code:".to_string(), 1);
        block.continuation_lines.push("```python".to_string());
        block.continuation_lines.push("def hello():".to_string());
        block
            .continuation_lines
            .push("    print(\"Hello\")".to_string());
        block.continuation_lines.push("```".to_string());

        let lines = format_block(&block);

        // Verify structure
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "    - Code:"); // 4 spaces
        assert_eq!(lines[1], "      ```python"); // 4 spaces + 2 spaces
        assert_eq!(lines[2], "      def hello():"); // 4 spaces + 2 spaces
        assert_eq!(lines[3], "          print(\"Hello\")"); // 4 spaces + 2 spaces (structural) + 4 spaces (content)
        assert_eq!(lines[4], "      ```"); // 4 spaces + 2 spaces

        // Verify indentation is preserved
        assert!(
            lines[3].contains("    print("),
            "4-space indentation should be preserved in nested code snippet"
        );
    }

    #[test]
    fn test_serialize_code_snippet_with_tabs() {
        // Test: Code snippet using tabs for indentation
        // Tabs should be preserved in the content

        let mut block = SerializedBlock::new("Code:".to_string(), 0);
        block.continuation_lines.push("```go".to_string());
        block.continuation_lines.push("func main() {".to_string());
        block
            .continuation_lines
            .push("\tprintln(\"Hello\")".to_string());
        block.continuation_lines.push("}".to_string());
        block.continuation_lines.push("```".to_string());

        let lines = format_block(&block);

        // Verify tab indentation is preserved
        assert_eq!(lines[3], "  \tprintln(\"Hello\")"); // 2 spaces (structural) + 1 tab (content)
        assert!(
            lines[3].contains("\tprintln"),
            "Tab indentation should be preserved in code snippet"
        );
    }

    // Position of the metadata (spec/95-persistence.md §9.3)

    const ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

    fn written_lines_with_metadata(text: &str, indent_level: usize) -> Vec<String> {
        let block = ParsedBlock::new(text.to_string(), indent_level, 1);
        let mut serialized = traverse_blocks(&[block]).remove(0);
        serialized.indent_level = indent_level;
        serialized
            .properties
            .insert("id".to_string(), ID.to_string());
        serialized
            .properties
            .insert("collapsed".to_string(), "true".to_string());
        format_block(&serialized)
    }

    #[test]
    fn test_format_block_writes_metadata_before_first_dash_line() {
        let id_line = format!("      id:: {ID}");
        for dash_line in ["- item", "-", "  - item"] {
            let text = format!("Original\nmore\n{dash_line}\nrest\n- last");
            assert_eq!(
                written_lines_with_metadata(&text, 1),
                [
                    "    - Original",
                    "      more",
                    &id_line,
                    "      collapsed:: true",
                    &format!("      {dash_line}"),
                    "      rest",
                    "      - last",
                ]
            );
        }
    }

    #[test]
    fn test_format_block_skips_dash_line_inside_snippet() {
        let id_line = format!("  id:: {ID}");
        assert_eq!(
            written_lines_with_metadata("```\n- code\n```\n- item", 0),
            [
                "- ```",
                "  - code",
                "  ```",
                &id_line,
                "  collapsed:: true",
                "  - item",
            ]
        );
    }

    #[test]
    fn test_format_block_keeps_metadata_last_after_open_fence_before_dash_line() {
        let id_line = format!("  id:: {ID}");
        assert_eq!(
            written_lines_with_metadata("Original\n```\n- code", 0),
            [
                "- Original",
                "  ```",
                "  - code",
                "  ```",
                &id_line,
                "  collapsed:: true",
            ]
        );
    }

    #[test]
    fn test_format_block_closes_fence_behind_dash_line_after_metadata() {
        let id_line = format!("  id:: {ID}");
        assert_eq!(
            written_lines_with_metadata("Original\n- ```\ncode", 0),
            [
                "- Original",
                &id_line,
                "  collapsed:: true",
                "  - ```",
                "  code",
                "  ```",
            ]
        );
    }

    #[test]
    fn test_written_metadata_wins_over_metadata_shaped_text_before_dash_line() {
        let other = "11111111-aaaa-4bbb-8ccc-000000000103";
        let text = format!("Original\nid:: {other}\ncollapsed:: false\n- item");
        let lines = written_lines_with_metadata(&text, 0);

        let parsed = crate::core::markdown::parse_markdown_file(&lines.join("\n"));

        let block = &parsed.blocks[0];
        assert_eq!(block.properties["id"], ID);
        assert_eq!(block.properties["collapsed"], "true");
    }

    #[test]
    fn test_format_block_without_dash_line_writes_metadata_after_text() {
        let id_line = format!("  id:: {ID}");
        assert_eq!(
            written_lines_with_metadata("- first line\n-no dash line", 0),
            [
                "- - first line",
                "  -no dash line",
                &id_line,
                "  collapsed:: true",
            ]
        );
    }

    // Closing an open fence (spec/95-persistence.md §9.4)

    fn written_lines(text: &str, indent_level: usize) -> Vec<String> {
        let block = ParsedBlock::new(text.to_string(), indent_level, 1);
        let mut serialized = traverse_blocks(&[block]).remove(0);
        serialized.indent_level = indent_level;
        format_block(&serialized)
    }

    #[test]
    fn test_format_block_closes_fence_opened_in_first_line() {
        assert_eq!(
            written_lines("```rust\nlet x = 1;", 0),
            ["- ```rust", "  let x = 1;", "  ```"]
        );
    }

    #[test]
    fn test_format_block_closes_fence_opened_in_later_line() {
        assert_eq!(
            written_lines("Beispiel\n```rust\nlet x = 1;", 0),
            ["- Beispiel", "  ```rust", "  let x = 1;", "  ```"]
        );
    }

    #[test]
    fn test_format_block_closes_fence_of_nested_block() {
        assert_eq!(
            written_lines("Code\n```\n    indented", 2),
            [
                "        - Code",
                "          ```",
                "              indented",
                "          ```"
            ]
        );
    }

    #[test]
    fn test_format_block_closes_open_snippet_after_closed_one() {
        assert_eq!(
            written_lines("```\na\n```\ntext\n```\nb", 0),
            ["- ```", "  a", "  ```", "  text", "  ```", "  b", "  ```"]
        );
    }

    #[test]
    fn test_format_block_closes_fence_after_trailing_empty_line() {
        assert_eq!(
            written_lines("```\na\n", 0),
            ["- ```", "  a", "  ", "  ```"]
        );
    }

    #[test]
    fn test_format_block_leaves_closed_snippet_unchanged() {
        assert_eq!(
            written_lines("Code\n```\na\n```", 0),
            ["- Code", "  ```", "  a", "  ```"]
        );
    }

    #[test]
    fn test_format_block_counts_fence_behind_a_dash_line() {
        assert_eq!(
            written_lines("Example:\n- ```rust\ncode\n```", 0),
            ["- Example:", "  - ```rust", "  code", "  ```"]
        );
    }

    #[test]
    fn test_format_block_closes_fence_opened_by_a_dash_line() {
        assert_eq!(
            written_lines("Example:\n- ```rust\ncode", 0),
            ["- Example:", "  - ```rust", "  code", "  ```"]
        );
    }

    #[test]
    fn test_format_block_takes_dash_line_inside_snippet_as_code() {
        assert_eq!(
            written_lines("```\n- ```\nx", 0),
            ["- ```", "  - ```", "  x", "  ```"]
        );
    }

    #[test]
    fn test_format_block_strips_no_bullet_from_the_first_text_line() {
        // The reader strips only the written bullet, so the first fence is text
        // and the last line opens a snippet.
        assert_eq!(
            written_lines("- ```rust\ncode\n```", 0),
            ["- - ```rust", "  code", "  ```", "  ```"]
        );
    }

    // REFACTOR-07: Frontmatter serialization tests removed
    // Properties are now stored as special blocks, so these tests are no longer relevant
    // New tests for property block serialization are in persistence.rs (REFACTOR-06)

    // REFACTOR-07: Tests for serialize_to_markdown_with_properties() removed
    // These tests are no longer relevant since properties are now stored as special blocks
    // New tests for property block serialization are in persistence.rs (REFACTOR-06)
}
