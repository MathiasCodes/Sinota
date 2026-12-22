// Public API for future features
#![allow(dead_code)]

// Type definitions for the renderer module

use crate::core::document::BlockId;
use chrono::NaiveDate;
use ratatui::style::{Color, Style};
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParentFocusConnectorKind {
    #[default]
    None,
    Vertical,
    Corner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ParentFocusConnector {
    pub kind: ParentFocusConnectorKind,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuoteRowKind {
    #[default]
    None,
    Quote,
    Attribution,
    /// Row of a callout block (`spec/60-content-formatting.md` §3.4B): the
    /// bullet column shows the callout bar instead of the bullet.
    Callout(crate::core::format::CalloutKind),
}

/// A renderable visual row with block context
#[derive(Debug, Clone)]
pub struct VisualRow {
    /// The block this row belongs to
    pub block_id: BlockId,
    /// Visual line index within the block
    pub line_index: usize,
    /// The text slice for this row (Cow allows both static and owned strings)
    pub text: Cow<'static, str>,
    /// Tree depth (for indentation)
    pub depth: usize,
    /// Styled spans over the text slice (byte offsets in this slice)
    pub spans: Vec<VisualSpan>,
    /// Code block role for this row (header/content/footer)
    pub code_block_role: Option<crate::ui::renderer::CodeBlockRole>,
    /// Language identifier if inside a code block
    pub code_block_language: Option<String>,
    /// Line number within the code block (1-based), only on first wrapped row
    pub code_line_number: Option<usize>,
    /// Total number of lines in the code block (for width calculation)
    pub code_total_lines: Option<usize>,
    /// Table row role for table-rendered rows (header/body/divider/border).
    pub table_row_role: Option<crate::ui::renderer::TableRowRole>,
    /// Inline image placements for this row (display-text byte offsets).
    pub inline_images: Vec<InlineImagePlacement>,
    /// Row kind (content vs spacing)
    pub kind: VisualRowKind,
    /// Whether this row is part of the selected block subtree (for highlight)
    pub selected: bool,
    /// Prefix of the block; drawing and coordinate mapping use it
    pub prefix: super::BlockPrefix,
    /// Parent-to-focus connector markers for prefix rendering
    pub parent_focus_connector: Vec<ParentFocusConnector>,
    /// Optional quote/attribution rendering hint for non-focused display rows;
    /// callout rows carry their kind in both focus modes
    pub quote_kind: QuoteRowKind,
    /// Task cockpit table columns around the row text (`spec/180-task-cockpit.md`
    /// §3.4). When set, the painter draws these cells instead of a bullet and
    /// confines the row text to the Task column.
    pub task_table: Option<Box<TaskTableColumns>>,
}

/// One fixed-width cell of a task cockpit table row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTableCell {
    /// Cell text; never wider than `width` terminal cells.
    pub text: String,
    /// Column width in terminal cells.
    pub width: usize,
    /// Style patched over the row base style.
    pub style: Style,
}

impl TaskTableCell {
    pub fn blank(width: usize) -> Self {
        Self {
            text: String::new(),
            width,
            style: Style::default(),
        }
    }
}

/// Cells of a task cockpit table row. Leading cells precede the Task column,
/// trailing cells follow it; adjacent columns are separated by one space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTableColumns {
    pub leading: Vec<TaskTableCell>,
    /// Width of the Task column in terminal cells.
    pub task_width: usize,
    pub trailing: Vec<TaskTableCell>,
    /// Text painted at the start of the Task column before the row text: the
    /// presentation indentation and bullet of the first row of a block, or
    /// blanks of the same width on its continuation rows.
    pub prefix: String,
    /// `Some(task)` when the row belongs to the child subtree of `task`
    /// (`spec/180-task-cockpit.md` §3.5) instead of being a task row itself.
    /// Child rows carry blank cells and are never selectable.
    pub child_of: Option<BlockId>,
}

