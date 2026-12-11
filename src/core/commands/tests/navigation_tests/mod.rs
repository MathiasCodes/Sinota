// Navigation command tests
//
// Tests for:
// - MoveLeft, MoveRight, MoveUp, MoveDown
// - MoveWordLeft, MoveWordRight
// - Home, End
// - DocumentHome, DocumentEnd

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::core::commands::types::CharSelection;
#[allow(unused_imports)]
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
#[allow(unused_imports)]
use crate::core::text::TextBuffer;
use crate::core::view_mode::{DateRange, StreamCursorContext, ViewMode};
#[allow(unused_imports)]
use std::cell::RefCell;
use std::rc::Rc;

mod char_selection_tests;
mod document_and_viewstate_tests;
mod goto_page_property_tests;
mod missing_block_log_tests;
mod property_navigation_tests;
mod virtual_section_tests;
mod word_and_line_tests;
