//! Journal stream tests
//!
//! Tests for StreamVisualRow, date headers, and stream rendering.

#[allow(unused_imports)]
use crate::core::commands::EditorMode;
#[allow(unused_imports)]
use crate::core::config::VisualConfig;
#[allow(unused_imports)]
use crate::core::cursor::Cursor;
#[allow(unused_imports)]
use crate::core::document::{Document, PageKey};
#[allow(unused_imports)]
use crate::core::format::FormatCache;
#[allow(unused_imports)]
use crate::core::view_mode::{DateRange, StreamBlock, StreamCursorContext};
#[allow(unused_imports)]
use crate::render::viewport::Viewport;
#[allow(unused_imports)]
use crate::render::wrap::WrapCache;
use crate::ui::renderer::*;
use ratatui::style::Color;

mod block_collection_and_style_tests;
mod code_block_tests;
mod date_header_tests;
mod heading_spacing_and_cursor_tests;
mod mermaid_tests;
