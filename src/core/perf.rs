// Performance instrumentation module
//
// Provides lightweight performance tracking for core editing operations.
// All instrumentation is behind the 'perf' feature flag and has near-zero
// overhead when disabled.
//
// Usage:
//   cargo build --features perf
//   cargo test --features perf
//   cargo bench --features perf

#[cfg(feature = "perf")]
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

mod timers;
#[cfg(feature = "perf")]
pub use timers::{
    CommandTimer, DayJumpTimer, InlineImageProtocolRenderTimer, MappingTimer, ModeToggleTimer,
    MoveNavTimer, RenderCollectTimer, RenderDrawTimer, RenderFormatTimer, RenderFrameTimer,
    RenderWrapTimer, StreamExtendTimer,
};

/// Global performance statistics
///
/// Uses atomic operations for thread-safe access without locks.
/// All counters are cumulative and can be reset.
#[cfg(feature = "perf")]
pub struct PerfStats {
    // Command execution timing
    cmd_exec_time_ns: AtomicU64,
    cmd_exec_count: AtomicUsize,

    // Wrap + mapping metrics
    wrap_reflow_count: AtomicUsize,
    wrap_cache_hit_count: AtomicUsize,
    wrap_cache_miss_count: AtomicUsize,
    mapping_time_ns: AtomicU64,
    mapping_calls_count: AtomicUsize,
    move_nav_time_ns: AtomicU64,
    move_nav_count: AtomicUsize,
    nav_blocks_considered: AtomicUsize,

    // Rope operations
    rope_insert_ops: AtomicUsize,
    rope_delete_ops: AtomicUsize,
    rope_split_ops: AtomicUsize,
    rope_merge_ops: AtomicUsize,

    // Transaction operations
    undo_push_count: AtomicUsize,
    redo_clear_count: AtomicUsize,
    undo_pop_count: AtomicUsize,
    redo_pop_count: AtomicUsize,

    // Grapheme operations
    grapheme_step_left_ops: AtomicUsize,
    grapheme_step_right_ops: AtomicUsize,

    // Journal stream metrics (PX3)
    stream_days_loaded: AtomicUsize,
    stream_blocks_collected: AtomicUsize,
    stream_headers_rendered: AtomicUsize,
    stream_extend_time_ns: AtomicU64,
    day_jump_time_ns: AtomicU64,
    mode_toggle_time_ns: AtomicU64,

    // Render pipeline stage timings (OPT-14)
    render_collect_time_ns: AtomicU64,
    render_wrap_time_ns: AtomicU64,
    render_format_time_ns: AtomicU64,
    render_draw_time_ns: AtomicU64,
    render_total_time_ns: AtomicU64,
    render_frame_count: AtomicUsize,

    // Frame time budget tracking (OPT-14)
    frames_within_budget: AtomicUsize,
    frames_over_budget: AtomicUsize,

    // Inline image rendering metrics (Initiative 146 measurement pass)
    inline_image_command_build_time_ns: AtomicU64,
    inline_image_command_build_count: AtomicUsize,
    inline_image_commands_visible: AtomicUsize,
    inline_image_frames_rendered: AtomicUsize,
    inline_image_frames_suppressed: AtomicUsize,
    inline_image_cache_hits: AtomicUsize,
    inline_image_cache_misses: AtomicUsize,
    inline_image_bg_load_started: AtomicUsize,
    inline_image_bg_load_completed: AtomicUsize,
    inline_image_protocol_render_time_ns: AtomicU64,
    inline_image_protocol_render_count: AtomicUsize,
    inline_image_protocol_resize_needed: AtomicUsize,
    inline_image_backend_disabled: AtomicUsize,
    inline_image_backend_query_failed: AtomicUsize,
    inline_image_backend_halfblocks_disabled: AtomicUsize,
    inline_image_backend_kitty: AtomicUsize,
    inline_image_backend_sixel: AtomicUsize,
    inline_image_backend_iterm2: AtomicUsize,
    inline_image_visible_content_rows: AtomicUsize,
    inline_image_placeholder_rows: AtomicUsize,
    inline_image_placeholder_groups: AtomicUsize,
    inline_image_row_focused_candidates: AtomicUsize,
    inline_image_row_mapping_missing: AtomicUsize,
    inline_image_row_source_rows: AtomicUsize,
    inline_image_row_placements: AtomicUsize,
    inline_image_placeholder_build_rows: AtomicUsize,
    inline_image_placeholder_build_groups: AtomicUsize,
    inline_image_placeholder_inactive_skips: AtomicUsize,
    inline_image_placeholder_empty_skips: AtomicUsize,
    inline_image_path_cache_hits: AtomicUsize,
    inline_image_path_cache_misses: AtomicUsize,
    inline_image_path_resolved: AtomicUsize,
    inline_image_path_unresolved: AtomicUsize,
    inline_image_command_skipped_code_block: AtomicUsize,
    inline_image_command_skipped_geometry: AtomicUsize,
}

