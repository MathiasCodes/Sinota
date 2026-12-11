//! Test utilities for UI integration testing
//!
//! This module provides reusable utilities for testing UI components and integration
//! between keymap, commands, and rendering. It enables automated verification of
//! UI functionality through buffer-based assertions.
//!
//! # Core Functions
//!
//! - [`render_page_to_buffer`] - Render a page view to a buffer (with default config)
//! - [`render_page_to_buffer_with_config`] - Render a page view with custom VisualConfig
//! - [`render_stream_to_buffer`] - Render a journal stream view to a buffer
//! - [`assert_buffer_contains`] - Assert text exists at a specific position
//! - [`assert_cursor_at`] - Assert cursor position in buffer
//! - [`assert_buffer_line`] - Assert entire line content
//!
//! # Helper Functions
//!
//! - [`create_test_document`] - Create a document with sample data
//! - [`create_test_executor`] - Create a command executor with test data
//! - [`setup_page_with_blocks`] - Create a page with multiple blocks
//! - [`setup_journal_stream`] - Create a journal stream with multiple days
//!
//! # Configuration Helpers
//!
//! - [`create_config_with_bullet`] - Create config with custom bullet prefix
//! - [`create_config_with_code_block_border`] - Create config with custom code block border
//! - [`create_config_with_indent`] - Create config with custom indent width
//!
//! # Usage Example
//!
//! ```rust
//! use sinota::ui::test_utils::*;
//! use sinota::core::commands::Command;
//!
//! // Create test executor
//! let (mut executor, _) = create_test_executor();
//!
//! // Execute command
//! executor.execute(Command::InsertText { text: "hello".to_string() });
//!
//! // Render to buffer with default config
//! let buffer = render_page_to_buffer(&executor, 80, 24);
//!
//! // Assert content (text starts at column 2 after bullet prefix "• ")
//! assert_buffer_contains(&buffer, "hello", (2, 0));
//! ```
//!
//! # Configuration Variant Testing Example
//!
//! ```rust
//! use sinota::ui::test_utils::*;
//! use sinota::core::config::BorderStyle;
//!
//! let (executor, _, _) = setup_page_with_blocks(&["```rust\nfn main() {}\n```"]);
//!
//! // Test with different border styles
//! let config = create_config_with_code_block_border(BorderStyle::Single);
//! let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
//! // Assert border characters are present
//! ```

use crate::core::commands::CommandExecutor;
use crate::core::config::{BorderStyle, VisualConfig};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::FormatCache;
use crate::core::view_mode::ViewMode;
use crate::render::viewport::Viewport;
use crate::render::wrap::WrapCache;
use crate::ui::page_search::PageSearchState;
use crate::ui::renderer::{
    PageViewportWidget, StreamViewportWidget, SyntaxHighlightCache, ViewportRenderer,
};
use chrono::NaiveDate;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::prelude::Widget;
use ratatui::style::Color;

// ============================================================================
// Core Rendering Functions
// ============================================================================

/// Render a page view to a buffer with default configuration
///
/// This function renders the current page view of a CommandExecutor to a
/// ratatui Buffer using the default VisualConfig (with page header disabled).
///
/// For testing with custom configuration, use [`render_page_to_buffer_with_config`].
///
/// # Arguments
///
/// * `executor` - The command executor with the document to render
/// * `width` - Terminal width in characters
/// * `height` - Terminal height in characters
///
/// # Returns
///
/// A Buffer containing the rendered output
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
/// use sinota::core::commands::Command;
///
/// let (mut executor, _) = create_test_executor();
/// executor.execute(Command::InsertText { text: "test".to_string() });
/// let buffer = render_page_to_buffer(&executor, 80, 24);
/// // Text starts at column 2 after bullet prefix "• "
/// assert_buffer_contains(&buffer, "test", (2, 0));
/// ```
pub fn render_page_to_buffer(executor: &CommandExecutor, width: u16, height: u16) -> Buffer {
    let mut config = VisualConfig::default();
    config.page_header.enabled = false;
    render_page_to_buffer_with_config(executor, width, height, &config)
}

