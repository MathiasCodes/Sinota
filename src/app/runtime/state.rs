use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use ratatui::prelude::Rect;

use crate::app::main_loop_helpers::{
    InfoOverlayState, PendingStreamScrollAnchor, ScrollFollowTarget,
};
use crate::core::commands::types::BoundaryDirection;
use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::{AppConfig, VisualConfig};
use crate::core::file_watcher::{FileWatcher, FileWatcherConfig};
use crate::core::format::FormatCache;
use crate::core::mounts::load_workspace_mounts;
use crate::core::reload::RetryManager;
use crate::core::syntax::SyntaxHighlighter;
use crate::core::view_mode::{SinglePageCursorContext, StreamCursorContext, ViewMode};
use crate::core::view_state::ViewTarget;
use crate::render::viewport::{Viewport, ViewportConfig};
use crate::render::wrap::WrapCache;
use crate::ui::code_copy_chooser::CodeCopyChooserState;
use crate::ui::inline_images::{InlineImageDimensionCache, InlineImageMachineKind};
use crate::ui::page_search::{PageSearchMatch, PageSearchState};
use crate::ui::renderer::mermaid::MermaidRenderCache;
use crate::ui::renderer::{PageVisualRow, StreamVisualRow, SyntaxHighlightCache};
use crate::ui::status_bar::GitStatusDisplay;
use crate::ui::stream_cache::StreamBlockCache;
use crate::ui::table_editor::TableEditorState;

use super::save_pipeline::SavePipeline;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingLocalSave {
    pub(crate) dirty_generation: u64,
    pub(crate) content_hash: u64,
    pub(crate) size_bytes: u64,
}

/// Layout and presentation inputs that make pane-local prepared rows reusable.
#[derive(Clone, PartialEq)]
pub(crate) struct PreparedRowsKey {
    view_target: ViewTarget,
    view_mode: ViewMode,
    editor_mode: EditorMode,
    stream_cursor_context: StreamCursorContext,
    single_page_cursor_context: SinglePageCursorContext,
    property_browse_row_position: Option<usize>,
    namespace_tag_row_position: Option<usize>,
    search_query: String,
    search_match_count: usize,
    active_search_match: Option<PageSearchMatch>,
    viewport_area: Rect,
    source_reveal_block: Option<crate::core::document::BlockId>,
    source_reveal_applied: bool,
    inline_image_machine: InlineImageMachineKind,
    inline_image_cell_size: Option<(u16, u16)>,
    inline_image_dimensions_fingerprint: (usize, u64),
}

impl PreparedRowsKey {
    pub(crate) fn from_inputs(inputs: PreparedRowsInputs<'_>) -> Self {
        Self {
            view_target: inputs.view_target,
            view_mode: inputs.view_mode,
            editor_mode: inputs.editor_mode,
            stream_cursor_context: inputs.stream_cursor_context,
            single_page_cursor_context: inputs.single_page_cursor_context,
            property_browse_row_position: inputs.property_browse_row_position,
            namespace_tag_row_position: inputs.namespace_tag_row_position,
            search_query: inputs.page_search.query().to_string(),
            search_match_count: inputs.page_search.match_count(),
            active_search_match: inputs.page_search.active_match().cloned(),
            viewport_area: inputs.viewport_area,
            source_reveal_block: inputs.source_reveal_block,
            source_reveal_applied: inputs.source_reveal_applied,
            inline_image_machine: inputs.inline_image_machine,
            inline_image_cell_size: inputs.inline_image_cell_size,
            inline_image_dimensions_fingerprint: inline_image_dimensions_fingerprint(
                inputs.inline_image_dimensions,
            ),
        }
    }
}

pub(crate) fn inline_image_dimensions_fingerprint(
    cache: &InlineImageDimensionCache,
) -> (usize, u64) {
    let mut hasher = DefaultHasher::new();
    for (path, dimensions) in cache {
        path.hash(&mut hasher);
        dimensions.hash(&mut hasher);
    }
    (cache.len(), hasher.finish())
}

