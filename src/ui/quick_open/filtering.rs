use crate::core::document::{Document, PageKey, PageOrigin};
use crate::core::index::LinkIndex;
use crate::core::page_query::{
    PageMatchTier, PageQueryOptions, find_folded_range_with, fold_for_search, fold_quote_char,
    fold_quotes, resolve_page_query_quote_insensitive, should_warn_on_ambiguity,
};

use super::{QuickOpenResult, is_tag_page_key, query_day_key};

#[derive(Debug)]
struct RankedQuickOpenResult {
    sort_tier: u8,
    sort_name_lower: String,
    result: QuickOpenResult,
}

fn compare_ranked_results(
    left: &RankedQuickOpenResult,
    right: &RankedQuickOpenResult,
) -> std::cmp::Ordering {
    left.sort_tier
        .cmp(&right.sort_tier)
        .then_with(|| left.sort_name_lower.cmp(&right.sort_name_lower))
}

fn push_top_k_ranked(
    top: &mut Vec<RankedQuickOpenResult>,
    candidate: RankedQuickOpenResult,
    max_results: usize,
) {
    if max_results == 0 {
        return;
    }

    let insert_at = top
        .binary_search_by(|existing| compare_ranked_results(existing, &candidate))
        .unwrap_or_else(|index| index);

    if top.len() < max_results {
        top.insert(insert_at, candidate);
        return;
    }

    if insert_at >= max_results {
        return;
    }

    top.insert(insert_at, candidate);
    top.truncate(max_results);
}

pub(super) fn filter_pages(
    document: &Document,
    query: &str,
    max_results: usize,
) -> Vec<QuickOpenResult> {
    let mut out = Vec::new();
    filter_pages_into(document, query, max_results, &mut out);
    out
}

pub(super) fn filter_pages_into_internal(
    document: &Document,
    link_index: Option<&LinkIndex>,
    query: &str,
    max_results: usize,
    tasks_enabled: bool,
    tasks_page_title: &str,
    out: &mut Vec<QuickOpenResult>,
) -> bool {
    out.clear();

    if query.trim().is_empty() {
        return false;
    }

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: true,
        include_virtual_targets: link_index.is_some(),
        include_tag_targets: link_index.is_some(),
    };
    let resolution = resolve_page_query_quote_insensitive(document, link_index, query, options);
    let is_ambiguous = should_warn_on_ambiguity(&resolution);

    let bounded_results = max_results.max(1);
    let mut page_results = Vec::new();
    let mut property_results = Vec::new();
    let mut tag_results = Vec::new();
    let mut page_tag_results = Vec::new();
    // The day a date query means is listed before all other results.
    let day_key = query_day_key(query);
    let mut day_result = None;

    for matched in resolution.all_matches {
        if is_tag_page_key(&matched.page_key) {
            let display_name = matched.display_name;
            push_top_k_ranked(
                &mut tag_results,
                RankedQuickOpenResult {
                    sort_tier: 3,
                    sort_name_lower: display_name.to_lowercase(),
                    result: QuickOpenResult::Tag {
                        display_name,
                        page_key: matched.page_key,
                    },
                },
                bounded_results,
            );
            continue;
        }

        let tier = match matched.tier {
            PageMatchTier::Exact => 0,
            PageMatchTier::Prefix => 1,
            PageMatchTier::Substring => 2,
        };
        let display_name = matched.display_name;
        let page_key = matched.page_key.clone();
        if day_key.as_ref() == Some(&page_key) {
            day_result = Some(QuickOpenResult::Page {
                display_name,
                page_key,
                origin_label: origin_label_for_page_key(document, &matched.page_key),
                tier,
            });
            continue;
        }
        push_top_k_ranked(
            &mut page_results,
            RankedQuickOpenResult {
                sort_tier: tier,
                sort_name_lower: display_name.to_lowercase(),
                result: QuickOpenResult::Page {
                    display_name,
                    page_key,
                    origin_label: origin_label_for_page_key(document, &matched.page_key),
                    tier,
                },
            },
            bounded_results,
        );
    }

    let mut page_results: Vec<QuickOpenResult> =
        page_results.into_iter().map(|entry| entry.result).collect();
    append_tasks_virtual_result(query, tasks_enabled, tasks_page_title, &mut page_results);
    if page_results.len() > bounded_results {
        page_results.sort_by(|a, b| {
            let a_tier = result_tier(a);
            let b_tier = result_tier(b);

            match a_tier.cmp(&b_tier) {
                std::cmp::Ordering::Equal => result_name(a)
                    .to_lowercase()
                    .cmp(&result_name(b).to_lowercase()),
                other => other,
            }
        });
        page_results.truncate(bounded_results);
    }
    if let Some(day) = day_result {
        page_results.insert(0, day);
        page_results.truncate(bounded_results);
    }

    append_property_results(query, link_index, bounded_results, &mut property_results);
    append_page_tag_value_results(query, link_index, bounded_results, &mut page_tag_results);

    out.extend(page_results);
    out.extend(property_results);
    out.extend(tag_results.into_iter().map(|entry| entry.result));
    out.extend(page_tag_results.into_iter().map(|entry| entry.result));
    out.truncate(bounded_results);
    is_ambiguous
}

