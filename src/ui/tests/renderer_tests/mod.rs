// Core renderer tests
//
// Tests for:
// - VisualRow creation
// - ViewportRenderer (collect_neighborhood, build_visual_rows, cursor_position)
// - Focus mode (marker visibility, heading prefix, link markers, highlight markers)
// - Heading spacing (added in viewport, cursor position accounting, spacing levels)
// - Wrap behavior (focus mode differences, focus toggle updates)

#[allow(unused_imports)]
use crate::core::commands::EditorMode;
#[allow(unused_imports)]
use crate::core::config::{BorderStyle, TableOverflowMode, VisualConfig};
#[allow(unused_imports)]
use crate::core::cursor::Cursor;
#[allow(unused_imports)]
use crate::core::document::{BlockId, Document, PageKey};
#[allow(unused_imports)]
use crate::core::format::{FormatCache, build_display_mapping, parse_block_format};
#[allow(unused_imports)]
use crate::render::viewport::Viewport;
#[allow(unused_imports)]
use crate::render::wrap::{RenderMode, WrapCache};
#[allow(unused_imports)]
use crate::ui::renderer::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::widgets::Widget;
use std::collections::HashSet;
use unicode_width::UnicodeWidthStr;

mod block_prefix_tests;
mod block_reference_and_selection_tests;
mod callout_frame_tests;
mod callout_tests;
mod hidden_numbering_line_tests;
mod numbered_list_gap_tests;
mod numbered_list_tests;
mod row_builder_characterisation;
mod search_tests;
mod styling_and_inline_image_tests;
mod table_and_code_block_tests;
mod task_cockpit_narrow_tests;
mod task_cockpit_table_tests;
mod task_cockpit_text_tests;
mod viewport_and_focus_tests;