pub(crate) struct PreparedRowsInputs<'a> {
    pub(crate) view_target: ViewTarget,
    pub(crate) view_mode: ViewMode,
    pub(crate) editor_mode: EditorMode,
    pub(crate) stream_cursor_context: StreamCursorContext,
    pub(crate) single_page_cursor_context: SinglePageCursorContext,
    pub(crate) property_browse_row_position: Option<usize>,
    pub(crate) namespace_tag_row_position: Option<usize>,
    pub(crate) page_search: &'a PageSearchState,
    pub(crate) viewport_area: Rect,
    pub(crate) source_reveal_block: Option<crate::core::document::BlockId>,
    pub(crate) source_reveal_applied: bool,
    pub(crate) inline_image_machine: InlineImageMachineKind,
    pub(crate) inline_image_cell_size: Option<(u16, u16)>,
    pub(crate) inline_image_dimensions: &'a InlineImageDimensionCache,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TasksOverviewVisualRowsKey {
    pub(crate) document_generation: u64,
    pub(crate) options: crate::core::view_mode::TasksOverviewOptions,
    pub(crate) page_title: String,
    pub(crate) wrap_width: usize,
    pub(crate) viewport_size: (u16, u16),
    pub(crate) visual_config: String,
    pub(crate) inline_image_kind: InlineImageMachineKind,
    pub(crate) inline_image_cell_size: Option<(u16, u16)>,
    pub(crate) inline_image_dimensions: (usize, u64),
}

pub(crate) struct TasksOverviewVisualRowsInputs<'a> {
    pub(crate) document: &'a crate::core::document::Document,
    pub(crate) options: crate::core::view_mode::TasksOverviewOptions,
    pub(crate) page_title: &'a str,
    pub(crate) wrap_width: usize,
    pub(crate) viewport_size: (u16, u16),
    pub(crate) visual_config: &'a VisualConfig,
    pub(crate) inline_image_kind: InlineImageMachineKind,
    pub(crate) inline_image_cell_size: Option<(u16, u16)>,
    pub(crate) inline_image_dimensions: (usize, u64),
}

type TasksOverviewVisualRowsCache = (
    TasksOverviewVisualRowsKey,
    Rc<[PageVisualRow]>,
    Rc<HashMap<crate::core::document::BlockId, usize>>,
    bool,
);

impl TasksOverviewVisualRowsKey {
    pub(crate) fn same_cache_context(&self, other: &Self) -> bool {
        self.document_generation == other.document_generation
            && self.options.reference_date == other.options.reference_date
            && self.page_title == other.page_title
            && self.wrap_width == other.wrap_width
            && self.viewport_size == other.viewport_size
            && self.visual_config == other.visual_config
            && self.inline_image_kind == other.inline_image_kind
            && self.inline_image_cell_size == other.inline_image_cell_size
            && self.inline_image_dimensions == other.inline_image_dimensions
    }

    pub(crate) fn new(inputs: TasksOverviewVisualRowsInputs<'_>) -> Option<Self> {
        let TasksOverviewVisualRowsInputs {
            document,
            options,
            page_title,
            wrap_width,
            viewport_size,
            visual_config,
            inline_image_kind,
            inline_image_cell_size,
            inline_image_dimensions,
        } = inputs;
        Some(Self {
            document_generation: document.workspace_generation(),
            options,
            page_title: page_title.to_string(),
            wrap_width,
            viewport_size,
            visual_config: format!("{visual_config:?}"),
            inline_image_kind,
            inline_image_cell_size,
            inline_image_dimensions,
        })
    }
}

/// Runtime-only render/mapping output for one stable pane slot.
///
/// The legacy top-level mapping fields remain the active-pane integration
/// surface until SVR-4 routes input by pane. These snapshots retain the
/// inactive pane's independently wrapped rows, geometry, focus, and viewport
/// so one pane's render cannot overwrite the other pane's mapping output.
#[derive(Clone)]
pub(crate) struct PaneRenderState {
    pub(crate) viewport: Viewport,
    /// Page search is pane-local even though its input overlay is global.
    pub(crate) page_search: PageSearchState,
    pub(crate) last_focus: Option<crate::core::document::BlockId>,
    pub(crate) last_page_rows: Rc<[PageVisualRow]>,
    pub(crate) last_stream_rows: Rc<[StreamVisualRow]>,
    pub(crate) last_viewport_area: Rect,
    pub(crate) source_reveal_block: Option<crate::core::document::BlockId>,
    pub(crate) source_reveal_applied: bool,
    pub(crate) prepared_rows_key: Option<PreparedRowsKey>,
    pub(crate) running_duration_targets: Vec<RunningDurationTarget>,
    pub(crate) running_duration_next_due: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Clone)]