#[cfg(feature = "perf")]
impl PerfStats {
    /// Create a new PerfStats instance
    pub const fn new() -> Self {
        PerfStats {
            cmd_exec_time_ns: AtomicU64::new(0),
            cmd_exec_count: AtomicUsize::new(0),
            wrap_reflow_count: AtomicUsize::new(0),
            wrap_cache_hit_count: AtomicUsize::new(0),
            wrap_cache_miss_count: AtomicUsize::new(0),
            mapping_time_ns: AtomicU64::new(0),
            mapping_calls_count: AtomicUsize::new(0),
            move_nav_time_ns: AtomicU64::new(0),
            move_nav_count: AtomicUsize::new(0),
            nav_blocks_considered: AtomicUsize::new(0),
            rope_insert_ops: AtomicUsize::new(0),
            rope_delete_ops: AtomicUsize::new(0),
            rope_split_ops: AtomicUsize::new(0),
            rope_merge_ops: AtomicUsize::new(0),
            undo_push_count: AtomicUsize::new(0),
            redo_clear_count: AtomicUsize::new(0),
            undo_pop_count: AtomicUsize::new(0),
            redo_pop_count: AtomicUsize::new(0),
            grapheme_step_left_ops: AtomicUsize::new(0),
            grapheme_step_right_ops: AtomicUsize::new(0),
            // Journal stream metrics (PX3)
            stream_days_loaded: AtomicUsize::new(0),
            stream_blocks_collected: AtomicUsize::new(0),
            stream_headers_rendered: AtomicUsize::new(0),
            stream_extend_time_ns: AtomicU64::new(0),
            day_jump_time_ns: AtomicU64::new(0),
            mode_toggle_time_ns: AtomicU64::new(0),
            // Render pipeline stage timings (OPT-14)
            render_collect_time_ns: AtomicU64::new(0),
            render_wrap_time_ns: AtomicU64::new(0),
            render_format_time_ns: AtomicU64::new(0),
            render_draw_time_ns: AtomicU64::new(0),
            render_total_time_ns: AtomicU64::new(0),
            render_frame_count: AtomicUsize::new(0),
            // Frame time budget tracking (OPT-14)
            frames_within_budget: AtomicUsize::new(0),
            frames_over_budget: AtomicUsize::new(0),
            // Inline image rendering metrics (Initiative 146 measurement pass)
            inline_image_command_build_time_ns: AtomicU64::new(0),
            inline_image_command_build_count: AtomicUsize::new(0),
            inline_image_commands_visible: AtomicUsize::new(0),
            inline_image_frames_rendered: AtomicUsize::new(0),
            inline_image_frames_suppressed: AtomicUsize::new(0),
            inline_image_cache_hits: AtomicUsize::new(0),
            inline_image_cache_misses: AtomicUsize::new(0),
            inline_image_bg_load_started: AtomicUsize::new(0),
            inline_image_bg_load_completed: AtomicUsize::new(0),
            inline_image_protocol_render_time_ns: AtomicU64::new(0),
            inline_image_protocol_render_count: AtomicUsize::new(0),
            inline_image_protocol_resize_needed: AtomicUsize::new(0),
            inline_image_backend_disabled: AtomicUsize::new(0),
            inline_image_backend_query_failed: AtomicUsize::new(0),
            inline_image_backend_halfblocks_disabled: AtomicUsize::new(0),
            inline_image_backend_kitty: AtomicUsize::new(0),
            inline_image_backend_sixel: AtomicUsize::new(0),
            inline_image_backend_iterm2: AtomicUsize::new(0),
            inline_image_visible_content_rows: AtomicUsize::new(0),
            inline_image_placeholder_rows: AtomicUsize::new(0),
            inline_image_placeholder_groups: AtomicUsize::new(0),
            inline_image_row_focused_candidates: AtomicUsize::new(0),
            inline_image_row_mapping_missing: AtomicUsize::new(0),
            inline_image_row_source_rows: AtomicUsize::new(0),
            inline_image_row_placements: AtomicUsize::new(0),
            inline_image_placeholder_build_rows: AtomicUsize::new(0),
            inline_image_placeholder_build_groups: AtomicUsize::new(0),
            inline_image_placeholder_inactive_skips: AtomicUsize::new(0),
            inline_image_placeholder_empty_skips: AtomicUsize::new(0),
            inline_image_path_cache_hits: AtomicUsize::new(0),
            inline_image_path_cache_misses: AtomicUsize::new(0),
            inline_image_path_resolved: AtomicUsize::new(0),
            inline_image_path_unresolved: AtomicUsize::new(0),
            inline_image_command_skipped_code_block: AtomicUsize::new(0),
            inline_image_command_skipped_geometry: AtomicUsize::new(0),
        }
    }