struct RankedBlockResult {
    sort_tier: u8,
    sort_page_name_lower: String,
    result: QuickOpenResult,
}

fn compare_ranked_block_results(
    left: &RankedBlockResult,
    right: &RankedBlockResult,
) -> std::cmp::Ordering {
    left.sort_tier
        .cmp(&right.sort_tier)
        .then_with(|| left.sort_page_name_lower.cmp(&right.sort_page_name_lower))
}

fn push_top_k_block_results(
    top: &mut Vec<RankedBlockResult>,
    candidate: RankedBlockResult,
    max_results: usize,
) {
    if max_results == 0 {
        return;
    }

    let insert_at = top
        .binary_search_by(|existing| compare_ranked_block_results(existing, &candidate))
        .unwrap_or_else(|index| index);

    if top.len() < max_results {
        top.insert(insert_at, candidate);
        return;
    }

    if insert_at >= max_results {
        return;
    }

    top.insert(insert_at, candidate);
    top.truncate(max_results);
}

pub(super) fn filter_pages_into(
    document: &Document,
    query: &str,
    max_results: usize,
    out: &mut Vec<QuickOpenResult>,
) {
    let _ = filter_pages_into_internal(document, None, query, max_results, false, "Tasks", out);
}

pub(super) fn filter_blocks(
    document: &Document,
    query: &str,
    max_results: usize,
) -> Vec<QuickOpenResult> {
    let mut out = Vec::new();
    filter_blocks_into(document, query, max_results, &mut out);
    out
}

pub(super) fn filter_blocks_into(
    document: &Document,
    query: &str,
    max_results: usize,
    out: &mut Vec<QuickOpenResult>,
) {
    out.clear();

    if query.trim().is_empty() {
        return;
    }

    let bounded_results = max_results.max(1);
    let mut ranked_results = Vec::new();
    let folded_query = fold_for_search(query);

    for block in document.blocks() {
        let text = block.text_content();
        if text.trim().is_empty() {
            continue;
        }

        let page = match document.find_page_of_block(&block.id) {
            Some(p) => p,
            None => continue,
        };

        if page.is_default() {
            continue;
        }

        let match_pos = match find_folded_range_with(&text, &folded_query) {
            Some(range) => range.start,
            None => continue,
        };

        let tier = if is_word_boundary_match(&text, match_pos) {
            4
        } else {
            5
        };

        push_top_k_block_results(
            &mut ranked_results,
            RankedBlockResult {
                sort_tier: tier,
                sort_page_name_lower: page.display_name.to_lowercase(),
                result: QuickOpenResult::Block {
                    page_name: page.display_name.clone(),
                    page_key: page.key.clone(),
                    block_id: block.id,
                    text: text.clone(),
                    tier,
                },
            },
            bounded_results,
        );
    }

    out.extend(ranked_results.into_iter().map(|entry| entry.result));
}

