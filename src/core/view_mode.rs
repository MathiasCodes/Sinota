// Public API for future features
#![allow(dead_code)]

// View Mode module
//
// Responsibilities:
// - Define ViewMode enum for SinglePage vs JournalStream modes
// - Provide DateRange helper for tracking loaded journal days
//
// Primary specs:
// - spec/40-rendering-pipeline.md (Section 11 View Modes)
// - spec/50-command-model.md (Section 9 View Mode Context)

use chrono::NaiveDate;

use crate::core::document::{BlockId, PageKey};
use crate::core::format::TaskStatus;

mod journal_helpers;
mod namespace_tag;
mod property_browse;
mod tasks_overview;

pub use journal_helpers::{
    find_next_journal_files, find_recent_journal_files, is_journal_page, parse_journal_date,
};
pub use namespace_tag::{
    NamespaceTagRow, collect_namespace_rows, collect_namespace_tag_rows, collect_tag_rows,
    remap_namespace_tag_row_position,
};
pub use property_browse::{
    PropertyBrowseRow, PropertyBrowseTarget, collect_property_key_rows,
    collect_property_value_rows, parse_property_target_query, property_key_row_at_position,
    property_value_row_at_position, remap_property_browse_row_position,
};
pub(crate) use tasks_overview::{
    CollectedTask, collect_all as collect_tasks_overview_metadata,
    collect_tasks_overview_projection_from_tasks,
};
#[allow(unused_imports)]
pub use tasks_overview::{
    collect_tasks_overview_projection, collect_tasks_overview_rows, count_tasks_overview_statuses,
    remap_tasks_overview_selection, tasks_overview_block_at_position, tasks_overview_task_position,
};

/// Range of dates loaded in journal stream mode.
/// Both start and end are inclusive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DateRange {
    /// Oldest date in range (inclusive)
    pub start: NaiveDate,
    /// Newest date in range (inclusive)
    pub end: NaiveDate,
}

impl DateRange {
    /// Create a new date range.
    /// Panics if start > end.
    pub fn new(start: NaiveDate, end: NaiveDate) -> Self {
        assert!(start <= end, "DateRange start must be <= end");
        DateRange { start, end }
    }

    /// Create a range containing a single date.
    pub fn single(date: NaiveDate) -> Self {
        DateRange {
            start: date,
            end: date,
        }
    }

    /// Check if the range contains a specific date.
    pub fn contains(&self, date: NaiveDate) -> bool {
        date >= self.start && date <= self.end
    }

    /// Extend the range to include an earlier date (if it's before start).
    pub fn extend_start(&mut self, date: NaiveDate) {
        if date < self.start {
            self.start = date;
        }
    }

    /// Extend the range to include a later date (if it's after end).
    pub fn extend_end(&mut self, date: NaiveDate) {
        if date > self.end {
            self.end = date;
        }
    }

    /// Get the number of days in the range (inclusive).
    pub fn len(&self) -> usize {
        (self.end - self.start).num_days() as usize + 1
    }

    /// Check if range is empty (should never happen with valid construction).
    pub fn is_empty(&self) -> bool {
        false // A valid range always contains at least one day
    }

    /// Iterate over all dates in the range from newest to oldest.
    pub fn iter_newest_first(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        DateRangeIterator {
            current: Some(self.end),
            end: self.start,
            direction: -1,
        }
    }

    /// Iterate over all dates in the range from oldest to newest.
    pub fn iter_oldest_first(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        DateRangeIterator {
            current: Some(self.start),
            end: self.end,
            direction: 1,
        }
    }
}

/// Iterator for DateRange
struct DateRangeIterator {
    current: Option<NaiveDate>,
    end: NaiveDate,
    direction: i64, // +1 for forward, -1 for backward
}

impl Iterator for DateRangeIterator {
    type Item = NaiveDate;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.current?;

        if self.direction > 0 && current > self.end {
            return None;
        }
        if self.direction < 0 && current < self.end {
            return None;
        }

        let result = current;
        self.current = current.checked_add_signed(chrono::Duration::days(self.direction));
        Some(result)
    }
}