    /// Reset all statistics to zero
    pub fn reset(&self) {
        self.cmd_exec_time_ns.store(0, Ordering::Relaxed);
        self.cmd_exec_count.store(0, Ordering::Relaxed);
        self.wrap_reflow_count.store(0, Ordering::Relaxed);
        self.wrap_cache_hit_count.store(0, Ordering::Relaxed);
        self.wrap_cache_miss_count.store(0, Ordering::Relaxed);
        self.mapping_time_ns.store(0, Ordering::Relaxed);
        self.mapping_calls_count.store(0, Ordering::Relaxed);
        self.move_nav_time_ns.store(0, Ordering::Relaxed);
        self.move_nav_count.store(0, Ordering::Relaxed);
        self.nav_blocks_considered.store(0, Ordering::Relaxed);
        self.rope_insert_ops.store(0, Ordering::Relaxed);
        self.rope_delete_ops.store(0, Ordering::Relaxed);
        self.rope_split_ops.store(0, Ordering::Relaxed);
        self.rope_merge_ops.store(0, Ordering::Relaxed);
        self.undo_push_count.store(0, Ordering::Relaxed);
        self.redo_clear_count.store(0, Ordering::Relaxed);
        self.undo_pop_count.store(0, Ordering::Relaxed);
        self.redo_pop_count.store(0, Ordering::Relaxed);
        self.grapheme_step_left_ops.store(0, Ordering::Relaxed);
        self.grapheme_step_right_ops.store(0, Ordering::Relaxed);
        // Journal stream metrics (PX3)
        self.stream_days_loaded.store(0, Ordering::Relaxed);
        self.stream_blocks_collected.store(0, Ordering::Relaxed);
        self.stream_headers_rendered.store(0, Ordering::Relaxed);
        self.stream_extend_time_ns.store(0, Ordering::Relaxed);
        self.day_jump_time_ns.store(0, Ordering::Relaxed);
        self.mode_toggle_time_ns.store(0, Ordering::Relaxed);
        // Render pipeline stage timings (OPT-14)
        self.render_collect_time_ns.store(0, Ordering::Relaxed);
        self.render_wrap_time_ns.store(0, Ordering::Relaxed);
        self.render_format_time_ns.store(0, Ordering::Relaxed);
        self.render_draw_time_ns.store(0, Ordering::Relaxed);
        self.render_total_time_ns.store(0, Ordering::Relaxed);
        self.render_frame_count.store(0, Ordering::Relaxed);
        // Frame time budget tracking (OPT-14)
        self.frames_within_budget.store(0, Ordering::Relaxed);
        self.frames_over_budget.store(0, Ordering::Relaxed);
        // Inline image rendering metrics (Initiative 146 measurement pass)
        self.inline_image_command_build_time_ns
            .store(0, Ordering::Relaxed);
        self.inline_image_command_build_count
            .store(0, Ordering::Relaxed);
        self.inline_image_commands_visible
            .store(0, Ordering::Relaxed);
        self.inline_image_frames_rendered
            .store(0, Ordering::Relaxed);
        self.inline_image_frames_suppressed
            .store(0, Ordering::Relaxed);
        self.inline_image_cache_hits.store(0, Ordering::Relaxed);
        self.inline_image_cache_misses.store(0, Ordering::Relaxed);
        self.inline_image_bg_load_started
            .store(0, Ordering::Relaxed);
        self.inline_image_bg_load_completed
            .store(0, Ordering::Relaxed);
        self.inline_image_protocol_render_time_ns
            .store(0, Ordering::Relaxed);
        self.inline_image_protocol_render_count
            .store(0, Ordering::Relaxed);
        self.inline_image_protocol_resize_needed
            .store(0, Ordering::Relaxed);
        self.inline_image_backend_disabled
            .store(0, Ordering::Relaxed);
        self.inline_image_backend_query_failed
            .store(0, Ordering::Relaxed);
        self.inline_image_backend_halfblocks_disabled
            .store(0, Ordering::Relaxed);
        self.inline_image_backend_kitty.store(0, Ordering::Relaxed);
        self.inline_image_backend_sixel.store(0, Ordering::Relaxed);
        self.inline_image_backend_iterm2.store(0, Ordering::Relaxed);
        self.inline_image_visible_content_rows
            .store(0, Ordering::Relaxed);
        self.inline_image_placeholder_rows
            .store(0, Ordering::Relaxed);
        self.inline_image_placeholder_groups
            .store(0, Ordering::Relaxed);
        self.inline_image_row_focused_candidates
            .store(0, Ordering::Relaxed);
        self.inline_image_row_mapping_missing
            .store(0, Ordering::Relaxed);
        self.inline_image_row_source_rows
            .store(0, Ordering::Relaxed);
        self.inline_image_row_placements.store(0, Ordering::Relaxed);
        self.inline_image_placeholder_build_rows
            .store(0, Ordering::Relaxed);
        self.inline_image_placeholder_build_groups
            .store(0, Ordering::Relaxed);
        self.inline_image_placeholder_inactive_skips
            .store(0, Ordering::Relaxed);
        self.inline_image_placeholder_empty_skips
            .store(0, Ordering::Relaxed);
        self.inline_image_path_cache_hits
            .store(0, Ordering::Relaxed);
        self.inline_image_path_cache_misses
            .store(0, Ordering::Relaxed);
        self.inline_image_path_resolved.store(0, Ordering::Relaxed);
        self.inline_image_path_unresolved
            .store(0, Ordering::Relaxed);
        self.inline_image_command_skipped_code_block
            .store(0, Ordering::Relaxed);
        self.inline_image_command_skipped_geometry
            .store(0, Ordering::Relaxed);
    }

