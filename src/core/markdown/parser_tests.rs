// Tests for Markdown parser - Block detection and indentation

use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_indentation_tab() {
        let lines = vec![
            "- Root block",
            "\t- Child block",
            "\t\t- Grandchild block",
            "\t- Another child",
        ];

        let style = detect_indentation_width(&lines);
        assert_eq!(style, IndentStyle::Tab);
    }

    #[test]
    fn test_detect_indentation_two_spaces() {
        let lines = vec![
            "- Root block",
            "  - Child block",
            "    - Grandchild block",
            "  - Another child",
        ];

        let style = detect_indentation_width(&lines);
        assert_eq!(style, IndentStyle::TwoSpaces);
    }

    #[test]
    fn test_detect_indentation_four_spaces() {
        let lines = vec![
            "- Root block",
            "    - Child block",
            "        - Grandchild block",
            "    - Another child",
        ];

        let style = detect_indentation_width(&lines);
        assert_eq!(style, IndentStyle::FourSpaces);
    }

    #[test]
    fn test_detect_indentation_mixed_tabs_and_spaces_uses_gcd_of_spaces() {
        // Mixed: tabs + spaces. Only the space-indented lines are used for GCD.
        // GCD(2, 4) = 2 → TwoSpaces.
        let lines = vec![
            "- Root block",
            "\t- Tab child",
            "  - Two space child",
            "    - Four space child",
        ];

        let style = detect_indentation_width(&lines);
        assert_eq!(style, IndentStyle::TwoSpaces);
    }

    #[test]
    fn test_detect_indentation_only_tabs() {
        let lines = vec!["- Root", "\t- Child", "\t\t- Grandchild"];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::Tab);
    }

    #[test]
    fn test_detect_indentation_three_spaces() {
        // GCD(3, 6) = 3 → Custom(3)
        let lines = vec!["- Root", "   - Child", "      - Grandchild"];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::Custom(3));
    }

    #[test]
    fn test_detect_indentation_five_spaces() {
        // GCD(5, 10) = 5 → Custom(5)
        let lines = vec!["- Root", "     - Child", "          - Grandchild"];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::Custom(5));
    }

    #[test]
    fn test_detect_indentation_inconsistent_falls_back_to_four_spaces() {
        // GCD(2, 3) = 1 → inconsistent → FourSpaces
        let lines = vec!["- Root", "  - Child A", "   - Child B"];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::FourSpaces);
    }

    #[test]
    fn test_detect_indentation_empty_file() {
        let lines: Vec<&str> = vec![];

        let style = detect_indentation_width(&lines);
        // Default to 4 spaces when no blocks found
        assert_eq!(style, IndentStyle::FourSpaces);
    }

    #[test]
    fn test_parse_block_line_valid() {
        let line = "- This is a block";
        let result = parse_block_line(line);
        assert_eq!(result, Some("This is a block".to_string()));
    }

    #[test]
    fn test_parse_block_line_with_leading_whitespace() {
        let line = "  - This is an indented block";
        let result = parse_block_line(line);
        assert_eq!(result, Some("This is an indented block".to_string()));
    }

    #[test]
    fn test_parse_block_line_not_a_block() {
        let line = "This is not a block";
        let result = parse_block_line(line);
        assert_eq!(result, None);
    }

    #[test]
    fn test_parse_block_line_dash_without_space() {
        let line = "-Not a block";
        let result = parse_block_line(line);
        assert_eq!(result, None);
    }

    #[test]
    fn test_parse_block_line_empty() {
        let line = "";
        let result = parse_block_line(line);
        assert_eq!(result, None);
    }

    #[test]
    fn test_parse_block_line_empty_block_without_trailing_space() {
        // Tolerant parsing: "-" without trailing space is an empty block
        let line = "-";
        let result = parse_block_line(line);
        assert_eq!(result, Some(String::new()));
    }

    #[test]
    fn test_parse_block_line_empty_block_with_indentation() {
        // Tolerant parsing: indented "-" without trailing space is an empty block
        let line = "    -";
        let result = parse_block_line(line);
        assert_eq!(result, Some(String::new()));
    }

    #[test]
    fn test_parse_block_line_empty_block_with_trailing_space() {
        // Standard case: "- " is an empty block
        let line = "- ";
        let result = parse_block_line(line);
        assert_eq!(result, Some(String::new()));
    }

    #[test]
    fn test_calculate_indent_level_tabs() {
        assert_eq!(calculate_indent_level("- Root", IndentStyle::Tab), 0);
        assert_eq!(calculate_indent_level("\t- Child", IndentStyle::Tab), 1);
        assert_eq!(
            calculate_indent_level("\t\t- Grandchild", IndentStyle::Tab),
            2
        );
    }

    #[test]
    fn test_calculate_indent_level_two_spaces() {
        assert_eq!(calculate_indent_level("- Root", IndentStyle::TwoSpaces), 0);
        assert_eq!(
            calculate_indent_level("  - Child", IndentStyle::TwoSpaces),
            1
        );
        assert_eq!(
            calculate_indent_level("    - Grandchild", IndentStyle::TwoSpaces),
            2
        );
    }

    #[test]
    fn test_calculate_indent_level_four_spaces() {
        assert_eq!(calculate_indent_level("- Root", IndentStyle::FourSpaces), 0);
        assert_eq!(
            calculate_indent_level("    - Child", IndentStyle::FourSpaces),
            1
        );
        assert_eq!(
            calculate_indent_level("        - Grandchild", IndentStyle::FourSpaces),
            2
        );
    }

    #[test]
    fn test_calculate_indent_level_invalid_rounds_to_nearest() {
        // 3 spaces with 2-space style should round to level 2 (nearest)
        assert_eq!(
            calculate_indent_level("   - Block", IndentStyle::TwoSpaces),
            2
        );

        // 1 space with 2-space style should round to level 1
        assert_eq!(
            calculate_indent_level(" - Block", IndentStyle::TwoSpaces),
            1
        );

        // 5 spaces with 4-space style should round to level 1
        assert_eq!(
            calculate_indent_level("     - Block", IndentStyle::FourSpaces),
            1
        );
    }

    #[test]
    fn test_indent_style_width() {
        assert_eq!(IndentStyle::Tab.width(), 1);
        assert_eq!(IndentStyle::TwoSpaces.width(), 2);
        assert_eq!(IndentStyle::FourSpaces.width(), 4);
    }

    #[test]
    fn test_indent_style_as_str() {
        assert_eq!(IndentStyle::Tab.as_str(), "\t");
        assert_eq!(IndentStyle::TwoSpaces.as_str(), "  ");
        assert_eq!(IndentStyle::FourSpaces.as_str(), "    ");
        assert_eq!(IndentStyle::Custom(3).as_str(), "   ");
        assert_eq!(IndentStyle::Custom(5).as_str(), "     ");
    }

    #[test]
    fn test_indent_style_width_custom() {
        assert_eq!(IndentStyle::Custom(3).width(), 3);
        assert_eq!(IndentStyle::Custom(5).width(), 5);
    }

    #[test]
    fn test_three_space_indent_parsed_into_correct_hierarchy() {
        // Simulate a clipboard paste with 3-space indentation
        let content = "- Parent\n   - Child\n      - Grandchild\n   - Sibling";
        let result = parse_markdown_file(content);
        assert_eq!(result.blocks.len(), 1, "one root block");
        let parent = &result.blocks[0];
        assert_eq!(parent.text, "Parent");
        assert_eq!(parent.children.len(), 2, "two children");
        let child = &parent.children[0];
        assert_eq!(child.text, "Child");
        assert_eq!(child.children.len(), 1, "one grandchild");
        assert_eq!(child.children[0].text, "Grandchild");
        assert_eq!(parent.children[1].text, "Sibling");
    }

    #[test]
    fn test_two_space_indent_parsed_into_correct_hierarchy() {
        // Typical external Markdown with 2-space indentation
        let content = "- Parent\n  - Child\n    - Grandchild\n  - Sibling";
        let result = parse_markdown_file(content);
        assert_eq!(result.blocks.len(), 1);
        let parent = &result.blocks[0];
        assert_eq!(parent.text, "Parent");
        assert_eq!(parent.children.len(), 2);
        assert_eq!(parent.children[0].text, "Child");
        assert_eq!(parent.children[0].children[0].text, "Grandchild");
        assert_eq!(parent.children[1].text, "Sibling");
    }

    // MD-A2: Hierarchy Construction Tests

    #[test]
    fn test_build_hierarchy_simple_flat() {
        let blocks = vec![
            ParsedBlock::new("Block 1".to_string(), 0, 1),
            ParsedBlock::new("Block 2".to_string(), 0, 2),
            ParsedBlock::new("Block 3".to_string(), 0, 3),
        ];

        let result = build_hierarchy(blocks);

        assert_eq!(result.len(), 3);
        assert_eq!(result[0].text, "Block 1");
        assert_eq!(result[1].text, "Block 2");
        assert_eq!(result[2].text, "Block 3");
        assert_eq!(result[0].children.len(), 0);
        assert_eq!(result[1].children.len(), 0);
        assert_eq!(result[2].children.len(), 0);
    }

    #[test]
    fn test_build_hierarchy_simple_parent_child() {
        let blocks = vec![
            ParsedBlock::new("Parent".to_string(), 0, 1),
            ParsedBlock::new("Child 1".to_string(), 1, 2),
            ParsedBlock::new("Child 2".to_string(), 1, 3),
        ];

        let result = build_hierarchy(blocks);

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "Parent");
        assert_eq!(result[0].children.len(), 2);
        assert_eq!(result[0].children[0].text, "Child 1");
        assert_eq!(result[0].children[1].text, "Child 2");
    }

    #[test]
    fn test_build_hierarchy_deep_nesting() {
        let blocks = vec![
            ParsedBlock::new("Root".to_string(), 0, 1),
            ParsedBlock::new("Level 1".to_string(), 1, 2),
            ParsedBlock::new("Level 2".to_string(), 2, 3),
            ParsedBlock::new("Level 3".to_string(), 3, 4),
        ];

        let result = build_hierarchy(blocks);

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "Root");
        assert_eq!(result[0].children.len(), 1);
        assert_eq!(result[0].children[0].text, "Level 1");
        assert_eq!(result[0].children[0].children.len(), 1);
        assert_eq!(result[0].children[0].children[0].text, "Level 2");
        assert_eq!(result[0].children[0].children[0].children.len(), 1);
        assert_eq!(
            result[0].children[0].children[0].children[0].text,
            "Level 3"
        );
    }

    #[test]
    fn test_build_hierarchy_mixed_levels() {
        let blocks = vec![
            ParsedBlock::new("Root 1".to_string(), 0, 1),
            ParsedBlock::new("Child 1.1".to_string(), 1, 2),
            ParsedBlock::new("Child 1.2".to_string(), 1, 3),
            ParsedBlock::new("Root 2".to_string(), 0, 4),
            ParsedBlock::new("Child 2.1".to_string(), 1, 5),
        ];

        let result = build_hierarchy(blocks);

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text, "Root 1");
        assert_eq!(result[0].children.len(), 2);
        assert_eq!(result[1].text, "Root 2");
        assert_eq!(result[1].children.len(), 1);
    }

    #[test]
    fn test_build_hierarchy_indent_decrease() {
        let blocks = vec![
            ParsedBlock::new("Root".to_string(), 0, 1),
            ParsedBlock::new("Child".to_string(), 1, 2),
            ParsedBlock::new("Grandchild".to_string(), 2, 3),
            ParsedBlock::new("Back to child".to_string(), 1, 4),
        ];

        let result = build_hierarchy(blocks);

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].children.len(), 2);
        assert_eq!(result[0].children[0].text, "Child");
        assert_eq!(result[0].children[0].children.len(), 1);
        assert_eq!(result[0].children[1].text, "Back to child");
    }

    #[test]
    fn test_build_hierarchy_orphaned_child_becomes_root() {
        // Tolerant parsing: if first block is indented, treat as root
        let blocks = vec![
            ParsedBlock::new("Orphaned child".to_string(), 1, 1),
            ParsedBlock::new("Another orphan".to_string(), 1, 2),
        ];

        let result = build_hierarchy(blocks);

        // Both should become root blocks (tolerant parsing)
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text, "Orphaned child");
        assert_eq!(result[1].text, "Another orphan");
    }

    #[test]
    fn test_build_hierarchy_orphaned_child_with_grandchild() {
        // If first block is indented, it becomes root, and deeper blocks become children
        let blocks = vec![
            ParsedBlock::new("Orphaned child".to_string(), 1, 1),
            ParsedBlock::new("Grandchild".to_string(), 2, 2),
        ];

        let result = build_hierarchy(blocks);

        // First becomes root, second becomes its child
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "Orphaned child");
        assert_eq!(result[0].children.len(), 1);
        assert_eq!(result[0].children[0].text, "Grandchild");
    }

    #[test]
    fn test_build_hierarchy_empty_input() {
        let blocks: Vec<ParsedBlock> = vec![];
        let result = build_hierarchy(blocks);
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_parsed_block_has_temp_id() {
        let block1 = ParsedBlock::new("Test".to_string(), 0, 1);
        let block2 = ParsedBlock::new("Test".to_string(), 0, 1);

        // Each block should have a unique temporary ID
        assert_ne!(block1.id, block2.id);
    }

    // MD-A3: Property Parsing Tests

    #[test]
    fn test_parse_property_line_id() {
        let line = "id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
        let result = parse_property_line(line);
        assert_eq!(
            result,
            Some((
                "id".to_string(),
                "7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string()
            ))
        );
    }

    #[test]
    fn test_parse_property_line_collapsed() {
        let line = "collapsed:: true";
        let result = parse_property_line(line);
        assert_eq!(result, Some(("collapsed".to_string(), "true".to_string())));
    }

    #[test]
    fn test_parse_property_line_with_leading_whitespace() {
        let line = "  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
        let result = parse_property_line(line);
        assert_eq!(
            result,
            Some((
                "id".to_string(),
                "7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string()
            ))
        );
    }

    #[test]
    fn test_parse_property_line_empty_value() {
        let line = "key::";
        let result = parse_property_line(line);
        assert_eq!(result, Some(("key".to_string(), "".to_string())));
    }

    #[test]
    fn property_line_grammar_rejects_embedded_colons_and_missing_space() {
        assert_eq!(
            parse_property_line("key:: value"),
            Some(("key".into(), "value".into()))
        );
        assert_eq!(
            parse_property_line("key::"),
            Some(("key".into(), "".into()))
        );
        assert_eq!(parse_property_line("key::value"), None);
        assert_eq!(
            parse_property_line("std::vec::Vec is a growable array"),
            None
        );
        assert_eq!(parse_property_line("key with space:: value"), None);
        assert_eq!(
            parse_property_line("id::\t11111111-1111-4111-8111-111111111111"),
            None
        );
        assert_eq!(parse_property_line("collapsed::\ttrue"), None);
        assert_eq!(
            parse_property_line("id:: 11111111-1111-4111-8111-111111111111")
                .unwrap()
                .0,
            "id"
        );
        assert_eq!(
            parse_property_line("collapsed:: true").unwrap().0,
            "collapsed"
        );
    }

    #[test]
    fn duplicate_metadata_keeps_earlier_lines_in_order_with_intervening_text() {
        let parsed = parse_markdown_file(concat!(
            "- Start\n",
            "  id:: 11111111-1111-4111-8111-111111111111\n",
            "  middle one\n",
            "  collapsed:: false\n",
            "  middle two\n",
            "  id:: 22222222-2222-4222-8222-222222222222\n",
            "  collapsed:: true\n",
            "  middle three\n",
            "  id:: 33333333-3333-4333-8333-333333333333\n",
            "  collapsed:: false"
        ));
        let block = &parsed.blocks[0];
        assert_eq!(
            block.properties.get("id").unwrap(),
            "33333333-3333-4333-8333-333333333333"
        );
        assert_eq!(block.properties.get("collapsed").unwrap(), "false");
        assert_eq!(
            block.text,
            concat!(
                "Start\n",
                "id:: 11111111-1111-4111-8111-111111111111\n",
                "middle one\n",
                "collapsed:: false\n",
                "middle two\n",
                "id:: 22222222-2222-4222-8222-222222222222\n",
                "collapsed:: true\n",
                "middle three"
            )
        );
    }

    #[test]
    fn test_parse_property_line_not_a_property() {
        let line = "This is not a property";
        let result = parse_property_line(line);
        assert_eq!(result, None);
    }

    #[test]
    fn test_parse_property_line_invalid_key_with_whitespace() {
        let line = "invalid key:: value";
        let result = parse_property_line(line);
        // Key contains whitespace, should be None
        assert_eq!(result, None);
    }

    // MD-A4: Multi-Line Blocks Tests

    #[test]
    fn test_parse_lines_simple_multiline_block() {
        let lines = vec!["- First line", "  Second line", "  Third line"];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::Tab);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "First line\nSecond line\nThird line");
        assert_eq!(blocks[0].indent_level, 0);
        assert_eq!(warnings.len(), 0);
    }

    #[test]
    fn test_parse_lines_multiline_with_empty_lines() {
        let lines = vec![
            "- First line",
            "  Second line",
            "",
            "  Third line after empty",
        ];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::Tab);

        assert_eq!(blocks.len(), 1);
        // Empty line should be preserved as \n
        assert_eq!(
            blocks[0].text,
            "First line\nSecond line\n\nThird line after empty"
        );
        assert_eq!(warnings.len(), 0);
    }

    #[test]
    fn test_parse_lines_multiline_with_properties() {
        let lines = vec![
            "- Block text",
            "  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31",
            "  Continuation line",
        ];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::Tab);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Block text\nContinuation line");
        assert_eq!(
            blocks[0].properties.get("id"),
            Some(&"7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string())
        );
        assert_eq!(warnings.len(), 0);
    }

    #[test]
    fn property_shaped_continuations_preserve_trailing_whitespace_only_outside_fences() {
        let parsed = parse_markdown_file(
            "- Root\n  custom:: value \n  ordinary text \n  ```\n  code  \n  ```",
        );
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(
            parsed.blocks[0].text,
            "Root\ncustom:: value \nordinary text\n```\ncode\n```"
        );
    }

    #[test]
    fn test_parse_lines_continuation_indentation_ignored() {
        // Note: This test has been updated to reflect the new behavior (QI-7 fix)
        // where content indentation (multiples of 2 spaces or tabs) is preserved
        //
        // Structural indentation for continuation lines is always: block_indent + "  " (2 spaces)
        // For root-level blocks (indent=0), structural indent is "  " (2 spaces)
        let lines = vec![
            "- Block text",
            "No indentation continuation", // No structural indent - trimmed completely
            "    Lots of indentation",     // 4 spaces = 2 structural + 2 content
            "\t\tTab indentation", // 2 tabs, but structural indent is "  " (spaces!) - trimmed
        ];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::Tab);

        assert_eq!(blocks.len(), 1);
        // Lines without structural indentation are trimmed
        // Lines with structural indentation preserve content indentation
        assert_eq!(
            blocks[0].text,
            "Block text\nNo indentation continuation\n  Lots of indentation\nTab indentation"
        );
        assert_eq!(warnings.len(), 0);
    }

    #[test]
    fn test_parse_lines_block_detection_takes_precedence() {
        let lines = vec![
            "- First block",
            "  Continuation of first",
            "- Second block starts here",
            "  Even with indentation",
        ];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::Tab);

        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, "First block\nContinuation of first");
        assert_eq!(
            blocks[1].text,
            "Second block starts here\nEven with indentation"
        );
        assert_eq!(warnings.len(), 0);
    }

    // MD-A5: Complete Parser Integration Tests

    #[test]
    fn test_parse_markdown_file_empty() {
        let content = "";
        let result = parse_markdown_file(content);

        assert_eq!(result.blocks.len(), 0);
        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_simple_hierarchy() {
        // Acceptance test MP1: Parse simple hierarchy
        let content = "- Root 1\n\
                       \t- Child 1.1\n\
                       \t- Child 1.2\n\
                       - Root 2\n\
                       \t- Child 2.1\n\
                       \t- Child 2.2\n\
                       - Root 3\n\
                       \t- Child 3.1\n\
                       \t- Child 3.2";

        let result = parse_markdown_file(content);

        // Should have 3 root blocks
        assert_eq!(result.blocks.len(), 3);

        // Each root should have 2 children
        assert_eq!(result.blocks[0].children.len(), 2);
        assert_eq!(result.blocks[1].children.len(), 2);
        assert_eq!(result.blocks[2].children.len(), 2);

        // Total: 9 blocks (3 roots + 6 children)
        let total_blocks = result.blocks.len()
            + result.blocks[0].children.len()
            + result.blocks[1].children.len()
            + result.blocks[2].children.len();
        assert_eq!(total_blocks, 9);

        // All blocks should have temporary IDs (UUIDs)
        assert_ne!(result.blocks[0].id, result.blocks[1].id);

        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_with_permanent_id() {
        // Acceptance test MP2: Parse block with permanent ID
        let content = "- Block with ID\n\
                       \tid:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31\n\
                       - Block without ID";

        let result = parse_markdown_file(content);

        assert_eq!(result.blocks.len(), 2);

        // First block should have id property
        assert_eq!(
            result.blocks[0].properties.get("id"),
            Some(&"7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string())
        );

        // Property should not be in visible text
        assert_eq!(result.blocks[0].text, "Block with ID");

        // Second block should not have id property
        assert_eq!(result.blocks[1].properties.get("id"), None);

        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_multiline_block() {
        // Acceptance test MP3: Parse multi-line block
        let content = "- First line\n\
                       \tSecond line\n\
                       \tThird line\n\
                       \t\n\
                       \tFourth line after empty";

        let result = parse_markdown_file(content);

        assert_eq!(result.blocks.len(), 1);

        // Block should have 3 hard line breaks (\n)
        assert_eq!(
            result.blocks[0].text,
            "First line\nSecond line\nThird line\n\nFourth line after empty"
        );

        // Count newlines
        let newline_count = result.blocks[0].text.matches('\n').count();
        assert_eq!(newline_count, 4); // 3 continuation lines + 1 empty line

        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_multiline_code_block_preserves_dash_lines() {
        let content = "- ```markdown\n\
                       \t# Überschrift\n\
                       \t- Topic 1\n\
                       \t- Topic 2\n\
                       \t```";

        let result = parse_markdown_file(content);

        assert_eq!(result.blocks.len(), 1);
        assert_eq!(
            result.blocks[0].text,
            "```markdown\n\t# Überschrift\n\t- Topic 1\n\t- Topic 2\n\t```"
        );
        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_mixed_indentation() {
        // Acceptance test MP6: Tolerant parsing (mixed indentation)
        // Use concat! to preserve exact indentation
        let content = concat!(
            "- Root with tabs\n",
            "\t- Child with tab\n",
            "- Root with 2 spaces\n",
            "  - Child with 2 spaces\n",
            "- Root with 4 spaces\n",
            "    - Child with 4 spaces"
        );

        let result = parse_markdown_file(content);

        // Should parse correctly despite mixed indentation
        assert_eq!(result.blocks.len(), 3);
        assert_eq!(result.blocks[0].children.len(), 1);
        assert_eq!(result.blocks[1].children.len(), 1);
        assert_eq!(result.blocks[2].children.len(), 1);

        // No errors should be thrown
        // Warnings are acceptable but not required
    }

    // MD-E2: Missing ID Repair Tests

    #[test]
    fn test_repair_missing_id_assigns_permanent_id() {
        // Test: Block is referenced but has no id:: property
        // Expected: Permanent ID is assigned and warning is logged

        // Create a block with a known UUID
        let block = ParsedBlock::new("Referenced block".to_string(), 0, 1);
        let block_uuid = block.id;

        // Create another block that references the first block
        let referencing_block =
            ParsedBlock::new(format!("See (({})) for details", block_uuid), 0, 2);

        let mut blocks = vec![block.clone(), referencing_block];

        // Verify block has no id:: property initially
        assert!(!blocks[0].properties.contains_key("id"));

        // Run repair
        let warnings = repair_missing_ids(&mut blocks);

        // Verify permanent ID was assigned
        assert!(blocks[0].properties.contains_key("id"));
        assert_eq!(
            blocks[0].properties.get("id"),
            Some(&block_uuid.to_string())
        );

        // Verify warning was logged
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("missing id:: property"));
        assert!(warnings[0].message.contains(&block_uuid.to_string()));
    }

    #[test]
    fn test_repair_orphaned_reference_logs_warning() {
        // Test: Block reference points to non-existent block
        // Expected: Warning is logged about orphaned reference

        let non_existent_uuid = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
        let block = ParsedBlock::new(format!("See (({})) for details", non_existent_uuid), 0, 1);

        let mut blocks = vec![block];

        // Run repair
        let warnings = repair_missing_ids(&mut blocks);

        // Verify warning was logged about orphaned reference
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("Orphaned block reference"));
        assert!(warnings[0].message.contains(non_existent_uuid));
    }

    #[test]
    fn test_repair_multiple_references_to_same_block() {
        // Test: Multiple blocks reference the same block
        // Expected: ID is assigned once, one warning logged

        let target_block = ParsedBlock::new("Target block".to_string(), 0, 1);
        let target_uuid = target_block.id;

        let ref_block1 = ParsedBlock::new(format!("First reference (({})))", target_uuid), 0, 2);

        let ref_block2 = ParsedBlock::new(format!("Second reference (({})))", target_uuid), 0, 3);

        let mut blocks = vec![target_block.clone(), ref_block1, ref_block2];

        // Verify no id:: property initially
        assert!(!blocks[0].properties.contains_key("id"));

        // Run repair
        let warnings = repair_missing_ids(&mut blocks);

        // Verify permanent ID was assigned
        assert!(blocks[0].properties.contains_key("id"));
        assert_eq!(
            blocks[0].properties.get("id"),
            Some(&target_uuid.to_string())
        );

        // Should only have one warning (for the first reference found)
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("missing id:: property"));
    }

    #[test]
    fn test_repair_nested_block_reference() {
        // Test: Reference to a nested (child) block
        // Expected: Child block gets permanent ID assigned

        let mut parent = ParsedBlock::new("Parent block".to_string(), 0, 1);
        let child = ParsedBlock::new("Child block".to_string(), 1, 2);
        let child_uuid = child.id;

        parent.children.push(child.clone());

        let referencing_block = ParsedBlock::new(format!("See child (({})))", child_uuid), 0, 3);

        let mut blocks = vec![parent, referencing_block];

        // Verify child has no id:: property initially
        assert!(!blocks[0].children[0].properties.contains_key("id"));

        // Run repair
        let warnings = repair_missing_ids(&mut blocks);

        // Verify permanent ID was assigned to child
        assert!(blocks[0].children[0].properties.contains_key("id"));
        assert_eq!(
            blocks[0].children[0].properties.get("id"),
            Some(&child_uuid.to_string())
        );

        // Verify warning was logged
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("missing id:: property"));
    }

    // MD-E3: Duplicate ID Handling Tests

    #[test]
    fn test_repair_duplicate_id_regenerates_second_occurrence() {
        // Test: Two blocks have the same id:: property
        // Expected: First keeps ID, second gets new ID, warning logged

        let duplicate_id = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

        let mut block1 = ParsedBlock::new("First block".to_string(), 0, 1);
        block1
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut block2 = ParsedBlock::new("Second block".to_string(), 0, 2);
        block2
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut blocks = vec![block1, block2];

        // Run repair
        let warnings = repair_duplicate_ids(&mut blocks);

        // Verify first block keeps original ID
        assert_eq!(
            blocks[0].properties.get("id"),
            Some(&duplicate_id.to_string())
        );

        // Verify second block became a temporary-ID block (no `id::`)
        assert!(!blocks[1].properties.contains_key("id"));
        assert_ne!(blocks[1].id.to_string(), duplicate_id);

        // Verify warning was logged
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("Duplicate block ID detected"));
        assert!(warnings[0].message.contains(duplicate_id));
        assert!(warnings[0].message.contains("Second block"));
    }

    #[test]
    fn test_repair_duplicate_id_nested_blocks() {
        // Test: Duplicate ID in parent and child
        // Expected: Parent keeps ID, child gets new ID

        let duplicate_id = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

        let mut parent = ParsedBlock::new("Parent block".to_string(), 0, 1);
        parent
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut child = ParsedBlock::new("Child block".to_string(), 1, 2);
        child
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        parent.children.push(child);

        let mut blocks = vec![parent];

        // Run repair
        let warnings = repair_duplicate_ids(&mut blocks);

        // Verify parent keeps original ID
        assert_eq!(
            blocks[0].properties.get("id"),
            Some(&duplicate_id.to_string())
        );

        // Verify child lost its `id::` and got a new temporary ID
        assert!(!blocks[0].children[0].properties.contains_key("id"));
        assert_ne!(blocks[0].children[0].id.to_string(), duplicate_id);

        // Verify warning was logged
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("Duplicate block ID detected"));
        assert!(warnings[0].message.contains(duplicate_id));
    }

    #[test]
    fn test_repair_duplicate_id_long_text_preview() {
        // Test: Duplicate ID with long block text
        // Expected: Warning shows truncated text preview

        let duplicate_id = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
        let long_text = "This is a very long block text that should be truncated in the warning message to avoid cluttering the logs";

        let mut block1 = ParsedBlock::new("Short text".to_string(), 0, 1);
        block1
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut block2 = ParsedBlock::new(long_text.to_string(), 0, 2);
        block2
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut blocks = vec![block1, block2];

        // Run repair
        let warnings = repair_duplicate_ids(&mut blocks);

        // Verify warning contains truncated text (50 chars + "...")
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0]
                .message
                .contains("This is a very long block text that should be trun...")
        );
        assert!(!warnings[0].message.contains("cluttering the logs"));
    }

    #[test]
    fn test_repair_duplicate_id_multibyte_preview_does_not_panic() {
        let duplicate_id = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
        let text = format!("{}ä{}", "a".repeat(49), "b".repeat(20));

        let mut block1 = ParsedBlock::new("First".to_string(), 0, 1);
        block1
            .properties
            .insert("id".to_string(), duplicate_id.to_string());
        let mut block2 = ParsedBlock::new(text, 0, 2);
        block2
            .properties
            .insert("id".to_string(), duplicate_id.to_string());

        let mut blocks = vec![block1, block2];
        let warnings = repair_duplicate_ids(&mut blocks);

        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0]
                .message
                .contains(&format!("{}ä...", "a".repeat(49)))
        );
    }

    #[test]
    fn test_repair_duplicate_id_compares_uuid_value_not_spelling() {
        let spellings = [
            "7932EB1D-027D-4DF5-A4EB-54B2E98BBF31",
            "7932eb1d027d4df5a4eb54b2e98bbf31",
            "{7932eb1d-027d-4df5-a4eb-54b2e98bbf31}",
            "urn:uuid:7932eb1d-027d-4df5-a4eb-54b2e98bbf31",
        ];
        let mut first = ParsedBlock::new("First".to_string(), 0, 1);
        first.properties.insert(
            "id".to_string(),
            "7932eb1d-027d-4df5-a4eb-54b2e98bbf31".to_string(),
        );
        let mut blocks = vec![first];
        for (i, spelling) in spellings.iter().enumerate() {
            let mut block = ParsedBlock::new(format!("Copy {i}"), 0, i + 2);
            block
                .properties
                .insert("id".to_string(), spelling.to_string());
            blocks.push(block);
        }

        let warnings = repair_duplicate_ids(&mut blocks);

        assert_eq!(warnings.len(), spellings.len());
        assert!(blocks[0].properties.contains_key("id"));
        for block in &blocks[1..] {
            assert!(!block.properties.contains_key("id"));
        }
    }

    // QI-7: Code Snippet Indentation Preservation Tests

    #[test]
    fn test_nested_fenced_code_preserves_seven_content_spaces_regression() {
        let markdown = concat!(
            "- Parent\n",
            "    - Code:\n",
            "      ```text\n",
            "             seven-space line\n",
            "      ```"
        );
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        assert_eq!(result.blocks[0].children.len(), 1);
        assert_eq!(
            result.blocks[0].children[0].text, "Code:\n```text\n       seven-space line\n```",
            "complete nested block text must preserve all seven code-content spaces"
        );
    }

    #[test]
    fn test_fenced_code_whitespace_matrix_and_hierarchy_roundtrip() {
        let markdown = concat!(
            "- Root\n",
            "  - Code:\n",
            "    ```text\n",
            "    zero\n",
            "     one\n",
            "        four\n",
            "           seven\n",
            "    \ttab\n",
            "    - literal list\n",
            "    key:: literal value\n",
            "    ```\n",
            "  outside:: property\n",
            "  ordinary   continuation   \n",
            "    - Real child\n",
            "        - Grandchild"
        );
        let parsed = parse_markdown_file(markdown);
        let code = &parsed.blocks[0].children[0];
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].children.len(), 1);
        assert_eq!(code.children.len(), 1);
        assert_eq!(code.children[0].text, "Real child");
        assert_eq!(code.children[0].children[0].text, "Grandchild");
        assert!(code.text.contains("outside:: property"));
        assert!(!code.properties.contains_key("key"));
        assert_eq!(
            code.text,
            "Code:\n```text\nzero\n one\n    four\n       seven\n\ttab\n- literal list\nkey:: literal value\n```\noutside:: property\nordinary   continuation"
        );

        let serialized = crate::core::markdown::serializer::serialize_to_markdown(&parsed.blocks);
        let reparsed = parse_markdown_file(&serialized);
        let reloaded = &reparsed.blocks[0].children[0];
        assert_eq!(reloaded.text, code.text);
        assert_eq!(reloaded.text, code.text);
        assert_eq!(reloaded.children.len(), 1);
        assert_eq!(reloaded.children[0].children.len(), 1);
    }

    #[test]
    fn test_fenced_dash_does_not_change_detected_indentation_unit() {
        let lines = [
            "- Root",
            "  ```text",
            "   - literal content",
            "  ```",
            "  - Child",
            "    - Grandchild",
        ];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::TwoSpaces);
        let parsed = parse_markdown_file(&lines.join("\n"));
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].children.len(), 1);
        assert_eq!(parsed.blocks[0].children[0].children.len(), 1);
        assert_eq!(
            parsed.blocks[0].text,
            "Root\n```text\n - literal content\n```"
        );

        let serialized = crate::core::markdown::serializer::serialize_to_markdown(&parsed.blocks);
        let reparsed = parse_markdown_file(&serialized);
        assert_eq!(reparsed.blocks.len(), 1);
        assert_eq!(reparsed.blocks[0].text, parsed.blocks[0].text);
        assert_eq!(reparsed.blocks[0].children.len(), 1);
        assert_eq!(reparsed.blocks[0].children[0].text, "Child");
        assert_eq!(reparsed.blocks[0].children[0].children.len(), 1);
        assert_eq!(
            reparsed.blocks[0].children[0].children[0].text,
            "Grandchild"
        );
    }

    #[test]
    fn test_root_fenced_code_preserves_zero_odd_even_and_tab_whitespace() {
        for (leading, expected) in [
            ("", ""),
            (" ", " "),
            ("    ", "    "),
            ("       ", "       "),
            ("\t", "\t"),
        ] {
            let markdown = format!("- Code:\n  ```text\n  {leading}payload\n  ```");
            let parsed = parse_markdown_file(&markdown);
            assert_eq!(parsed.blocks.len(), 1);
            assert_eq!(
                parsed.blocks[0].text,
                format!("Code:\n```text\n{expected}payload\n```"),
                "leading content whitespace must survive for {leading:?}"
            );

            let serialized =
                crate::core::markdown::serializer::serialize_to_markdown(&parsed.blocks);
            let reparsed = parse_markdown_file(&serialized);
            assert_eq!(
                reparsed.blocks[0].text,
                format!("Code:\n```text\n{expected}payload\n```"),
                "leading content whitespace must survive serialize/reparse for {leading:?}"
            );
        }
    }

    #[test]
    fn test_fence_markers_inside_plain_lines_do_not_change_indentation_detection() {
        let lines = [
            "- Text with ``` embedded",
            "  continuation with ``` embedded",
            "  - Child",
            "    - Grandchild",
        ];
        assert_eq!(detect_indentation_width(&lines), IndentStyle::TwoSpaces);
        let parsed = parse_markdown_file(&lines.join("\n"));
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(
            parsed.blocks[0].text,
            "Text with ``` embedded\ncontinuation with ``` embedded"
        );
        assert_eq!(parsed.blocks[0].children.len(), 1);
        assert_eq!(parsed.blocks[0].children[0].children.len(), 1);
    }

    #[test]
    fn test_fence_like_property_is_recognized_as_fence_opener() {
        let markdown = concat!(
            "- Root\n",
            "  ```:: value\n",
            "  - Child\n",
            "    - Grandchild"
        );
        let parsed = parse_markdown_file(markdown);
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(
            parsed.blocks[0].text,
            "Root\n```:: value\n- Child\n  - Grandchild"
        );
        assert!(!parsed.blocks[0].properties.contains_key("```"));
        assert!(parsed.blocks[0].children.is_empty());

        let serialized = crate::core::markdown::serializer::serialize_to_markdown(&parsed.blocks);
        let reparsed = parse_markdown_file(&serialized);
        // The serializer closes the open fence (spec/95-persistence.md §9.4).
        assert_eq!(
            reparsed.blocks[0].text,
            format!("{}\n```", parsed.blocks[0].text)
        );
        assert!(reparsed.blocks[0].children.is_empty());
    }

    #[test]
    fn test_fence_opener_shaped_like_property_hides_code_from_indentation_detection() {
        let parse_with_opener = |opener: &str| {
            let markdown = format!(
                "- Code\n  {opener}\n      - item\n  ```\n    - Child\n        - Grandchild"
            );
            parse_markdown_file(&markdown)
        };

        for opener in ["```yaml", "```:: x"] {
            let parsed = parse_with_opener(opener);
            assert_eq!(parsed.blocks.len(), 1, "{opener}");
            let children = &parsed.blocks[0].children;
            assert_eq!(children.len(), 1, "{opener}");
            assert_eq!(children[0].text, "Child", "{opener}");
            assert_eq!(children[0].children.len(), 1, "{opener}");
            assert_eq!(children[0].children[0].text, "Grandchild", "{opener}");
        }
    }

    #[test]
    fn test_parse_code_snippet_preserves_indentation() {
        // Test: Code snippet with indentation should preserve indentation after parsing
        // Current behavior: FAILS - indentation is lost due to trim()
        // Expected: Indentation preserved

        let markdown = "- Code:\n  ```rust\n  fn main() {\n      println!(\"Hello\");\n  }\n  ```";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];

        // Block text should contain the code snippet with preserved indentation
        let expected_text = "Code:\n```rust\nfn main() {\n    println!(\"Hello\");\n}\n```";
        assert_eq!(
            block.text, expected_text,
            "Code snippet indentation should be preserved"
        );

        // Verify specific indentation is present
        assert!(
            block.text.contains("    println!"),
            "4-space indentation should be preserved in code snippet"
        );
    }

    #[test]
    fn test_parse_nested_code_snippet_preserves_indentation() {
        // Test: Code snippet in nested block (indent_level > 0) preserves indentation
        // Current behavior: FAILS - indentation is lost
        // Expected: Indentation preserved

        let markdown = "- Parent\n\t- Code:\n\t  ```python\n\t  def hello():\n\t      print(\"Hello\")\n\t  ```";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let parent = &result.blocks[0];
        assert_eq!(parent.children.len(), 1);
        let child = &parent.children[0];

        // Child block should preserve code indentation
        let expected_text = "Code:\n```python\ndef hello():\n    print(\"Hello\")\n```";
        assert_eq!(
            child.text, expected_text,
            "Nested code snippet indentation should be preserved"
        );

        // Verify specific indentation is present
        assert!(
            child.text.contains("    print("),
            "4-space indentation should be preserved in nested code snippet"
        );
    }

    #[test]
    fn test_parse_code_snippet_with_mixed_indentation() {
        // Test: Code snippet with varying indentation levels
        // Current behavior: FAILS - all indentation is lost
        // Expected: All indentation levels preserved

        let markdown = "- Example:\n  ```javascript\n  function test() {\n    if (true) {\n      console.log(\"nested\");\n    }\n  }\n  ```";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];

        // Verify different indentation levels are preserved
        assert!(
            block.text.contains("  if (true)"),
            "2-space indentation should be preserved"
        );
        assert!(
            block.text.contains("    console.log"),
            "4-space indentation should be preserved"
        );
    }

    #[test]
    fn test_parse_code_snippet_with_tabs() {
        // Test: Code snippet using tabs for indentation
        // Current behavior: FAILS - tabs are lost
        // Expected: Tabs preserved

        let markdown = "- Code:\n  ```go\n  func main() {\n  \tprintln(\"Hello\")\n  }\n  ```";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];

        // Verify tab indentation is preserved
        assert!(
            block.text.contains("\tprintln"),
            "Tab indentation should be preserved in code snippet"
        );
    }

    #[test]
    fn test_parse_code_snippet_with_empty_lines() {
        // Test: Code snippet with empty lines (should preserve empty lines)
        // Current behavior: Should work (empty lines are preserved)
        // Expected: Empty lines preserved

        let markdown =
            "- Code:\n  ```rust\n  fn main() {\n  \n      println!(\"Hello\");\n  }\n  ```";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];

        // Count newlines - should have empty line preserved
        // Expected: "Code:\n```rust\nfn main() {\n\n    println!(\"Hello\");\n}\n```"
        // That's 6 newlines total (including the double newline for the empty line)
        let newline_count = block.text.matches('\n').count();
        assert_eq!(newline_count, 6, "Empty lines should be preserved");
    }

    #[test]
    fn test_roundtrip_code_snippet_indentation() {
        // Test: Round-trip (parse → serialize → parse) preserves code snippet indentation
        // Current behavior: FAILS - indentation lost on first parse
        // Expected: Indentation preserved through round-trip

        let original = "- Code:\n  ```rust\n  fn main() {\n      println!(\"Hello\");\n  }\n  ```";

        // First parse
        let result1 = parse_markdown_file(original);
        assert_eq!(result1.blocks.len(), 1);

        // Serialize
        let serialized_blocks = crate::core::markdown::serializer::traverse_blocks(&result1.blocks);
        let lines = crate::core::markdown::serializer::format_blocks(&serialized_blocks);
        let serialized = lines.join("\n");

        // Second parse
        let result2 = parse_markdown_file(&serialized);
        assert_eq!(result2.blocks.len(), 1);

        // Compare block text - should be identical
        assert_eq!(
            result1.blocks[0].text, result2.blocks[0].text,
            "Round-trip should preserve code snippet indentation"
        );

        // Verify indentation is still present
        assert!(
            result2.blocks[0].text.contains("    println!"),
            "4-space indentation should survive round-trip"
        );
    }

    #[test]
    fn test_parse_non_code_continuation_lines_trim_correctly() {
        // Test: Non-code continuation lines should still trim leading/trailing whitespace
        // This ensures our fix doesn't break normal text continuation lines
        // Expected: Normal text is trimmed (existing behavior)

        let markdown = "- First line\n     Second line with extra spaces   \n  Third line";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];

        // Non-code continuation lines should be trimmed
        let expected_text = "First line\nSecond line with extra spaces\nThird line";
        assert_eq!(block.text, expected_text, "Non-code text should be trimmed");
    }

    // ========================================
    // Frontmatter parsing tests (PP-2, PP-3)
    // ========================================

    #[test]
    fn test_parse_property_list_basic() {
        let result = parse_property_list("project, work, urgent");
        assert_eq!(result, vec!["project", "work", "urgent"]);
    }

    #[test]
    fn test_parse_property_list_with_slashes() {
        let result = parse_property_list("project/alpha, work\\tasks, personal note");
        assert_eq!(
            result,
            vec!["project/alpha", "work\\tasks", "personal note"]
        );
    }

    #[test]
    fn test_parse_property_list_with_whitespace() {
        let result = parse_property_list("  project  ,  work  ,  urgent  ");
        assert_eq!(result, vec!["project", "work", "urgent"]);
    }

    #[test]
    fn test_parse_property_list_single_value() {
        let result = parse_property_list("project");
        assert_eq!(result, vec!["project"]);
    }

    #[test]
    fn test_parse_property_list_empty() {
        let result = parse_property_list("");
        assert_eq!(result, Vec::<String>::new());
    }

    #[test]
    fn test_parse_property_list_empty_values_filtered() {
        let result = parse_property_list("project, , work, ,urgent");
        assert_eq!(result, vec!["project", "work", "urgent"]);
    }

    #[test]
    fn test_frontmatter_extraction_basic() {
        let markdown = "tags:: project, work\nalias:: Alpha\nstatus:: active\n\n- First block";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 4);
        assert_eq!(result.frontmatter[0], "tags:: project, work".to_string());
        assert_eq!(result.frontmatter[1], "alias:: Alpha".to_string());
        assert_eq!(result.frontmatter[2], "status:: active".to_string());
        assert_eq!(result.frontmatter[3], "".to_string());
        assert_eq!(result.blocks.len(), 1);
    }

    #[test]
    fn test_frontmatter_only_no_blocks() {
        let markdown = "tags:: project\nalias:: Test Page";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 2);
        assert_eq!(result.frontmatter[0], "tags:: project".to_string());
        assert_eq!(result.frontmatter[1], "alias:: Test Page".to_string());
        assert_eq!(result.blocks.len(), 0);
    }

    #[test]
    fn test_frontmatter_no_frontmatter() {
        let markdown = "- First block\n- Second block";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 0);
        assert_eq!(result.blocks.len(), 2);
    }

    #[test]
    fn test_frontmatter_empty_lines_preserved() {
        let markdown = "tags:: project\n\n\nalias:: Alpha\n\n- First block";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 5);
        assert_eq!(result.frontmatter[0], "tags:: project".to_string());
        assert_eq!(result.frontmatter[1], "".to_string());
        assert_eq!(result.frontmatter[2], "".to_string());
        assert_eq!(result.frontmatter[3], "alias:: Alpha".to_string());
        assert_eq!(result.frontmatter[4], "".to_string());
    }

    #[test]
    fn test_frontmatter_non_matching_lines_preserved() {
        let markdown =
            "# This is a heading\ntags:: project\nSome random text\nalias:: Alpha\n\n- First block";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 5);
        assert_eq!(result.frontmatter[0], "# This is a heading".to_string());
        assert_eq!(result.frontmatter[1], "tags:: project".to_string());
        assert_eq!(result.frontmatter[2], "Some random text".to_string());
        assert_eq!(result.frontmatter[3], "alias:: Alpha".to_string());
        assert_eq!(result.frontmatter[4], "".to_string());
    }

    #[test]
    fn test_normal_page_parser_treats_leading_heading_as_content_start() {
        let markdown = "# Heading\ntags:: still block property\n- Child";
        let result = parse_markdown_file_for_normal_page(markdown);

        assert!(result.frontmatter.is_empty());
        assert_eq!(result.blocks.len(), 2);
        assert_eq!(
            result.blocks[0].text,
            "# Heading\ntags:: still block property"
        );
        assert_eq!(result.blocks[1].text, "Child");
    }

    #[test]
    fn test_frontmatter_empty_file() {
        let markdown = "";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 0);
        assert_eq!(result.blocks.len(), 0);
    }

    #[test]
    fn test_frontmatter_with_slashes_and_backslashes() {
        let markdown = "tags:: project/alpha, work\\tasks, personal note\n\n- First block";
        let result = parse_markdown_file(markdown);

        assert_eq!(result.frontmatter.len(), 2);
        assert_eq!(
            result.frontmatter[0],
            "tags:: project/alpha, work\\tasks, personal note".to_string()
        );
        assert_eq!(result.frontmatter[1], "".to_string());
    }

    // ===== Comprehensive End-to-End Test (PP-6) =====

    #[test]
    fn test_frontmatter_comprehensive_all_features() {
        let markdown = concat!(
            "# This is a heading (ignored)\n",
            "tags:: project, work\n",
            "alias:: Alpha\n",
            "status:: active\n",
            "\n",
            "tags:: urgent\n",
            "alias:: Project Alpha\n",
            "priority:: high\n",
            "priority:: critical\n",
            "empty:: \n",
            "Some random text (ignored)\n",
            "\n",
            "- First block\n",
            "- Second block"
        );

        let result = parse_markdown_file(markdown);

        // Verify frontmatter extraction (lossless, includes headings, empty lines)
        assert_eq!(result.frontmatter.len(), 12);
        assert_eq!(
            result.frontmatter[0],
            "# This is a heading (ignored)".to_string()
        );
        assert_eq!(result.frontmatter[4], "".to_string());
        assert_eq!(
            result.frontmatter[10],
            "Some random text (ignored)".to_string()
        );
        assert_eq!(result.frontmatter[11], "".to_string());

        // Verify blocks are parsed correctly
        assert_eq!(result.blocks.len(), 2);
        assert_eq!(result.blocks[0].text, "First block");
        assert_eq!(result.blocks[1].text, "Second block");

        // REFACTOR-08: PageProperties conversion test removed
        // Properties are now stored as special blocks, not as PageProperties struct
        // Property block creation and merging is tested in persistence tests (REFACTOR-06)
    }

    #[test]
    fn test_parse_lines_empty_block_without_trailing_space() {
        // Test tolerant parsing: "-" without trailing space should be recognized as empty block
        // Note: parse_lines_into_blocks returns a FLAT list, hierarchy is built later
        let lines = vec![
            "- First block",
            "    - Child with text",
            "    -", // Empty block without trailing space
        ];

        let (blocks, warnings) = parse_lines_into_blocks(&lines, IndentStyle::FourSpaces);

        // Should have 3 blocks in flat list (before hierarchy building)
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].text, "First block");
        assert_eq!(blocks[0].indent_level, 0);
        assert_eq!(blocks[1].text, "Child with text");
        assert_eq!(blocks[1].indent_level, 1);
        assert_eq!(blocks[2].text, ""); // Empty block without trailing space
        assert_eq!(blocks[2].indent_level, 1);
        assert_eq!(warnings.len(), 0);
    }

    #[test]
    fn test_parse_markdown_file_empty_blocks_mixed() {
        // Test that both "- " and "-" are recognized as empty blocks
        // Use proper indentation (4 spaces for child, 8 spaces for grandchild)
        let content = "- [[Meeting 2026-02-05]]\n    - \"Thirteen items are far too many\" - Bob Example\n        - \"Just get things done\" - Alice Example\n    -";

        let result = parse_markdown_file(content);

        assert_eq!(result.blocks.len(), 1);
        assert_eq!(result.blocks[0].text, "[[Meeting 2026-02-05]]");
        assert_eq!(result.blocks[0].children.len(), 2);
        assert_eq!(
            result.blocks[0].children[0].text,
            "\"Thirteen items are far too many\" - Bob Example"
        );
        assert_eq!(result.blocks[0].children[0].children.len(), 1);
        assert_eq!(
            result.blocks[0].children[0].children[0].text,
            "\"Just get things done\" - Alice Example"
        );
        assert_eq!(result.blocks[0].children[1].text, ""); // Empty block without trailing space
        assert_eq!(result.warnings.len(), 0);
    }

    #[test]
    fn fence_markers_with_colons_still_open_and_close_code() {
        let markdown = concat!(
            "- Root\n",
            "  ```:: opener\n",
            "  owner:: Alice\n",
            "  - literal code block line\n",
            "  ```:: closer\n",
            "  - Child after fence"
        );
        let parsed = parse_markdown_file(markdown);
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].children.len(), 1);
        assert_eq!(
            parsed.blocks[0].text,
            "Root\n```:: opener\nowner:: Alice\n- literal code block line\n```:: closer"
        );
        assert_eq!(parsed.blocks[0].children[0].text, "Child after fence");
    }
}