pub(crate) struct RunningDurationTarget {
    pub(crate) block_id: crate::core::document::BlockId,
    pub(crate) display: String,
    pub(crate) duration_prefix: String,
    pub(crate) warning_display: String,
    pub(crate) warning: bool,
    pub(crate) next_refresh: chrono::DateTime<chrono::Utc>,
}

impl Default for PaneRenderState {
    fn default() -> Self {
        Self {
            viewport: Viewport::default(),
            page_search: PageSearchState::default(),
            last_focus: None,
            last_page_rows: Rc::from(Vec::<PageVisualRow>::new()),
            last_stream_rows: Rc::from(Vec::<StreamVisualRow>::new()),
            last_viewport_area: Rect::default(),
            source_reveal_block: None,
            source_reveal_applied: false,
            prepared_rows_key: None,
            running_duration_targets: Vec::new(),
            running_duration_next_due: None,
        }
    }
}

pub(crate) struct AppRuntimeState {
    pub(crate) workspace_ready: bool,
    pub(crate) format_cache: FormatCache,
    pub(crate) highlight_cache: SyntaxHighlightCache,
    pub(crate) mermaid_cache: MermaidRenderCache,
    pub(crate) wrap_cache: WrapCache,
    pub(crate) stream_cache: StreamBlockCache,
    pub(crate) last_git_status: Option<GitStatusDisplay>,
    pub(crate) last_git_running: bool,
    pub(crate) viewport: Viewport,
    pub(crate) last_focus: Option<crate::core::document::BlockId>,
    pub(crate) last_page_rows: Rc<[PageVisualRow]>,
    pub(crate) last_stream_rows: Rc<[StreamVisualRow]>,
    pub(crate) last_viewport_area: Rect,
    pub(crate) source_reveal_block: Option<crate::core::document::BlockId>,
    pub(crate) source_reveal_applied: bool,
    pub(crate) prepared_rows_key: Option<PreparedRowsKey>,
    pub(crate) primary_pane_render: PaneRenderState,
    pub(crate) reference_pane_render: PaneRenderState,
    /// Whether the reference pane was visible in the most recently rendered
    /// layout. A narrow terminal temporarily hides it without discarding its
    /// pane-local render state or allowing stale geometry to receive input.
    pub(crate) reference_pane_visible: bool,
    pub(crate) scroll_delta: Option<i32>,
    pub(crate) scroll_boundary_hint: Option<BoundaryDirection>,
    pub(crate) pending_stream_scroll_anchor: Option<PendingStreamScrollAnchor>,
    pub(crate) wheel_scroll_suppressed_target: Option<ScrollFollowTarget>,
    pub(crate) last_change_time: Option<Instant>,
    pub(crate) recovery: super::recovery_store::RecoveryState,
    /// Deadline at which the status-bar "last modified" relative-time string
    /// is due to change (e.g., "just now" → "1m ago"). Set by the status-bar
    /// render for `SinglePage` views and consulted by the idle poll gate so
    /// quiet sessions still tick the label forward.
    pub(crate) statusbar_time_refresh_deadline: Option<Instant>,
    pub(crate) tasks_overview_reference_date: Option<chrono::NaiveDate>,
    pub(crate) tasks_overview_visual_rows_cache: Option<TasksOverviewVisualRowsCache>,
    pub(crate) tasks_overview_visual_rows_variants: Vec<TasksOverviewVisualRowsCache>,
    pub(crate) tasks_overview_visual_variants_primed_for: Option<TasksOverviewVisualRowsKey>,
    pub(crate) tasks_overview_table_geometry_dirty: bool,
    pub(crate) running_duration_targets: Vec<RunningDurationTarget>,
    pub(crate) running_duration_next_due: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) running_duration_last_sample: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) pending_autosave_git_sync: bool,
    pub(crate) pending_local_saves: HashMap<crate::core::document::PageKey, PendingLocalSave>,
    pub(crate) pending_delete_checks: HashMap<crate::core::document::PageKey, u8>,
    /// Other file seen for a loaded page, rejected as a duplicate. It takes
    /// over if the page's own file is deleted.
    pub(crate) duplicate_paths: HashMap<crate::core::document::PageKey, std::path::PathBuf>,
    /// Files reported as rejected, until they are loaded or gone.
    pub(crate) rejected_files: super::rejected_files::RejectedFiles,
    /// File events dropped for disconnected folders, which are made up for.
    pub(crate) skipped_events: super::skipped_events::SkippedEvents,
    /// The places scanned for pages, read once for each background tick.
    pub(crate) tick_places: Option<Rc<crate::core::persistence::PagePlaces>>,
    /// Conflict copies of pages whose external version is not loaded yet.
    pub(crate) conflict_copy_records:
        HashMap<crate::core::document::PageKey, super::conflict_resolution::ConflictCopyRecord>,
    /// Pages with an unresolved save conflict (spec/96-file-reload.md section
    /// 4.3), mapped to the next time resolution is retried. Autosave skips them.
    pub(crate) conflict_blocked_pages: HashMap<crate::core::document::PageKey, Instant>,
    /// Causes of open conflicts which a frame has shown, by page.
    pub(crate) announced_conflicts:
        HashMap<crate::core::document::PageKey, std::collections::HashSet<String>>,
    /// Pages which could not be saved.
    pub(crate) save_failures:
        HashMap<crate::core::document::PageKey, super::save_failure::SaveFailureRecord>,
    /// Save and conflict alerts which no frame has drawn yet.
    pub(crate) unseen_alert: super::save_alert::UnseenAlert,
    /// Set by such an alert, so that the idle loop draws a frame.
    pub(crate) alert_frame_requested: bool,
    /// An autosave has written a page since the last Git sync request.
    pub(crate) unsynced_autosave: bool,
    /// Pages whose last conflict copy failed, mapped to the next attempt.
    pub(crate) copy_retry_at: HashMap<crate::core::document::PageKey, Instant>,
    /// Changed files which wait for such an attempt on another page, with
    /// their path and the time at which they are queued again.
    pub(crate) parked_events:
        HashMap<crate::core::document::PageKey, (std::path::PathBuf, Instant)>,
    /// Changed files which would replace several pages and failed, with the
    /// error which has been shown. They are retried until they succeed.
    pub(crate) rejected_takeovers: HashMap<crate::core::document::PageKey, String>,
    pub(crate) pending_file_events: VecDeque<crate::core::file_watcher::FileEvent>,
    pub(crate) flash_message: Option<String>,
    pub(crate) flash_pending_clear: bool,
    pub(crate) info_overlays: InfoOverlayState,
    pub(crate) page_search: PageSearchState,
    pub(crate) task_due_dialog: Option<crate::ui::task_due_dialog::TaskDueDialogState>,
    pub(crate) task_priority_dialog:
        Option<crate::ui::task_priority_dialog::TaskPriorityDialogState>,
    pub(crate) table_editor: Option<TableEditorState>,
    pub(crate) code_copy_chooser: Option<CodeCopyChooserState>,
    pub(crate) template_picker: Option<crate::ui::template_picker::TemplatePickerState>,
    pub(crate) file_watcher: Option<FileWatcher>,
    pub(crate) retry_manager: RetryManager,
    pub(crate) save_pipeline: SavePipeline,
    pub(crate) base_visual_config: VisualConfig,
    pub(crate) active_theme_path: PathBuf,
    pub(crate) syntax_highlighter: SyntaxHighlighter,
    /// Per-file image dimension cache to avoid reading file headers every frame.
    pub(crate) inline_image_dimension_cache: crate::ui::inline_images::InlineImageDimensionCache,
    /// Per-target path resolution cache to avoid repeated is_file() calls.
    pub(crate) resolved_path_cache: crate::ui::inline_images::ResolvedPathCache,
    /// Timestamp of the last scroll event. Used to debounce inline image
    /// rendering — images are suppressed during rapid scrolling and "pop in"
    /// once movement settles (inspired by Yazi's `image_delay`).
    pub(crate) last_scroll_at: Option<Instant>,
    /// True while visible inline images have pending background protocol-cache
    /// work that should trigger follow-up render ticks.
    pub(crate) inline_image_followup_render_pending: bool,
    #[cfg(test)]
    pub(crate) render_clock_override: Option<chrono::DateTime<chrono::Utc>>,
    #[cfg(test)]
    pub(crate) prepared_row_collection_count: usize,
    #[cfg(test)]
    pub(crate) prepared_row_reuse_count: usize,
    #[cfg(test)]
    pub(crate) tasks_overview_visual_rows_build_count: usize,
}

