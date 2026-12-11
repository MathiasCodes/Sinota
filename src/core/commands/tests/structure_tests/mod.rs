// Structure command tests

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
use crate::core::commands::types::EditorMode;
use crate::core::document::Page;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

mod indent_outdent_tests;
mod split_block_tests;
