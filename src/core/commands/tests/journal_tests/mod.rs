// Journal command tests

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_display_name;
use crate::core::text::TextBuffer;
use crate::core::view_mode::{DateRange, ViewMode};
use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
use std::cell::RefCell;
use std::rc::Rc;

const JOURNAL_DISPLAY_TEMPLATE: &str = "%B %d, %Y";

fn add_journal_page(document: &mut Document, date: NaiveDate) -> (PageKey, BlockId) {
    use crate::core::journal::format_journal_filename;

    let key_string = format_journal_filename(date);
    let key = PageKey::from_name(&key_string);
    let display_name = format_journal_display_name(date, JOURNAL_DISPLAY_TEMPLATE);
    document.get_or_create_page_with_key(key.clone(), display_name);

    let block = document.create_block();
    document.add_root_block_to_page(&key, block);
    (key, block)
}

mod acceptance_tests;
mod created_day_title_tests;
mod day_boundary_merge_tests;
mod hidden_frontmatter_tests;
mod range_and_boundary_tests;
mod stream_and_open_tests;
mod stream_extension_and_jump_tests;
