use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
#[cfg(feature = "perf")]
use std::time::Instant;
use std::time::{Duration, Instant as StdInstant};

use image::DynamicImage;
use image::imageops::FilterType;
use ratatui::Frame;
use ratatui::layout::Rect;
#[cfg(feature = "perf")]
use ratatui_image::ResizeEncodeRender;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{CropOptions, Resize, StatefulImage};
use unicode_width::UnicodeWidthStr;

use crate::core::config::VisualConfig;
use crate::core::document::{Document, Page, PageOrigin};
#[cfg(feature = "perf")]
use crate::core::perf::InlineImageProtocolRenderTimer;
use crate::core::persistence::content_root_dir_for_page;
use crate::ui::renderer::{PageVisualRow, StreamVisualRow, VisualRow, VisualRowKind};

/// Cache key: image path + the natural cell-equivalent size the protocol
/// was pre-resized to. Different reserved sizes (e.g. after a terminal
/// resize) get distinct cache entries so `Resize::Crop` stays a pure crop.
pub type InlineImageCacheKey = (PathBuf, (u16, u16));
pub type InlineImageProtocolCache = HashMap<InlineImageCacheKey, StatefulProtocol>;

/// Dimension cache: avoids re-reading image file headers every frame.
/// Keyed by resolved absolute path → (pixel width, pixel height).
pub type InlineImageDimensionCache = HashMap<PathBuf, (u32, u32)>;

/// Path resolution cache: avoids repeated `is_file()` filesystem calls
/// during `build_render_commands_from_rows`. Keyed by the raw target
/// string from the markup → resolved absolute path (or `None` if the
/// file does not exist). Cleared on workspace switch.
pub type ResolvedPathCache = HashMap<String, Option<PathBuf>>;

/// Result of a background image decode + resize operation.
struct BgLoadResult {
    cache_key: InlineImageCacheKey,
    image: DynamicImage,
}

/// Background loader that decodes and resizes images off the render thread.
/// On each frame, completed results are drained and converted to protocols
/// on the main thread (since `Picker::new_resize_protocol` may not be `Send`).
pub struct InlineImageBgLoader {
    tx: mpsc::Sender<BgLoadResult>,
    rx: mpsc::Receiver<BgLoadResult>,
    /// Cache keys currently being processed by background threads.
    pending: HashSet<InlineImageCacheKey>,
}

impl InlineImageBgLoader {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            pending: HashSet::new(),
        }
    }

    /// Drain completed background loads into the protocol cache.
    /// Must be called on the main/render thread before protocol rendering.
    pub fn drain_completed(
        &mut self,
        protocol_cache: &mut InlineImageProtocolCache,
        picker: &Picker,
    ) -> usize {
        let mut completed = 0usize;
        while let Ok(result) = self.rx.try_recv() {
            self.pending.remove(&result.cache_key);
            protocol_cache.insert(result.cache_key, picker.new_resize_protocol(result.image));
            completed += 1;
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_bg_load_completed();
        }
        completed
    }

    fn has_pending(&self, cache_key: &InlineImageCacheKey) -> bool {
        self.pending.contains(cache_key)
    }

    /// Spawn a background decode + resize for a cache miss.
    /// Returns `true` if a background load was started, `false` if already
    /// pending or the thread could not be spawned.
    fn request_load(
        &mut self,
        cache_key: InlineImageCacheKey,
        target_w_px: u32,
        target_h_px: u32,
    ) -> bool {
        if self.pending.contains(&cache_key) {
            return false;
        }
        let tx = self.tx.clone();
        let path = cache_key.0.clone();
        let key = cache_key.clone();
        self.pending.insert(cache_key);
        std::thread::spawn(move || {
            let Ok(reader) = image::ImageReader::open(&path) else {
                return;
            };
            let Ok(image) = reader.decode() else {
                return;
            };
            let resized = image.resize_exact(target_w_px, target_h_px, FilterType::Triangle);
            let _ = tx.send(BgLoadResult {
                cache_key: key,
                image: resized,
            });
        });
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_bg_load_started();
        true
    }
}

impl Default for InlineImageBgLoader {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineImageMachineKind {
    Disabled,
    Unsupported,
    KittyRatatui,
    SixelRatatui,
    Iterm2Ratatui,
}

impl InlineImageMachineKind {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            InlineImageMachineKind::KittyRatatui
                | InlineImageMachineKind::SixelRatatui
                | InlineImageMachineKind::Iterm2Ratatui
        )
    }

    pub fn settle_duration(self) -> Duration {
        match self {
            InlineImageMachineKind::KittyRatatui => Duration::from_millis(100),
            InlineImageMachineKind::SixelRatatui => Duration::from_millis(220),
            InlineImageMachineKind::Iterm2Ratatui => Duration::from_millis(150),
            InlineImageMachineKind::Disabled | InlineImageMachineKind::Unsupported => {
                Duration::ZERO
            }
        }
    }
}