/// Render a page view to a buffer with custom configuration
///
/// This function renders the current page view of a CommandExecutor to a
/// ratatui Buffer using a custom VisualConfig. This is useful for testing
/// how different configuration options affect rendering.
///
/// # Arguments
///
/// * `executor` - The command executor with the document to render
/// * `width` - Terminal width in characters
/// * `height` - Terminal height in characters
/// * `config` - The VisualConfig to use for rendering
///
/// # Returns
///
/// A Buffer containing the rendered output
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
/// use sinota::core::config::BorderStyle;
///
/// let (executor, _, _) = setup_page_with_blocks(&["```rust\nfn main() {}\n```"]);
///
/// // Test with custom border style
/// let config = create_config_with_code_block_border(BorderStyle::Single);
/// let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
/// // Assert border characters are present
/// ```
pub fn render_page_to_buffer_with_config(
    executor: &CommandExecutor,
    width: u16,
    height: u16,
    config: &VisualConfig,
) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);

    // Get rendering components
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();

    // Set viewport focus to current cursor block
    // This is critical - without a focused block, the renderer returns empty rows
    if let Some(cursor) = executor.editor_mode().cursor() {
        viewport.set_focus(cursor.block_id);
    } else {
        // Fallback: try to find any block in the current page
        if let ViewMode::SinglePage(ref page_key) = executor.view_mode
            && let Some(page) = executor.document.get_page(page_key)
            && let Some(&first_block) = page.root_blocks.first()
        {
            viewport.set_focus(first_block);
        }
    }

    // Create renderer
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = executor.editor_mode();
    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        width as usize,
        config,
        &link_index,
    );

    // Build visual rows and render
    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, config, 0);
    Widget::render(widget, area, &mut buffer);

    buffer
}

pub fn render_page_to_buffer_with_search(
    executor: &CommandExecutor,
    width: u16,
    height: u16,
    config: &VisualConfig,
    page_search: &PageSearchState,
) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);

    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();

    if let Some(cursor) = executor.editor_mode().cursor() {
        viewport.set_focus(cursor.block_id);
    } else if let ViewMode::SinglePage(ref page_key) = executor.view_mode
        && let Some(page) = executor.document.get_page(page_key)
        && let Some(&first_block) = page.root_blocks.first()
    {
        viewport.set_focus(first_block);
    }

    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = executor.editor_mode();
    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        width as usize,
        config,
        &link_index,
    );
    renderer.set_page_search(page_search);

    let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, config, 0);
    Widget::render(widget, area, &mut buffer);

    buffer
}