/// View mode for the editor viewport.
/// Determines how blocks are collected and displayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewMode {
    /// Single page mode - displays blocks from exactly one page.
    /// This is the default mode for non-journal pages.
    SinglePage(PageKey),

    /// Journal stream mode - displays blocks from multiple journal pages.
    /// Pages are sorted chronologically (newest at top by default).
    JournalStream {
        /// The current focus date (anchor point for navigation).
        anchor_date: NaiveDate,
        /// Range of dates currently loaded into the stream.
        loaded_range: DateRange,
    },

    /// Virtual tasks overview mode - displays open tasks across all pages.
    TasksOverview {
        /// Configured title for the virtual tasks page.
        page_title: String,
    },

    /// Virtual namespace target view that lists descendant concrete pages.
    NamespaceTarget {
        /// Canonical namespace key (for example `project` or `project/alpha`)
        namespace_key: PageKey,
    },

    /// Virtual tag target view that lists source blocks for a tag query.
    TagTarget {
        /// Canonical lowercase tag key (without `tag:` prefix).
        tag_key: String,
    },

    /// Virtual property-key target view that lists known values for a property.
    PropertyKeyTarget {
        /// Canonical lowercase property key.
        property_key: String,
    },

    /// Virtual property key/value target view that lists matching source pages.
    PropertyValueTarget {
        /// Canonical lowercase property key.
        property_key: String,
        /// Canonical lowercase property value.
        property_value: String,
    },

    /// Block excerpt view — displays a single block and its subtree in a
    /// focused editing view. The underlying document is the source page.
    /// This is a transient view: it is never persisted across restarts.
    BlockExcerpt {
        /// The page that owns the excerpt root block.
        source_page: PageKey,
        /// The root block of the excerpt.
        root_block_id: BlockId,
    },
}

/// Grouping mode for the headless task cockpit projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TasksOverviewGrouping {
    #[default]
    Date,
    SourcePage,
}

/// Session-controlled projection options with an injectable reference day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TasksOverviewOptions {
    pub grouping: TasksOverviewGrouping,
    pub show_completed: bool,
    pub reference_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TasksOverviewDateGroup {
    Overdue,
    Today,
    Upcoming,
    NoDate,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TasksOverviewProjectionRow {
    GroupHeader(TasksOverviewDateGroup),
    SourcePageHeader {
        source_page_key: PageKey,
    },
    Task {
        source_page_key: PageKey,
        source_block_id: BlockId,
        status: TaskStatus,
        metadata: crate::core::format::ParsedTaskMetadata,
    },
}

impl TasksOverviewProjectionRow {
    pub fn source_block_id(&self) -> Option<BlockId> {
        match self {
            Self::Task {
                source_block_id, ..
            } => Some(*source_block_id),
            _ => None,
        }
    }

    pub fn status(&self) -> Option<TaskStatus> {
        match self {
            Self::Task { status, .. } => Some(*status),
            _ => None,
        }
    }
}

/// A row in the virtual Tasks Overview view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TasksOverviewRow {
    /// Non-selectable source page group header.
    SourcePageHeader { source_page_key: PageKey },
    /// Selectable task row mapped to a real source block.
    TaskRow {
        source_page_key: PageKey,
        source_block_id: BlockId,
        status: TaskStatus,
    },
}

impl TasksOverviewRow {
    pub fn source_page_key(&self) -> &PageKey {
        match self {
            Self::SourcePageHeader { source_page_key }
            | Self::TaskRow {
                source_page_key, ..
            } => source_page_key,
        }
    }
    pub fn source_block_id(&self) -> Option<BlockId> {
        match self {
            Self::TaskRow {
                source_block_id, ..
            } => Some(*source_block_id),
            _ => None,
        }
    }
    pub fn status(&self) -> Option<TaskStatus> {
        match self {
            Self::TaskRow { status, .. } => Some(*status),
            _ => None,
        }
    }
    pub fn is_selectable(&self) -> bool {
        matches!(self, Self::TaskRow { .. })
    }
}

/// Disambiguates where a block instance is rendered in Journal Stream mode.
///
/// The same `block_id` may appear in the main stream content and in one or more
/// backlinks sections, so cursor/selection targeting must include this context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamCursorContext {
    MainContent,
    Backlinks { host_page_key: PageKey },
}

/// Disambiguates where a block instance is rendered in SinglePage mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinglePageCursorContext {
    MainContent,
    Backlinks,
}

impl ViewMode {
    /// Create a SinglePage view mode for the given page.
    pub fn single_page(page_key: PageKey) -> Self {
        ViewMode::SinglePage(page_key)
    }