impl AppRuntimeState {
    pub(crate) fn new(
        config: &AppConfig,
        base_visual_config: VisualConfig,
        workspace_dir: &Path,
        executor: &CommandExecutor,
    ) -> Self {
        Self::new_with_workspace_watch(config, base_visual_config, workspace_dir, executor, true)
    }

    pub(crate) fn new_with_workspace_watch(
        config: &AppConfig,
        base_visual_config: VisualConfig,
        workspace_dir: &Path,
        executor: &CommandExecutor,
        watch_workspace: bool,
    ) -> Self {
        let mut viewport = Viewport::new(ViewportConfig::default());
        let first_block = match &executor.view_mode {
            ViewMode::SinglePage(page_key) => executor
                .document
                .get_page(page_key)
                .and_then(|p| executor.document.displayed_root_blocks(p).first().copied()),
            ViewMode::JournalStream { anchor_date, .. } => {
                let page_name = format!("{}", anchor_date.format("%Y-%m-%d"));
                executor
                    .document
                    .get_page_by_name(&page_name)
                    .and_then(|p| executor.document.displayed_root_blocks(p).first().copied())
            }
            ViewMode::TasksOverview { .. }
            | ViewMode::NamespaceTarget { .. }
            | ViewMode::TagTarget { .. }
            | ViewMode::PropertyKeyTarget { .. }
            | ViewMode::PropertyValueTarget { .. } => None,
            ViewMode::BlockExcerpt { root_block_id, .. } => Some(*root_block_id),
        };
        if let Some(block) = first_block {
            viewport.set_focus(block);
        }

        let mut flash_message = None;
        let active_theme_path = crate::core::config::get_theme_config_path(config);
        let file_watcher = if watch_workspace && config.reload.enabled {
            let mounts = load_workspace_mounts(workspace_dir).unwrap_or_default();
            match FileWatcher::new(FileWatcherConfig {
                workspace_dir,
                mounts: &mounts,
                persistence: &config.persistence,
                config_path: Some(&crate::core::config::get_global_config_path()),
                debounce_ms: config.reload.debounce_ms,
            }) {
                Ok(watcher) => Some(watcher),
                Err(err) => {
                    flash_message = Some(format!("File watching unavailable: {}", err));
                    None
                }
            }
        } else {
            None
        };

        Self {
            workspace_ready: watch_workspace,
            format_cache: FormatCache::new(),
            highlight_cache: SyntaxHighlightCache::new(),
            mermaid_cache: MermaidRenderCache::default(),
            wrap_cache: WrapCache::new(),
            stream_cache: StreamBlockCache::new(),
            last_git_status: None,
            last_git_running: false,
            last_focus: viewport.focused_block(),
            viewport,
            last_page_rows: Rc::from(Vec::<PageVisualRow>::new()),
            last_stream_rows: Rc::from(Vec::<StreamVisualRow>::new()),
            last_viewport_area: Rect::default(),
            source_reveal_block: None,
            source_reveal_applied: false,
            prepared_rows_key: None,
            primary_pane_render: PaneRenderState::default(),
            reference_pane_render: PaneRenderState::default(),
            reference_pane_visible: false,
            scroll_delta: None,
            scroll_boundary_hint: None,
            pending_stream_scroll_anchor: None,
            wheel_scroll_suppressed_target: None,
            last_change_time: None,
            recovery: Default::default(),
            statusbar_time_refresh_deadline: None,
            tasks_overview_reference_date: executor.tasks_overview_options().reference_date,
            tasks_overview_visual_rows_cache: None,
            tasks_overview_visual_rows_variants: Vec::new(),
            tasks_overview_visual_variants_primed_for: None,
            tasks_overview_table_geometry_dirty: false,
            running_duration_targets: Vec::new(),
            running_duration_next_due: None,
            running_duration_last_sample: None,
            pending_autosave_git_sync: false,
            pending_local_saves: HashMap::new(),
            pending_delete_checks: HashMap::new(),
            duplicate_paths: HashMap::new(),
            rejected_files: Default::default(),
            skipped_events: Default::default(),
            tick_places: None,
            conflict_blocked_pages: HashMap::new(),
            announced_conflicts: HashMap::new(),
            save_failures: HashMap::new(),
            unseen_alert: Default::default(),
            alert_frame_requested: false,
            unsynced_autosave: false,
            copy_retry_at: HashMap::new(),
            parked_events: HashMap::new(),
            rejected_takeovers: HashMap::new(),
            conflict_copy_records: HashMap::new(),
            pending_file_events: VecDeque::new(),
            flash_message,
            flash_pending_clear: false,
            info_overlays: InfoOverlayState::default(),
            page_search: PageSearchState::default(),
            task_due_dialog: None,
            task_priority_dialog: None,
            table_editor: None,
            code_copy_chooser: None,
            template_picker: None,
            file_watcher,
            retry_manager: RetryManager::new(),
            save_pipeline: SavePipeline::new(),
            base_visual_config,
            active_theme_path,
            syntax_highlighter: SyntaxHighlighter::new(
                config.visual.code_block.syntax_theme.clone(),
            ),
            inline_image_dimension_cache: HashMap::new(),
            resolved_path_cache: HashMap::new(),
            last_scroll_at: None,
            inline_image_followup_render_pending: false,
            #[cfg(test)]
            render_clock_override: None,
            #[cfg(test)]
            prepared_row_collection_count: 0,
            #[cfg(test)]
            prepared_row_reuse_count: 0,
            #[cfg(test)]
            tasks_overview_visual_rows_build_count: 0,
        }
    }

