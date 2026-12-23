// CommandExecutor - Core executor struct and basic methods
//
// This module contains:
// - CommandExecutor struct definition
// - Constructors and initialization
// - Helper methods for command implementations

use crate::core::commands::structure::extract_markdown_table_selection_text;
use crate::core::commands::table_editor::parse_table_segment;
use crate::core::config::{
    BacklinksSortOrder, CalloutsConfig, DeleteStrategy, LinkSchemeTable, PersistenceConfig,
    SmartQuotes, TasksConfig,
};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, Page, PageKey};
use crate::core::format::number_marker_width;
use crate::core::index::LinkIndex;
use crate::core::page_stats::PageStats;
use crate::core::view_mode::{
    SinglePageCursorContext, StreamCursorContext, TasksOverviewGrouping, TasksOverviewOptions,
    ViewMode,
};
use crate::render::wrap::WrapCache;
use chrono::{Offset, TimeZone};
use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

use super::super::transaction::Transaction;
use super::super::types::{
    ContentBlockKeyAutocompleteState, DEFAULT_WRAP_WIDTH, EditorMode, PageLinkAutocompleteState,
    PropertyAutocompleteKind, PropertyAutocompleteState, StatusAlert, StatusAlertLevel,
    TagAutocompleteState,
};

type TasksOverviewProjectionCache = (
    u64,
    TasksOverviewOptions,
    Rc<[crate::core::view_mode::TasksOverviewProjectionRow]>,
);
type TasksOverviewMetadataCache = (u64, Rc<[crate::core::view_mode::CollectedTask]>);

fn cockpit_day_at_offset(
    now: chrono::DateTime<chrono::Utc>,
    offset: chrono::FixedOffset,
) -> chrono::NaiveDate {
    now.with_timezone(&offset).date_naive()
}