    /// Create a JournalStream view mode anchored on a specific date.
    /// Initially loads only the anchor date.
    pub fn journal_stream(anchor_date: NaiveDate) -> Self {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range: DateRange::single(anchor_date),
        }
    }

    /// Create a TasksOverview view mode with the configured title.
    pub fn tasks_overview(page_title: String) -> Self {
        ViewMode::TasksOverview { page_title }
    }

    /// Create a NamespaceTarget view mode for the given namespace key.
    pub fn namespace_target(namespace_key: PageKey) -> Self {
        ViewMode::NamespaceTarget { namespace_key }
    }

    /// Create a TagTarget view mode for the given canonical tag key.
    pub fn tag_target(tag_key: String) -> Self {
        ViewMode::TagTarget { tag_key }
    }

    /// Create a PropertyKeyTarget view mode for the given canonical property key.
    pub fn property_key_target(property_key: String) -> Self {
        ViewMode::PropertyKeyTarget { property_key }
    }

    /// Create a PropertyValueTarget view mode for the given canonical key/value target.
    pub fn property_value_target(property_key: String, property_value: String) -> Self {
        ViewMode::PropertyValueTarget {
            property_key,
            property_value,
        }
    }

    /// Check if currently in single page mode.
    pub fn is_single_page(&self) -> bool {
        matches!(self, ViewMode::SinglePage(_))
    }

    /// Check if currently in journal stream mode.
    pub fn is_journal_stream(&self) -> bool {
        matches!(self, ViewMode::JournalStream { .. })
    }

    /// Check if currently in tasks overview mode.
    pub fn is_tasks_overview(&self) -> bool {
        matches!(self, ViewMode::TasksOverview { .. })
    }

    /// Check if currently in namespace target mode.
    pub fn is_namespace_target(&self) -> bool {
        matches!(self, ViewMode::NamespaceTarget { .. })
    }

    /// Check if currently in tag target mode.
    pub fn is_tag_target(&self) -> bool {
        matches!(self, ViewMode::TagTarget { .. })
    }

    /// Check if currently in property-key target mode.
    pub fn is_property_key_target(&self) -> bool {
        matches!(self, ViewMode::PropertyKeyTarget { .. })
    }

    /// Check if currently in property-value target mode.
    pub fn is_property_value_target(&self) -> bool {
        matches!(self, ViewMode::PropertyValueTarget { .. })
    }

    /// Create a BlockExcerpt view mode for the given source page and root block.
    pub fn block_excerpt(source_page: PageKey, root_block_id: BlockId) -> Self {
        ViewMode::BlockExcerpt {
            source_page,
            root_block_id,
        }
    }

    /// Check if currently in block excerpt mode.
    pub fn is_block_excerpt(&self) -> bool {
        matches!(self, ViewMode::BlockExcerpt { .. })
    }
}

/// State for journal stream mode.
/// Tracks which journal pages are loaded and provides methods for
/// extending the loaded range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalStreamState {
    /// The current anchor date (focus point for navigation).
    pub anchor_date: NaiveDate,
    /// Range of dates currently loaded.
    pub loaded_range: DateRange,
}

impl JournalStreamState {
    /// Create a new journal stream state anchored on a specific date.
    /// Initially only the anchor date is loaded.
    pub fn new(anchor_date: NaiveDate) -> Self {
        JournalStreamState {
            anchor_date,
            loaded_range: DateRange::single(anchor_date),
        }
    }

    /// Create a journal stream state with a specific loaded range.
    pub fn with_range(anchor_date: NaiveDate, loaded_range: DateRange) -> Self {
        JournalStreamState {
            anchor_date,
            loaded_range,
        }
    }

    /// Check if a specific date is loaded in the stream.
    pub fn contains_date(&self, date: NaiveDate) -> bool {
        self.loaded_range.contains(date)
    }

    /// Add a day to the loaded range.
    /// Extends the range if the date is outside the current range.
    pub fn add_day(&mut self, date: NaiveDate) {
        if date < self.loaded_range.start {
            self.loaded_range.extend_start(date);
        } else if date > self.loaded_range.end {
            self.loaded_range.extend_end(date);
        }
        // If date is already in range, no change needed
    }

    /// Remove days from the start of the range.
    /// Returns the new start date.
    /// If count >= loaded days, only the anchor date remains.
    pub fn remove_oldest_days(&mut self, count: usize) -> NaiveDate {
        let days_loaded = self.loaded_range.len();
        if count >= days_loaded {
            // Keep at least the anchor date
            self.loaded_range = DateRange::single(self.anchor_date);
        } else {
            // Move start forward by count days
            if let Some(new_start) = self
                .loaded_range
                .start
                .checked_add_signed(chrono::Duration::days(count as i64))
                && new_start <= self.loaded_range.end
            {
                self.loaded_range.start = new_start;
            }
        }
        self.loaded_range.start
    }