    pub(crate) fn snapshot_pane_render_state(&mut self, pane_id: crate::core::view_state::PaneId) {
        let snapshot = PaneRenderState {
            viewport: self.viewport.clone(),
            page_search: self.page_search.clone(),
            last_focus: self.last_focus,
            last_page_rows: Rc::clone(&self.last_page_rows),
            last_stream_rows: Rc::clone(&self.last_stream_rows),
            last_viewport_area: self.last_viewport_area,
            source_reveal_block: self.source_reveal_block,
            source_reveal_applied: self.source_reveal_applied,
            prepared_rows_key: self.prepared_rows_key.clone(),
            running_duration_targets: self.running_duration_targets.clone(),
            running_duration_next_due: self.running_duration_next_due,
        };
        match pane_id {
            crate::core::view_state::PaneId::Primary => self.primary_pane_render = snapshot,
            crate::core::view_state::PaneId::Reference => self.reference_pane_render = snapshot,
        }
    }

    /// Make a rendered pane's mapping state the active runtime integration state.
    /// The outgoing active state is retained by its stable pane slot.
    pub(crate) fn activate_pane_render_state(&mut self, pane_id: crate::core::view_state::PaneId) {
        let next = match pane_id {
            crate::core::view_state::PaneId::Primary => self.primary_pane_render.clone(),
            crate::core::view_state::PaneId::Reference => self.reference_pane_render.clone(),
        };
        let outgoing = PaneRenderState {
            viewport: self.viewport.clone(),
            page_search: self.page_search.clone(),
            last_focus: self.last_focus,
            last_page_rows: Rc::clone(&self.last_page_rows),
            last_stream_rows: Rc::clone(&self.last_stream_rows),
            last_viewport_area: self.last_viewport_area,
            source_reveal_block: self.source_reveal_block,
            source_reveal_applied: self.source_reveal_applied,
            prepared_rows_key: self.prepared_rows_key.clone(),
            running_duration_targets: self.running_duration_targets.clone(),
            running_duration_next_due: self.running_duration_next_due,
        };
        match pane_id {
            crate::core::view_state::PaneId::Primary => self.reference_pane_render = outgoing,
            crate::core::view_state::PaneId::Reference => self.primary_pane_render = outgoing,
        }
        self.viewport = next.viewport;
        self.page_search = next.page_search;
        self.last_focus = next.last_focus;
        self.last_page_rows = next.last_page_rows;
        self.last_stream_rows = next.last_stream_rows;
        self.last_viewport_area = next.last_viewport_area;
        self.source_reveal_block = next.source_reveal_block;
        self.source_reveal_applied = next.source_reveal_applied;
        self.prepared_rows_key = next.prepared_rows_key;
        self.running_duration_targets = next.running_duration_targets;
        self.running_duration_next_due = next.running_duration_next_due;
    }