    // Command execution tracking
    pub fn record_cmd_exec(&self, duration_ns: u64) {
        self.cmd_exec_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
        self.cmd_exec_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn cmd_exec_time_ns(&self) -> u64 {
        self.cmd_exec_time_ns.load(Ordering::Relaxed)
    }

    pub fn cmd_exec_count(&self) -> usize {
        self.cmd_exec_count.load(Ordering::Relaxed)
    }

    pub fn avg_cmd_exec_time_ns(&self) -> u64 {
        let count = self.cmd_exec_count();
        if count == 0 {
            0
        } else {
            self.cmd_exec_time_ns() / (count as u64)
        }
    }

    // Wrap + mapping tracking
    pub fn record_wrap_reflow(&self) {
        self.wrap_reflow_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn wrap_reflow_count(&self) -> usize {
        self.wrap_reflow_count.load(Ordering::Relaxed)
    }

    pub fn record_wrap_cache_hit(&self) {
        self.wrap_cache_hit_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn wrap_cache_hit_count(&self) -> usize {
        self.wrap_cache_hit_count.load(Ordering::Relaxed)
    }

    pub fn record_wrap_cache_miss(&self) {
        self.wrap_cache_miss_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn wrap_cache_miss_count(&self) -> usize {
        self.wrap_cache_miss_count.load(Ordering::Relaxed)
    }

    /// Calculate wrap cache hit rate as a percentage (0.0 to 100.0)
    pub fn wrap_cache_hit_rate(&self) -> f64 {
        let hits = self.wrap_cache_hit_count() as f64;
        let misses = self.wrap_cache_miss_count() as f64;
        let total = hits + misses;
        if total == 0.0 {
            0.0
        } else {
            (hits / total) * 100.0
        }
    }

    /// Calculate total wrap cache accesses (hits + misses)
    pub fn wrap_cache_total_accesses(&self) -> usize {
        self.wrap_cache_hit_count() + self.wrap_cache_miss_count()
    }

    pub fn record_mapping_call(&self) {
        self.mapping_calls_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_mapping_time(&self, duration_ns: u64) {
        self.mapping_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn mapping_calls_count(&self) -> usize {
        self.mapping_calls_count.load(Ordering::Relaxed)
    }

    pub fn mapping_time_ns(&self) -> u64 {
        self.mapping_time_ns.load(Ordering::Relaxed)
    }

    pub fn record_move_nav_call(&self) {
        self.move_nav_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_move_nav_time(&self, duration_ns: u64) {
        self.move_nav_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn move_nav_count(&self) -> usize {
        self.move_nav_count.load(Ordering::Relaxed)
    }

    pub fn move_nav_time_ns(&self) -> u64 {
        self.move_nav_time_ns.load(Ordering::Relaxed)
    }

    pub fn record_nav_blocks_considered(&self, count: usize) {
        self.nav_blocks_considered
            .fetch_add(count, Ordering::Relaxed);
    }

    pub fn nav_blocks_considered(&self) -> usize {
        self.nav_blocks_considered.load(Ordering::Relaxed)
    }

    // Rope operation tracking
    pub fn record_rope_insert(&self) {
        self.rope_insert_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_rope_delete(&self) {
        self.rope_delete_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_rope_split(&self) {
        self.rope_split_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_rope_merge(&self) {
        self.rope_merge_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn rope_insert_ops(&self) -> usize {
        self.rope_insert_ops.load(Ordering::Relaxed)
    }

    pub fn rope_delete_ops(&self) -> usize {
        self.rope_delete_ops.load(Ordering::Relaxed)
    }

    pub fn rope_split_ops(&self) -> usize {
        self.rope_split_ops.load(Ordering::Relaxed)
    }

    pub fn rope_merge_ops(&self) -> usize {
        self.rope_merge_ops.load(Ordering::Relaxed)
    }

    // Transaction tracking
    pub fn record_undo_push(&self) {
        self.undo_push_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_redo_clear(&self) {
        self.redo_clear_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_undo_pop(&self) {
        self.undo_pop_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_redo_pop(&self) {
        self.redo_pop_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn undo_push_count(&self) -> usize {
        self.undo_push_count.load(Ordering::Relaxed)
    }

    pub fn redo_clear_count(&self) -> usize {
        self.redo_clear_count.load(Ordering::Relaxed)
    }

    pub fn undo_pop_count(&self) -> usize {
        self.undo_pop_count.load(Ordering::Relaxed)
    }

    pub fn redo_pop_count(&self) -> usize {
        self.redo_pop_count.load(Ordering::Relaxed)
    }

    // Grapheme operation tracking
    pub fn record_grapheme_step_left(&self) {
        self.grapheme_step_left_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_grapheme_step_right(&self) {
        self.grapheme_step_right_ops.fetch_add(1, Ordering::Relaxed);
    }

    pub fn grapheme_step_left_ops(&self) -> usize {
        self.grapheme_step_left_ops.load(Ordering::Relaxed)
    }

    pub fn grapheme_step_right_ops(&self) -> usize {
        self.grapheme_step_right_ops.load(Ordering::Relaxed)
    }

    // Journal stream metrics (PX3)

    /// Record the number of days currently loaded in the stream.
    /// This is a snapshot, not cumulative - stores the current value.
    pub fn record_stream_days_loaded(&self, count: usize) {
        self.stream_days_loaded.store(count, Ordering::Relaxed);
    }

    pub fn stream_days_loaded(&self) -> usize {
        self.stream_days_loaded.load(Ordering::Relaxed)
    }

    /// Record blocks collected during a render cycle (cumulative).
    pub fn record_stream_blocks_collected(&self, count: usize) {
        self.stream_blocks_collected
            .fetch_add(count, Ordering::Relaxed);
    }

    pub fn stream_blocks_collected(&self) -> usize {
        self.stream_blocks_collected.load(Ordering::Relaxed)
    }

    /// Record date headers rendered (cumulative).
    pub fn record_stream_headers_rendered(&self, count: usize) {
        self.stream_headers_rendered
            .fetch_add(count, Ordering::Relaxed);
    }

    pub fn stream_headers_rendered(&self) -> usize {
        self.stream_headers_rendered.load(Ordering::Relaxed)
    }

    /// Record time spent in stream extension operations.
    pub fn record_stream_extend_time(&self, duration_ns: u64) {
        self.stream_extend_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn stream_extend_time_ns(&self) -> u64 {
        self.stream_extend_time_ns.load(Ordering::Relaxed)
    }

    /// Record time spent in day jump operations.
    pub fn record_day_jump_time(&self, duration_ns: u64) {
        self.day_jump_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn day_jump_time_ns(&self) -> u64 {
        self.day_jump_time_ns.load(Ordering::Relaxed)
    }

    /// Record time spent in mode toggle operations.
    pub fn record_mode_toggle_time(&self, duration_ns: u64) {
        self.mode_toggle_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn mode_toggle_time_ns(&self) -> u64 {
        self.mode_toggle_time_ns.load(Ordering::Relaxed)
    }

    // Render pipeline stage timing methods (OPT-14)

    /// Record time spent collecting blocks for rendering
    pub fn record_render_collect_time(&self, duration_ns: u64) {
        self.render_collect_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn render_collect_time_ns(&self) -> u64 {
        self.render_collect_time_ns.load(Ordering::Relaxed)
    }

    /// Record time spent wrapping text
    pub fn record_render_wrap_time(&self, duration_ns: u64) {
        self.render_wrap_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn render_wrap_time_ns(&self) -> u64 {
        self.render_wrap_time_ns.load(Ordering::Relaxed)
    }

    /// Record time spent formatting text (spans, styles)
    pub fn record_render_format_time(&self, duration_ns: u64) {
        self.render_format_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn render_format_time_ns(&self) -> u64 {
        self.render_format_time_ns.load(Ordering::Relaxed)
    }

    /// Record time spent drawing to the terminal
    pub fn record_render_draw_time(&self, duration_ns: u64) {
        self.render_draw_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub fn render_draw_time_ns(&self) -> u64 {
        self.render_draw_time_ns.load(Ordering::Relaxed)
    }

    /// Record total frame render time and check against budget
    ///
    /// Frame budget is 16.67ms (60 FPS) = 16_670_000 ns
    pub fn record_render_frame(&self, duration_ns: u64) {
        self.render_total_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
        self.render_frame_count.fetch_add(1, Ordering::Relaxed);

        // Frame budget: 16.67ms for 60 FPS
        const FRAME_BUDGET_NS: u64 = 16_670_000;
        if duration_ns <= FRAME_BUDGET_NS {
            self.frames_within_budget.fetch_add(1, Ordering::Relaxed);
        } else {
            self.frames_over_budget.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn render_total_time_ns(&self) -> u64 {
        self.render_total_time_ns.load(Ordering::Relaxed)
    }

    pub fn render_frame_count(&self) -> usize {
        self.render_frame_count.load(Ordering::Relaxed)
    }

    /// Calculate average frame time in nanoseconds
    pub fn avg_frame_time_ns(&self) -> u64 {
        let count = self.render_frame_count();
        if count == 0 {
            0
        } else {
            self.render_total_time_ns() / (count as u64)
        }
    }

    /// Calculate average frame rate (FPS)
    pub fn avg_frame_rate(&self) -> f64 {
        let avg_ns = self.avg_frame_time_ns();
        if avg_ns == 0 {
            0.0
        } else {
            1_000_000_000.0 / (avg_ns as f64)
        }
    }

    pub fn frames_within_budget(&self) -> usize {
        self.frames_within_budget.load(Ordering::Relaxed)
    }

    pub fn frames_over_budget(&self) -> usize {
        self.frames_over_budget.load(Ordering::Relaxed)
    }

    /// Calculate percentage of frames within budget (0.0 to 100.0)
    pub fn frame_budget_success_rate(&self) -> f64 {
        let within = self.frames_within_budget() as f64;
        let over = self.frames_over_budget() as f64;
        let total = within + over;
        if total == 0.0 {
            0.0
        } else {
            (within / total) * 100.0
        }
    }

    pub fn record_inline_image_command_build(&self, duration_ns: u64, visible_commands: usize) {
        self.inline_image_command_build_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
        self.inline_image_command_build_count
            .fetch_add(1, Ordering::Relaxed);
        self.inline_image_commands_visible
            .fetch_add(visible_commands, Ordering::Relaxed);
    }

    pub fn inline_image_command_build_time_ns(&self) -> u64 {
        self.inline_image_command_build_time_ns
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_command_build_count(&self) -> usize {
        self.inline_image_command_build_count
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_commands_visible(&self) -> usize {
        self.inline_image_commands_visible.load(Ordering::Relaxed)
    }

    pub fn avg_inline_image_command_build_time_ns(&self) -> u64 {
        let count = self.inline_image_command_build_count();
        if count == 0 {
            0
        } else {
            self.inline_image_command_build_time_ns() / (count as u64)
        }
    }

    pub fn record_inline_image_frame_rendered(&self) {
        self.inline_image_frames_rendered
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_frame_suppressed(&self) {
        self.inline_image_frames_suppressed
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_frames_rendered(&self) -> usize {
        self.inline_image_frames_rendered.load(Ordering::Relaxed)
    }

    pub fn inline_image_frames_suppressed(&self) -> usize {
        self.inline_image_frames_suppressed.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_cache_hit(&self) {
        self.inline_image_cache_hits.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_cache_miss(&self) {
        self.inline_image_cache_misses
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_cache_hits(&self) -> usize {
        self.inline_image_cache_hits.load(Ordering::Relaxed)
    }

    pub fn inline_image_cache_misses(&self) -> usize {
        self.inline_image_cache_misses.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_bg_load_started(&self) {
        self.inline_image_bg_load_started
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_bg_load_completed(&self) {
        self.inline_image_bg_load_completed
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_bg_load_started(&self) -> usize {
        self.inline_image_bg_load_started.load(Ordering::Relaxed)
    }

    pub fn inline_image_bg_load_completed(&self) -> usize {
        self.inline_image_bg_load_completed.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_protocol_render_time(&self, duration_ns: u64) {
        self.inline_image_protocol_render_time_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
        self.inline_image_protocol_render_count
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_protocol_render_time_ns(&self) -> u64 {
        self.inline_image_protocol_render_time_ns
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_protocol_render_count(&self) -> usize {
        self.inline_image_protocol_render_count
            .load(Ordering::Relaxed)
    }

    pub fn avg_inline_image_protocol_render_time_ns(&self) -> u64 {
        let count = self.inline_image_protocol_render_count();
        if count == 0 {
            0
        } else {
            self.inline_image_protocol_render_time_ns() / (count as u64)
        }
    }

    pub fn record_inline_image_protocol_resize_needed(&self) {
        self.inline_image_protocol_resize_needed
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_protocol_resize_needed(&self) -> usize {
        self.inline_image_protocol_resize_needed
            .load(Ordering::Relaxed)
    }

    pub fn record_inline_image_backend_disabled(&self) {
        self.inline_image_backend_disabled
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_backend_query_failed(&self) {
        self.inline_image_backend_query_failed
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_backend_halfblocks_disabled(&self) {
        self.inline_image_backend_halfblocks_disabled
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_backend_kitty(&self) {
        self.inline_image_backend_kitty
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_backend_sixel(&self) {
        self.inline_image_backend_sixel
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_backend_iterm2(&self) {
        self.inline_image_backend_iterm2
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_backend_disabled(&self) -> usize {
        self.inline_image_backend_disabled.load(Ordering::Relaxed)
    }

    pub fn inline_image_backend_query_failed(&self) -> usize {
        self.inline_image_backend_query_failed
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_backend_halfblocks_disabled(&self) -> usize {
        self.inline_image_backend_halfblocks_disabled
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_backend_kitty(&self) -> usize {
        self.inline_image_backend_kitty.load(Ordering::Relaxed)
    }

    pub fn inline_image_backend_sixel(&self) -> usize {
        self.inline_image_backend_sixel.load(Ordering::Relaxed)
    }

    pub fn inline_image_backend_iterm2(&self) -> usize {
        self.inline_image_backend_iterm2.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_command_scan(
        &self,
        visible_content_rows: usize,
        placeholder_rows: usize,
        placeholder_groups: usize,
    ) {
        self.inline_image_visible_content_rows
            .fetch_add(visible_content_rows, Ordering::Relaxed);
        self.inline_image_placeholder_rows
            .fetch_add(placeholder_rows, Ordering::Relaxed);
        self.inline_image_placeholder_groups
            .fetch_add(placeholder_groups, Ordering::Relaxed);
    }

    pub fn inline_image_visible_content_rows(&self) -> usize {
        self.inline_image_visible_content_rows
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_rows(&self) -> usize {
        self.inline_image_placeholder_rows.load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_groups(&self) -> usize {
        self.inline_image_placeholder_groups.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_row_focused_candidate(&self) {
        self.inline_image_row_focused_candidates
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_row_mapping_missing(&self) {
        self.inline_image_row_mapping_missing
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_row_source(&self, placements: usize) {
        self.inline_image_row_source_rows
            .fetch_add(1, Ordering::Relaxed);
        self.inline_image_row_placements
            .fetch_add(placements, Ordering::Relaxed);
    }

    pub fn record_inline_image_placeholder_build(&self, rows: usize, groups: usize) {
        self.inline_image_placeholder_build_rows
            .fetch_add(rows, Ordering::Relaxed);
        self.inline_image_placeholder_build_groups
            .fetch_add(groups, Ordering::Relaxed);
    }

    pub fn record_inline_image_placeholder_inactive_skip(&self) {
        self.inline_image_placeholder_inactive_skips
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_placeholder_empty_skip(&self) {
        self.inline_image_placeholder_empty_skips
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_row_focused_candidates(&self) -> usize {
        self.inline_image_row_focused_candidates
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_row_mapping_missing(&self) -> usize {
        self.inline_image_row_mapping_missing
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_row_source_rows(&self) -> usize {
        self.inline_image_row_source_rows.load(Ordering::Relaxed)
    }

    pub fn inline_image_row_placements(&self) -> usize {
        self.inline_image_row_placements.load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_build_rows(&self) -> usize {
        self.inline_image_placeholder_build_rows
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_build_groups(&self) -> usize {
        self.inline_image_placeholder_build_groups
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_inactive_skips(&self) -> usize {
        self.inline_image_placeholder_inactive_skips
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_placeholder_empty_skips(&self) -> usize {
        self.inline_image_placeholder_empty_skips
            .load(Ordering::Relaxed)
    }

    pub fn record_inline_image_path_cache_hit(&self) {
        self.inline_image_path_cache_hits
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_path_cache_miss(&self) {
        self.inline_image_path_cache_misses
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_path_resolved(&self) {
        self.inline_image_path_resolved
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_path_unresolved(&self) {
        self.inline_image_path_unresolved
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_path_cache_hits(&self) -> usize {
        self.inline_image_path_cache_hits.load(Ordering::Relaxed)
    }

    pub fn inline_image_path_cache_misses(&self) -> usize {
        self.inline_image_path_cache_misses.load(Ordering::Relaxed)
    }

    pub fn inline_image_path_resolved(&self) -> usize {
        self.inline_image_path_resolved.load(Ordering::Relaxed)
    }

    pub fn inline_image_path_unresolved(&self) -> usize {
        self.inline_image_path_unresolved.load(Ordering::Relaxed)
    }

    pub fn record_inline_image_command_skipped_code_block(&self) {
        self.inline_image_command_skipped_code_block
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_inline_image_command_skipped_geometry(&self) {
        self.inline_image_command_skipped_geometry
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inline_image_command_skipped_code_block(&self) -> usize {
        self.inline_image_command_skipped_code_block
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_command_skipped_geometry(&self) -> usize {
        self.inline_image_command_skipped_geometry
            .load(Ordering::Relaxed)
    }

    pub fn inline_image_summary(&self) -> String {
        format!(
            "image_backend: disabled={} query_failed={} halfblocks_disabled={} kitty={} sixel={} iterm2={} | image_rows: focused_candidates={} mapping_missing={} source_rows={} placements={} placeholder_build_rows={} placeholder_build_groups={} inactive_skips={} empty_skips={} | image_commands: builds={} avg_build_ns={} visible_total={} rows={} placeholders={} groups={} skipped_code={} skipped_geometry={} | image_paths: cache_hits={} cache_misses={} resolved={} unresolved={} | image_frames: rendered={} suppressed={} | image_cache: hits={} misses={} bg_started={} bg_completed={} | image_protocol: renders={} avg_render_ns={} resize_needed={}",
            self.inline_image_backend_disabled(),
            self.inline_image_backend_query_failed(),
            self.inline_image_backend_halfblocks_disabled(),
            self.inline_image_backend_kitty(),
            self.inline_image_backend_sixel(),
            self.inline_image_backend_iterm2(),
            self.inline_image_row_focused_candidates(),
            self.inline_image_row_mapping_missing(),
            self.inline_image_row_source_rows(),
            self.inline_image_row_placements(),
            self.inline_image_placeholder_build_rows(),
            self.inline_image_placeholder_build_groups(),
            self.inline_image_placeholder_inactive_skips(),
            self.inline_image_placeholder_empty_skips(),
            self.inline_image_command_build_count(),
            self.avg_inline_image_command_build_time_ns(),
            self.inline_image_commands_visible(),
            self.inline_image_visible_content_rows(),
            self.inline_image_placeholder_rows(),
            self.inline_image_placeholder_groups(),
            self.inline_image_command_skipped_code_block(),
            self.inline_image_command_skipped_geometry(),
            self.inline_image_path_cache_hits(),
            self.inline_image_path_cache_misses(),
            self.inline_image_path_resolved(),
            self.inline_image_path_unresolved(),
            self.inline_image_frames_rendered(),
            self.inline_image_frames_suppressed(),
            self.inline_image_cache_hits(),
            self.inline_image_cache_misses(),
            self.inline_image_bg_load_started(),
            self.inline_image_bg_load_completed(),
            self.inline_image_protocol_render_count(),
            self.avg_inline_image_protocol_render_time_ns(),
            self.inline_image_protocol_resize_needed(),
        )
    }

    /// Generate a summary string of performance counters for debug logging.
    ///
    /// This provides a compact, human-readable summary of key metrics:
    /// - Command execution count and average time
    /// - Wrap cache hits/misses/reflowed
    /// - Rope operations
    pub fn summary(&self) -> String {
        format!(
            "cmds={} avg_ns={} | wrap: hits={} misses={} reflows={} | rope: ins={} del={} split={} merge={}",
            self.cmd_exec_count(),
            self.avg_cmd_exec_time_ns(),
            self.wrap_cache_hit_count(),
            self.wrap_cache_miss_count(),
            self.wrap_reflow_count(),
            self.rope_insert_ops(),
            self.rope_delete_ops(),
            self.rope_split_ops(),
            self.rope_merge_ops(),
        )
    }
}

#[cfg(feature = "perf")]
impl Default for PerfStats {
    fn default() -> Self {
        Self::new()
    }
}

/// Global performance statistics instance
#[cfg(feature = "perf")]
static PERF_STATS: PerfStats = PerfStats::new();

/// Get a reference to the global performance statistics
#[cfg(feature = "perf")]
pub fn stats() -> &'static PerfStats {
    &PERF_STATS
}

/// Macro for instrumenting command execution
#[macro_export]
macro_rules! perf_cmd {
    ($body:expr) => {{
        #[cfg(feature = "perf")]
        let _timer = $crate::core::perf::CommandTimer::new();
        $body
    }};
}

/// Macro for recording rope operations
#[macro_export]
macro_rules! perf_rope_insert {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_rope_insert();
    };
}

#[macro_export]
macro_rules! perf_rope_delete {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_rope_delete();
    };
}

#[macro_export]
macro_rules! perf_rope_split {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_rope_split();
    };
}

#[macro_export]
macro_rules! perf_rope_merge {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_rope_merge();
    };
}

#[macro_export]
macro_rules! perf_wrap_cache_hit {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_wrap_cache_hit();
    };
}

#[macro_export]
macro_rules! perf_wrap_cache_miss {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_wrap_cache_miss();
    };
}

#[macro_export]
macro_rules! perf_wrap_reflow {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_wrap_reflow();
    };
}

#[macro_export]
macro_rules! perf_nav_blocks_considered {
    ($count:expr) => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_nav_blocks_considered($count);
    };
}

#[macro_export]
macro_rules! perf_undo_push {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_undo_push();
    };
}

#[macro_export]
macro_rules! perf_redo_clear {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_redo_clear();
    };
}

#[macro_export]
macro_rules! perf_grapheme_step_left {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_grapheme_step_left();
    };
}

#[macro_export]
macro_rules! perf_grapheme_step_right {
    () => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_grapheme_step_right();
    };
}

// Journal stream macros (PX3)

#[macro_export]
macro_rules! perf_stream_days_loaded {
    ($count:expr) => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_stream_days_loaded($count);
    };
}

#[macro_export]
macro_rules! perf_stream_blocks_collected {
    ($count:expr) => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_stream_blocks_collected($count);
    };
}

#[macro_export]
macro_rules! perf_stream_headers_rendered {
    ($count:expr) => {
        #[cfg(feature = "perf")]
        $crate::core::perf::stats().record_stream_headers_rendered($count);
    };
}

#[cfg(all(test, feature = "perf"))]
mod tests;
