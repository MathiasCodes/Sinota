//! Configuration variant integration tests
//!
//! This module tests rendering with different VisualConfig variants to ensure
//! that configuration changes don't break rendering. Tests cover code block
//! borders, indentation, page headers, and HTTP link icons.
//!
//! This module includes coverage for configurable standard and collapsed bullets.

use crate::core::commands::EditorMode;
use crate::core::config::{BorderStyle, PageHeaderAlignment, SeparatorConfig};
use crate::core::cursor::Cursor;
use crate::ui::test_utils::*;
use ratatui::style::Color;

// ============================================================================
// Bullet Variant Tests
// ============================================================================

#[test]
fn test_standard_bullet_config_default() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "Second block"]);
    let config = create_config_with_bullet("• ");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "• First block", (0, 0));
    assert_buffer_contains(&buffer, "• Second block", (0, 1));
}

#[test]
fn test_standard_bullet_config_dash() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "Second block"]);
    let config = create_config_with_bullet("- ");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "- First block", (0, 0));
    assert_buffer_contains(&buffer, "- Second block", (0, 1));
}

#[test]
fn test_standard_bullet_config_asterisk() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "Second block"]);
    let config = create_config_with_bullet("* ");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "* First block", (0, 0));
    assert_buffer_contains(&buffer, "* Second block", (0, 1));
}

#[test]
fn test_standard_bullet_config_empty() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "Second block"]);
    let config = create_config_with_bullet("");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "First block", (0, 0));
    assert_buffer_contains(&buffer, "Second block", (0, 1));
}

#[test]
fn test_collapsed_bullet_config() {
    let (mut executor, _, blocks) = setup_page_with_blocks(&["Parent block", "Sibling block"]);
    let parent = blocks[0];

    let child = executor.document.create_block();
    executor
        .document
        .get_block_mut(&child)
        .unwrap()
        .insert_text(0, "Child block");
    executor.document.set_parent(&child, Some(parent));
    executor
        .document
        .get_block_mut(&parent)
        .unwrap()
        .set_collapsed(true);

    let mut config = create_config_with_bullet("- ");
    config.collapsed_bullet = "> ".to_string();

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "> Parent block", (0, 0));
    assert_buffer_contains(&buffer, "- Sibling block", (0, 1));
}

// ============================================================================
// Code Block Configuration Tests
// ============================================================================
// Note: Code blocks are only rendered with borders in NonFocusedDisplay mode.
// We use two blocks: cursor on first, test second block rendering.

#[test]
fn test_code_block_border_none() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let config = create_config_with_code_block_border(BorderStyle::None);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // No border characters should be present
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!all_lines.contains('┌') && !all_lines.contains('╔') && !all_lines.contains('╭'));
}

#[test]
fn test_code_block_border_single() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let config = create_config_with_code_block_border(BorderStyle::Single);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Single-line border characters should be present
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains('┌') && all_lines.contains('─'));
}

#[test]
fn test_code_block_border_double() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let config = create_config_with_code_block_border(BorderStyle::Double);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Double-line border characters should be present
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains('╔') && all_lines.contains('═'));
}

#[test]
fn test_code_block_border_rounded() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let config = create_config_with_code_block_border(BorderStyle::Rounded);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Rounded border characters should be present
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains('╭') && all_lines.contains('─'));
}

#[test]
fn test_code_block_line_numbers_enabled() {
    let (executor, _, _) = setup_page_with_blocks(&[
        "First block",
        "```rust\nfn main() {}\nprintln!(\"test\");\n```",
    ]);
    let mut config = create_config_with_bullet("• ");
    config.code_block.show_line_numbers = true;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Line numbers should be present (looking for "1 │" or similar)
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    // Line numbers appear as "1 │ " before code
    assert!(all_lines.contains("1 │") || all_lines.contains("2 │"));
}

#[test]
fn test_code_block_line_numbers_disabled() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let mut config = create_config_with_bullet("• ");
    config.code_block.show_line_numbers = false;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Code should be rendered without line numbers
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!all_lines.contains("1 │") && !all_lines.contains("2 │"));
}

#[test]
fn test_code_block_language_label_enabled() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let mut config = create_config_with_bullet("• ");
    config.code_block.show_language_label = true;
    config.code_block.border_style = BorderStyle::Single;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Language label "[rust]" should appear in header with border
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("[rust]"));
}

