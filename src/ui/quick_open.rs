// Public API for future features
#![allow(dead_code)]

// Quick Open state and filtering
//
// Responsibilities:
// - Manage overlay open/close and input buffer
// - Filter pages by name+alias with exact/prefix/substring tiers
// - Track selection and provide chosen query for execution

mod filtering;
mod state;

use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::journal::{format_journal_filename, parse_journal_link_target};
use crate::core::workspace_ui_state::RecentTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickOpenResult {
    PinnedPage {
        display_name: String,
        page_key: PageKey,
        origin_label: Option<String>,
    },
    RecentTarget {
        display_name: String,
        target: RecentTarget,
        origin_label: Option<String>,
    },
    Page {
        display_name: String,
        page_key: PageKey,
        origin_label: Option<String>,
        /// 0 = exact name/alias, 1 = prefix name/alias, 2 = substring name/alias
        tier: u8,
    },
    Tag {
        display_name: String,
        page_key: PageKey,
    },
    PageTagValue {
        display_name: String,
        canonical_value: String,
        /// 0 = exact value, 1 = prefix value, 2 = substring value
        tier: u8,
    },
    PropertyKey {
        display_name: String,
        property_key: String,
        /// 0 = exact key, 1 = prefix key, 2 = substring key
        tier: u8,
    },
    PropertyValue {
        display_name: String,
        property_key: String,
        property_value: String,
        /// 0 = exact value, 1 = prefix value, 2 = substring value
        tier: u8,
    },
    CreateNewPage {
        title: String,
    },
    Block {
        page_name: String,
        page_key: PageKey,
        block_id: BlockId,
        text: String,
        /// 4 = word match, 5 = substring match
        tier: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum QuickOpenVisualRow {
    SectionHeader(QuickOpenSection),
    Spacer,
    Result(usize),
    BlockPageHeader(String),
    Placeholder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuickOpenSection {
    Pinned,
    Recent,
    Pages,
    Properties,
    Tags,
    PageTags,
    Blocks,
}

#[derive(Debug)]
pub struct QuickOpenState {
    open: bool,
    input: crate::ui::text_input::SingleLineTextInputState,
    pub selected: usize,
    pub results: Vec<QuickOpenResult>,
    pub page_results_ambiguous: bool,
    scratch: Vec<QuickOpenResult>,
    max_results: usize,
    scroll_offset: usize,
    viewport_height: usize,
    tasks_enabled: bool,
    tasks_page_title: String,
    pinned_pages: Vec<PageKey>,
    recent_targets: Vec<RecentTarget>,
}

/// The day a query means if it is a date, as in links
/// (`spec/65-link-navigation.md` §2.1).
pub(crate) fn query_date(query: &str) -> Option<chrono::NaiveDate> {
    parse_journal_link_target(query.trim())
}

fn query_day_key(query: &str) -> Option<PageKey> {
    query_date(query).map(|date| PageKey::from_name(&format_journal_filename(date)))
}

pub fn filter_pages(document: &Document, query: &str, max_results: usize) -> Vec<QuickOpenResult> {
    filtering::filter_pages(document, query, max_results)
}

fn filter_pages_into_internal(
    document: &Document,
    link_index: Option<&LinkIndex>,
    query: &str,
    max_results: usize,
    tasks_enabled: bool,
    tasks_page_title: &str,
    out: &mut Vec<QuickOpenResult>,
) -> bool {
    filtering::filter_pages_into_internal(
        document,
        link_index,
        query,
        max_results,
        tasks_enabled,
        tasks_page_title,
        out,
    )
}

pub fn filter_pages_into(
    document: &Document,
    query: &str,
    max_results: usize,
    out: &mut Vec<QuickOpenResult>,
) {
    filtering::filter_pages_into(document, query, max_results, out)
}

pub fn filter_blocks(document: &Document, query: &str, max_results: usize) -> Vec<QuickOpenResult> {
    filtering::filter_blocks(document, query, max_results)
}

pub fn filter_blocks_into(
    document: &Document,
    query: &str,
    max_results: usize,
    out: &mut Vec<QuickOpenResult>,
) {
    filtering::filter_blocks_into(document, query, max_results, out)
}

fn generate_context_preview(text: &str, match_pos: usize, query_len: usize) -> String {
    filtering::generate_context_preview(text, match_pos, query_len)
}

pub fn block_list_preview(text: &str, query: &str) -> String {
    let compact = text
        .replace('\n', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if compact.is_empty() {
        return String::new();
    }

    if let Some(range) = crate::core::page_query::find_folded_range(&compact, query) {
        generate_context_preview(&compact, range.start, range.len())
    } else {
        generate_context_preview(&compact, 0, query.chars().count())
    }
}

pub(crate) fn selected_block_detail(
    results: &[QuickOpenResult],
    selected: usize,
    _query: &str,
) -> Option<String> {
    let QuickOpenResult::Block { text, .. } = results.get(selected)? else {
        return None;
    };

    Some(text.clone())
}

pub(crate) fn build_visual_rows(
    results: &[QuickOpenResult],
    input_is_empty: bool,
) -> Vec<QuickOpenVisualRow> {
    if results.is_empty() {
        return input_is_empty
            .then_some(QuickOpenVisualRow::Placeholder)
            .into_iter()
            .collect();
    }

    let has_recent = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::RecentTarget { .. }));
    let has_pinned = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::PinnedPage { .. }));
    let has_pages = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::Page { .. }));
    let has_properties = results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::PropertyKey { .. } | QuickOpenResult::PropertyValue { .. }
        )
    });
    let has_tags = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::Tag { .. }));
    let has_page_tags = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::PageTagValue { .. }));
    let has_create = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::CreateNewPage { .. }));
    let has_blocks = results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::Block { .. }));

    let mut rows = Vec::new();

    if has_pinned {
        rows.push(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Pinned));
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::PinnedPage { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_pinned
        && (has_recent
            || has_pages
            || has_properties
            || has_tags
            || has_page_tags
            || has_create
            || has_blocks)
    {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_recent {
        rows.push(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Recent));
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::RecentTarget { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_recent
        && (has_pages || has_properties || has_tags || has_page_tags || has_create || has_blocks)
    {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_pages {
        rows.push(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Pages));
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::Page { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_pages && (has_properties || has_tags || has_page_tags || has_create || has_blocks) {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_properties {
        rows.push(QuickOpenVisualRow::SectionHeader(
            QuickOpenSection::Properties,
        ));
        for (index, result) in results.iter().enumerate() {
            if matches!(
                result,
                QuickOpenResult::PropertyKey { .. } | QuickOpenResult::PropertyValue { .. }
            ) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_properties && (has_tags || has_page_tags || has_create || has_blocks) {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_tags {
        rows.push(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Tags));
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::Tag { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_tags && (has_page_tags || has_create || has_blocks) {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_page_tags {
        rows.push(QuickOpenVisualRow::SectionHeader(
            QuickOpenSection::PageTags,
        ));
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::PageTagValue { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_page_tags && (has_create || has_blocks) {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_create {
        for (index, result) in results.iter().enumerate() {
            if matches!(result, QuickOpenResult::CreateNewPage { .. }) {
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    if has_create && has_blocks {
        rows.push(QuickOpenVisualRow::Spacer);
    }

    if has_blocks {
        rows.push(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Blocks));
        let mut current_page: Option<&str> = None;
        for (index, result) in results.iter().enumerate() {
            if let QuickOpenResult::Block { page_name, .. } = result {
                if current_page != Some(page_name.as_str()) {
                    if current_page.is_some() {
                        rows.push(QuickOpenVisualRow::Spacer);
                    }
                    rows.push(QuickOpenVisualRow::BlockPageHeader(page_name.clone()));
                    current_page = Some(page_name.as_str());
                }
                rows.push(QuickOpenVisualRow::Result(index));
            }
        }
    }

    rows
}

pub(crate) fn is_tag_page_key(page_key: &PageKey) -> bool {
    page_key.as_str().starts_with("tag:")
}
#[cfg(test)]
mod date_tests;
#[cfg(test)]
mod tests;