    /// Promote the currently active pane to the single-pane slot and discard
    /// runtime-only state from the former reference pane after it is closed.
    pub(crate) fn close_reference_pane_render_state(&mut self) {
        self.snapshot_pane_render_state(crate::core::view_state::PaneId::Primary);
        self.reference_pane_render = PaneRenderState::default();
        self.reference_pane_visible = false;
    }

    /// Render a non-active pane through the legacy renderer without allowing it
    /// to replace the active pane's mapping integration state.
    pub(crate) fn with_pane_render_state<T>(
        &mut self,
        pane_id: crate::core::view_state::PaneId,
        render: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let pane_render = match pane_id {
            crate::core::view_state::PaneId::Primary => &mut self.primary_pane_render,
            crate::core::view_state::PaneId::Reference => &mut self.reference_pane_render,
        };
        std::mem::swap(&mut self.viewport, &mut pane_render.viewport);
        std::mem::swap(&mut self.page_search, &mut pane_render.page_search);
        std::mem::swap(&mut self.last_focus, &mut pane_render.last_focus);
        std::mem::swap(&mut self.last_page_rows, &mut pane_render.last_page_rows);
        std::mem::swap(
            &mut self.last_stream_rows,
            &mut pane_render.last_stream_rows,
        );
        std::mem::swap(
            &mut self.last_viewport_area,
            &mut pane_render.last_viewport_area,
        );
        std::mem::swap(
            &mut self.source_reveal_block,
            &mut pane_render.source_reveal_block,
        );
        std::mem::swap(
            &mut self.source_reveal_applied,
            &mut pane_render.source_reveal_applied,
        );
        std::mem::swap(
            &mut self.prepared_rows_key,
            &mut pane_render.prepared_rows_key,
        );
        std::mem::swap(
            &mut self.running_duration_targets,
            &mut pane_render.running_duration_targets,
        );
        std::mem::swap(
            &mut self.running_duration_next_due,
            &mut pane_render.running_duration_next_due,
        );

        let result = render(self);

        let pane_render = match pane_id {
            crate::core::view_state::PaneId::Primary => &mut self.primary_pane_render,
            crate::core::view_state::PaneId::Reference => &mut self.reference_pane_render,
        };
        std::mem::swap(&mut self.viewport, &mut pane_render.viewport);
        std::mem::swap(&mut self.page_search, &mut pane_render.page_search);
        std::mem::swap(&mut self.last_focus, &mut pane_render.last_focus);
        std::mem::swap(&mut self.last_page_rows, &mut pane_render.last_page_rows);
        std::mem::swap(
            &mut self.last_stream_rows,
            &mut pane_render.last_stream_rows,
        );
        std::mem::swap(
            &mut self.last_viewport_area,
            &mut pane_render.last_viewport_area,
        );
        std::mem::swap(
            &mut self.source_reveal_block,
            &mut pane_render.source_reveal_block,
        );
        std::mem::swap(
            &mut self.source_reveal_applied,
            &mut pane_render.source_reveal_applied,
        );
        std::mem::swap(
            &mut self.prepared_rows_key,
            &mut pane_render.prepared_rows_key,
        );
        std::mem::swap(
            &mut self.running_duration_targets,
            &mut pane_render.running_duration_targets,
        );
        std::mem::swap(
            &mut self.running_duration_next_due,
            &mut pane_render.running_duration_next_due,
        );
        result
    }