#[derive(Debug)]
pub enum InlineImageRenderMachine {
    Disabled,
    Unsupported,
    KittyRatatui { picker: Picker },
    SixelRatatui { picker: Picker },
    Iterm2Ratatui { picker: Picker },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineImageRenderOutcome {
    pub defer_command_state: bool,
    pub needs_followup_render: bool,
}

impl InlineImageRenderMachine {
    pub fn kind(&self) -> InlineImageMachineKind {
        match self {
            InlineImageRenderMachine::Disabled => InlineImageMachineKind::Disabled,
            InlineImageRenderMachine::Unsupported => InlineImageMachineKind::Unsupported,
            InlineImageRenderMachine::KittyRatatui { .. } => InlineImageMachineKind::KittyRatatui,
            InlineImageRenderMachine::SixelRatatui { .. } => InlineImageMachineKind::SixelRatatui,
            InlineImageRenderMachine::Iterm2Ratatui { .. } => InlineImageMachineKind::Iterm2Ratatui,
        }
    }

    pub fn is_active(&self) -> bool {
        self.kind().is_active()
    }

    pub fn reserves_layout(&self) -> bool {
        !matches!(self, InlineImageRenderMachine::Disabled)
    }

    pub fn settle_duration(&self) -> Duration {
        self.kind().settle_duration()
    }

    pub fn is_scroll_suppressed(&self, last_scroll_at: Option<StdInstant>) -> bool {
        let settle_duration = self.settle_duration();
        self.is_active()
            && !settle_duration.is_zero()
            && last_scroll_at.is_some_and(|t| t.elapsed() < settle_duration)
    }

    pub fn scroll_settle_expired(&self, last_scroll_at: Option<StdInstant>) -> bool {
        let settle_duration = self.settle_duration();
        self.is_active()
            && !settle_duration.is_zero()
            && last_scroll_at.is_some_and(|t| t.elapsed() >= settle_duration)
    }

    pub fn cell_size(&self) -> Option<(u16, u16)> {
        self.picker().map(Picker::font_size)
    }

    fn picker(&self) -> Option<&Picker> {
        match self {
            InlineImageRenderMachine::KittyRatatui { picker }
            | InlineImageRenderMachine::SixelRatatui { picker }
            | InlineImageRenderMachine::Iterm2Ratatui { picker } => Some(picker),
            InlineImageRenderMachine::Disabled | InlineImageRenderMachine::Unsupported => None,
        }
    }

