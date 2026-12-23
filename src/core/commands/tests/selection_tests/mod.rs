// Selection command tests

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
use crate::core::commands::types::{CharSelection, MultiBlockSelection};
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_filename;
#[allow(unused_imports)]
use crate::core::text::TextBuffer;
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

mod block_reference_tests;
mod char_selection_extension_tests;
mod delete_replace_tests;
mod escape_tests;
mod home_end_tests;
mod jump_keys_tests;
mod mode_transition_tests;
mod selection_clearing_tests;
mod selection_mode_tests;
mod wordwise_tests;