/// Render a journal stream view to a buffer
///
/// This function renders the journal stream view of a CommandExecutor to a
/// ratatui Buffer.
///
/// # Arguments
///
/// * `executor` - The command executor with the document to render
/// * `width` - Terminal width in characters
/// * `height` - Terminal height in characters
///
/// # Returns
///
/// A Buffer containing the rendered output
///
/// # Note
///
/// This function requires the executor to be in JournalStream view mode.
/// For testing stream rendering, use `setup_journal_stream` to create
/// an executor with the correct view mode.
pub fn render_stream_to_buffer(executor: &CommandExecutor, width: u16, height: u16) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);

    // Get rendering components
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::default();

    // Set viewport focus to current cursor block
    if let Some(cursor) = executor.editor_mode().cursor() {
        viewport.set_focus(cursor.block_id);
    }

    // Create renderer
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = executor.editor_mode();
    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        width as usize,
        &config,
        &link_index,
    );

    // Collect stream blocks from view mode
    let stream_blocks = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => {
            use crate::core::view_mode::StreamBlock;
            let mut blocks = Vec::new();

            // Iterate through dates in loaded range
            for date in loaded_range.iter_newest_first() {
                blocks.push(StreamBlock::date_header(date));

                // Get page for this date
                let page_name = crate::core::journal::format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                if let Some(page) = executor.document.get_page(&page_key) {
                    for &block_id in &page.root_blocks {
                        blocks.push(StreamBlock::content_block(block_id, page_key.clone(), date));
                    }
                }
            }
            blocks
        }
        _ => Vec::new(), // Not in stream mode, return empty
    };

    // Build visual rows and render
    let (stream_rows, cursor_pos, _had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    let widget = StreamViewportWidget::new(stream_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    buffer
}

// ============================================================================
// Assertion Functions
// ============================================================================

/// Assert that a buffer contains specific text at a given position
///
/// # Arguments
///
/// * `buffer` - The buffer to check
/// * `text` - The text to search for
/// * `position` - The (x, y) position where the text should start
///
/// # Panics
///
/// Panics if the text is not found at the specified position
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// let (executor, _, _) = setup_page_with_blocks(&["hello world"]);
/// let buffer = render_page_to_buffer(&executor, 80, 24);
/// // Text starts at column 2 after bullet prefix "• "
/// assert_buffer_contains(&buffer, "hello", (2, 0));
/// ```
pub fn assert_buffer_contains(buffer: &Buffer, text: &str, position: (u16, u16)) {
    let (x, y) = position;
    let area = buffer.area();

    // Check bounds
    assert!(
        x < area.width && y < area.height,
        "Position ({}, {}) is out of bounds (width: {}, height: {})",
        x,
        y,
        area.width,
        area.height
    );

    // Extract text from buffer at position
    let mut actual = String::new();
    for (i, _ch) in text.chars().enumerate() {
        let current_x = x + i as u16;
        if current_x >= area.width {
            break;
        }
        actual.push_str(buffer[(current_x, y)].symbol());
    }

    assert_eq!(
        actual, text,
        "Expected '{}' at position ({}, {}), but found '{}'",
        text, x, y, actual
    );
}

/// Assert that the cursor is rendered at a specific buffer position.
///
/// Cursor rendering in viewport widgets is style-based (white background,
/// black foreground). This assertion validates that the cursor style appears
/// exactly once in the buffer and matches the expected coordinates.
///
/// # Arguments
///
/// * `buffer` - The buffer to check
/// * `x` - Expected x position
/// * `y` - Expected y position
///
/// # Panics
///
/// Panics if the cursor is not found at the specified position
pub fn assert_cursor_at(buffer: &Buffer, x: u16, y: u16) {
    let area = buffer.area();

    assert!(
        x < area.width && y < area.height,
        "Cursor position ({}, {}) is out of bounds (width: {}, height: {})",
        x,
        y,
        area.width,
        area.height
    );

    let expected_cell = &buffer[(x, y)];
    assert_eq!(
        expected_cell.bg,
        Color::White,
        "Expected cursor background at ({}, {}), found {:?}",
        x,
        y,
        expected_cell.bg
    );
    assert_eq!(
        expected_cell.fg,
        Color::Black,
        "Expected cursor foreground at ({}, {}), found {:?}",
        x,
        y,
        expected_cell.fg
    );

    let mut cursor_cells: Vec<(u16, u16)> = Vec::new();
    for row in 0..area.height {
        for col in 0..area.width {
            let cell = &buffer[(col, row)];
            if cell.bg == Color::White && cell.fg == Color::Black {
                cursor_cells.push((col, row));
            }
        }
    }

    assert!(
        cursor_cells.contains(&(x, y)),
        "Cursor style was not found at expected position ({}, {}). Found at: {:?}",
        x,
        y,
        cursor_cells
    );
    assert_eq!(
        cursor_cells.len(),
        1,
        "Expected exactly one rendered cursor cell, found {} at {:?}",
        cursor_cells.len(),
        cursor_cells
    );
}

/// Assert that a specific line in the buffer matches expected content
///
/// # Arguments
///
/// * `buffer` - The buffer to check
/// * `line_no` - The line number (0-based)
/// * `expected` - The expected line content
///
/// # Panics
///
/// Panics if the line content doesn't match
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// let (executor, _, _) = setup_page_with_blocks(&["First block"]);
/// let buffer = render_page_to_buffer(&executor, 80, 24);
/// // Line includes bullet prefix "• "
/// assert_buffer_line(&buffer, 0, "• First block");
/// ```
pub fn assert_buffer_line(buffer: &Buffer, line_no: u16, expected: &str) {
    let area = buffer.area();

    assert!(
        line_no < area.height,
        "Line {} is out of bounds (height: {})",
        line_no,
        area.height
    );

    // Extract entire line from buffer
    let mut actual = String::new();
    for x in 0..area.width {
        actual.push_str(buffer[(x, line_no)].symbol());
    }

    // Trim trailing spaces for comparison
    let actual = actual.trim_end();
    let expected = expected.trim_end();

    assert_eq!(
        actual, expected,
        "Line {} content mismatch.\nExpected: '{}'\nActual:   '{}'",
        line_no, expected, actual
    );
}

/// Get the text content of a specific line in the buffer
///
/// # Arguments
///
/// * `buffer` - The buffer to read from
/// * `line_no` - The line number (0-based)
///
/// # Returns
///
/// The line content as a String (with trailing spaces trimmed)
pub fn get_buffer_line(buffer: &Buffer, line_no: u16) -> String {
    let area = buffer.area();

    assert!(
        line_no < area.height,
        "Line {} is out of bounds (height: {})",
        line_no,
        area.height
    );

    let mut line = String::new();
    for x in 0..area.width {
        line.push_str(buffer[(x, line_no)].symbol());
    }

    line.trim_end().to_string()
}

// ============================================================================
// Helper Functions for Test Setup
// ============================================================================

/// Create a test document with sample data
///
/// Creates a document with a default page containing one empty block.
///
/// # Returns
///
/// A Document with basic test data
pub fn create_test_document() -> Document {
    let mut doc = Document::new();
    doc.get_or_create_page("default".to_string());
    let page_key = PageKey::from_name("default");
    let block = doc.create_block();
    doc.add_root_block_to_page(&page_key, block);
    doc
}

/// Create a command executor with test data
///
/// Creates a CommandExecutor with a default document and cursor positioned
/// at the first block.
///
/// # Returns
///
/// A CommandExecutor ready for testing
pub fn create_test_executor() -> (CommandExecutor, crate::core::index::LinkIndex) {
    use crate::core::index::LinkIndex;
    use std::cell::RefCell;
    use std::rc::Rc;

    let doc = create_test_document();
    let page_key = PageKey::from_name("default");
    let page = doc.get_page(&page_key).unwrap();
    let block_id = page.root_blocks[0];
    let cursor = Cursor::new(block_id, 0);

    // Create a LinkIndex wrapped in Rc<RefCell<>>
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor =
        CommandExecutor::with_document_and_cursor(doc, cursor, Rc::clone(&link_index), 1000);

    // Return executor and a new LinkIndex for testing
    // (The executor has its own Rc<RefCell<LinkIndex>>)
    (executor, LinkIndex::new())
}

/// Set up a page with multiple blocks containing specified text
///
/// # Arguments
///
/// * `texts` - Array of text content for each block
///
/// # Returns
///
/// A tuple of (CommandExecutor, PageKey, Vec<BlockId>)
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// let (executor, page_key, blocks) = setup_page_with_blocks(&["First", "Second", "Third"]);
/// assert_eq!(blocks.len(), 3);
/// ```
pub fn setup_page_with_blocks(texts: &[&str]) -> (CommandExecutor, PageKey, Vec<BlockId>) {
    use crate::core::index::LinkIndex;
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut doc = Document::new();
    doc.get_or_create_page("test".to_string());
    let page_key = PageKey::from_name("test");

    let mut block_ids = Vec::new();
    for text in texts {
        let block = doc.create_block();
        doc.get_block_mut(&block).unwrap().insert_text(0, text);
        doc.add_root_block_to_page(&page_key, block);
        block_ids.push(block);
    }

    let cursor = Cursor::new(block_ids[0], 0);
    // Create a LinkIndex wrapped in Rc<RefCell<>>
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);

    (executor, page_key, block_ids)
}