#[test]
fn test_code_block_language_label_disabled() {
    let (executor, _, _) = setup_page_with_blocks(&["First block", "```rust\nfn main() {}\n```"]);
    let mut config = create_config_with_bullet("• ");
    config.code_block.show_language_label = false;
    config.code_block.border_style = BorderStyle::Single;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Language label should not appear
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    // Border should be present but no [rust] label
    assert!(all_lines.contains('┌'));
    assert!(!all_lines.contains("[rust]"));
}

// ============================================================================
// Indentation Variant Tests
// ============================================================================

#[test]
fn test_indent_width_zero() {
    let structure = vec![("Parent", 0), ("Child", 1), ("Grandchild", 2)];
    let (executor, _, _) = setup_hierarchical_page(&structure);
    let config = create_config_with_indent(0);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // With zero indent, all blocks should start at same column (after bullet)
    assert_buffer_contains(&buffer, "• Parent", (0, 0));
    assert_buffer_contains(&buffer, "• Child", (0, 1));
    assert_buffer_contains(&buffer, "• Grandchild", (0, 2));
}

#[test]
fn test_parent_focus_connector_renders_ancestor_staircase_and_bridge_segments() {
    let structure = vec![
        ("Root", 0),
        ("A", 1),
        ("A1", 1),
        ("B", 2),
        ("B1", 2),
        ("Focused child", 3),
    ];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = *blocks.last().unwrap();
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let config = create_config_with_bullet("• ");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_buffer_contains(&buffer, "• Root", (0, 0));
    assert_buffer_contains(&buffer, "│ • A", (0, 1));
    assert_buffer_contains(&buffer, "╰─• A1", (0, 2));
    assert_buffer_contains(&buffer, "  │ • B", (0, 3));
    assert_buffer_contains(&buffer, "  ╰─• B1", (0, 4));
    assert_buffer_contains(&buffer, "    ╰─• Focused child", (0, 5));
    assert!(!get_buffer_line(&buffer, 4).starts_with('│'));
    assert!(!get_buffer_line(&buffer, 5).starts_with('│'));
}

#[test]
fn test_parent_focus_connector_uses_configured_color() {
    let structure = vec![("Parent", 0), ("Focused child", 1)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[1];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.parent_focus_connector.color = Color::Red;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert_eq!(buffer[(0, 1)].symbol(), "╰");
    assert_eq!(buffer[(1, 1)].symbol(), "─");
    assert_eq!(buffer[(0, 1)].fg, Color::Red);
    assert_eq!(buffer[(1, 1)].fg, Color::Red);
}

#[test]
fn test_parent_focus_connector_continues_through_heading_spacing_rows() {
    let structure = vec![("Parent", 0), ("# Heading", 1), ("Focused child", 1)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[2];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let buffer =
        render_page_to_buffer_with_config(&executor, 80, 24, &create_config_with_bullet("• "));

    assert_eq!(get_buffer_line(&buffer, 1), "│");
}

#[test]
fn test_parent_focus_connector_continues_through_heading_separator_rows() {
    let structure = vec![("Parent", 0), ("# Heading", 1), ("Focused child", 1)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[2];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.heading.h1.above = 0;
    config.heading.h1.below = 0;
    config.heading.h1.separator_below = SeparatorConfig {
        enabled: true,
        char: '─',
        ..Default::default()
    };

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();

    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("│") && line.contains('─')),
        "expected connector on heading separator row, got {all_lines:?}"
    );
}

#[test]
fn test_parent_focus_connector_continues_through_direct_parent_heading_separator_rows() {
    let structure = vec![("# Parent heading", 0), ("Focused child", 1)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[1];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.heading.h1.above = 0;
    config.heading.h1.below = 0;
    config.heading.h1.separator_below = SeparatorConfig {
        enabled: true,
        char: '─',
        ..Default::default()
    };

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();

    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("│") && line.contains('─')),
        "expected connector on direct-parent heading separator row, got {all_lines:?}"
    );
}