    /// Return a source reveal only once for the current pane render state.
    /// The applied flag is runtime-only so subsequent user scrolling is independent.
    pub(crate) fn pending_source_reveal(
        &mut self,
        source_block: Option<crate::core::document::BlockId>,
    ) -> Option<crate::core::document::BlockId> {
        if self.source_reveal_block != source_block {
            self.source_reveal_block = source_block;
            self.source_reveal_applied = false;
        }
        if self.source_reveal_applied {
            None
        } else {
            source_block
        }
    }

    pub(crate) fn mark_source_reveal_applied(&mut self) {
        self.source_reveal_applied = true;
    }

    /// Let focus, reveal targets and open dialogs follow a block whose ID
    /// changed.
    pub(crate) fn replace_block_id(
        &mut self,
        old: crate::core::document::BlockId,
        new: crate::core::document::BlockId,
    ) {
        let panes = [
            &mut self.primary_pane_render,
            &mut self.reference_pane_render,
        ];
        let mut ids = vec![&mut self.last_focus, &mut self.source_reveal_block];
        for pane in panes {
            ids.push(&mut pane.last_focus);
            ids.push(&mut pane.source_reveal_block);
        }
        for id in ids {
            if *id == Some(old) {
                *id = Some(new);
            }
        }
        let dialogs = [
            self.task_due_dialog.as_mut().map(|d| &mut d.source_block),
            self.task_priority_dialog
                .as_mut()
                .map(|d| &mut d.source_block),
            self.table_editor.as_mut().map(|e| &mut e.data.block_id),
        ];
        for id in dialogs.into_iter().flatten() {
            if *id == old {
                *id = new;
            }
        }
    }