/// Set up a journal stream with multiple days
///
/// Creates a document with journal pages for consecutive days.
///
/// # Arguments
///
/// * `start_date` - The starting date for the journal
/// * `num_days` - Number of consecutive days to create
/// * `blocks_per_day` - Number of blocks to create per day
///
/// # Returns
///
/// A tuple of (CommandExecutor, Vec<(NaiveDate, PageKey, Vec<BlockId>)>)
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
/// use chrono::NaiveDate;
///
/// let start = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
/// let (executor, days) = setup_journal_stream(start, 3, 2);
/// assert_eq!(days.len(), 3);
/// ```
pub fn setup_journal_stream(
    start_date: NaiveDate,
    num_days: usize,
    blocks_per_day: usize,
) -> (CommandExecutor, Vec<(NaiveDate, PageKey, Vec<BlockId>)>) {
    use crate::core::index::LinkIndex;
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut doc = Document::new();
    let mut days = Vec::new();

    for i in 0..num_days {
        let date = start_date + chrono::Duration::days(i as i64);
        let page_name = crate::core::journal::format_journal_filename(date);
        doc.get_or_create_page(page_name.clone());
        let page_key = PageKey::from_name(&page_name);

        let mut block_ids = Vec::new();
        for j in 0..blocks_per_day {
            let block = doc.create_block();
            let text = format!("Day {} Block {}", i + 1, j + 1);
            doc.get_block_mut(&block).unwrap().insert_text(0, &text);
            doc.add_root_block_to_page(&page_key, block);
            block_ids.push(block);
        }

        days.push((date, page_key, block_ids));
    }

    // Create executor with cursor on first block of first day
    let first_block = days[0].2[0];
    let cursor = Cursor::new(first_block, 0);
    // Create a LinkIndex wrapped in Rc<RefCell<>>
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);

    // Set view mode to journal stream
    let end_date = start_date + chrono::Duration::days((num_days - 1) as i64);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: start_date,
        loaded_range: crate::core::view_mode::DateRange::new(start_date, end_date),
    };

    (executor, days)
}