    pub fn render(
        &self,
        frame: &mut Frame<'_>,
        commands: &[InlineImageRenderCommand],
        protocol_cache: &mut InlineImageProtocolCache,
        bg_loader: &mut InlineImageBgLoader,
        commands_changed: bool,
        scroll_suppressed: bool,
    ) -> InlineImageRenderOutcome {
        let Some(picker) = self.picker() else {
            return InlineImageRenderOutcome {
                defer_command_state: false,
                needs_followup_render: false,
            };
        };

        if scroll_suppressed {
            #[cfg(feature = "perf")]
            if !commands.is_empty() {
                crate::core::perf::stats().record_inline_image_frame_suppressed();
            }
            bg_loader.drain_completed(protocol_cache, picker);
            return InlineImageRenderOutcome {
                defer_command_state: true,
                needs_followup_render: false,
            };
        }

        render_ratatui_inline_images(
            frame,
            picker,
            commands,
            protocol_cache,
            bg_loader,
            commands_changed,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineImageRenderCommand {
    pub path: PathBuf,
    pub x: u16,
    pub y: u16,
    /// On-screen draw width in cells (visible portion).
    pub width: u16,
    /// On-screen draw height in cells (visible portion). May be less
    /// than `natural_cells.1` when the placeholder group is partially
    /// scrolled off a viewport edge.
    pub height: u16,
    /// Full reserved size of the placeholder group in cells. The
    /// protocol cache pre-resizes the source image to this size, so
    /// `Resize::Crop` shows the correct portion at natural scale when
    /// `(width, height) < natural_cells`.
    pub natural_cells: (u16, u16),
    /// `true` when the top of the image has scrolled past the viewport
    /// top — the cropped image should keep its bottom rows.
    pub clip_top: bool,
}

fn machine_kind_from_protocol(protocol: ProtocolType) -> InlineImageMachineKind {
    match protocol {
        ProtocolType::Kitty => InlineImageMachineKind::KittyRatatui,
        ProtocolType::Sixel => InlineImageMachineKind::SixelRatatui,
        ProtocolType::Iterm2 => InlineImageMachineKind::Iterm2Ratatui,
        ProtocolType::Halfblocks => InlineImageMachineKind::Unsupported,
    }
}

fn machine_from_picker(picker: Picker) -> InlineImageRenderMachine {
    match machine_kind_from_protocol(picker.protocol_type()) {
        InlineImageMachineKind::KittyRatatui => InlineImageRenderMachine::KittyRatatui { picker },
        InlineImageMachineKind::SixelRatatui => InlineImageRenderMachine::SixelRatatui { picker },
        InlineImageMachineKind::Iterm2Ratatui => InlineImageRenderMachine::Iterm2Ratatui { picker },
        InlineImageMachineKind::Disabled | InlineImageMachineKind::Unsupported => {
            InlineImageRenderMachine::Unsupported
        }
    }
}

pub fn detect_inline_image_machine(config: &VisualConfig) -> InlineImageRenderMachine {
    if !config.inline_images.enabled {
        #[cfg(feature = "perf")]
        {
            crate::core::perf::stats().record_inline_image_backend_disabled();
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "INLINE_IMAGE_BACKEND",
                "status" => "disabled_by_config"
            );
        }
        return InlineImageRenderMachine::Disabled;
    }

    let picker = match Picker::from_query_stdio() {
        Ok(picker) => picker,
        Err(_error) => {
            #[cfg(feature = "perf")]
            {
                crate::core::perf::stats().record_inline_image_backend_query_failed();
                crate::log_event!(
                    crate::core::logging::LogLevel::Warn,
                    "INLINE_IMAGE_BACKEND",
                    "status" => "query_failed",
                    "error" => _error
                );
            }
            return InlineImageRenderMachine::Unsupported;
        }
    };

    if matches!(picker.protocol_type(), ProtocolType::Halfblocks) {
        #[cfg(feature = "perf")]
        {
            crate::core::perf::stats().record_inline_image_backend_halfblocks_disabled();
            crate::log_event!(
                crate::core::logging::LogLevel::Warn,
                "INLINE_IMAGE_BACKEND",
                "status" => "halfblocks_disabled",
                "protocol" => format!("{:?}", picker.protocol_type()),
                "cell" => format!("{:?}", picker.font_size())
            );
        }
        return InlineImageRenderMachine::Unsupported;
    }

    #[cfg(feature = "perf")]
    {
        match picker.protocol_type() {
            ProtocolType::Kitty => crate::core::perf::stats().record_inline_image_backend_kitty(),
            ProtocolType::Sixel => crate::core::perf::stats().record_inline_image_backend_sixel(),
            ProtocolType::Iterm2 => crate::core::perf::stats().record_inline_image_backend_iterm2(),
            ProtocolType::Halfblocks => {}
        }
        crate::log_event!(
            crate::core::logging::LogLevel::Warn,
            "INLINE_IMAGE_BACKEND",
            "status" => "active",
            "protocol" => format!("{:?}", picker.protocol_type()),
            "cell" => format!("{:?}", picker.font_size())
        );
    }

    machine_from_picker(picker)
}

pub fn build_page_render_commands(
    rows: &[PageVisualRow],
    scroll_offset: usize,
    area: Rect,
    config: &VisualConfig,
    document: &Document,
    workspace_dir: &Path,
    resolved_path_cache: &mut ResolvedPathCache,
) -> Vec<InlineImageRenderCommand> {
    let visible: Vec<ScreenRowRef<'_>> = rows
        .iter()
        .skip(scroll_offset)
        .take(area.height as usize)
        .enumerate()
        .filter_map(|(screen_row, row)| match row {
            PageVisualRow::Content(content) => Some(ScreenRowRef {
                screen_row,
                row: content,
            }),
            _ => None,
        })
        .collect();
    build_render_commands_from_rows(
        &visible,
        area,
        config,
        document,
        workspace_dir,
        resolved_path_cache,
    )
}

pub fn build_stream_render_commands(
    rows: &[StreamVisualRow],
    scroll_offset: usize,
    area: Rect,
    config: &VisualConfig,
    document: &Document,
    workspace_dir: &Path,
    resolved_path_cache: &mut ResolvedPathCache,
) -> Vec<InlineImageRenderCommand> {
    let visible: Vec<ScreenRowRef<'_>> = rows
        .iter()
        .skip(scroll_offset)
        .take(area.height as usize)
        .enumerate()
        .filter_map(|(screen_row, row)| match row {
            StreamVisualRow::Content(content) => Some(ScreenRowRef {
                screen_row,
                row: content,
            }),
            _ => None,
        })
        .collect();
    build_render_commands_from_rows(
        &visible,
        area,
        config,
        document,
        workspace_dir,
        resolved_path_cache,
    )
}

#[derive(Clone, Copy)]
struct ScreenRowRef<'a> {
    screen_row: usize,
    row: &'a VisualRow,
}

fn build_render_commands_from_rows(
    rows: &[ScreenRowRef<'_>],
    area: Rect,
    config: &VisualConfig,
    document: &Document,
    workspace_dir: &Path,
    resolved_path_cache: &mut ResolvedPathCache,
) -> Vec<InlineImageRenderCommand> {
    #[cfg(feature = "perf")]
    let inline_image_command_build_started_at = Instant::now();

    // Per spec §4.9, image draw commands are derived from
    // `ImagePlaceholder` row geometry only. Content rows that happen to
    // carry inline-image markup byte ranges (used for marker styling)
    // do not emit draw commands — the placeholder rows below them do.
    let mut out = Vec::new();
    let mut idx = 0usize;
    #[cfg(feature = "perf")]
    let mut placeholder_rows = 0usize;
    #[cfg(feature = "perf")]
    let mut placeholder_groups = 0usize;
    while idx < rows.len() {
        let current = rows[idx];
        if matches!(current.row.kind, VisualRowKind::ImagePlaceholder) {
            let visible_group_height =
                placeholder_group_height(rows, idx).min(area.height as usize - current.screen_row);
            #[cfg(feature = "perf")]
            {
                placeholder_rows += visible_group_height;
                placeholder_groups += 1;
            }
            let mut context = PlaceholderCommandContext {
                config,
                document,
                workspace_dir,
                out: &mut out,
                resolved_path_cache,
            };
            collect_placeholder_image_command(
                current.row,
                area,
                current.screen_row,
                visible_group_height,
                &mut context,
            );
            idx += visible_group_height.max(1);
            continue;
        }
        idx += 1;
    }

    #[cfg(feature = "perf")]
    {
        crate::core::perf::stats().record_inline_image_command_scan(
            rows.len(),
            placeholder_rows,
            placeholder_groups,
        );
        crate::core::perf::stats().record_inline_image_command_build(
            inline_image_command_build_started_at.elapsed().as_nanos() as u64,
            out.len(),
        );
    }

    out
}

fn placeholder_group_height(rows: &[ScreenRowRef<'_>], start_row: usize) -> usize {
    let Some(first) = rows.get(start_row) else {
        return 0;
    };
    if !matches!(first.row.kind, VisualRowKind::ImagePlaceholder) {
        return 0;
    }
    let Some(first_image) = first.row.inline_images.first() else {
        return 0;
    };

    let mut count = 0usize;
    for row in rows.iter().skip(start_row) {
        let Some(image) = row.row.inline_images.first() else {
            break;
        };
        if !matches!(row.row.kind, VisualRowKind::ImagePlaceholder)
            || row.row.block_id != first.row.block_id
            || image.target != first_image.target
            || row.row.inline_images.len() != 1
            || image.group_row_offset != first_image.group_row_offset.saturating_add(count)
            || image.group_total_rows != first_image.group_total_rows
        {
            break;
        }
        if row.screen_row != first.screen_row + count {
            break;
        }
        count += 1;
    }
    count
}

struct PlaceholderCommandContext<'a> {
    config: &'a VisualConfig,
    document: &'a Document,
    workspace_dir: &'a Path,
    out: &'a mut Vec<InlineImageRenderCommand>,
    resolved_path_cache: &'a mut ResolvedPathCache,
}

fn collect_placeholder_image_command(
    row: &VisualRow,
    area: Rect,
    screen_row: usize,
    visible_group_height: usize,
    context: &mut PlaceholderCommandContext<'_>,
) {
    if !matches!(row.kind, VisualRowKind::ImagePlaceholder)
        || area.width == 0
        || area.height == 0
        || visible_group_height == 0
    {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_command_skipped_geometry();
        return;
    }
    let Some(image) = row.inline_images.first() else {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_command_skipped_geometry();
        return;
    };
    if row.code_block_role.is_some() {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_command_skipped_code_block();
        return;
    }
    // R3: Use the resolved path cache to avoid repeated is_file()
    // filesystem calls during scrolling.
    let cache_key = image_resolution_cache_key(row.block_id, image.target.as_str(), context);
    let path = match context.resolved_path_cache.get(&cache_key) {
        Some(cached) => {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_path_cache_hit();
            match cached {
                Some(p) => {
                    #[cfg(feature = "perf")]
                    crate::core::perf::stats().record_inline_image_path_resolved();
                    p.clone()
                }
                None => {
                    #[cfg(feature = "perf")]
                    crate::core::perf::stats().record_inline_image_path_unresolved();
                    return;
                }
            }
        }
        None => {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_path_cache_miss();
            let resolved = resolve_image_path(
                &image.target,
                row.block_id,
                context.document,
                context.workspace_dir,
            );
            context
                .resolved_path_cache
                .insert(cache_key, resolved.clone());
            match resolved {
                Some(p) => {
                    #[cfg(feature = "perf")]
                    crate::core::perf::stats().record_inline_image_path_resolved();
                    p
                }
                None => {
                    #[cfg(feature = "perf")]
                    crate::core::perf::stats().record_inline_image_path_unresolved();
                    return;
                }
            }
        }
    };

    // Placeholder text is `width` spaces of horizontal extent; the
    // image draws over that span. `image.start..image.end` covers the
    // full row text width. The row is rendered with indent + bullet
    // prefix on screen, so the image's screen-x is offset by that.
    let content_x_base =
        area.x as usize + row.depth * context.config.indent_width + row.prefix.width();
    let start_col = UnicodeWidthStr::width(row.text.get(0..image.start).unwrap_or_default());
    let end_col = UnicodeWidthStr::width(row.text.get(0..image.end).unwrap_or_default());
    let width_cols = end_col.saturating_sub(start_col).max(1);

    let x = content_x_base.saturating_add(start_col);
    let y = area.y as usize + screen_row;
    if x >= area.x as usize + area.width as usize {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_command_skipped_geometry();
        return;
    }
    if y >= area.y as usize + area.height as usize {
        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_command_skipped_geometry();
        return;
    }
    let available_width_cells = area.x as usize + area.width as usize - x;
    let available_height_cells = area.y as usize + area.height as usize - y;
    let visible_width = width_cols.min(available_width_cells).max(1);
    let visible_height = visible_group_height.min(available_height_cells).max(1);

    // Natural size = the full reserved placeholder group, independent
    // of the current scroll position (spec §4.9). When fewer than
    // `group_total_rows` rows are visible, partial visibility is
    // expressed as cropping; the image keeps its natural scale.
    let natural_total_rows = image.group_total_rows.max(visible_group_height).max(1);
    let natural_cells = (clamp_to_u16(width_cols), clamp_to_u16(natural_total_rows));
    // `clip_top` is set when the top of the image has scrolled past
    // the viewport top; the cropped image should keep its bottom rows.
    let clip_top = image.group_row_offset > 0;

    context.out.push(InlineImageRenderCommand {
        path,
        x: clamp_to_u16(x),
        y: clamp_to_u16(y),
        width: clamp_to_u16(visible_width),
        height: clamp_to_u16(visible_height),
        natural_cells,
        clip_top,
    });
}

fn clamp_to_u16(v: usize) -> u16 {
    v.min(u16::MAX as usize) as u16
}

fn image_resolution_cache_key(
    block_id: crate::core::document::BlockId,
    target: &str,
    context: &PlaceholderCommandContext<'_>,
) -> String {
    let Some(page) = context.document.find_page_of_block(&block_id) else {
        return format!("workspace::{target}");
    };
    match &page.origin {
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => format!(
            "mounted:{mount_alias}:{}::{target}",
            relative_path
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .to_string_lossy()
        ),
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
            format!("local:{}::{target}", page.key.as_str())
        }
    }
}

fn resolve_image_path(
    target: &str,
    block_id: crate::core::document::BlockId,
    document: &Document,
    workspace_dir: &Path,
) -> Option<PathBuf> {
    if target.contains("://") || target.is_empty() {
        return None;
    }
    let path = Path::new(target);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }

    let page = document.find_page_of_block(&block_id);
    resolve_relative_image_path(path, page, workspace_dir)
}

fn resolve_relative_image_path(
    path: &Path,
    page: Option<&Page>,
    workspace_dir: &Path,
) -> Option<PathBuf> {
    match page {
        Some(page) => match &page.origin {
            PageOrigin::Mounted { relative_path, .. } => {
                let mount_root = content_root_dir_for_page(page, workspace_dir).ok()?;
                let mut candidates = Vec::new();
                if let Some(parent) = relative_path.parent() {
                    candidates.push(mount_root.join(parent).join(path));
                }
                candidates.push(mount_root.join(path));
                candidates.into_iter().find(|p| p.is_file())
            }
            PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
                let candidates = [
                    workspace_dir.join(path),
                    workspace_dir.join("pages").join(path),
                    workspace_dir.join("journals").join(path),
                ];
                candidates.into_iter().find(|p| p.is_file())
            }
        },
        None => {
            let candidates = [
                workspace_dir.join(path),
                workspace_dir.join("pages").join(path),
                workspace_dir.join("journals").join(path),
            ];
            candidates.into_iter().find(|p| p.is_file())
        }
    }
}

/// Render inline images through the backend-neutral ratatui-image path.
/// When `commands_changed` is false, cache misses may still require a
/// follow-up render if a load is pending for visible commands.
fn render_ratatui_inline_images(
    frame: &mut Frame<'_>,
    picker: &Picker,
    commands: &[InlineImageRenderCommand],
    protocol_cache: &mut InlineImageProtocolCache,
    bg_loader: &mut InlineImageBgLoader,
    commands_changed: bool,
) -> InlineImageRenderOutcome {
    let (cell_w, cell_h) = picker.font_size();
    if cell_w == 0 || cell_h == 0 {
        return InlineImageRenderOutcome {
            defer_command_state: false,
            needs_followup_render: false,
        };
    }

    #[cfg(feature = "perf")]
    if !commands.is_empty() {
        crate::core::perf::stats().record_inline_image_frame_rendered();
    }

    // P2: Always drain completed background loads so newly-decoded
    // images appear as soon as possible.
    bg_loader.drain_completed(protocol_cache, picker);

    let mut needs_followup_render = false;
    for cmd in commands {
        let cache_key: InlineImageCacheKey = (cmd.path.clone(), cmd.natural_cells);
        if !protocol_cache.contains_key(&cache_key) {
            #[cfg(feature = "perf")]
            crate::core::perf::stats().record_inline_image_cache_miss();

            needs_followup_render = true;
            if !commands_changed && bg_loader.has_pending(&cache_key) {
                continue;
            }
            // P2: Dispatch cache-miss work to a background thread.
            // The image will appear on the next frame once the
            // background thread finishes decode + resize.
            let target_w_px = (cmd.natural_cells.0 as u32)
                .saturating_mul(cell_w as u32)
                .max(1);
            let target_h_px = (cmd.natural_cells.1 as u32)
                .saturating_mul(cell_h as u32)
                .max(1);
            bg_loader.request_load(cache_key, target_w_px, target_h_px);
            continue;
        }

        #[cfg(feature = "perf")]
        crate::core::perf::stats().record_inline_image_cache_hit();

        let Some(protocol) = protocol_cache.get_mut(&cache_key) else {
            continue;
        };
        let area = Rect::new(cmd.x, cmd.y, cmd.width, cmd.height);
        let resize = Resize::Crop(Some(CropOptions {
            clip_top: cmd.clip_top,
            clip_left: false,
        }));

        #[cfg(feature = "perf")]
        if protocol.needs_resize(&resize, area).is_some() {
            crate::core::perf::stats().record_inline_image_protocol_resize_needed();
        }

        #[cfg(feature = "perf")]
        let _inline_image_protocol_render_timer = InlineImageProtocolRenderTimer::new();
        frame.render_stateful_widget(
            StatefulImage::<StatefulProtocol>::default().resize(resize),
            area,
            protocol,
        );
    }

    InlineImageRenderOutcome {
        defer_command_state: false,
        needs_followup_render,
    }
}

