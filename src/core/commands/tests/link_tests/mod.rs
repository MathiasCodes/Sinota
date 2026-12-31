// Link command tests

#[allow(unused_imports)]
use super::super::*;
use crate::core::commands::CommandExecutor;
use crate::core::commands::types::TableRowSelection;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

mod actionable_target_tests;
mod date_link_tests;
mod external_scheme_tests;
mod follow_link_tests;
mod open_first_link_tests;
mod open_link_by_index_and_markdown_tests;
