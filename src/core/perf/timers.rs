#[cfg(feature = "perf")]
use std::time::Instant;

#[cfg(feature = "perf")]
use super::stats;

/// RAII guard for timing command execution
#[cfg(feature = "perf")]
pub struct CommandTimer {
    #[allow(dead_code)]
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for CommandTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl CommandTimer {
    pub fn new() -> Self {
        CommandTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for CommandTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_cmd_exec(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing mapping calls
#[cfg(feature = "perf")]
pub struct MappingTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for MappingTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl MappingTimer {
    pub fn new() -> Self {
        stats().record_mapping_call();
        MappingTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for MappingTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_mapping_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing MoveUp/MoveDown
#[cfg(feature = "perf")]
pub struct MoveNavTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for MoveNavTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl MoveNavTimer {
    pub fn new() -> Self {
        stats().record_move_nav_call();
        MoveNavTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for MoveNavTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_move_nav_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing stream extend operations (PX3)
#[cfg(feature = "perf")]
pub struct StreamExtendTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for StreamExtendTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl StreamExtendTimer {
    pub fn new() -> Self {
        StreamExtendTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for StreamExtendTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_stream_extend_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing day jump operations (PX3)
#[cfg(feature = "perf")]
pub struct DayJumpTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for DayJumpTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl DayJumpTimer {
    pub fn new() -> Self {
        DayJumpTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for DayJumpTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_day_jump_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing mode toggle operations (PX3)
#[cfg(feature = "perf")]
pub struct ModeToggleTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for ModeToggleTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl ModeToggleTimer {
    pub fn new() -> Self {
        ModeToggleTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for ModeToggleTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_mode_toggle_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing render frame (OPT-14)
#[cfg(feature = "perf")]
pub struct RenderFrameTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for RenderFrameTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl RenderFrameTimer {
    pub fn new() -> Self {
        RenderFrameTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for RenderFrameTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_render_frame(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing render collect stage (OPT-14)
#[cfg(feature = "perf")]
pub struct RenderCollectTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for RenderCollectTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl RenderCollectTimer {
    pub fn new() -> Self {
        RenderCollectTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for RenderCollectTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_render_collect_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing render wrap stage (OPT-14)
#[cfg(feature = "perf")]
pub struct RenderWrapTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for RenderWrapTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl RenderWrapTimer {
    pub fn new() -> Self {
        RenderWrapTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for RenderWrapTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_render_wrap_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing render format stage (OPT-14)
#[cfg(feature = "perf")]
pub struct RenderFormatTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for RenderFormatTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl RenderFormatTimer {
    pub fn new() -> Self {
        RenderFormatTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for RenderFormatTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_render_format_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing render draw stage (OPT-14)
#[cfg(feature = "perf")]
pub struct RenderDrawTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for RenderDrawTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl RenderDrawTimer {
    pub fn new() -> Self {
        RenderDrawTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for RenderDrawTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_render_draw_time(elapsed.as_nanos() as u64);
    }
}

/// RAII guard for timing inline image protocol render calls.
#[cfg(feature = "perf")]
pub struct InlineImageProtocolRenderTimer {
    start: Instant,
}

#[cfg(feature = "perf")]
impl Default for InlineImageProtocolRenderTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "perf")]
impl InlineImageProtocolRenderTimer {
    pub fn new() -> Self {
        InlineImageProtocolRenderTimer {
            start: Instant::now(),
        }
    }
}

#[cfg(feature = "perf")]
impl Drop for InlineImageProtocolRenderTimer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        stats().record_inline_image_protocol_render_time(elapsed.as_nanos() as u64);
    }
}