impl TaskTableColumns {
    /// Terminal cells taken by [`Self::prefix`].
    pub fn prefix_width(&self) -> usize {
        unicode_width::UnicodeWidthStr::width(self.prefix.as_str())
    }

    /// Whether the row belongs to a task's child subtree.
    pub fn is_child(&self) -> bool {
        self.child_of.is_some()
    }

    /// Cells from the end of the indentation to the start of the Task column.
    pub fn leading_width(&self) -> usize {
        self.leading.iter().map(|cell| cell.width + 1).sum()
    }

    /// Cells from the end of the Task column to the end of the row.
    pub fn trailing_width(&self) -> usize {
        self.trailing.iter().map(|cell| 1 + cell.width).sum()
    }
}

impl VisualRow {
    /// Line index used to paint the prefix of a separator row other than a
    /// full-width one. Such rows are blank in front, except the horizontal
    /// rule of a numbered item, which shows its number.
    pub(super) fn separator_prefix_line(&self) -> usize {
        usize::from(!(self.line_index == usize::MAX && self.prefix.is_number()))
    }

    /// Whether the row is part of a cockpit task's child subtree. Such rows
    /// carry the child block's identity but are never selectable and never
    /// own cockpit cells.
    pub fn is_cockpit_child_row(&self) -> bool {
        self.task_table
            .as_deref()
            .is_some_and(|columns| columns.is_child())
    }

    /// The task a click on this cockpit row selects: the owner of a child
    /// row, otherwise the row's own block.
    pub fn cockpit_click_target(&self) -> BlockId {
        self.task_table
            .as_deref()
            .and_then(|columns| columns.child_of)
            .unwrap_or(self.block_id)
    }

    /// Kind of the framed callout this row belongs to (header, content or
    /// footer row), `None` for every other row. A callout never carries real
    /// code-block rows, so its code-block role marks the frame rows.
    pub fn callout_frame_kind(&self) -> Option<crate::core::format::CalloutKind> {
        match (self.quote_kind, self.code_block_role) {
            (QuoteRowKind::Callout(kind), Some(_)) => Some(kind),
            _ => None,
        }
    }

    /// For the top or bottom border of a code block, the step to the code row
    /// next to it, which a click on the border addresses; `None` for every
    /// other row.
    pub fn code_border_step(&self) -> Option<isize> {
        match self.code_style_role()? {
            crate::ui::renderer::CodeBlockRole::Header => Some(1),
            crate::ui::renderer::CodeBlockRole::Footer => Some(-1),
            crate::ui::renderer::CodeBlockRole::Content => None,
        }
    }