/// Create a page with hierarchical blocks (parent-child relationships)
///
/// # Arguments
///
/// * `structure` - Array of (text, depth) tuples defining the hierarchy
///
/// # Returns
///
/// A tuple of (CommandExecutor, PageKey, Vec<BlockId>)
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// let structure = vec![
///     ("Parent", 0),
///     ("Child 1", 1),
///     ("Child 2", 1),
/// ];
/// let (executor, page_key, blocks) = setup_hierarchical_page(&structure);
/// ```
pub fn setup_hierarchical_page(
    structure: &[(&str, usize)],
) -> (CommandExecutor, PageKey, Vec<BlockId>) {
    use crate::core::index::LinkIndex;
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut doc = Document::new();
    doc.get_or_create_page("test".to_string());
    let page_key = PageKey::from_name("test");

    let mut block_ids = Vec::new();
    let mut parent_stack: Vec<(usize, BlockId)> = Vec::new();

    for (text, depth) in structure {
        let block = doc.create_block();
        doc.get_block_mut(&block).unwrap().insert_text(0, text);

        // Find parent based on depth
        while let Some((parent_depth, _)) = parent_stack.last() {
            if parent_depth >= depth {
                parent_stack.pop();
            } else {
                break;
            }
        }

        if let Some((_, parent_id)) = parent_stack.last() {
            // Add as child by setting parent relationship
            doc.set_parent(&block, Some(*parent_id));
        } else {
            // Add as root
            doc.add_root_block_to_page(&page_key, block);
        }

        parent_stack.push((*depth, block));
        block_ids.push(block);
    }

    let cursor = Cursor::new(block_ids[0], 0);
    // Create a LinkIndex wrapped in Rc<RefCell<>>
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::with_document_and_cursor(doc, cursor, link_index, 1000);

    (executor, page_key, block_ids)
}

// ============================================================================
// Configuration Helper Functions
// ============================================================================

/// Create a VisualConfig with a custom standard bullet
///
/// This helper creates a VisualConfig with all default settings except for
/// the standard bullet, which is set to the provided value.
///
/// # Arguments
///
/// * `prefix` - The standard bullet to use (e.g., "• ", "- ", "* ", "")
///
/// # Returns
///
/// A VisualConfig with the custom standard bullet
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// // Create a config with custom bullet
/// let config = create_config_with_bullet("- ");
/// assert_eq!(config.standard_bullet, "- ");
/// assert_eq!(config.page_header.enabled, false);
/// ```
pub fn create_config_with_bullet(prefix: &str) -> VisualConfig {
    VisualConfig {
        standard_bullet: prefix.to_string(),
        page_header: crate::core::config::PageHeaderConfig {
            enabled: false,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Create a VisualConfig with a custom code block border style
///
/// This helper creates a VisualConfig with all default settings except for
/// the code block border style, which is set to the provided value.
///
/// # Arguments
///
/// * `style` - The border style to use (None, Single, Double, Rounded)
///
/// # Returns
///
/// A VisualConfig with the custom code block border style
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
/// use sinota::core::config::BorderStyle;
///
/// let (executor, _, _) = setup_page_with_blocks(&["```rust\nfn main() {}\n```"]);
///
/// // Test with single-line border
/// let config = create_config_with_code_block_border(BorderStyle::Single);
/// let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
/// // Assert border characters are present
/// ```
pub fn create_config_with_code_block_border(style: BorderStyle) -> VisualConfig {
    let mut config = VisualConfig::default();
    config.code_block.border_style = style;
    config.page_header.enabled = false; // Disable for simpler test output
    config
}

/// Create a VisualConfig with a custom indent width
///
/// This helper creates a VisualConfig with all default settings except for
/// the indent width, which is set to the provided value.
///
/// # Arguments
///
/// * `width` - The indent width in spaces (e.g., 0, 2, 4)
///
/// # Returns
///
/// A VisualConfig with the custom indent width
///
/// # Example
///
/// ```rust
/// use sinota::ui::test_utils::*;
///
/// let structure = vec![("Parent", 0), ("Child", 1)];
/// let (executor, _, _) = setup_hierarchical_page(&structure);
///
/// // Test with 4-space indent
/// let config = create_config_with_indent(4);
/// let buffer = render_page_to_buffer_with_config(&executor, 80, 24, &config);
/// // Assert child is indented by 4 spaces
/// ```
pub fn create_config_with_indent(width: usize) -> VisualConfig {
    VisualConfig {
        indent_width: width,
        page_header: crate::core::config::PageHeaderConfig {
            enabled: false,
            ..Default::default()
        },
        ..Default::default()
    }
}