fn local_offset_at_utc(now: chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset {
    chrono::Local
        .offset_from_utc_datetime(&now.naive_utc())
        .fix()
}

/// Command executor
/// Executes commands against a Document and Cursor state
#[derive(Debug)]
pub struct CommandExecutor {
    /// The document being edited
    pub document: Document,

    /// Current view mode (SinglePage or JournalStream)
    pub view_mode: ViewMode,

    /// Link index for backlinks navigation awareness (Task BL-12)
    pub(in crate::core::commands) link_index: Rc<RefCell<LinkIndex>>,

    /// Wrap cache for visual line computations
    /// Public to allow synchronization with main rendering cache
    pub wrap_cache: WrapCache,

    /// Current wrap width used for visual mapping
    pub(in crate::core::commands) wrap_width: usize,

    /// Undo stack - contains transactions that can be undone
    pub(in crate::core::commands) undo_stack: Vec<Transaction>,

    /// Redo stack - contains transactions that can be redone
    /// Cleared when a new transaction is created
    pub(in crate::core::commands) redo_stack: Vec<Transaction>,

    /// Time window for coalescing InsertText transactions (in milliseconds)
    pub(in crate::core::commands) coalesce_window_ms: u64,

    /// Journal timezone (configurable, default to local offset)
    pub(in crate::core::commands) journal_tz: chrono::FixedOffset,

    /// Function used to obtain "now" in UTC (injectable for tests)
    pub(in crate::core::commands) now_fn: fn() -> chrono::DateTime<chrono::Utc>,
    /// Current local timezone offset resolver for cockpit reference dates.
    tasks_overview_offset_fn: fn(chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset,

    /// Editor mode (tri-state: Edit with cursor, Select with selection, or NoSelection)
    pub(in crate::core::commands) editor_mode: EditorMode,

    /// Terminal paste payload available only while dispatching a bracketed paste event.
    pub(in crate::core::commands) pending_terminal_paste_payload: Option<String>,

    /// Page link autocomplete state (Edit mode only)
    pub page_link_autocomplete: Option<PageLinkAutocompleteState>,
    pub(in crate::core::commands) page_link_autocomplete_disabled: Option<(BlockId, usize)>,
    pub(in crate::core::commands) page_link_autocomplete_allowed: Option<(BlockId, usize)>,

    /// Tag autocomplete state (Edit mode only)
    pub tag_autocomplete: Option<TagAutocompleteState>,
    pub(in crate::core::commands) tag_autocomplete_disabled: Option<(BlockId, usize)>,
    pub(in crate::core::commands) tag_autocomplete_allowed: Option<(BlockId, usize)>,

    /// Property autocomplete state (Edit mode only)
    pub property_autocomplete: Option<PropertyAutocompleteState>,
    pub content_block_key_autocomplete: Option<ContentBlockKeyAutocompleteState>,
    pub(in crate::core::commands) property_autocomplete_disabled:
        Option<(BlockId, PropertyAutocompleteKind, usize)>,
    pub(in crate::core::commands) property_autocomplete_allowed:
        Option<(BlockId, PropertyAutocompleteKind, usize)>,

    /// Cached page statistics for status bar display
    /// Invalidated on text changes, page switches, file reloads
    pub page_stats: PageStats,

    /// Flag to track if page_stats needs recomputation
    pub page_stats_dirty: bool,

    /// In-memory per-view state store (Task NAV-1)
    pub view_state_store: crate::core::view_state::ViewStateStore,

    /// Runtime-only identity and state of the active pane and optional reference pane.
    /// The legacy single-pane runtime fields remain the active primary-pane path
    /// until later Split View tasks add lifecycle and focus transitions.
    pub pane_state: crate::core::view_state::PaneState,

    /// Selectable row position for virtual property browse views.
    pub(in crate::core::commands) property_browse_row_position: Option<usize>,

    /// Selectable row position for virtual namespace and tag target views.
    pub(in crate::core::commands) namespace_tag_row_position: Option<usize>,

    /// Navigation history for back/forward navigation (Initiative 36, Task NH-2)
    pub navigation_history: crate::core::navigation_history::NavigationHistory,

    /// Return state for property area toggle (Alt+P)
    pub(in crate::core::commands) property_return_state: Option<EditorMode>,

    /// Backlinks sort order (kept in sync with visual config)
    pub(in crate::core::commands) backlinks_sort_order: BacklinksSortOrder,

    /// Maximum number of days to keep loaded in journal stream mode
    /// When this limit is exceeded, oldest or newest days are unloaded
    pub(in crate::core::commands) max_loaded_days: usize,

    /// Visual cursor disambiguation for journal stream rendering/navigation.
    /// Needed because a single block can be rendered in both main content
    /// and backlinks sections.
    pub(in crate::core::commands) stream_cursor_context: StreamCursorContext,

    /// Visual occurrence identity for SinglePage rendering and navigation.
    pub(in crate::core::commands) single_page_cursor_context: SinglePageCursorContext,

    /// Persistent status alert generated by command execution.
    /// Persists until explicitly dismissed or process exit.
    pub(in crate::core::commands) status_alert: Option<StatusAlert>,

    /// Workspace root used for persistence lifecycle commands.
    pub(in crate::core::commands) workspace_dir: Option<PathBuf>,

    /// Active persistence configuration.
    pub(in crate::core::commands) persistence_config: PersistenceConfig,

    /// Launcher used by `OpenConfigFile`.
    pub(in crate::core::commands) config_path_opener: fn(&Path) -> Result<(), io::Error>,

    /// Active page-delete strategy.
    pub(in crate::core::commands) delete_strategy: DeleteStrategy,

    /// System-trash mover used by `system_trash_auto` (replaceable in tests).
    pub(in crate::core::commands) trash_delete: fn(&Path) -> Result<(), io::Error>,

    /// Tasks Overview configuration.
    pub(in crate::core::commands) tasks_config: TasksConfig,
    /// Session-only task cockpit projection controls.
    pub(in crate::core::commands) tasks_overview_grouping: TasksOverviewGrouping,
    pub(in crate::core::commands) tasks_overview_show_completed: bool,
    tasks_overview_projection_cache: RefCell<Option<TasksOverviewProjectionCache>>,
    tasks_overview_metadata_cache: RefCell<Option<TasksOverviewMetadataCache>>,
    #[cfg(test)]
    pub(crate) tasks_overview_projection_rebuild_count: std::cell::Cell<usize>,
    #[cfg(test)]
    pub(crate) tasks_overview_metadata_collection_count: std::cell::Cell<usize>,
    /// Effective link schemes used to detect external links (fixed per run).
    pub(in crate::core::commands) link_schemes: Rc<LinkSchemeTable>,
    /// Callout configuration; framed callouts wrap narrower (fixed per run).
    pub(in crate::core::commands) callouts: CalloutsConfig,
    /// Display width of the bar segment of a bar-style callout (bar glyph and
    /// the gap of `visual.standard_bullet`); bar-style callouts wrap narrower.
    pub(in crate::core::commands) callout_bar_width: usize,
    /// Display width of `visual.standard_bullet` and of the marker behind a
    /// list number; numbered items wrap narrower by their difference plus the
    /// digits.
    pub(in crate::core::commands) standard_bullet_width: usize,
    pub(in crate::core::commands) number_marker_width: usize,
    /// Latest viewport height in rows for Select-mode page jumps.
    pub(in crate::core::commands) selection_jump_viewport_rows: usize,
    /// One-step guard that prevents immediate re-entry into table-row navigation
    /// after exiting at a row boundary on the same block and direction.
    pub(in crate::core::commands) table_row_boundary_exit: Option<(
        BlockId,
        crate::core::commands::selection::table_rows::TableRowNavDirection,
    )>,
    /// Config flag: auto-indent new block after heading-end Enter.
    pub(in crate::core::commands) auto_indent_after_heading_enter: bool,
    /// Config flag: auto fold transitions in task status cycling.
    pub(in crate::core::commands) task_status_auto_fold: bool,
    /// Config flag: typographic quotation marks for typed `"`.
    pub(in crate::core::commands) smart_quotes: SmartQuotes,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn clamp_edit_cursor_to_current_block(&mut self) {
        let (block_id, byte_offset) = match self.editor_mode.cursor() {
            Some(cursor) => (cursor.block_id, cursor.byte_offset),
            None => return,
        };

        let Some(block) = self.document.get_block(&block_id) else {
            return;
        };
        let len = block.text.len_bytes();

        // A stale anchor selects nothing and would panic the commands that
        // read it.
        if let EditorMode::Edit {
            char_selection: Some(selection),
            ..
        } = &self.editor_mode
            && !block
                .text_content()
                .is_char_boundary(selection.anchor_offset)
        {
            self.editor_mode.clear_char_selection();
        }

        let clamped_offset = byte_offset.min(len);
        if clamped_offset == byte_offset {
            return;
        }

        if let Some(cursor) = self.editor_mode.cursor_mut() {
            cursor.byte_offset = clamped_offset;
            cursor.clear_preferred_visual_x();
        }
    }

    /// Private helper to initialize common CommandExecutor fields
    fn init_executor(
        document: Document,
        view_mode: ViewMode,
        editor_mode: EditorMode,
        link_index: Rc<RefCell<LinkIndex>>,
        coalesce_window_ms: u64,
    ) -> Self {
        let local_tz = chrono::Local::now().offset().fix();
        let active_target = match &view_mode {
            ViewMode::SinglePage(page_key) => {
                crate::core::view_state::ViewTarget::SinglePage(page_key.clone())
            }
            ViewMode::JournalStream { .. } => crate::core::view_state::ViewTarget::JournalStream,
            ViewMode::TasksOverview { .. } => crate::core::view_state::ViewTarget::TasksOverview,
            ViewMode::NamespaceTarget { namespace_key } => {
                crate::core::view_state::ViewTarget::NamespaceTarget(namespace_key.clone())
            }
            ViewMode::TagTarget { tag_key } => {
                crate::core::view_state::ViewTarget::TagTarget(tag_key.clone())
            }
            ViewMode::PropertyKeyTarget { property_key } => {
                crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key.clone())
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => crate::core::view_state::ViewTarget::PropertyValueTarget {
                property_key: property_key.clone(),
                property_value: property_value.clone(),
            },
            ViewMode::BlockExcerpt {
                source_page,
                root_block_id,
            } => crate::core::view_state::ViewTarget::BlockExcerpt {
                source_page: source_page.clone(),
                root_block_id: *root_block_id,
            },
        };
        let preferred_visual_x = editor_mode
            .cursor()
            .and_then(|cursor| cursor.preferred_visual_x);
        let pane_state =
            crate::core::view_state::PaneState::new(crate::core::view_state::PaneViewState::new(
                active_target,
                crate::core::view_state::ViewState::new(editor_mode.clone(), 0, preferred_visual_x),
            ));
        CommandExecutor {
            document,
            view_mode,
            link_index,
            wrap_cache: WrapCache::new(),
            wrap_width: DEFAULT_WRAP_WIDTH,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            coalesce_window_ms,
            journal_tz: local_tz,
            now_fn: chrono::Utc::now,
            tasks_overview_offset_fn: local_offset_at_utc,
            editor_mode,
            pending_terminal_paste_payload: None,
            page_link_autocomplete: None,
            page_link_autocomplete_disabled: None,
            page_link_autocomplete_allowed: None,
            tag_autocomplete: None,
            tag_autocomplete_disabled: None,
            tag_autocomplete_allowed: None,
            property_autocomplete: None,
            content_block_key_autocomplete: None,
            property_autocomplete_disabled: None,
            property_autocomplete_allowed: None,
            page_stats: PageStats::empty(),
            page_stats_dirty: true,
            view_state_store: crate::core::view_state::ViewStateStore::new(),
            pane_state,
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            navigation_history: crate::core::navigation_history::NavigationHistory::new(50),
            property_return_state: None,
            backlinks_sort_order: BacklinksSortOrder::Alphabetical,
            max_loaded_days: 30, // Default value, will be overridden by config
            stream_cursor_context: StreamCursorContext::MainContent,
            single_page_cursor_context: SinglePageCursorContext::MainContent,
            status_alert: None,
            workspace_dir: None,
            persistence_config: PersistenceConfig::default(),
            config_path_opener: Self::open_path_with_system_editor,
            delete_strategy: DeleteStrategy::SystemTrashAuto,
            trash_delete: crate::core::commands::lifecycle::system_trash_delete,
            tasks_config: TasksConfig::default(),
            tasks_overview_grouping: TasksOverviewGrouping::Date,
            tasks_overview_show_completed: false,
            tasks_overview_projection_cache: RefCell::new(None),
            tasks_overview_metadata_cache: RefCell::new(None),
            #[cfg(test)]
            tasks_overview_projection_rebuild_count: std::cell::Cell::new(0),
            #[cfg(test)]
            tasks_overview_metadata_collection_count: std::cell::Cell::new(0),
            link_schemes: Rc::new(LinkSchemeTable::default()),
            callouts: CalloutsConfig::default(),
            callout_bar_width: crate::core::config::callout_bar_width(
                &crate::core::config::VisualConfig::default().standard_bullet,
            ),
            standard_bullet_width: UnicodeWidthStr::width(
                crate::core::config::VisualConfig::default()
                    .standard_bullet
                    .as_str(),
            ),
            number_marker_width: number_marker_width(
                &crate::core::config::VisualConfig::default().collapsed_bullet,
            ),
            selection_jump_viewport_rows: 0,
            table_row_boundary_exit: None,
            auto_indent_after_heading_enter: true,
            task_status_auto_fold: true,
            smart_quotes: SmartQuotes::Off,
        }
    }

    /// Create a new command executor with an empty document
    pub fn new(link_index: Rc<RefCell<LinkIndex>>, coalesce_window_ms: u64) -> Self {
        // Create a document with a default page and one empty block
        let mut document = Document::new();
        let _page = document.get_or_create_page(Page::DEFAULT_NAME.to_string());
        let page_key = PageKey::from_name(Page::DEFAULT_NAME);
        let block_id = document.create_block();
        document.add_root_block_to_page(&page_key, block_id);

        let view_mode = ViewMode::single_page(page_key);
        // Note: For testing convenience, this starts in Edit mode with cursor at first block.
        // The TUI application (main.rs) is responsible for setting the correct startup mode
        // per spec/20-editor-interaction.md (Select mode with no selection).
        let editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, 0),
            char_selection: None,
        };

        Self::init_executor(
            document,
            view_mode,
            editor_mode,
            link_index,
            coalesce_window_ms,
        )
    }

    /// Set or clear the transient payload supplied by a terminal bracketed-paste event.
    pub fn set_pending_terminal_paste_payload(&mut self, payload: Option<String>) {
        self.pending_terminal_paste_payload = payload;
    }

    /// Update the backlinks sort order (used for navigation consistency).
    pub fn set_backlinks_sort_order(&mut self, sort_order: BacklinksSortOrder) {
        self.backlinks_sort_order = sort_order;
    }

    /// Update the maximum loaded days limit (used for journal stream unloading).
    pub fn set_max_loaded_days(&mut self, max_loaded_days: usize) {
        self.max_loaded_days = max_loaded_days;
    }

    /// Update persistence context for lifecycle operations (rename/delete).
    pub fn set_persistence_context(
        &mut self,
        workspace_dir: PathBuf,
        persistence_config: PersistenceConfig,
    ) {
        if self
            .workspace_dir
            .as_ref()
            .is_some_and(|current| current != &workspace_dir)
        {
            self.tasks_overview_grouping = TasksOverviewGrouping::Date;
            self.tasks_overview_show_completed = false;
        }
        self.delete_strategy = persistence_config.delete.strategy.clone();
        self.persistence_config = persistence_config;
        self.workspace_dir = Some(workspace_dir);
    }

    /// Update tasks overview feature configuration.
    pub fn set_tasks_config(&mut self, tasks_config: TasksConfig) {
        self.tasks_config = tasks_config;
    }

    pub fn set_tasks_overview_grouping(&mut self, grouping: TasksOverviewGrouping) {
        if self.tasks_overview_grouping == grouping {
            return;
        }
        let previous_rows = self
            .view_mode
            .is_tasks_overview()
            .then(|| self.collect_tasks_overview_projection());
        let previous_selection = self.editor_mode.selected_block();
        self.tasks_overview_grouping = grouping;
        if let Some(previous_rows) = previous_rows {
            self.remap_tasks_overview_selection_after_projection_option_change(
                previous_selection,
                &previous_rows,
            );
        }
    }

    pub fn set_tasks_overview_show_completed(&mut self, show_completed: bool) {
        if self.tasks_overview_show_completed == show_completed {
            return;
        }
        let previous_rows = self
            .view_mode
            .is_tasks_overview()
            .then(|| self.collect_tasks_overview_projection());
        let previous_selection = self.editor_mode.selected_block();
        self.tasks_overview_show_completed = show_completed;
        if let Some(previous_rows) = previous_rows {
            self.remap_tasks_overview_selection_after_projection_option_change(
                previous_selection,
                &previous_rows,
            );
        }
    }

    pub fn toggle_tasks_overview_completed(&mut self) {
        self.set_tasks_overview_show_completed(!self.tasks_overview_show_completed);
    }

    pub fn toggle_tasks_overview_grouping(&mut self) {
        let grouping = match self.tasks_overview_grouping {
            TasksOverviewGrouping::Date => TasksOverviewGrouping::SourcePage,
            TasksOverviewGrouping::SourcePage => TasksOverviewGrouping::Date,
        };
        self.set_tasks_overview_grouping(grouping);
    }

    pub fn tasks_overview_options(&self) -> TasksOverviewOptions {
        let now = (self.now_fn)();
        let offset = (self.tasks_overview_offset_fn)(now);
        let reference_date = cockpit_day_at_offset(now, offset);
        TasksOverviewOptions {
            grouping: self.tasks_overview_grouping,
            show_completed: self.tasks_overview_show_completed,
            reference_date: Some(reference_date),
        }
    }

    pub fn collect_tasks_overview_projection(
        &self,
    ) -> Rc<[crate::core::view_mode::TasksOverviewProjectionRow]> {
        self.collect_tasks_overview_projection_for_options(self.tasks_overview_options())
    }

    pub(crate) fn collect_tasks_overview_projection_for_options(
        &self,
        options: TasksOverviewOptions,
    ) -> Rc<[crate::core::view_mode::TasksOverviewProjectionRow]> {
        let generation = self.document.workspace_generation();
        let cached_projection = self.tasks_overview_projection_cache.borrow();
        if let Some((cached_generation, cached_options, rows)) = cached_projection.as_ref()
            && *cached_generation == generation
            && *cached_options == options
        {
            return Rc::clone(rows);
        }
        drop(cached_projection);

        let cached_tasks = {
            self.tasks_overview_metadata_cache
                .borrow()
                .as_ref()
                .filter(|(cached_generation, _)| *cached_generation == generation)
                .map(|(_, tasks)| Rc::clone(tasks))
        };
        let tasks = cached_tasks.unwrap_or_else(|| {
            #[cfg(test)]
            self.tasks_overview_metadata_collection_count
                .set(self.tasks_overview_metadata_collection_count.get() + 1);
            let tasks: Rc<[crate::core::view_mode::CollectedTask]> =
                crate::core::view_mode::collect_tasks_overview_metadata(&self.document).into();
            *self.tasks_overview_metadata_cache.borrow_mut() =
                Some((generation, Rc::clone(&tasks)));
            tasks
        });
        let rows: Rc<[crate::core::view_mode::TasksOverviewProjectionRow]> =
            crate::core::view_mode::collect_tasks_overview_projection_from_tasks(&tasks, options)
                .into();
        *self.tasks_overview_projection_cache.borrow_mut() =
            Some((generation, options, Rc::clone(&rows)));
        #[cfg(test)]
        self.tasks_overview_projection_rebuild_count
            .set(self.tasks_overview_projection_rebuild_count.get() + 1);
        rows
    }

    pub(crate) fn invalidate_tasks_overview_projection_cache(&mut self) {
        *self.tasks_overview_projection_cache.borrow_mut() = None;
    }

    #[cfg(test)]
    pub(crate) fn set_clock_for_tests(
        &mut self,
        now_fn: fn() -> chrono::DateTime<chrono::Utc>,
        journal_tz: chrono::FixedOffset,
    ) {
        self.now_fn = now_fn;
        self.journal_tz = journal_tz;
    }

    #[cfg(test)]
    pub(crate) fn set_tasks_overview_timezone_for_tests(
        &mut self,
        offset_at: fn(chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset,
    ) {
        self.tasks_overview_offset_fn = offset_at;
    }

    #[cfg(test)]
    pub(crate) fn uses_local_tasks_overview_offset_for_tests(&self) -> bool {
        std::ptr::fn_addr_eq(
            self.tasks_overview_offset_fn,
            local_offset_at_utc as fn(chrono::DateTime<chrono::Utc>) -> chrono::FixedOffset,
        )
    }

    /// Set the effective link schemes (`VisualConfig::link_schemes`).
    pub fn set_link_schemes(&mut self, link_schemes: LinkSchemeTable) {
        self.link_schemes = Rc::new(link_schemes);
        self.link_index
            .borrow_mut()
            .rebuild_from_document_with_schemes(&self.document, &self.link_schemes);
    }

    /// Set the callout configuration (`VisualConfig::callouts`) and the
    /// standard bullet (`VisualConfig::standard_bullet`). Callouts reserve
    /// their frame or bar columns when commands wrap a block.
    pub fn set_callouts_config(&mut self, callouts: CalloutsConfig, standard_bullet: &str) {
        let bar_width = crate::core::config::callout_bar_width(standard_bullet);
        if self.callouts != callouts || self.callout_bar_width != bar_width {
            self.callouts = callouts;
            self.callout_bar_width = bar_width;
            self.wrap_cache.clear();
        }
    }

    /// Set the configured bullets (`visual.standard_bullet` and
    /// `visual.collapsed_bullet`), which decide how much narrower commands
    /// wrap the items of numbered lists.
    pub fn set_list_bullets(&mut self, standard_bullet: &str, collapsed_bullet: &str) {
        self.standard_bullet_width = UnicodeWidthStr::width(standard_bullet);
        self.number_marker_width = number_marker_width(collapsed_bullet);
    }

    /// Effective link schemes used to detect external links (shared, so
    /// per-frame consumers can keep a cheap handle).
    pub fn link_schemes(&self) -> &Rc<LinkSchemeTable> {
        &self.link_schemes
    }

    #[cfg(test)]
    pub fn set_config_path_opener_for_test(&mut self, opener: fn(&Path) -> Result<(), io::Error>) {
        self.config_path_opener = opener;
    }

    #[cfg(test)]
    pub fn set_trash_delete_for_test(&mut self, trash_delete: fn(&Path) -> Result<(), io::Error>) {
        self.trash_delete = trash_delete;
    }

    /// Update the viewport height used by Select-mode page-jump commands.
    pub fn set_selection_jump_viewport_rows(&mut self, rows: usize) {
        self.selection_jump_viewport_rows = rows;
    }

    /// Update heading-enter auto-indent behavior.
    pub fn set_auto_indent_after_heading_enter(&mut self, enabled: bool) {
        self.auto_indent_after_heading_enter = enabled;
    }

    /// Update task-status transition auto-fold behavior.
    pub fn set_task_status_auto_fold(&mut self, enabled: bool) {
        self.task_status_auto_fold = enabled;
    }

    /// Update the typographic quote style applied when typing `"`.
    pub fn set_smart_quotes(&mut self, style: SmartQuotes) {
        self.smart_quotes = style;
    }

    /// Enter the virtual Tasks Overview view.
    ///
    /// Per spec, this view always starts in Select mode.
    pub fn enter_tasks_overview(&mut self, page_title: String) {
        self.view_mode = ViewMode::tasks_overview(page_title);
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
    }

    /// Create a command executor with a given document and cursor
    pub fn with_document_and_cursor(
        document: Document,
        cursor: Cursor,
        link_index: Rc<RefCell<LinkIndex>>,
        coalesce_window_ms: u64,
    ) -> Self {
        // Default to the first page found, or create a default view mode
        let page_key = document
            .pages()
            .next()
            .map(|p| p.key.clone())
            .unwrap_or_else(|| PageKey::from_name(Page::DEFAULT_NAME));
        let view_mode = ViewMode::single_page(page_key);
        let editor_mode = EditorMode::Edit {
            cursor,
            char_selection: None,
        };

        Self::init_executor(
            document,
            view_mode,
            editor_mode,
            link_index,
            coalesce_window_ms,
        )
    }

    /// Set the wrap width used for visual-line mapping (clamped to at least 1).
    /// Changing the width clears the wrap cache as required by the resize spec.
    pub fn set_wrap_width(&mut self, wrap_width: usize) {
        let width = wrap_width.max(1);
        if self.wrap_width != width {
            self.wrap_width = width;
            self.wrap_cache.invalidate_width_change();
        }
    }

    /// Current editor mode
    pub fn editor_mode(&self) -> EditorMode {
        self.editor_mode.clone()
    }

    pub(crate) fn tasks_feature_enabled(&self) -> bool {
        self.tasks_config.enabled
    }

    pub(crate) fn fenced_code_block(&self) -> bool {
        let EditorMode::Edit { cursor, .. } = &self.editor_mode else {
            return false;
        };
        self.document
            .get_block(&cursor.block_id)
            .is_some_and(|block| {
                crate::core::code_block::find_fenced_code_snippet_at_offset(
                    &block.text.to_string(),
                    cursor.byte_offset,
                )
                .is_some()
            })
    }

    pub(crate) fn valid_first_pipe_table(&self) -> bool {
        let EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } = &self.editor_mode
        else {
            return false;
        };
        let Some(block) = self.document.get_block(block_id) else {
            return false;
        };
        let block_text = block.text_content();
        let Some(segment) =
            crate::core::commands::structure::first_markdown_table_segment(&block_text)
        else {
            return false;
        };

        parse_table_segment(&block_text[segment.start..segment.end]).is_some()
    }

    /// Set editor mode (for special cases like file reload)
    ///
    /// This method is intended for special cases where the editor mode needs to be
    /// restored after external events (e.g., file reload). Normal mode transitions
    /// should use commands like `EnterSelectionMode` and `EnterEditFromSelection`.
    pub fn set_editor_mode(&mut self, mode: EditorMode) {
        self.editor_mode = mode;
        self.table_row_boundary_exit = None;
        self.refresh_page_link_autocomplete();
    }

    /// Current journal-stream cursor context.
    pub fn stream_cursor_context(&self) -> &StreamCursorContext {
        &self.stream_cursor_context
    }

    /// Set journal-stream cursor context.
    pub fn set_stream_cursor_context(&mut self, context: StreamCursorContext) {
        self.stream_cursor_context = context;
    }

    pub fn single_page_cursor_context(&self) -> SinglePageCursorContext {
        self.single_page_cursor_context
    }

    pub fn set_single_page_cursor_context(&mut self, context: SinglePageCursorContext) {
        self.single_page_cursor_context = context;
    }

    /// Set a warning-level status alert.
    pub fn set_status_warning(&mut self, warning: String) {
        self.status_alert = Some(StatusAlert {
            level: StatusAlertLevel::Warning,
            message: warning,
        });
    }

    /// Set an error-level status alert.
    pub fn set_status_error(&mut self, error: String) {
        self.status_alert = Some(StatusAlert {
            level: StatusAlertLevel::Error,
            message: error,
        });
    }

    /// Get the active status alert (if any).
    pub fn status_alert(&self) -> Option<&StatusAlert> {
        self.status_alert.as_ref()
    }

    /// Clear any active status alert.
    pub fn clear_status_alert(&mut self) {
        self.status_alert = None;
    }

    pub(crate) fn active_table_row_selection_text(&self) -> Option<String> {
        let EditorMode::Select {
            selected_block: Some(block_id),
            table_row_selection: Some(selection),
            ..
        } = &self.editor_mode
        else {
            return None;
        };

        let block = self.document.get_block(block_id)?;
        extract_markdown_table_selection_text(&block.text_content(), selection)
    }

    pub(crate) fn select_mode_link_scope_text(&self) -> Option<String> {
        if let Some(text) = self.active_table_row_selection_text() {
            return Some(text);
        }

        let EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } = &self.editor_mode
        else {
            return None;
        };

        self.document
            .get_block(block_id)
            .map(|block| block.text.to_string())
    }

    pub(crate) fn selected_backlink_source_in_rendered_context(
        &self,
    ) -> Option<(PageKey, BlockId)> {
        let EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } = &self.editor_mode
        else {
            return None;
        };

        match &self.view_mode {
            ViewMode::SinglePage(host_page_key) => {
                let is_backlink_member = self.single_page_cursor_context
                    == SinglePageCursorContext::Backlinks
                    && self
                        .backlink_render_order_for_page(host_page_key)
                        .contains(block_id);
                let source_page = self.document.find_page_of_block(block_id)?;
                is_backlink_member.then(|| (source_page.key.clone(), *block_id))
            }
            ViewMode::JournalStream { .. } => {
                let crate::core::view_mode::StreamCursorContext::Backlinks { host_page_key } =
                    &self.stream_cursor_context
                else {
                    return None;
                };

                self.is_backlink_subtree_block_for_page(host_page_key, *block_id)
                    .then(|| {
                        let page = self.document.find_page_of_block(block_id)?;
                        Some((page.key.clone(), *block_id))
                    })
                    .flatten()
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. }
            | ViewMode::BlockExcerpt { .. } => None,
        }
    }

    pub(crate) fn selected_legacy_backlink_source_in_rendered_context(
        &self,
    ) -> Option<(PageKey, BlockId)> {
        if let source @ Some(_) = self.selected_backlink_source_in_rendered_context() {
            return source;
        }
        let ViewMode::SinglePage(host_page_key) = &self.view_mode else {
            return None;
        };
        let block_id = self.editor_mode.selected_block()?;
        if !self
            .backlink_render_order_for_page(host_page_key)
            .contains(&block_id)
        {
            return None;
        }
        let source_page = self.document.find_page_of_block(&block_id)?;
        (source_page.key != *host_page_key).then(|| (source_page.key.clone(), block_id))
    }

    pub(crate) fn selected_backlink_block_in_rendered_context(&self) -> Option<BlockId> {
        self.selected_backlink_source_in_rendered_context()
            .map(|(_, block_id)| block_id)
    }

    pub fn focus_match_for_page_search(&mut self, block_id: BlockId, byte_offset: usize) -> bool {
        let Some(page) = self.document.find_page_of_block(&block_id) else {
            return false;
        };

        let mut excerpt_root: Option<BlockId> = None;
        match &mut self.view_mode {
            ViewMode::SinglePage(current_page) => {
                let context = if &page.key == current_page {
                    SinglePageCursorContext::MainContent
                } else {
                    let host_page_key = current_page.clone();
                    if !self.is_backlink_subtree_block_for_page(&host_page_key, block_id) {
                        return false;
                    }
                    SinglePageCursorContext::Backlinks
                };
                self.single_page_cursor_context = context;
            }
            ViewMode::JournalStream { loaded_range, .. } => {
                let Some(match_date) =
                    crate::core::view_mode::parse_journal_date(page.key.as_str())
                else {
                    return false;
                };
                loaded_range.extend_start(match_date);
                loaded_range.extend_end(match_date);
                self.stream_cursor_context = StreamCursorContext::MainContent;
            }
            ViewMode::BlockExcerpt { root_block_id, .. } => {
                excerpt_root = Some(*root_block_id);
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => {
                return false;
            }
        }

        if let Some(root) = excerpt_root {
            let mut current = Some(block_id);
            let mut in_subtree = false;
            while let Some(id) = current {
                if id == root {
                    in_subtree = true;
                    break;
                }
                current = self.document.get_block(&id).and_then(|b| b.parent);
            }
            if !in_subtree {
                return false;
            }
        }

        let Some(block) = self.document.get_block(&block_id) else {
            return false;
        };
        let clamped_offset = byte_offset.min(block.text.len_bytes());
        let expanded = self.expand_collapsed_ancestors_up_to(block_id, excerpt_root);

        match &mut self.editor_mode {
            EditorMode::Edit { cursor, .. } => {
                cursor.block_id = block_id;
                cursor.byte_offset = clamped_offset;
                cursor.clear_preferred_visual_x();
                self.editor_mode.clear_char_selection();
            }
            EditorMode::Select {
                selected_block,
                multi_block_selection,
                table_row_selection,
            } => {
                *selected_block = Some(block_id);
                *multi_block_selection = None;
                *table_row_selection = None;
            }
            EditorMode::Visual { .. } => {
                self.editor_mode = EditorMode::Select {
                    selected_block: Some(block_id),
                    multi_block_selection: None,
                    table_row_selection: None,
                };
            }
        }

        expanded || self.active_block_id() == Some(block_id)
    }

    pub fn disable_page_link_autocomplete(&mut self) {
        if let Some(state) = &self.page_link_autocomplete {
            self.page_link_autocomplete_disabled = Some((state.block_id, state.start_offset));
        }
        self.page_link_autocomplete = None;
        self.page_link_autocomplete_allowed = None;
    }

    pub fn disable_tag_autocomplete(&mut self) {
        if let Some(state) = &self.tag_autocomplete {
            self.tag_autocomplete_disabled = Some((state.block_id, state.start_offset));
        }
        self.tag_autocomplete = None;
        self.tag_autocomplete_allowed = None;
    }

    pub fn disable_property_autocomplete(&mut self) {
        if let Some(state) = &self.property_autocomplete {
            self.property_autocomplete_disabled =
                Some((state.block_id, state.kind, state.replace_start));
        }
        self.property_autocomplete = None;
        self.property_autocomplete_allowed = None;
    }

    pub fn clear_property_autocomplete(&mut self) {
        self.property_autocomplete = None;
        self.property_autocomplete_disabled = None;
        self.property_autocomplete_allowed = None;
    }

    pub fn disable_content_block_key_autocomplete(&mut self) {
        self.content_block_key_autocomplete = None;
    }

    pub(crate) fn is_active_editable_content_source(&self, block_id: BlockId) -> bool {
        let Some(block) = self.document.get_block(&block_id) else {
            return false;
        };
        if block.is_property_block() {
            return false;
        }
        let Some(owner) = self.document.find_page_of_block(&block_id) else {
            return false;
        };
        match &self.view_mode {
            ViewMode::SinglePage(page) => page == &owner.key,
            ViewMode::JournalStream { loaded_range, .. } => {
                owner.key.is_journal()
                    && crate::core::view_mode::parse_journal_date(owner.key.as_str())
                        .is_some_and(|date| loaded_range.contains(date))
            }
            _ => false,
        }
    }

    pub fn refresh_content_block_key_autocomplete(&mut self, insert_continuation: bool) {
        let Some(previous) = self.content_block_key_autocomplete.clone() else {
            return;
        };
        let Some(cursor) = self.editor_mode.cursor() else {
            self.content_block_key_autocomplete = None;
            return;
        };
        if self.editor_mode.has_char_selection() || cursor.block_id != previous.block_id {
            self.content_block_key_autocomplete = None;
            return;
        }
        let Some(block) = self.document.get_block(&cursor.block_id) else {
            self.content_block_key_autocomplete = None;
            return;
        };
        let detected = crate::core::commands::ContentBlockKeyAutocompleteState::detect(
            cursor.block_id,
            &block.text_content(),
            cursor.byte_offset,
        );
        if !self.is_active_editable_content_source(cursor.block_id)
            || cursor.byte_offset != previous.replace_end
        {
            self.content_block_key_autocomplete = None;
            return;
        }
        let current_matches = detected.as_ref().is_some_and(|current| {
            current.block_id == previous.block_id
                && current.line_start == previous.line_start
                && current.replace_end == previous.replace_end
                && current.query == previous.query
                && current.line_snapshot == previous.line_snapshot
        });
        if previous.workspace_generation != self.document.workspace_generation() || !current_matches
        {
            if insert_continuation && !previous.invalidated && current_matches {
                let mut advanced = previous;
                advanced.workspace_generation = self.document.workspace_generation();
                advanced.invalidated = false;
                self.content_block_key_autocomplete = Some(advanced);
            } else {
                let mut invalidated = previous;
                invalidated.invalidated = true;
                self.content_block_key_autocomplete = Some(invalidated);
            }
        }
    }

    /// Refresh page-link autocomplete state from current cursor position.
    pub fn refresh_page_link_autocomplete(&mut self) {
        let cursor = match self.editor_mode.cursor() {
            Some(cursor) => cursor,
            None => {
                self.page_link_autocomplete = None;
                self.page_link_autocomplete_disabled = None;
                self.page_link_autocomplete_allowed = None;
                return;
            }
        };

        if self.editor_mode.has_char_selection() {
            self.page_link_autocomplete = None;
            self.page_link_autocomplete_allowed = None;
            return;
        }

        let block = match self.document.get_block(&cursor.block_id) {
            Some(block) => block,
            None => {
                self.page_link_autocomplete = None;
                self.page_link_autocomplete_disabled = None;
                self.page_link_autocomplete_allowed = None;
                return;
            }
        };

        if block.is_property_block() {
            self.page_link_autocomplete = None;
            self.page_link_autocomplete_disabled = None;
            self.page_link_autocomplete_allowed = None;
            return;
        }

        let text = block.text_content();
        let detected =
            PageLinkAutocompleteState::detect(cursor.block_id, &text, cursor.byte_offset);
        match detected {
            Some(state) => {
                if let Some((block_id, start_offset)) = self.page_link_autocomplete_disabled {
                    if block_id == state.block_id && start_offset == state.start_offset {
                        self.page_link_autocomplete = None;
                        if let Some((allowed_block, allowed_start)) =
                            self.page_link_autocomplete_allowed
                            && (allowed_block != state.block_id
                                || allowed_start != state.start_offset)
                        {
                            self.page_link_autocomplete_allowed = None;
                        }
                        return;
                    }
                    self.page_link_autocomplete_disabled = None;
                }

                if let Some(current) = &self.page_link_autocomplete {
                    if current.block_id == state.block_id
                        && current.start_offset == state.start_offset
                    {
                        self.page_link_autocomplete = Some(state);
                        return;
                    }
                    self.page_link_autocomplete = None;
                }

                if let Some((block_id, start_offset)) = self.page_link_autocomplete_allowed {
                    if block_id == state.block_id && start_offset == state.start_offset {
                        self.page_link_autocomplete = Some(state);
                    }
                    self.page_link_autocomplete_allowed = None;
                } else {
                    self.page_link_autocomplete = None;
                }
            }
            None => {
                self.page_link_autocomplete = None;
                self.page_link_autocomplete_disabled = None;
                self.page_link_autocomplete_allowed = None;
            }
        }
    }

    /// Refresh tag autocomplete state from current cursor position.
    pub fn refresh_tag_autocomplete(&mut self) {
        let cursor = match self.editor_mode.cursor() {
            Some(cursor) => cursor,
            None => {
                self.tag_autocomplete = None;
                self.tag_autocomplete_disabled = None;
                self.tag_autocomplete_allowed = None;
                return;
            }
        };

        if self.editor_mode.has_char_selection() {
            self.tag_autocomplete = None;
            self.tag_autocomplete_allowed = None;
            return;
        }

        let block = match self.document.get_block(&cursor.block_id) {
            Some(block) => block,
            None => {
                self.tag_autocomplete = None;
                self.tag_autocomplete_disabled = None;
                self.tag_autocomplete_allowed = None;
                return;
            }
        };

        if block.is_property_block() {
            self.tag_autocomplete = None;
            self.tag_autocomplete_disabled = None;
            self.tag_autocomplete_allowed = None;
            return;
        }

        let text = block.text_content();
        let detected = TagAutocompleteState::detect(cursor.block_id, &text, cursor.byte_offset);
        match detected {
            Some(state) => {
                if let Some((block_id, start_offset)) = self.tag_autocomplete_disabled {
                    if block_id == state.block_id && start_offset == state.start_offset {
                        self.tag_autocomplete = None;
                        if let Some((allowed_block, allowed_start)) = self.tag_autocomplete_allowed
                            && (allowed_block != state.block_id
                                || allowed_start != state.start_offset)
                        {
                            self.tag_autocomplete_allowed = None;
                        }
                        return;
                    }
                    self.tag_autocomplete_disabled = None;
                }

                if let Some(current) = &self.tag_autocomplete {
                    if current.block_id == state.block_id
                        && current.start_offset == state.start_offset
                    {
                        self.tag_autocomplete = Some(state);
                        return;
                    }
                    self.tag_autocomplete = None;
                }

                if let Some((block_id, start_offset)) = self.tag_autocomplete_allowed {
                    if block_id == state.block_id && start_offset == state.start_offset {
                        self.tag_autocomplete = Some(state);
                    }
                    self.tag_autocomplete_allowed = None;
                } else {
                    self.tag_autocomplete = None;
                }
            }
            None => {
                self.tag_autocomplete = None;
                self.tag_autocomplete_disabled = None;
                self.tag_autocomplete_allowed = None;
            }
        }
    }

    /// Refresh property autocomplete state from current cursor position.
    pub fn refresh_property_autocomplete(&mut self) {
        let cursor = match self.editor_mode.cursor() {
            Some(cursor) => cursor,
            None => {
                self.property_autocomplete = None;
                self.property_autocomplete_disabled = None;
                self.property_autocomplete_allowed = None;
                return;
            }
        };

        if self.editor_mode.has_char_selection() {
            self.property_autocomplete = None;
            self.property_autocomplete_allowed = None;
            return;
        }

        let block = match self.document.get_block(&cursor.block_id) {
            Some(block) => block,
            None => {
                self.property_autocomplete = None;
                self.property_autocomplete_disabled = None;
                self.property_autocomplete_allowed = None;
                return;
            }
        };

        if !block.is_property_block() {
            self.property_autocomplete = None;
            self.property_autocomplete_disabled = None;
            self.property_autocomplete_allowed = None;
            return;
        }

        let Some(page) = self.document.find_page_of_block(&cursor.block_id) else {
            self.property_autocomplete = None;
            self.property_autocomplete_disabled = None;
            self.property_autocomplete_allowed = None;
            return;
        };

        if page.key.is_journal() {
            self.property_autocomplete = None;
            self.property_autocomplete_disabled = None;
            self.property_autocomplete_allowed = None;
            return;
        }

        let text = block.text_content();
        let detected =
            PropertyAutocompleteState::detect(cursor.block_id, &text, cursor.byte_offset);
        match detected {
            Some(state) => {
                if let Some((block_id, kind, replace_start)) = self.property_autocomplete_disabled {
                    if block_id == state.block_id
                        && kind == state.kind
                        && replace_start == state.replace_start
                    {
                        self.property_autocomplete = None;
                        if let Some((allowed_block, allowed_kind, allowed_start)) =
                            self.property_autocomplete_allowed
                            && (allowed_block != state.block_id
                                || allowed_kind != state.kind
                                || allowed_start != state.replace_start)
                        {
                            self.property_autocomplete_allowed = None;
                        }
                        return;
                    }
                    self.property_autocomplete_disabled = None;
                }

                if let Some(current) = &self.property_autocomplete {
                    if current.block_id == state.block_id
                        && current.kind == state.kind
                        && current.replace_start == state.replace_start
                    {
                        self.property_autocomplete = Some(state);
                        return;
                    }
                    self.property_autocomplete = None;
                }

                if let Some((block_id, kind, replace_start)) = self.property_autocomplete_allowed {
                    if block_id == state.block_id
                        && kind == state.kind
                        && replace_start == state.replace_start
                    {
                        self.property_autocomplete = Some(state);
                    }
                    self.property_autocomplete_allowed = None;
                } else {
                    self.property_autocomplete = None;
                }
            }
            None => {
                self.property_autocomplete = None;
                self.property_autocomplete_disabled = None;
                self.property_autocomplete_allowed = None;
            }
        }
    }
}