    /// Remove days from the end of the range.
    /// Returns the new end date.
    /// If count >= loaded days, only the anchor date remains.
    pub fn remove_newest_days(&mut self, count: usize) -> NaiveDate {
        let days_loaded = self.loaded_range.len();
        if count >= days_loaded {
            // Keep at least the anchor date
            self.loaded_range = DateRange::single(self.anchor_date);
        } else {
            // Move end backward by count days
            if let Some(new_end) = self
                .loaded_range
                .end
                .checked_add_signed(chrono::Duration::days(-(count as i64)))
                && new_end >= self.loaded_range.start
            {
                self.loaded_range.end = new_end;
            }
        }
        self.loaded_range.end
    }

    /// Get the oldest loaded date.
    pub fn oldest_date(&self) -> NaiveDate {
        self.loaded_range.start
    }

    /// Get the newest loaded date.
    pub fn newest_date(&self) -> NaiveDate {
        self.loaded_range.end
    }

    /// Get the number of days currently loaded.
    pub fn days_loaded(&self) -> usize {
        self.loaded_range.len()
    }

    /// Update the anchor date (e.g., when navigating to a different day).
    pub fn set_anchor(&mut self, date: NaiveDate) {
        self.anchor_date = date;
        // Ensure anchor is in loaded range
        self.add_day(date);
    }

    /// Iterate over loaded dates from newest to oldest.
    pub fn iter_newest_first(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        self.loaded_range.iter_newest_first()
    }

    /// Iterate over loaded dates from oldest to newest.
    pub fn iter_oldest_first(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        self.loaded_range.iter_oldest_first()
    }
}

/// A block in the journal stream, which can be either a date header or content.
/// Used for rendering the stream view where multiple days are displayed together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamBlock {
    /// A date header row (not editable, cursor skips over it).
    /// Displayed as centered text like "── 2025-12-21 ──"
    DateHeader(NaiveDate),

    /// A content block from a journal page.
    /// Contains the block ID and the page it belongs to.
    ContentBlock {
        block_id: BlockId,
        page_key: PageKey,
        /// Date of the journal page this block belongs to
        date: NaiveDate,
    },
}

impl StreamBlock {
    /// Create a new date header.
    pub fn date_header(date: NaiveDate) -> Self {
        StreamBlock::DateHeader(date)
    }

    /// Create a new content block.
    pub fn content_block(block_id: BlockId, page_key: PageKey, date: NaiveDate) -> Self {
        StreamBlock::ContentBlock {
            block_id,
            page_key,
            date,
        }
    }

    /// Check if this is a date header.
    pub fn is_date_header(&self) -> bool {
        matches!(self, StreamBlock::DateHeader(_))
    }

    /// Check if this is a content block.
    pub fn is_content_block(&self) -> bool {
        matches!(self, StreamBlock::ContentBlock { .. })
    }

    /// Get the block ID if this is a content block.
    pub fn block_id(&self) -> Option<BlockId> {
        match self {
            StreamBlock::ContentBlock { block_id, .. } => Some(*block_id),
            StreamBlock::DateHeader(_) => None,
        }
    }

    /// Get the date associated with this stream block.
    pub fn date(&self) -> NaiveDate {
        match self {
            StreamBlock::DateHeader(date) => *date,
            StreamBlock::ContentBlock { date, .. } => *date,
        }
    }

    /// Format the date header text for display.
    /// Uses the provided configuration to expand template and apply padding.
    ///
    /// # Arguments
    /// * `date` - The date to format
    /// * `config` - Configuration for date header styling
    ///
    /// # Returns
    /// Formatted date header text with template expansion and padding applied
    pub fn format_date_header(
        date: NaiveDate,
        config: &crate::core::config::DateHeaderConfig,
    ) -> String {
        use crate::core::config::DateHeaderFormatter;

        // Expand template using formatter
        let formatter = DateHeaderFormatter::new(config.date_format.clone());
        let formatted = formatter.format(date);

        // Apply padding
        if config.padding > 0 {
            let padding_str = " ".repeat(config.padding);
            format!("{}{}{}", padding_str, formatted, padding_str)
        } else {
            formatted
        }
    }
}

#[cfg(test)]
mod tests;