pub(super) fn generate_context_preview(text: &str, match_pos: usize, _query_len: usize) -> String {
    const PREVIEW_LEN: usize = 60;
    const ELLIPSIS: &str = "...";

    let chars: Vec<char> = text.chars().collect();
    let char_count = chars.len();
    let match_char_pos = text[..match_pos].chars().count();

    let start_char = match_char_pos.saturating_sub(30);
    let end_char = (start_char + PREVIEW_LEN).min(char_count);

    let preview_chars: String = chars[start_char..end_char].iter().collect();
    let mut preview = preview_chars;

    if start_char > 0 {
        preview = format!("{}{}", ELLIPSIS, preview);
    }

    if end_char < char_count {
        preview = format!("{}{}", preview, ELLIPSIS);
    }

    preview
}

fn append_tasks_virtual_result(
    query: &str,
    tasks_enabled: bool,
    tasks_page_title: &str,
    out: &mut Vec<QuickOpenResult>,
) {
    if !tasks_enabled {
        return;
    }

    let title_key = PageKey::from_name(tasks_page_title);
    let query_key = PageKey::from_name(query);
    let title_folded = fold_quotes(title_key.as_str());
    let query_folded = fold_quotes(query_key.as_str());
    let title_norm = title_folded.as_str();
    let query_norm = query_folded.as_str();
    if title_norm.is_empty() || query_norm.is_empty() || !title_norm.contains(query_norm) {
        return;
    }

    if out.iter().any(|r| {
        matches!(
            r,
            QuickOpenResult::Page { page_key, .. } if page_key == &title_key
        )
    }) {
        return;
    }

    let tier = if title_norm == query_norm {
        0
    } else if title_norm.starts_with(query_norm) {
        1
    } else {
        2
    };

    out.push(QuickOpenResult::Page {
        display_name: tasks_page_title.to_string(),
        page_key: title_key,
        origin_label: None,
        tier,
    });
}

fn origin_label_for_page_key(document: &Document, page_key: &PageKey) -> Option<String> {
    let page = document.get_page(page_key)?;
    Some(match &page.origin {
        PageOrigin::Mounted { mount_alias, .. } => mount_alias.clone(),
        PageOrigin::LocalNormal | PageOrigin::LocalJournal => "local".to_string(),
    })
}

fn append_property_results(
    query: &str,
    link_index: Option<&LinkIndex>,
    max_results: usize,
    out: &mut Vec<QuickOpenResult>,
) {
    out.clear();

    let Some(index) = link_index else {
        return;
    };

    let Some(parsed_query) = parse_property_quick_open_query(query) else {
        return;
    };

    match parsed_query {
        PropertyQuickOpenQuery::Key { key_query } => {
            let mut ranked = Vec::new();
            for property_key in index.property_keys() {
                let Some(tier) = classify_quick_open_match(&property_key, &key_query) else {
                    continue;
                };
                let display_name = format!("property:{property_key}");
                push_top_k_ranked(
                    &mut ranked,
                    RankedQuickOpenResult {
                        sort_tier: tier,
                        sort_name_lower: display_name.to_lowercase(),
                        result: QuickOpenResult::PropertyKey {
                            display_name,
                            property_key,
                            tier,
                        },
                    },
                    max_results,
                );
            }
            out.extend(ranked.into_iter().map(|entry| entry.result));
        }
        PropertyQuickOpenQuery::Value {
            property_key,
            value_query,
        } => {
            if !index.has_property_key(&property_key) {
                return;
            }

            let mut ranked = Vec::new();
            for value in index.property_values(&property_key) {
                let Some(tier) = classify_quick_open_match(&value.canonical_value, &value_query)
                else {
                    continue;
                };
                let display_name = format!("property:{property_key}/{}", value.canonical_value);
                push_top_k_ranked(
                    &mut ranked,
                    RankedQuickOpenResult {
                        sort_tier: tier,
                        sort_name_lower: display_name.to_lowercase(),
                        result: QuickOpenResult::PropertyValue {
                            display_name,
                            property_key: property_key.clone(),
                            property_value: value.canonical_value,
                            tier,
                        },
                    },
                    max_results,
                );
            }
            out.extend(ranked.into_iter().map(|entry| entry.result));
        }
    }
}

