use super::*;

#[test]
fn test_perf_stats_summary() {
    let stats = PerfStats::new();
    let summary = stats.summary();
    // Should contain key metric names
    assert!(summary.contains("cmds="));
    assert!(summary.contains("wrap:"));
    assert!(summary.contains("hits="));
    assert!(summary.contains("misses="));
    assert!(summary.contains("reflows="));
    assert!(summary.contains("rope:"));

    let image_summary = stats.inline_image_summary();
    assert!(image_summary.contains("image_backend:"));
    assert!(image_summary.contains("image_commands:"));
    assert!(image_summary.contains("image_paths:"));
    assert!(image_summary.contains("image_frames:"));
    assert!(image_summary.contains("image_cache:"));
    assert!(image_summary.contains("image_protocol:"));
}

#[test]
fn test_perf_stats_reset() {
    let stats = PerfStats::new();
    stats.record_rope_insert();
    stats.record_wrap_reflow();
    stats.record_inline_image_cache_hit();
    stats.record_inline_image_frame_rendered();
    assert_eq!(stats.rope_insert_ops(), 1);
    assert_eq!(stats.wrap_reflow_count(), 1);
    assert_eq!(stats.inline_image_cache_hits(), 1);
    assert_eq!(stats.inline_image_frames_rendered(), 1);

    stats.reset();
    assert_eq!(stats.rope_insert_ops(), 0);
    assert_eq!(stats.wrap_reflow_count(), 0);
    assert_eq!(stats.inline_image_cache_hits(), 0);
    assert_eq!(stats.inline_image_frames_rendered(), 0);
}

#[test]
fn test_wrap_cache_hit_rate() {
    let stats = PerfStats::new();

    // No accesses yet
    assert_eq!(stats.wrap_cache_hit_rate(), 0.0);

    // 3 hits, 1 miss = 75% hit rate
    stats.record_wrap_cache_hit();
    stats.record_wrap_cache_hit();
    stats.record_wrap_cache_hit();
    stats.record_wrap_cache_miss();

    assert_eq!(stats.wrap_cache_total_accesses(), 4);
    assert_eq!(stats.wrap_cache_hit_rate(), 75.0);
}

#[test]
fn test_frame_budget_tracking() {
    let stats = PerfStats::new();

    // Frame within budget (10ms < 16.67ms)
    stats.record_render_frame(10_000_000);
    assert_eq!(stats.frames_within_budget(), 1);
    assert_eq!(stats.frames_over_budget(), 0);
    assert_eq!(stats.frame_budget_success_rate(), 100.0);

    // Frame over budget (20ms > 16.67ms)
    stats.record_render_frame(20_000_000);
    assert_eq!(stats.frames_within_budget(), 1);
    assert_eq!(stats.frames_over_budget(), 1);
    assert_eq!(stats.frame_budget_success_rate(), 50.0);
}

#[test]
fn test_avg_frame_rate() {
    let stats = PerfStats::new();

    // No frames yet
    assert_eq!(stats.avg_frame_rate(), 0.0);

    // 10ms per frame = 100 FPS
    stats.record_render_frame(10_000_000);
    stats.record_render_frame(10_000_000);

    assert_eq!(stats.render_frame_count(), 2);
    assert_eq!(stats.avg_frame_time_ns(), 10_000_000);
    assert_eq!(stats.avg_frame_rate(), 100.0);
}

#[test]
fn test_render_pipeline_stage_timing() {
    let stats = PerfStats::new();

    stats.record_render_collect_time(1_000_000);
    stats.record_render_wrap_time(2_000_000);
    stats.record_render_format_time(3_000_000);
    stats.record_render_draw_time(4_000_000);

    assert_eq!(stats.render_collect_time_ns(), 1_000_000);
    assert_eq!(stats.render_wrap_time_ns(), 2_000_000);
    assert_eq!(stats.render_format_time_ns(), 3_000_000);
    assert_eq!(stats.render_draw_time_ns(), 4_000_000);
}

#[test]
fn test_inline_image_perf_counters() {
    let stats = PerfStats::new();

    stats.record_inline_image_command_build(300, 2);
    stats.record_inline_image_command_build(700, 3);
    stats.record_inline_image_frame_rendered();
    stats.record_inline_image_frame_suppressed();
    stats.record_inline_image_cache_hit();
    stats.record_inline_image_cache_miss();
    stats.record_inline_image_bg_load_started();
    stats.record_inline_image_bg_load_completed();
    stats.record_inline_image_protocol_render_time(1_000);
    stats.record_inline_image_protocol_render_time(3_000);
    stats.record_inline_image_protocol_resize_needed();
    stats.record_inline_image_backend_kitty();
    stats.record_inline_image_command_scan(10, 4, 2);
    stats.record_inline_image_row_focused_candidate();
    stats.record_inline_image_row_mapping_missing();
    stats.record_inline_image_row_source(3);
    stats.record_inline_image_placeholder_build(9, 3);
    stats.record_inline_image_placeholder_inactive_skip();
    stats.record_inline_image_placeholder_empty_skip();
    stats.record_inline_image_path_cache_hit();
    stats.record_inline_image_path_cache_miss();
    stats.record_inline_image_path_resolved();
    stats.record_inline_image_path_unresolved();
    stats.record_inline_image_command_skipped_code_block();
    stats.record_inline_image_command_skipped_geometry();

    assert_eq!(stats.inline_image_command_build_count(), 2);
    assert_eq!(stats.inline_image_commands_visible(), 5);
    assert_eq!(stats.avg_inline_image_command_build_time_ns(), 500);
    assert_eq!(stats.inline_image_frames_rendered(), 1);
    assert_eq!(stats.inline_image_frames_suppressed(), 1);
    assert_eq!(stats.inline_image_cache_hits(), 1);
    assert_eq!(stats.inline_image_cache_misses(), 1);
    assert_eq!(stats.inline_image_bg_load_started(), 1);
    assert_eq!(stats.inline_image_bg_load_completed(), 1);
    assert_eq!(stats.inline_image_protocol_render_count(), 2);
    assert_eq!(stats.avg_inline_image_protocol_render_time_ns(), 2_000);
    assert_eq!(stats.inline_image_protocol_resize_needed(), 1);
    assert_eq!(stats.inline_image_backend_kitty(), 1);
    assert_eq!(stats.inline_image_visible_content_rows(), 10);
    assert_eq!(stats.inline_image_placeholder_rows(), 4);
    assert_eq!(stats.inline_image_placeholder_groups(), 2);
    assert_eq!(stats.inline_image_row_focused_candidates(), 1);
    assert_eq!(stats.inline_image_row_mapping_missing(), 1);
    assert_eq!(stats.inline_image_row_source_rows(), 1);
    assert_eq!(stats.inline_image_row_placements(), 3);
    assert_eq!(stats.inline_image_placeholder_build_rows(), 9);
    assert_eq!(stats.inline_image_placeholder_build_groups(), 3);
    assert_eq!(stats.inline_image_placeholder_inactive_skips(), 1);
    assert_eq!(stats.inline_image_placeholder_empty_skips(), 1);
    assert_eq!(stats.inline_image_path_cache_hits(), 1);
    assert_eq!(stats.inline_image_path_cache_misses(), 1);
    assert_eq!(stats.inline_image_path_resolved(), 1);
    assert_eq!(stats.inline_image_path_unresolved(), 1);
    assert_eq!(stats.inline_image_command_skipped_code_block(), 1);
    assert_eq!(stats.inline_image_command_skipped_geometry(), 1);
}