    /// Code-block role for code-block styling: `None` for callout frame rows,
    /// which share the role only to place header, content and footer rows.
    pub fn code_style_role(&self) -> Option<crate::ui::renderer::CodeBlockRole> {
        if self.callout_frame_kind().is_some() {
            None
        } else {
            self.code_block_role
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualSpan {
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineImagePlacement {
    pub start: usize,
    pub end: usize,
    pub target: String,
    /// Position of this placement within its `ImagePlaceholder` group
    /// (0-indexed). `0` for non-placeholder placements. Together with
    /// `group_total_rows` this tells the renderer how to crop the
    /// image when only part of the group is visible.
    pub group_row_offset: usize,
    /// Total number of rows in the `ImagePlaceholder` group this
    /// placement belongs to. `0` for non-placeholder placements (i.e.,
    /// the placement marks the markup byte range on a Content row,
    /// not a reserved image row).
    pub group_total_rows: usize,
}

// Static strings for common row types (avoids allocations)
pub(super) const EMPTY_ROW_TEXT: &str = "";
pub(super) const ERROR_ROW_TEXT: &str = "⚠ render error — block hidden (see log)";

/// Type of date header row in journal stream mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateHeaderRow {
    /// Empty spacing line above or below the date header.
    Spacing,
    /// The main date text row (e.g., "── 2025-12-21 ──").
    DateText,
    /// A separator line (e.g., "────────────").
    Separator,
    /// A line of ASCII art text (index indicates which line of the art).
    AsciiArtLine(usize),
}

/// Type of page header row in single-page mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageHeaderRow {
    /// Empty spacing line above or below the page header.
    Spacing,
    /// The main page text row (page name).
    PageText,
    /// A separator line (e.g., "────────────").
    Separator,
    /// A line of ASCII art text (index indicates which line of the art).
    AsciiArtLine(usize),
}

/// A visual row in journal stream mode, which can be a date header or content.
#[derive(Debug, Clone)]
pub enum StreamVisualRow {
    /// A date header row (not editable, cursor skips).
    DateHeader {
        date: NaiveDate,
        /// Type of date header row.
        row_type: DateHeaderRow,
        /// Formatted text for this row.
        text: String,
        /// Horizontal alignment for this row.
        alignment: crate::core::config::DateHeaderAlignment,
        /// Style (foreground/background colors) for this row.
        style: Style,
    },
    /// A content row from a block.
    Content(VisualRow),
    /// A backlinks section header or source page header (not editable, cursor skips).
    BacklinksHeader {
        /// Header text ("Backlinks" or source page name).
        text: String,
        /// Style (foreground/background colors, typically bold or italic).
        style: Style,
        /// True for "Backlinks" section header, false for source page headers.
        is_section_header: bool,
    },
    /// Empty spacing row between backlink groups (not editable, cursor skips).
    BacklinksSpacing,
}

impl StreamVisualRow {
    /// Create date header rows (may be multiple rows for separators/ASCII art).
    ///
    /// # Arguments
    /// * `date` - The date to display
    /// * `config` - Configuration for date header styling
    /// * `width` - Viewport width for separator lines
    ///
    /// # Returns
    /// A vector of StreamVisualRow, which may include:
    /// - Separator rows (if configured)
    /// - Date text row (always present)
    /// - ASCII art rows (if configured, placeholder for DH-B3)
    pub fn date_header(
        date: NaiveDate,
        config: &crate::core::config::DateHeaderConfig,
        width: usize,
    ) -> Vec<Self> {
        use crate::core::view_mode::StreamBlock;

        let mut rows = Vec::new();

        // Build style for date text and ASCII art (not separators)
        let mut text_style = Style::default();
        if let Some(fg) = config.foreground_color.to_ratatui_color() {
            text_style = text_style.fg(fg);
        }
        if let Some(bg_color) = &config.background_color
            && let Some(bg) = bg_color.to_ratatui_color()
        {
            text_style = text_style.bg(bg);
        }

        // Add spacing above (before separator)
        let spacing_above = config.spacing.above.min(10); // Clamp to max 10
        for _ in 0..spacing_above {
            rows.push(StreamVisualRow::DateHeader {
                date,
                row_type: DateHeaderRow::Spacing,
                text: String::new(),
                alignment: config.alignment,
                style: Style::default(),
            });
        }

        // Add top separator if configured
        if config.separator_above {
            rows.push(StreamVisualRow::DateHeader {
                date,
                row_type: DateHeaderRow::Separator,
                text: "─".repeat(width),
                alignment: config.alignment,
                style: Style::default(), // Separators use default style (no colors)
            });
        }

        // Add ASCII art rows when style is active, otherwise add main date text row
        if config.ascii_art_style != crate::core::config::AsciiArtStyle::None {
            use crate::core::config::AsciiArtRenderer;

            // Format the date text first
            let date_text = StreamBlock::format_date_header(date, config);

            // Render as ASCII art
            let renderer = AsciiArtRenderer::new(config.ascii_art_style);
            let art_lines = renderer.render(&date_text);

            // Add each line as a separate row
            for (index, line) in art_lines.iter().enumerate() {
                rows.push(StreamVisualRow::DateHeader {
                    date,
                    row_type: DateHeaderRow::AsciiArtLine(index),
                    text: line.clone(),
                    alignment: config.alignment,
                    style: text_style, // Apply colors to ASCII art
                });
            }
        } else {
            // Add main date text row (non-ASCII art)
            let date_text = StreamBlock::format_date_header(date, config);
            rows.push(StreamVisualRow::DateHeader {
                date,
                row_type: DateHeaderRow::DateText,
                text: date_text,
                alignment: config.alignment,
                style: text_style, // Apply colors to date text
            });
        }

        // Add bottom separator if configured
        if config.separator_below {
            rows.push(StreamVisualRow::DateHeader {
                date,
                row_type: DateHeaderRow::Separator,
                text: "─".repeat(width),
                alignment: config.alignment,
                style: Style::default(), // Separators use default style (no colors)
            });
        }

        // Add spacing below (after separator)
        let spacing_below = config.spacing.below.min(10); // Clamp to max 10
        for _ in 0..spacing_below {
            rows.push(StreamVisualRow::DateHeader {
                date,
                row_type: DateHeaderRow::Spacing,
                text: String::new(),
                alignment: config.alignment,
                style: Style::default(),
            });
        }

        rows
    }

    /// Create a content row from a VisualRow.
    pub fn content(row: VisualRow) -> Self {
        StreamVisualRow::Content(row)
    }

    /// Check if this is a date header.
    pub fn is_date_header(&self) -> bool {
        matches!(self, StreamVisualRow::DateHeader { .. })
    }

    /// Get the date if this is a date header row.
    pub fn date(&self) -> Option<NaiveDate> {
        match self {
            StreamVisualRow::DateHeader { date, .. } => Some(*date),
            StreamVisualRow::Content(_)
            | StreamVisualRow::BacklinksHeader { .. }
            | StreamVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the date header row type if this is a date header.
    pub fn row_type(&self) -> Option<&DateHeaderRow> {
        match self {
            StreamVisualRow::DateHeader { row_type, .. } => Some(row_type),
            StreamVisualRow::Content(_)
            | StreamVisualRow::BacklinksHeader { .. }
            | StreamVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the alignment if this is a date header row.
    pub fn alignment(&self) -> Option<&crate::core::config::DateHeaderAlignment> {
        match self {
            StreamVisualRow::DateHeader { alignment, .. } => Some(alignment),
            StreamVisualRow::Content(_)
            | StreamVisualRow::BacklinksHeader { .. }
            | StreamVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the block ID if this is a content row.
    pub fn block_id(&self) -> Option<BlockId> {
        match self {
            StreamVisualRow::Content(row) => Some(row.block_id),
            StreamVisualRow::DateHeader { .. }
            | StreamVisualRow::BacklinksHeader { .. }
            | StreamVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the text content.
    pub fn text(&self) -> &str {
        match self {
            StreamVisualRow::DateHeader { text, .. } => text,
            StreamVisualRow::Content(row) => &row.text,
            StreamVisualRow::BacklinksHeader { text, .. } => text,
            StreamVisualRow::BacklinksSpacing => "",
        }
    }

    pub fn is_selected(&self) -> bool {
        matches!(self, StreamVisualRow::Content(row) if row.selected)
    }
}

/// A visual row in single-page mode, which can be a page header or content.
#[derive(Debug, Clone)]
pub enum PageVisualRow {
    /// A page header row (not editable, cursor skips).
    PageHeader {
        page_name: String,
        /// Type of page header row.
        row_type: PageHeaderRow,
        /// Formatted text for this row.
        text: String,
        /// Horizontal alignment for this row.
        alignment: crate::core::config::PageHeaderAlignment,
        /// Style (foreground/background colors) for this row.
        style: Style,
    },
    /// A property row (frontmatter metadata, not editable in this phase).
    Property {
        /// Property key (e.g., "tags", "alias", "status")
        key: String,
        /// Property value (e.g., "project, work" or "active")
        value: String,
        /// Formatted text for this row (e.g., "tags:: project, work")
        text: String,
        /// Style (foreground/background colors)
        style: Style,
    },
    /// Separator row between properties and content blocks (not editable, cursor skips).
    PropertySeparator {
        /// Rendered separator text (e.g., "────────────").
        text: String,
        /// Style (foreground/background colors).
        style: Style,
    },
    /// A content row from a block.
    Content(VisualRow),
    /// A backlinks section header or source page header (not editable, cursor skips).
    BacklinksHeader {
        /// Header text ("Backlinks" or source page name).
        text: String,
        /// Style (foreground/background colors, typically bold or italic).
        style: Style,
        /// True for "Backlinks" section header, false for source page headers.
        is_section_header: bool,
    },
    /// A non-selectable detail line with inline styled segments.
    StyledBacklinksHeader {
        text: String,
        style: Style,
        spans: Vec<VisualSpan>,
        is_section_header: bool,
        task_owner: Option<BlockId>,
        compact_detail: Option<String>,
        compact_time_range: Option<(usize, usize)>,
    },
    /// Empty spacing row between backlink groups (not editable, cursor skips).
    BacklinksSpacing,
}

impl PageVisualRow {
    /// Create page header rows (may be multiple rows for separators/ASCII art).
    ///
    /// # Arguments
    /// * `page_name` - The page name to display
    /// * `config` - Configuration for page header styling
    /// * `width` - Viewport width for separator lines
    ///
    /// # Returns
    /// A vector of PageVisualRow, which may include:
    /// - Spacing rows (if configured)
    /// - Separator rows (if configured)
    /// - Page text row or ASCII art rows
    pub fn page_header(
        page_name: String,
        config: &crate::core::config::PageHeaderConfig,
        width: usize,
    ) -> Vec<Self> {
        let mut rows = Vec::new();

        // Build style for page text and ASCII art (not separators)
        let mut text_style = Style::default();
        if let Some(fg) = config.foreground_color.to_ratatui_color() {
            text_style = text_style.fg(fg);
        }
        if let Some(bg_color) = &config.background_color
            && let Some(bg) = bg_color.to_ratatui_color()
        {
            text_style = text_style.bg(bg);
        }

        // Add spacing above (before separator)
        let spacing_above = config.spacing.above.min(10); // Clamp to max 10
        for _ in 0..spacing_above {
            rows.push(PageVisualRow::PageHeader {
                page_name: page_name.clone(),
                row_type: PageHeaderRow::Spacing,
                text: String::new(),
                alignment: config.alignment,
                style: Style::default(),
            });
        }

        // Add top separator if configured
        if config.separator_above {
            rows.push(PageVisualRow::PageHeader {
                page_name: page_name.clone(),
                row_type: PageHeaderRow::Separator,
                text: "─".repeat(width),
                alignment: config.alignment,
                style: Style::default(), // Separators use default style (no colors)
            });
        }

        // Add ASCII art rows when style is active, otherwise add main page text row
        if config.ascii_art_style != crate::core::config::AsciiArtStyle::None {
            use crate::core::config::AsciiArtRenderer;

            // Render page name as ASCII art
            let renderer = AsciiArtRenderer::new(config.ascii_art_style);
            let art_lines = renderer.render(&page_name);

            // Add each line as a separate row
            for (index, line) in art_lines.iter().enumerate() {
                rows.push(PageVisualRow::PageHeader {
                    page_name: page_name.clone(),
                    row_type: PageHeaderRow::AsciiArtLine(index),
                    text: line.clone(),
                    alignment: config.alignment,
                    style: text_style, // Apply colors to ASCII art
                });
            }
        } else {
            // Add main page text row (non-ASCII art)
            rows.push(PageVisualRow::PageHeader {
                page_name: page_name.clone(),
                row_type: PageHeaderRow::PageText,
                text: page_name.clone(),
                alignment: config.alignment,
                style: text_style, // Apply colors to page text
            });
        }

        // Add bottom separator if configured
        if config.separator_below {
            rows.push(PageVisualRow::PageHeader {
                page_name: page_name.clone(),
                row_type: PageHeaderRow::Separator,
                text: "─".repeat(width),
                alignment: config.alignment,
                style: Style::default(), // Separators use default style (no colors)
            });
        }

        // Add spacing below (after separator)
        let spacing_below = config.spacing.below.min(10); // Clamp to max 10
        for _ in 0..spacing_below {
            rows.push(PageVisualRow::PageHeader {
                page_name: page_name.clone(),
                row_type: PageHeaderRow::Spacing,
                text: String::new(),
                alignment: config.alignment,
                style: Style::default(),
            });
        }

        rows
    }

    /// Create a content row from a VisualRow.
    pub fn content(row: VisualRow) -> Self {
        PageVisualRow::Content(row)
    }

    /// Check if this is a page header.
    pub fn is_page_header(&self) -> bool {
        matches!(self, PageVisualRow::PageHeader { .. })
    }

    /// Get the page name if this is a page header row.
    pub fn page_name(&self) -> Option<&str> {
        match self {
            PageVisualRow::PageHeader { page_name, .. } => Some(page_name),
            PageVisualRow::Content(_)
            | PageVisualRow::Property { .. }
            | PageVisualRow::PropertySeparator { .. }
            | PageVisualRow::BacklinksHeader { .. }
            | PageVisualRow::StyledBacklinksHeader { .. }
            | PageVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the page header row type if this is a page header.
    pub fn row_type(&self) -> Option<&PageHeaderRow> {
        match self {
            PageVisualRow::PageHeader { row_type, .. } => Some(row_type),
            PageVisualRow::Content(_)
            | PageVisualRow::Property { .. }
            | PageVisualRow::PropertySeparator { .. }
            | PageVisualRow::BacklinksHeader { .. }
            | PageVisualRow::StyledBacklinksHeader { .. }
            | PageVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the alignment if this is a page header row.
    pub fn alignment(&self) -> Option<&crate::core::config::PageHeaderAlignment> {
        match self {
            PageVisualRow::PageHeader { alignment, .. } => Some(alignment),
            PageVisualRow::Content(_)
            | PageVisualRow::Property { .. }
            | PageVisualRow::PropertySeparator { .. }
            | PageVisualRow::BacklinksHeader { .. }
            | PageVisualRow::StyledBacklinksHeader { .. }
            | PageVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the block ID if this is a content row.
    pub fn block_id(&self) -> Option<BlockId> {
        match self {
            PageVisualRow::Content(row) => Some(row.block_id),
            PageVisualRow::PageHeader { .. }
            | PageVisualRow::Property { .. }
            | PageVisualRow::PropertySeparator { .. }
            | PageVisualRow::BacklinksHeader { .. }
            | PageVisualRow::StyledBacklinksHeader { .. }
            | PageVisualRow::BacklinksSpacing => None,
        }
    }

    /// Get the text content.
    pub fn text(&self) -> &str {
        match self {
            PageVisualRow::PageHeader { text, .. } => text,
            PageVisualRow::Property { text, .. } => text,
            PageVisualRow::PropertySeparator { text, .. } => text,
            PageVisualRow::Content(row) => &row.text,
            PageVisualRow::BacklinksHeader { text, .. } => text,
            PageVisualRow::StyledBacklinksHeader { text, .. } => text,
            PageVisualRow::BacklinksSpacing => "",
        }
    }

    /// Check if this is a selected content row.
    pub fn is_selected(&self) -> bool {
        matches!(self, PageVisualRow::Content(row) if row.selected)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualRowKind {
    Content,
    /// Layout-reserved row for inline image rendering.
    /// This row is non-focusable and exists only to reserve viewport height.
    ImagePlaceholder,
    Spacing,
    ErrorPlaceholder,
    /// A separator line for a heading (above or below the heading text).
    /// The separator character and width are stored in the VisualRow's text field.
    HeadingSeparator,
    /// Synthetic, read-only duration or repair warning for a source block.
    DerivedDuration,
    MermaidDiagram,
}

/// Default background color for selection highlight (dark gray, closer to black for better contrast)
pub const SELECTION_BG: Color = Color::Rgb(40, 40, 40);