pub fn prune_inline_image_protocol_cache(
    protocol_cache: &mut InlineImageProtocolCache,
    commands: &[InlineImageRenderCommand],
) {
    let active_keys: HashSet<InlineImageCacheKey> = commands
        .iter()
        .map(|cmd| (cmd.path.clone(), cmd.natural_cells))
        .collect();
    protocol_cache.retain(|key, _| active_keys.contains(key));
}

/// Returns `true` when *any* field of the render commands has changed
/// (position, size, clip — everything). Used to decide whether
/// `render_stateful_widget` must re-render protocols.
pub fn inline_image_commands_changed(
    previous: &[InlineImageRenderCommand],
    current: &[InlineImageRenderCommand],
) -> bool {
    previous != current
}

/// Returns `true` only when the *identity set* of visible images has
/// changed — i.e. a different file appeared/disappeared or the
/// natural_cells size changed (which alters the cache key). Purely
/// positional changes (x, y, height, clip_top) are ignored.
///
/// This is used for:
/// - P3 cache-miss skip: when identity is stable, all protocols must
///   already be cached, so cache-miss processing can be skipped.
/// - Protocol cache pruning: only prune when the identity set changes.
pub fn inline_image_identity_changed(
    previous: &[InlineImageRenderCommand],
    current: &[InlineImageRenderCommand],
) -> bool {
    if previous.len() != current.len() {
        return true;
    }
    previous
        .iter()
        .zip(current.iter())
        .any(|(a, b)| a.path != b.path || a.natural_cells != b.natural_cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::PageHeaderAlignment;
    use crate::core::document::{BlockId, Document, Page, PageKey};
    use crate::ui::renderer::{InlineImagePlacement, PageHeaderRow, PageVisualRow};
    use ratatui::style::Style;
    use std::borrow::Cow;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_image_file() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sinota-inline-image-test-{}.png",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock before unix epoch")
                .as_nanos()
        ));
        std::fs::write(&path, b"stub").expect("failed to write temp image file");
        path
    }

    fn make_document_with_block(block_id: BlockId) -> Document {
        let mut document = Document::new();
        let page = Page::new("Test".to_string());
        let page_key = PageKey::from_name("Test");
        document.insert_page(page);
        document.add_root_block_to_page(&page_key, block_id);
        document
    }

    #[test]
    fn machine_policy_uses_backend_specific_settle_durations() {
        assert_eq!(
            InlineImageMachineKind::KittyRatatui.settle_duration(),
            Duration::from_millis(100)
        );
        assert_eq!(
            InlineImageMachineKind::SixelRatatui.settle_duration(),
            Duration::from_millis(220)
        );
        assert_eq!(
            InlineImageMachineKind::Iterm2Ratatui.settle_duration(),
            Duration::from_millis(150)
        );
        assert_eq!(
            InlineImageMachineKind::Unsupported.settle_duration(),
            Duration::ZERO
        );
        assert!(!InlineImageMachineKind::Disabled.is_active());
        assert!(!InlineImageMachineKind::Unsupported.is_active());
        assert!(InlineImageMachineKind::KittyRatatui.is_active());
    }

    #[test]
    fn machine_policy_maps_protocols_to_render_machines() {
        assert_eq!(
            machine_kind_from_protocol(ProtocolType::Kitty),
            InlineImageMachineKind::KittyRatatui
        );
        assert_eq!(
            machine_kind_from_protocol(ProtocolType::Sixel),
            InlineImageMachineKind::SixelRatatui
        );
        assert_eq!(
            machine_kind_from_protocol(ProtocolType::Iterm2),
            InlineImageMachineKind::Iterm2Ratatui
        );
        assert_eq!(
            machine_kind_from_protocol(ProtocolType::Halfblocks),
            InlineImageMachineKind::Unsupported
        );
    }

    #[test]
    fn disabled_machine_never_suppresses_or_expires_scroll() {
        let machine = InlineImageRenderMachine::Disabled;
        let recent_scroll = Some(StdInstant::now());
        assert!(!machine.is_active());
        assert!(!machine.reserves_layout());
        assert!(!machine.is_scroll_suppressed(recent_scroll));
        assert!(!machine.scroll_settle_expired(recent_scroll));
    }

    #[test]
    fn unsupported_machine_reserves_layout_without_protocol_activity() {
        let machine = InlineImageRenderMachine::Unsupported;
        assert!(!machine.is_active());
        assert!(machine.reserves_layout());
        assert_eq!(machine.cell_size(), None);
    }

    #[test]
    fn page_render_commands_keep_screen_row_offset_after_headers() {
        let image_path = make_temp_image_file();
        let config = VisualConfig::default();
        let block_id = BlockId::new();
        let placeholder = VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Owned(" ".repeat(40)),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: vec![InlineImagePlacement {
                start: 0,
                end: 40,
                target: image_path.to_string_lossy().to_string(),
                group_row_offset: 0,
                group_total_rows: 2,
            }],
            kind: VisualRowKind::ImagePlaceholder,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        };
        let rows = vec![
            PageVisualRow::PageHeader {
                page_name: "Test".to_string(),
                row_type: PageHeaderRow::PageText,
                text: "Header".to_string(),
                alignment: PageHeaderAlignment::Left,
                style: Style::default(),
            },
            PageVisualRow::Content(placeholder.clone()),
            PageVisualRow::Content({
                let mut second_row = placeholder;
                second_row.inline_images[0].group_row_offset = 1;
                second_row
            }),
        ];
        let document = make_document_with_block(block_id);

        let mut rpc = ResolvedPathCache::new();
        let commands = build_page_render_commands(
            &rows,
            0,
            Rect::new(0, 0, 80, 20),
            &config,
            &document,
            Path::new("/"),
            &mut rpc,
        );
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].y, 1, "image should start after one header row");

        let _ = std::fs::remove_file(image_path);
    }

    #[test]
    fn inline_image_commands_changed_detects_noop_and_changes() {
        let cmd = InlineImageRenderCommand {
            path: PathBuf::from("/tmp/x.png"),
            x: 2,
            y: 3,
            width: 10,
            height: 4,
            natural_cells: (10, 4),
            clip_top: false,
        };
        assert!(!inline_image_commands_changed(
            std::slice::from_ref(&cmd),
            std::slice::from_ref(&cmd)
        ));

        let mut moved = cmd.clone();
        moved.y += 1;
        assert!(inline_image_commands_changed(
            std::slice::from_ref(&cmd),
            std::slice::from_ref(&moved)
        ));
    }

    #[test]
    fn placeholder_with_offset_emits_clip_top_and_full_natural_height() {
        let image_path = make_temp_image_file();
        let config = VisualConfig::default();
        let block_id = BlockId::new();
        // Simulate a 5-row placeholder group where the top 2 rows
        // have scrolled off — the first visible row has offset 2.
        let make_row = |offset: usize| VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Owned(" ".repeat(40)),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: vec![InlineImagePlacement {
                start: 0,
                end: 40,
                target: image_path.to_string_lossy().to_string(),
                group_row_offset: offset,
                group_total_rows: 5,
            }],
            kind: VisualRowKind::ImagePlaceholder,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        };
        let rows = vec![
            PageVisualRow::Content(make_row(2)),
            PageVisualRow::Content(make_row(3)),
            PageVisualRow::Content(make_row(4)),
        ];
        let document = make_document_with_block(block_id);

        let mut rpc = ResolvedPathCache::new();
        let commands = build_page_render_commands(
            &rows,
            0,
            Rect::new(0, 0, 80, 20),
            &config,
            &document,
            Path::new("/"),
            &mut rpc,
        );
        assert_eq!(
            commands.len(),
            1,
            "one render command for the visible group"
        );
        let cmd = &commands[0];
        assert!(cmd.clip_top, "top of image scrolled off => clip_top=true");
        assert_eq!(cmd.natural_cells.1, 5, "natural_cells.height = full group");
        assert_eq!(cmd.height, 3, "draw rect height = 3 visible rows");

        let _ = std::fs::remove_file(image_path);
    }

    #[test]
    fn fully_visible_placeholder_emits_clip_top_false() {
        let image_path = make_temp_image_file();
        let config = VisualConfig::default();
        let block_id = BlockId::new();
        let make_row = |offset: usize| VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Owned(" ".repeat(40)),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: vec![InlineImagePlacement {
                start: 0,
                end: 40,
                target: image_path.to_string_lossy().to_string(),
                group_row_offset: offset,
                group_total_rows: 3,
            }],
            kind: VisualRowKind::ImagePlaceholder,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        };
        let rows = vec![
            PageVisualRow::Content(make_row(0)),
            PageVisualRow::Content(make_row(1)),
            PageVisualRow::Content(make_row(2)),
        ];
        let document = make_document_with_block(block_id);

        let mut rpc = ResolvedPathCache::new();
        let commands = build_page_render_commands(
            &rows,
            0,
            Rect::new(0, 0, 80, 20),
            &config,
            &document,
            Path::new("/"),
            &mut rpc,
        );
        assert_eq!(commands.len(), 1);
        let cmd = &commands[0];
        assert!(!cmd.clip_top, "top fully visible => clip_top=false");
        assert_eq!(cmd.height, 3);
        assert_eq!(cmd.natural_cells.1, 3);

        let _ = std::fs::remove_file(image_path);
    }

    #[test]
    fn mounted_page_image_target_resolves_against_mount_root_not_workspace_root() {
        let workspace = tempfile::tempdir().unwrap();
        let mount_root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
        std::fs::write(
            workspace.path().join(".sinota/mounts.toml"),
            format!(
                "[mounts.kb]\npath = {}\n",
                crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
            ),
        )
        .unwrap();

        let local_assets = workspace.path().join("assets");
        std::fs::create_dir_all(&local_assets).unwrap();
        let local_image = local_assets.join("same.png");
        std::fs::write(&local_image, b"local").unwrap();

        let mounted_assets = mount_root.path().join("assets");
        std::fs::create_dir_all(&mounted_assets).unwrap();
        let mounted_image = mounted_assets.join("same.png");
        std::fs::write(&mounted_image, b"mounted").unwrap();

        let mut document = Document::new();
        let page = Page::new_mounted(
            "Mounted".to_string(),
            "kb".to_string(),
            PathBuf::from("nested/Mounted.md"),
        );
        let page_key = page.key.clone();
        document.insert_page(page);
        let block_id = document.create_block_with_text("![](assets/same.png)");
        document.add_root_block_to_page(&page_key, block_id);

        let row = VisualRow {
            block_id,
            line_index: usize::MAX,
            text: Cow::Owned(" ".repeat(20)),
            depth: 0,
            spans: Vec::new(),
            code_block_role: None,
            code_block_language: None,
            code_line_number: None,
            code_total_lines: None,
            table_row_role: None,
            inline_images: vec![InlineImagePlacement {
                start: 0,
                end: 20,
                target: "assets/same.png".to_string(),
                group_row_offset: 0,
                group_total_rows: 1,
            }],
            kind: VisualRowKind::ImagePlaceholder,
            selected: false,
            prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
            parent_focus_connector: Default::default(),
            quote_kind: Default::default(),
            task_table: None,
        };
        let rows = vec![PageVisualRow::Content(row)];

        let mut rpc = ResolvedPathCache::new();
        let commands = build_page_render_commands(
            &rows,
            0,
            Rect::new(0, 0, 80, 20),
            &VisualConfig::default(),
            &document,
            workspace.path(),
            &mut rpc,
        );

        assert_eq!(commands.len(), 1);
        let command_path = std::fs::canonicalize(&commands[0].path).unwrap();
        let mounted_path = std::fs::canonicalize(&mounted_image).unwrap();
        let local_path = std::fs::canonicalize(&local_image).unwrap();
        assert_eq!(command_path, mounted_path);
        assert_ne!(command_path, local_path);
    }
}