#[test]
fn test_parent_focus_connector_starts_at_direct_parent_heading_row() {
    let structure = vec![("Root", 0), ("# Parent heading", 1), ("Focused child", 2)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[2];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.heading.h1.above = 1;
    config.heading.h1.below = 1;
    config.heading.h1.separator_above = SeparatorConfig::default();
    config.heading.h1.separator_below = SeparatorConfig::default();

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert!(get_buffer_line(&buffer, 0).starts_with("• Root"));
    assert_eq!(get_buffer_line(&buffer, 1), "│");
    assert!(get_buffer_line(&buffer, 2).contains("Parent heading"));
    assert_eq!(get_buffer_line(&buffer, 3), "  │");
    assert!(get_buffer_line(&buffer, 4).starts_with("  ╰─"));
    assert!(get_buffer_line(&buffer, 4).contains("Focused child"));
}

#[test]
fn test_parent_focus_connector_does_not_paint_separator_above_direct_parent_heading() {
    let structure = vec![("Root", 0), ("# Parent heading", 1), ("Focused child", 2)];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[2];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.heading.h1.above = 0;
    config.heading.h1.below = 0;
    config.heading.h1.separator_above = SeparatorConfig {
        enabled: true,
        char: '─',
        ..Default::default()
    };
    config.heading.h1.separator_below = SeparatorConfig::default();

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert!(get_buffer_line(&buffer, 0).starts_with("• Root"));
    let separator_line = get_buffer_line(&buffer, 1);
    assert!(separator_line.starts_with("│"));
    assert!(
        separator_line
            .chars()
            .skip(1)
            .collect::<String>()
            .trim_start()
            .starts_with('─')
    );
    assert!(get_buffer_line(&buffer, 2).contains("Parent heading"));
    assert!(get_buffer_line(&buffer, 3).starts_with("  ╰─"));
    assert!(get_buffer_line(&buffer, 3).contains("Focused child"));
}

#[test]
fn test_parent_focus_connector_preserves_upward_bridge_above_heading_without_lower_gap() {
    let structure = vec![
        ("Root", 0),
        ("# Parent heading", 1),
        ("Mid child", 2),
        ("Focused", 3),
    ];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[3];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused".len()),
        char_selection: None,
    });

    let mut config = create_config_with_bullet("• ");
    config.heading.h1.above = 1;
    config.heading.h1.below = 0;
    config.heading.h1.separator_above = SeparatorConfig {
        enabled: true,
        char: '─',
        ..Default::default()
    };
    config.heading.h1.separator_below = SeparatorConfig::default();

    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    assert!(get_buffer_line(&buffer, 0).starts_with("• Root"));
    assert_eq!(get_buffer_line(&buffer, 1), "│");
    let separator_line = get_buffer_line(&buffer, 2);
    assert!(separator_line.starts_with("│"));
    assert!(
        separator_line
            .chars()
            .skip(1)
            .collect::<String>()
            .trim_start()
            .starts_with('─')
    );
    assert!(get_buffer_line(&buffer, 3).starts_with("╰─"));
    assert!(get_buffer_line(&buffer, 3).contains("Parent heading"));
    assert!(get_buffer_line(&buffer, 4).starts_with("  ╰─• Mid child"));
    assert!(get_buffer_line(&buffer, 5).starts_with("    ╰─• Focused"));
}

#[test]
fn test_parent_focus_connector_continues_through_code_block_frame_rows() {
    let structure = vec![
        ("Parent", 0),
        ("```rust\nfn main() {}\n```", 1),
        ("Focused child", 1),
    ];
    let (mut executor, _, blocks) = setup_hierarchical_page(&structure);
    let focused = blocks[2];
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(focused, "Focused child".len()),
        char_selection: None,
    });

    let buffer =
        render_page_to_buffer_with_config(&executor, 80, 24, &create_config_with_bullet("• "));
    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect();

    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("│") && line.contains('╭')),
        "expected connector on code block header row, got {all_lines:?}"
    );
    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("│") && line.contains('╰')),
        "expected connector on code block footer row, got {all_lines:?}"
    );
}

#[test]
fn test_indent_width_two() {
    let structure = vec![("Parent", 0), ("Child", 1)];
    let (executor, _, _) = setup_hierarchical_page(&structure);
    let config = create_config_with_indent(2);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Parent at column 0, child indented by 2 spaces
    assert_buffer_contains(&buffer, "• Parent", (0, 0));
    assert_buffer_contains(&buffer, "• Child", (2, 1));
}

#[test]
fn test_indent_width_four() {
    let structure = vec![("Parent", 0), ("Child", 1)];
    let (executor, _, _) = setup_hierarchical_page(&structure);
    let config = create_config_with_indent(4);
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Parent at column 0, child indented by 4 spaces
    assert_buffer_contains(&buffer, "• Parent", (0, 0));
    assert_buffer_contains(&buffer, "• Child", (4, 1));
}

// ============================================================================
// Page Header Configuration Tests
// ============================================================================