    /// Shared-document mutations invalidate both pane snapshots without touching
    /// their independent scroll offsets.
    pub(crate) fn invalidate_pane_viewports_after_document_mutation(&mut self) {
        self.viewport.invalidate_cache();
        self.primary_pane_render.viewport.invalidate_cache();
        self.reference_pane_render.viewport.invalidate_cache();
        self.invalidate_all_prepared_rows();
    }

    pub(crate) fn invalidate_all_prepared_rows(&mut self) {
        self.prepared_rows_key = None;
        self.primary_pane_render.prepared_rows_key = None;
        self.reference_pane_render.prepared_rows_key = None;
    }

    /// Refresh page-search block references for both panes against one shared
    /// document. The inactive pane is projected only while rebuilding its local
    /// search state, so active input state and either scroll position do not move.
    pub(crate) fn refresh_pane_searches_after_document_mutation(
        &mut self,
        executor: &mut CommandExecutor,
    ) {
        self.page_search.refresh_after_document_mutation(executor);

        let inactive_pane = match executor.pane_state.active_pane() {
            crate::core::view_state::PaneId::Primary => crate::core::view_state::PaneId::Reference,
            crate::core::view_state::PaneId::Reference => crate::core::view_state::PaneId::Primary,
        };
        let Some(inactive) = executor.pane_state.pane(inactive_pane).cloned() else {
            return;
        };
        self.with_pane_render_state(inactive_pane, |runtime_state| {
            executor.with_render_pane_state(&inactive.target, &inactive.state, |executor| {
                runtime_state
                    .page_search
                    .refresh_after_document_mutation(executor);
            });
        });
    }

    /// Apply Journal Stream boundary loading for the inactive pane's own
    /// rendered viewport after a reference-scroll input route.
    pub(crate) fn extend_inactive_stream_after_scroll(
        &mut self,
        executor: &mut CommandExecutor,
        boundary: BoundaryDirection,
    ) {
        let inactive_pane = match executor.pane_state.active_pane() {
            crate::core::view_state::PaneId::Primary => crate::core::view_state::PaneId::Reference,
            crate::core::view_state::PaneId::Reference => crate::core::view_state::PaneId::Primary,
        };
        let (viewport_height, total_rows) = match inactive_pane {
            crate::core::view_state::PaneId::Primary => (
                self.primary_pane_render.last_viewport_area.height as usize,
                self.primary_pane_render.last_stream_rows.len(),
            ),
            crate::core::view_state::PaneId::Reference => (
                self.reference_pane_render.last_viewport_area.height as usize,
                self.reference_pane_render.last_stream_rows.len(),
            ),
        };
        let Some(pane) = executor.pane_state.pane(inactive_pane) else {
            return;
        };
        let result = executor.extend_inactive_stream_for_viewport(
            pane.state.scroll_top,
            viewport_height,
            total_rows,
            boundary,
        );
        self.wrap_cache.apply_invalidations(&result.invalidations);
        self.highlight_cache
            .apply_invalidations(&result.invalidations);
        self.stream_cache
            .apply_invalidations(&result.invalidations, &executor.document);
    }
}