fn append_page_tag_value_results(
    query: &str,
    link_index: Option<&LinkIndex>,
    max_results: usize,
    out: &mut Vec<RankedQuickOpenResult>,
) {
    out.clear();

    let Some(index) = link_index else {
        return;
    };

    // Explicit `property:` queries keep using the existing property section/results.
    if parse_property_quick_open_query(query).is_some() {
        return;
    }

    let value_query = normalize_property_search_segment(query);
    if value_query.is_empty() {
        return;
    }

    for value in index.property_values("tags") {
        let Some(tier) = classify_quick_open_match(&value.canonical_value, &value_query) else {
            continue;
        };
        push_top_k_ranked(
            out,
            RankedQuickOpenResult {
                sort_tier: tier,
                // Spec requires tier first, then canonical value ordering.
                sort_name_lower: value.canonical_value.clone(),
                result: QuickOpenResult::PageTagValue {
                    display_name: value.display_value,
                    canonical_value: value.canonical_value,
                    tier,
                },
            },
            max_results,
        );
    }
}

fn is_word_boundary_match(text: &str, match_pos: usize) -> bool {
    if match_pos == 0 {
        return true;
    }

    let before_match = &text[..match_pos];
    if let Some(prev_char) = before_match.chars().last().map(fold_quote_char) {
        prev_char.is_whitespace() || prev_char.is_ascii_punctuation()
    } else {
        false
    }
}

fn classify_quick_open_match(candidate: &str, query: &str) -> Option<u8> {
    let exact = candidate == query;
    let prefix = candidate.starts_with(query);
    let substring = candidate.contains(query);

    if !substring {
        return None;
    }

    Some(if exact {
        0
    } else if prefix {
        1
    } else {
        2
    })
}

fn result_tier(result: &QuickOpenResult) -> u8 {
    match result {
        QuickOpenResult::PinnedPage { .. } => 0,
        QuickOpenResult::RecentTarget { .. } => 0,
        QuickOpenResult::Page { tier, .. } => *tier,
        QuickOpenResult::PropertyKey { tier, .. } => 3 + *tier,
        QuickOpenResult::PropertyValue { tier, .. } => 6 + *tier,
        QuickOpenResult::Tag { .. } => 9,
        QuickOpenResult::PageTagValue { tier, .. } => 10 + *tier,
        QuickOpenResult::CreateNewPage { .. } => 13,
        QuickOpenResult::Block { tier, .. } => *tier,
    }
}

fn result_name(result: &QuickOpenResult) -> &str {
    match result {
        QuickOpenResult::PinnedPage { display_name, .. } => display_name,
        QuickOpenResult::RecentTarget { display_name, .. } => display_name,
        QuickOpenResult::Page { display_name, .. } => display_name,
        QuickOpenResult::Tag { display_name, .. } => display_name,
        QuickOpenResult::PageTagValue { display_name, .. } => display_name,
        QuickOpenResult::PropertyKey { display_name, .. } => display_name,
        QuickOpenResult::PropertyValue { display_name, .. } => display_name,
        QuickOpenResult::CreateNewPage { title } => title,
        QuickOpenResult::Block { page_name, .. } => page_name,
    }
}

enum PropertyQuickOpenQuery {
    Key {
        key_query: String,
    },
    Value {
        property_key: String,
        value_query: String,
    },
}

fn parse_property_quick_open_query(query: &str) -> Option<PropertyQuickOpenQuery> {
    let trimmed = query.trim();
    let (prefix, remainder) = trimmed.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("property") {
        return None;
    }

    let remainder = remainder.trim();
    if let Some((key_query, value_query)) = remainder.split_once('/') {
        let property_key = normalize_property_search_segment(key_query);
        if property_key.is_empty() {
            return None;
        }
        return Some(PropertyQuickOpenQuery::Value {
            property_key,
            value_query: normalize_property_search_segment(value_query),
        });
    }

    Some(PropertyQuickOpenQuery::Key {
        key_query: normalize_property_search_segment(remainder),
    })
}

fn normalize_property_search_segment(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}