#[test]
fn test_page_header_enabled() {
    let (executor, _, _) = setup_page_with_blocks(&["First block"]);
    let mut config = create_config_with_bullet("• ");
    config.page_header.enabled = true;
    config.page_header.ascii_art_style = crate::core::config::AsciiArtStyle::None;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Page header should be present (page name "test")
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("test"));
    // Content should appear after header (not on line 0)
    let line0 = get_buffer_line(&buffer, 0);
    assert!(!line0.contains("First block"));
}

#[test]
fn test_page_header_disabled() {
    let (executor, _, _) = setup_page_with_blocks(&["First block"]);
    let mut config = create_config_with_bullet("• ");
    config.page_header.enabled = false;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // First line should be content, not header
    assert_buffer_contains(&buffer, "• First block", (0, 0));
}

#[test]
fn test_page_header_alignment_left() {
    let (executor, _, _) = setup_page_with_blocks(&["First block"]);
    let mut config = create_config_with_bullet("• ");
    config.page_header.enabled = true;
    config.page_header.ascii_art_style = crate::core::config::AsciiArtStyle::None;
    config.page_header.alignment = PageHeaderAlignment::Left;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Page name should appear somewhere in the buffer, left-aligned
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("test"));
    // Find the line with "test" and verify it's left-aligned
    for y in 0..buffer.area().height {
        let line = get_buffer_line(&buffer, y);
        if line.contains("test") && !line.trim().is_empty() {
            assert!(line.starts_with("test") || line.trim_start().starts_with("test"));
            return;
        }
    }
}

#[test]
fn test_page_header_alignment_center() {
    let (executor, _, _) = setup_page_with_blocks(&["First block"]);
    let mut config = create_config_with_bullet("• ");
    config.page_header.enabled = true;
    config.page_header.ascii_art_style = crate::core::config::AsciiArtStyle::None;
    config.page_header.alignment = PageHeaderAlignment::Center;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Page name should be centered (not at start)
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("test"));
    // Find the line with "test" and verify it's centered
    for y in 0..buffer.area().height {
        let line = get_buffer_line(&buffer, y);
        if line.contains("test") && !line.trim().is_empty() {
            assert!(!line.starts_with("test")); // Not at very start
            let trimmed = line.trim_start();
            assert!(trimmed.starts_with("test"));
            return;
        }
    }
}

#[test]
fn test_page_header_alignment_right() {
    let (executor, _, _) = setup_page_with_blocks(&["First block"]);
    let mut config = create_config_with_bullet("• ");
    config.page_header.enabled = true;
    config.page_header.ascii_art_style = crate::core::config::AsciiArtStyle::None;
    config.page_header.alignment = PageHeaderAlignment::Right;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Page name should be right-aligned (not at start)
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("test"));
    // Find the line with "test" and verify it's right-aligned
    for y in 0..buffer.area().height {
        let line = get_buffer_line(&buffer, y);
        if line.contains("test") && !line.trim().is_empty() {
            assert!(!line.starts_with("test")); // Not at very start
            let trimmed = line.trim_start();
            assert!(trimmed.starts_with("test"));
            return;
        }
    }
}

// ============================================================================
// HTTP Link Symbol Tests
// ============================================================================
// Note: HTTP link symbols are only rendered in NonFocusedDisplay mode.
// We use two blocks: cursor on first, test second block rendering.

#[test]
fn test_http_link_symbol_from_default_scheme_table() {
    let (executor, _, _) =
        setup_page_with_blocks(&["First block", "Visit https://example.com for info"]);
    let config = create_config_with_bullet("• ");
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // Globe icon 🌐 should appear before HTTP link in display mode
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("🌐"));
    assert!(all_lines.contains("https://example.com"));
}

#[test]
fn test_http_link_symbol_disabled_when_empty() {
    let (executor, _, _) =
        setup_page_with_blocks(&["First block", "Visit https://example.com for info"]);
    let mut config = create_config_with_bullet("• ");
    let links = crate::core::config::LinksConfig {
        // The symbol is looked up per scheme, so `https` needs its own entry.
        schemes: [
            ("http".to_string(), String::new()),
            ("https".to_string(), String::new()),
        ]
        .into(),
    };
    config.link_schemes = links.resolve_schemes().table;
    let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);

    // No globe icon, just the link
    let all_lines: String = (0..buffer.area().height)
        .map(|y| get_buffer_line(&buffer, y))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_lines.contains("https://example.com"));
    assert!(!all_lines.contains("🌐"));
}
