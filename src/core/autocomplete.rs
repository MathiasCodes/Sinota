// Page link autocomplete helpers
//
// Responsibilities:
// - Suggest page titles and aliases for `[[` link entry (Edit mode)
// - Resolve via name+alias ranking (exact/prefix/substring)
// - Deterministic resolver order (exact, prefix, substring; alphabetical tie-break)

use crate::core::document::{BlockId, Document};
use crate::core::index::LinkIndex;
use crate::core::page_query::{
    PageCandidateOrigin, PageMatchTier, PageQueryOptions, resolve_page_query,
    resolve_page_query_with_index, should_warn_on_ambiguity,
};
use crate::core::{format::extract_tag_key, format::parse_inline_markup};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageLinkSuggestionKind {
    Existing,
    Alias,
    CreateNew,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkSuggestion {
    pub title: String,
    pub kind: PageLinkSuggestionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkSuggestionResult {
    pub suggestions: Vec<PageLinkSuggestion>,
    pub is_ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSuggestion {
    pub tag: String,
}

/// Distinct, workspace-local keys used by valid content-block property lines.
/// This is deliberately separate from the page-property key pool.
pub fn content_block_keys(document: &Document) -> std::rc::Rc<[String]> {
    if let Some(keys) = document.cached_content_block_keys() {
        return keys;
    }
    let keys = collect_all_content_block_keys(document);
    document.store_content_block_keys(keys)
}

fn collect_all_content_block_keys(document: &Document) -> Vec<String> {
    let mut keys = BTreeMap::new();
    for page in document.pages() {
        for root in &page.root_blocks {
            collect_content_block_keys(document, *root, &mut keys);
        }
    }
    keys.into_values().collect()
}

fn collect_content_block_keys(
    document: &Document,
    id: crate::core::document::BlockId,
    keys: &mut BTreeMap<String, String>,
) {
    let Some(block) = document.get_block(&id) else {
        return;
    };
    let text = block.text_content();
    let mut fenced = false;
    for (line_number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if fenced {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, line);
            continue;
        }
        if trimmed.starts_with("```") {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, line);
            continue;
        }
        if line_number == 0 {
            continue;
        }
        let Some((key, remainder)) = trimmed.split_once("::") else {
            continue;
        };
        if key.is_empty() || key.chars().any(char::is_whitespace) || key.contains(':') {
            continue;
        }
        if !remainder.is_empty() && !remainder.starts_with(' ') {
            continue;
        }
        if ["template", "due", "priority", "id", "collapsed"]
            .iter()
            .any(|excluded| key.eq_ignore_ascii_case(excluded))
        {
            continue;
        }
        let folded = key.to_lowercase();
        keys.entry(folded)
            .and_modify(|representative| {
                if key < representative.as_str() {
                    *representative = key.to_owned();
                }
            })
            .or_insert_with(|| key.to_owned());
    }
    for child in &block.children {
        collect_content_block_keys(document, *child, keys);
    }
}

pub fn content_block_key_suggestions(
    document: &Document,
    query: &str,
    first_line: bool,
    task: bool,
) -> Vec<String> {
    content_block_key_suggestions_from_pool(&content_block_keys(document), query, first_line, task)
}

pub fn content_block_key_suggestions_from_pool(
    keys: &[String],
    query: &str,
    first_line: bool,
    task: bool,
) -> Vec<String> {
    let mut pool = BTreeMap::new();
    pool.insert("template".to_owned(), "template".to_owned());
    if !first_line {
        pool.extend(
            keys.iter()
                .filter(|key| {
                    !["template", "due", "priority", "id", "collapsed"]
                        .iter()
                        .any(|builtin| key.eq_ignore_ascii_case(builtin))
                })
                .cloned()
                .map(|key| (key.to_lowercase(), key)),
        );
        if task {
            pool.insert("due".to_owned(), "due".to_owned());
            pool.insert("priority".to_owned(), "priority".to_owned());
        }
    }
    let query = query.to_lowercase();
    pool.into_values()
        .filter(|key| key.to_lowercase().contains(&query))
        .collect()
}

#[cfg(test)]
mod content_key_tests {
    use super::{content_block_key_suggestions, content_block_keys};
    use crate::core::document::{BlockType, Document, Page, PageKey};

    #[test]
    fn content_keys_exclude_frontmatter_fences_and_malformed_lines_but_keep_used_page_keys() {
        let mut document = Document::new();
        let page_key = PageKey::from_name("Notes");
        document.insert_page(Page::new("Notes".into()));
        let frontmatter = document.create_block();
        {
            let block = document.get_block_mut(&frontmatter).unwrap();
            block.text = crate::core::text::TextBuffer::from_str("tags:: page-only");
            block.block_type = BlockType::Property;
        }
        document.add_root_block_to_page(&page_key, frontmatter);
        let block = document.create_block_with_text(
            "Heading\ntags:: content-tag\nalias:: content-alias\nbad::value\nstd::vec::Vec prose\n```\ninside:: code\n```\nid:: 123\ncollapsed:: true",
        );
        document.add_root_block_to_page(&page_key, block);

        let keys = content_block_keys(&document);
        assert_eq!(keys.as_ref(), ["alias".to_owned(), "tags".to_owned()]);
        let continuation = content_block_key_suggestions(&document, "", false, false);
        assert!(continuation.contains(&"tags".to_owned()));
        assert!(continuation.contains(&"alias".to_owned()));
        assert!(!continuation.contains(&"due".to_owned()));
        assert!(!continuation.contains(&"priority".to_owned()));
        assert_eq!(
            content_block_key_suggestions(&document, "", true, false),
            ["template"]
        );
        let task = content_block_key_suggestions(&document, "", false, true);
        assert!(task.contains(&"due".to_owned()));
        assert!(task.contains(&"priority".to_owned()));
    }

    #[test]
    fn content_key_pool_deduplicates_case_insensitively_deterministically() {
        fn document_with_page_order(order: [&str; 2]) -> Document {
            let mut document = Document::new();
            for name in order {
                let key = PageKey::from_name(name);
                document.insert_page(Page::new(name.into()));
                let text = if name == "A" {
                    "Heading\nStatus:: value\nTemplate:: value\nDUE:: value\nPRIORITY:: value\nID:: x\nCollapsed:: true"
                } else {
                    "Heading\nstatus:: value"
                };
                let block = document.create_block_with_text(text);
                document.add_root_block_to_page(&key, block);
            }
            document
        }

        let first = document_with_page_order(["A", "B"]);
        let reversed = document_with_page_order(["B", "A"]);
        assert_eq!(content_block_keys(&first).as_ref(), ["Status"]);
        assert_eq!(content_block_keys(&reversed).as_ref(), ["Status"]);
        let suggestions = content_block_key_suggestions(&first, "", false, false);
        assert_eq!(suggestions, ["Status", "template"]);
        assert!(!suggestions.iter().any(|key| {
            ["due", "priority", "id", "collapsed"]
                .iter()
                .any(|excluded| key.eq_ignore_ascii_case(excluded))
        }));
    }

    #[test]
    fn content_key_cache_reuses_complete_keys_until_document_generation_changes() {
        let mut document = Document::new();
        let page_key = PageKey::from_name("default");
        document.insert_page(Page::new("default".into()));
        for index in 0..80 {
            let text = format!("Heading {index}\ncustom_{index:03}:: value");
            let block = document.create_block_with_text(&text);
            document.add_root_block_to_page(&page_key, block);
        }

        assert!(
            content_block_key_suggestions(&document, "custom_079", false, false)
                .contains(&"custom_079".to_owned())
        );
        for _ in 0..20 {
            let _ = content_block_key_suggestions(&document, "custom_", false, false);
        }
        assert_eq!(document.content_block_key_collection_count.get(), 1);

        let new_block = document.create_block_with_text("Heading\nnew_key:: value");
        document.add_root_block_to_page(&page_key, new_block);
        assert!(
            content_block_key_suggestions(&document, "new_key", false, false)
                .contains(&"new_key".to_owned())
        );
        assert_eq!(document.content_block_key_collection_count.get(), 2);

        let other_workspace = Document::new();
        assert!(
            !content_block_key_suggestions(&other_workspace, "custom_079", false, false)
                .contains(&"custom_079".to_owned())
        );
        assert_eq!(other_workspace.content_block_key_collection_count.get(), 1);
    }
}

fn collect_property_keys(document: &Document) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    keys.insert("alias".to_string());
    keys.insert("tags".to_string());

    for page in document.pages() {
        if page.key.is_journal() {
            continue;
        }

        for block_id in &page.root_blocks {
            let Some(block) = document.get_block(block_id) else {
                continue;
            };
            if !block.is_property_block() {
                break;
            }
            let Some((key, _)) = block.parse_property_line() else {
                continue;
            };
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                keys.insert(trimmed.to_string());
            }
        }
    }

    keys
}

fn rank_case_insensitive(values: impl IntoIterator<Item = String>, query: &str) -> Vec<String> {
    let query_lower = query.to_lowercase();
    let mut exact = Vec::new();
    let mut prefix = Vec::new();
    let mut substring = Vec::new();

    for value in values {
        let value_lower = value.to_lowercase();
        if query_lower.is_empty() {
            prefix.push((value_lower, value));
        } else if value_lower == query_lower {
            exact.push((value_lower, value));
        } else if value_lower.starts_with(&query_lower) {
            prefix.push((value_lower, value));
        } else if value_lower.contains(&query_lower) {
            substring.push((value_lower, value));
        }
    }

    exact.sort_by(|a, b| a.0.cmp(&b.0));
    prefix.sort_by(|a, b| a.0.cmp(&b.0));
    substring.sort_by(|a, b| a.0.cmp(&b.0));

    exact
        .into_iter()
        .chain(prefix)
        .chain(substring)
        .map(|(_, value)| value)
        .collect()
}

#[derive(Debug, Clone)]
struct RankedSuggestion {
    title: String,
    title_lower: String,
    tier: PageMatchTier,
    kind: PageLinkSuggestionKind,
    origin: PageCandidateOrigin,
}

#[derive(Debug, Clone)]
struct AliasCandidate {
    title: String,
    canonical_key: crate::core::document::PageKey,
}

#[derive(Debug, Clone)]
struct ExactPrefixPageMatch {
    page_key: crate::core::document::PageKey,
    display_name: String,
    tier: PageMatchTier,
    name_hit: bool,
    alias_hit: bool,
    origin: PageCandidateOrigin,
}

fn classify_candidate_key(candidate_key: &str, query_key: &str) -> Option<PageMatchTier> {
    if candidate_key.is_empty() {
        return None;
    }

    let exact = candidate_key == query_key;
    let prefix = candidate_key.starts_with(query_key);
    let substring = candidate_key.contains(query_key);
    if !substring {
        return None;
    }

    if exact {
        Some(PageMatchTier::Exact)
    } else if prefix {
        Some(PageMatchTier::Prefix)
    } else {
        Some(PageMatchTier::Substring)
    }
}

fn exact_or_prefix_match(candidate_key: &str, query_key: &str) -> Option<PageMatchTier> {
    match classify_candidate_key(candidate_key, query_key) {
        Some(PageMatchTier::Exact) => Some(PageMatchTier::Exact),
        Some(PageMatchTier::Prefix) => Some(PageMatchTier::Prefix),
        _ => None,
    }
}

fn page_aliases_for_autocomplete(
    document: &Document,
    page_key: &crate::core::document::PageKey,
) -> Vec<AliasCandidate> {
    document
        .get_property_blocks(page_key)
        .into_iter()
        .filter(|(_, key, _)| key.eq_ignore_ascii_case("alias"))
        .flat_map(|(_, _, value)| {
            value
                .split(',')
                .map(str::trim)
                .filter(|alias| !alias.is_empty())
                .map(|alias| AliasCandidate {
                    title: alias.to_owned(),
                    canonical_key: crate::core::document::PageKey::from_name(alias),
                })
                .collect::<Vec<AliasCandidate>>()
        })
        .collect()
}

fn canonical_tag_key(tag: &str) -> String {
    tag.to_lowercase()
}

/// Build page link suggestions for the given query.
///
/// - Matches are case-insensitive substring matches on page display name.
/// - Journal pages are excluded.
/// - If no exact match exists, a "Create new page" entry is appended.
pub fn page_link_suggestions(document: &Document, query: &str) -> Vec<PageLinkSuggestion> {
    page_link_suggestions_with_meta(document, query).suggestions
}

/// Build page link suggestions with ambiguity metadata.
///
/// - Matching/ranking uses the unified page query resolver (exact > prefix > substring)
///   with equal priority for name and alias matches.
/// - Journal pages are excluded.
/// - If no exact match exists, a "Create new page" entry is appended.
pub fn page_link_suggestions_with_meta(
    document: &Document,
    query: &str,
) -> PageLinkSuggestionResult {
    page_link_suggestions_with_meta_internal(document, None, query)
}

/// Build page link suggestions with ambiguity metadata using link index virtual targets.
pub fn page_link_suggestions_with_meta_with_index(
    document: &Document,
    link_index: &LinkIndex,
    query: &str,
) -> PageLinkSuggestionResult {
    page_link_suggestions_with_meta_internal(document, Some(link_index), query)
}

fn page_link_suggestions_with_meta_internal(
    document: &Document,
    link_index: Option<&LinkIndex>,
    query: &str,
) -> PageLinkSuggestionResult {
    page_link_suggestions_with_meta_internal_limited(document, link_index, query, None, None)
}

pub fn page_link_suggestions_with_meta_with_index_limited(
    document: &Document,
    link_index: &LinkIndex,
    query: &str,
    active_block_id: BlockId,
    max_suggestions: usize,
) -> PageLinkSuggestionResult {
    page_link_suggestions_with_meta_internal_limited(
        document,
        Some(link_index),
        query,
        Some(active_block_id),
        Some(max_suggestions),
    )
}

fn compare_ranked_suggestions(
    left: &RankedSuggestion,
    right: &RankedSuggestion,
) -> std::cmp::Ordering {
    (left.tier as u8)
        .cmp(&(right.tier as u8))
        .then_with(|| {
            let left_origin = if left.origin == PageCandidateOrigin::Existing {
                0u8
            } else {
                1u8
            };
            let right_origin = if right.origin == PageCandidateOrigin::Existing {
                0u8
            } else {
                1u8
            };
            left_origin.cmp(&right_origin)
        })
        .then_with(|| left.title_lower.cmp(&right.title_lower))
}

fn compare_exact_prefix_page_matches(
    left: &ExactPrefixPageMatch,
    right: &ExactPrefixPageMatch,
) -> std::cmp::Ordering {
    (left.tier as u8)
        .cmp(&(right.tier as u8))
        .then_with(|| {
            let left_origin = if left.origin == PageCandidateOrigin::Existing {
                0u8
            } else {
                1u8
            };
            let right_origin = if right.origin == PageCandidateOrigin::Existing {
                0u8
            } else {
                1u8
            };
            left_origin.cmp(&right_origin)
        })
        .then_with(|| {
            crate::core::document::PageKey::from_name(&left.display_name)
                .as_str()
                .cmp(crate::core::document::PageKey::from_name(&right.display_name).as_str())
        })
        .then_with(|| {
            left.display_name
                .to_lowercase()
                .cmp(&right.display_name.to_lowercase())
        })
}

fn update_exact_prefix_page_match(
    matches: &mut HashMap<crate::core::document::PageKey, ExactPrefixPageMatch>,
    page_key: crate::core::document::PageKey,
    display_name: String,
    tier: PageMatchTier,
    origin: PageCandidateOrigin,
    name_hit: bool,
    alias_hit: bool,
) {
    use std::collections::hash_map::Entry;

    match matches.entry(page_key.clone()) {
        Entry::Vacant(slot) => {
            slot.insert(ExactPrefixPageMatch {
                page_key,
                display_name,
                tier,
                name_hit,
                alias_hit,
                origin,
            });
        }
        Entry::Occupied(mut slot) => {
            let existing = slot.get_mut();
            if (tier as u8) < (existing.tier as u8) {
                existing.display_name = display_name;
                existing.tier = tier;
                existing.origin = origin;
            } else if tier == existing.tier
                && existing.origin == PageCandidateOrigin::Virtual
                && origin == PageCandidateOrigin::Existing
            {
                existing.display_name = display_name;
                existing.origin = origin;
            }
            existing.name_hit |= name_hit;
            existing.alias_hit |= alias_hit;
        }
    }
}

fn upsert_ranked_suggestion(
    suggestions: &mut HashMap<String, RankedSuggestion>,
    candidate: RankedSuggestion,
) {
    use std::collections::hash_map::Entry;

    match suggestions.entry(candidate.title_lower.clone()) {
        Entry::Vacant(slot) => {
            slot.insert(candidate);
        }
        Entry::Occupied(mut slot) => {
            if compare_ranked_suggestions(&candidate, slot.get()) == std::cmp::Ordering::Less {
                slot.insert(candidate);
            }
        }
    }
}

fn exact_prefix_fast_path_with_index(
    document: &Document,
    link_index: &LinkIndex,
    query: &str,
    active_block_id: Option<BlockId>,
    max_suggestions: usize,
) -> Option<PageLinkSuggestionResult> {
    if max_suggestions == 0 {
        return Some(PageLinkSuggestionResult {
            suggestions: Vec::new(),
            is_ambiguous: false,
        });
    }

    let query_key = crate::core::document::PageKey::from_name(query);
    let query_key = query_key.as_str();
    if query_key.is_empty() {
        return Some(PageLinkSuggestionResult {
            suggestions: Vec::new(),
            is_ambiguous: false,
        });
    }

    let mut page_matches: HashMap<crate::core::document::PageKey, ExactPrefixPageMatch> =
        HashMap::new();

    for (page_key, display_name) in link_index.pages_by_prefix(query_key) {
        if page_key.is_journal() {
            continue;
        }
        let tier = if page_key.as_str() == query_key {
            PageMatchTier::Exact
        } else {
            PageMatchTier::Prefix
        };
        update_exact_prefix_page_match(
            &mut page_matches,
            page_key,
            display_name,
            tier,
            PageCandidateOrigin::Existing,
            true,
            false,
        );
    }

    for page in document.pages() {
        if page.is_default() || page.key.is_journal() {
            continue;
        }

        for alias in page_aliases_for_autocomplete(document, &page.key) {
            let Some(alias_tier) = exact_or_prefix_match(alias.canonical_key.as_str(), query_key)
            else {
                continue;
            };
            update_exact_prefix_page_match(
                &mut page_matches,
                page.key.clone(),
                page.display_name.clone(),
                alias_tier,
                PageCandidateOrigin::Existing,
                false,
                true,
            );
        }
    }

    let existing_keys: HashSet<_> = document.pages().map(|page| page.key.clone()).collect();
    let mut virtual_targets = link_index.namespace_targets();
    virtual_targets.extend(link_index.virtual_page_targets(&existing_keys));
    dedupe_virtual_targets(&mut virtual_targets);

    for page_key in virtual_targets {
        if page_key.as_str() == "default" || page_key.is_journal() {
            continue;
        }
        // Skip virtual targets that are exclusively referenced by the active block — they exist
        // only because of the link currently being typed, not as independent virtual pages.
        if let Some(active_block) = active_block_id {
            let backlinks = link_index.get_page_backlinks(&page_key);
            if backlinks.len() == 1 && backlinks[0] == active_block {
                continue;
            }
        }
        let Some(tier) = exact_or_prefix_match(page_key.as_str(), query_key) else {
            continue;
        };
        let display_name = link_index
            .display_name_for_page_target(&page_key)
            .unwrap_or_else(|| page_key.as_str().to_string());
        update_exact_prefix_page_match(
            &mut page_matches,
            page_key,
            display_name,
            tier,
            PageCandidateOrigin::Virtual,
            true,
            false,
        );
    }

    let mut sorted_matches: Vec<_> = page_matches.into_values().collect();
    sorted_matches.sort_by(compare_exact_prefix_page_matches);

    let mut ranked_suggestions: HashMap<String, RankedSuggestion> = HashMap::new();
    for matched in &sorted_matches {
        let title_lower = matched.display_name.to_lowercase();
        upsert_ranked_suggestion(
            &mut ranked_suggestions,
            RankedSuggestion {
                title: matched.display_name.clone(),
                title_lower,
                tier: matched.tier,
                kind: PageLinkSuggestionKind::Existing,
                origin: matched.origin,
            },
        );

        if matched.origin != PageCandidateOrigin::Existing {
            continue;
        }

        for alias in page_aliases_for_autocomplete(document, &matched.page_key) {
            let Some(alias_tier) = exact_or_prefix_match(alias.canonical_key.as_str(), query_key)
            else {
                continue;
            };
            let title_lower = alias.title.to_lowercase();
            upsert_ranked_suggestion(
                &mut ranked_suggestions,
                RankedSuggestion {
                    title: alias.title,
                    title_lower,
                    tier: alias_tier,
                    kind: PageLinkSuggestionKind::Alias,
                    origin: PageCandidateOrigin::Existing,
                },
            );
        }
    }

    if ranked_suggestions.len() < max_suggestions {
        return None;
    }

    let mut ranked: Vec<_> = ranked_suggestions.into_values().collect();
    ranked.sort_by(compare_ranked_suggestions);

    let has_exact_match = ranked.iter().any(|item| item.tier == PageMatchTier::Exact);
    let top_tier_is_ambiguous = if let Some(first) = sorted_matches.first() {
        first.tier == PageMatchTier::Exact
            && sorted_matches
                .iter()
                .take_while(|item| item.tier == first.tier)
                .count()
                > 1
            && sorted_matches
                .iter()
                .take_while(|item| item.tier == first.tier)
                .any(|item| item.alias_hit)
    } else {
        false
    };

    let mut suggestions: Vec<PageLinkSuggestion> = ranked
        .into_iter()
        .take(max_suggestions)
        .map(|item| PageLinkSuggestion {
            title: item.title,
            kind: item.kind,
        })
        .collect();

    if !has_exact_match {
        suggestions.push(PageLinkSuggestion {
            title: "Create new page".to_string(),
            kind: PageLinkSuggestionKind::CreateNew,
        });
    }

    Some(PageLinkSuggestionResult {
        suggestions,
        is_ambiguous: top_tier_is_ambiguous,
    })
}

fn dedupe_virtual_targets(targets: &mut Vec<crate::core::document::PageKey>) {
    let mut seen = HashSet::new();
    targets.retain(|key| seen.insert(key.clone()));
}

fn push_top_k_ranked_suggestion(
    top: &mut Vec<RankedSuggestion>,
    candidate: RankedSuggestion,
    max_suggestions: usize,
) {
    if max_suggestions == 0 {
        return;
    }

    let insert_at = top
        .binary_search_by(|existing| compare_ranked_suggestions(existing, &candidate))
        .unwrap_or_else(|index| index);

    if top.len() < max_suggestions {
        top.insert(insert_at, candidate);
        return;
    }

    if insert_at >= max_suggestions {
        return;
    }

    top.insert(insert_at, candidate);
    top.truncate(max_suggestions);
}

fn push_ranked_suggestion(
    ranked: &mut Vec<RankedSuggestion>,
    candidate: RankedSuggestion,
    max_suggestions: Option<usize>,
) {
    if let Some(limit) = max_suggestions {
        push_top_k_ranked_suggestion(ranked, candidate, limit);
    } else {
        ranked.push(candidate);
    }
}

fn page_link_suggestions_with_meta_internal_limited(
    document: &Document,
    link_index: Option<&LinkIndex>,
    query: &str,
    active_block_id: Option<BlockId>,
    max_suggestions: Option<usize>,
) -> PageLinkSuggestionResult {
    if let (Some(index), Some(limit)) = (link_index, max_suggestions)
        && let Some(result) =
            exact_prefix_fast_path_with_index(document, index, query, active_block_id, limit)
    {
        return result;
    }

    let query_key = crate::core::document::PageKey::from_name(query);
    let query_key = query_key.as_str();
    if query_key.is_empty() {
        return PageLinkSuggestionResult {
            suggestions: Vec::new(),
            is_ambiguous: false,
        };
    }

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: link_index.is_some(),
        include_tag_targets: false,
    };
    let resolution = if link_index.is_some() {
        resolve_page_query_with_index(document, link_index, query, options)
    } else {
        resolve_page_query(document, query, options)
    };
    let is_ambiguous = should_warn_on_ambiguity(&resolution);
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut ranked: Vec<RankedSuggestion> = Vec::new();

    for matched in &resolution.all_matches {
        let page_title = matched.display_name.clone();
        let page_dedupe = page_title.to_lowercase();
        if seen_titles.insert(page_dedupe.clone()) {
            push_ranked_suggestion(
                &mut ranked,
                RankedSuggestion {
                    title: page_title,
                    title_lower: page_dedupe,
                    tier: matched.tier,
                    kind: PageLinkSuggestionKind::Existing,
                    origin: matched.origin,
                },
                max_suggestions,
            );
        }

        for alias in page_aliases_for_autocomplete(document, &matched.page_key) {
            let Some(alias_tier) = classify_candidate_key(alias.canonical_key.as_str(), query_key)
            else {
                continue;
            };
            let alias_dedupe = alias.title.to_lowercase();
            if seen_titles.insert(alias_dedupe.clone()) {
                push_ranked_suggestion(
                    &mut ranked,
                    RankedSuggestion {
                        title: alias.title,
                        title_lower: alias_dedupe,
                        tier: alias_tier,
                        kind: PageLinkSuggestionKind::Alias,
                        origin: PageCandidateOrigin::Existing,
                    },
                    max_suggestions,
                );
            }
        }
    }

    if max_suggestions.is_none() {
        ranked.sort_by(compare_ranked_suggestions);
    }

    // Remove virtual exact matches that are only referenced by the active block — they exist
    // solely because of the link currently being typed, not as independent virtual pages.
    if let (Some(active_block), Some(index)) = (active_block_id, link_index) {
        ranked.retain(|item| {
            if item.tier == PageMatchTier::Exact && item.origin == PageCandidateOrigin::Virtual {
                let page_key = crate::core::document::PageKey::from_name(&item.title);
                let backlinks = index.get_page_backlinks(&page_key);
                backlinks.len() != 1 || backlinks[0] != active_block
            } else {
                true
            }
        });
    }

    let has_exact_match = ranked.iter().any(|item| item.tier == PageMatchTier::Exact);

    let mut out: Vec<PageLinkSuggestion> = ranked
        .into_iter()
        .map(|item| PageLinkSuggestion {
            title: item.title,
            kind: item.kind,
        })
        .collect();

    if !has_exact_match {
        out.push(PageLinkSuggestion {
            title: "Create new page".to_string(),
            kind: PageLinkSuggestionKind::CreateNew,
        });
    }

    PageLinkSuggestionResult {
        suggestions: out,
        is_ambiguous,
    }
}

/// Build tag suggestions from the known in-memory tag index.
pub fn tag_suggestions(link_index: &LinkIndex, query: &str) -> Vec<TagSuggestion> {
    let query_key = canonical_tag_key(query);
    let mut exact = Vec::new();
    let mut prefix = Vec::new();

    for tag in link_index.tag_targets() {
        let display_tag = link_index
            .display_name_for_tag_target(&tag)
            .unwrap_or_else(|| tag.clone());
        let key = canonical_tag_key(&tag);
        if query_key.is_empty() {
            prefix.push(TagSuggestion { tag: display_tag });
            continue;
        }

        if key == query_key {
            exact.push(TagSuggestion { tag: display_tag });
        } else if key.starts_with(&query_key) {
            prefix.push(TagSuggestion { tag: display_tag });
        }
    }

    exact.sort_by_key(|suggestion| canonical_tag_key(&suggestion.tag));
    prefix.sort_by_key(|suggestion| canonical_tag_key(&suggestion.tag));

    exact.into_iter().chain(prefix).collect()
}

pub fn visible_tag_suggestions(
    document: &Document,
    link_index: &LinkIndex,
    active_block_id: crate::core::document::BlockId,
    active_start_offset: usize,
    query: &str,
) -> Vec<TagSuggestion> {
    let mut suggestions = tag_suggestions(link_index, query);
    if query.is_empty()
        || active_query_exists_elsewhere(
            document,
            link_index,
            active_block_id,
            active_start_offset,
            query,
        )
    {
        return suggestions;
    }

    let query_key = canonical_tag_key(query);
    suggestions.retain(|suggestion| canonical_tag_key(&suggestion.tag) != query_key);
    suggestions
}

pub fn property_key_suggestions(document: &Document, query: &str) -> Vec<String> {
    rank_case_insensitive(collect_property_keys(document), query)
}

fn property_value_pool(document: &Document, property_key: &str) -> BTreeSet<String> {
    let mut values = BTreeSet::new();

    for page in document.pages() {
        if page.key.is_journal() {
            continue;
        }

        for block_id in &page.root_blocks {
            let Some(block) = document.get_block(block_id) else {
                continue;
            };
            if !block.is_property_block() {
                break;
            }
            let Some((key, value)) = block.parse_property_line() else {
                continue;
            };
            if !key.eq_ignore_ascii_case(property_key) {
                continue;
            }

            if property_key.eq_ignore_ascii_case("alias") {
                for alias in value
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    values.insert(alias.to_string());
                }
            } else if !value.trim().is_empty() {
                values.insert(value.trim().to_string());
            }
        }
    }

    values
}

fn property_tag_value_pool(document: &Document) -> BTreeSet<String> {
    let mut values = BTreeSet::new();

    for page in document.pages() {
        if page.key.is_journal() {
            continue;
        }

        for block_id in &page.root_blocks {
            let Some(block) = document.get_block(block_id) else {
                continue;
            };
            if !block.is_property_block() {
                break;
            }
            let Some((key, value)) = block.parse_property_line() else {
                continue;
            };
            if !key.eq_ignore_ascii_case("tags") {
                continue;
            }

            for tag in value
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                values.insert(tag.to_string());
            }
        }
    }

    values
}

pub fn property_value_suggestions(
    document: &Document,
    link_index: &LinkIndex,
    property_key: &str,
    query: &str,
) -> Vec<String> {
    if property_key.eq_ignore_ascii_case("tags") {
        let mut combined = Vec::new();
        let mut seen = HashSet::new();

        for suggestion in tag_suggestions(link_index, query) {
            let key = canonical_tag_key(&suggestion.tag);
            if seen.insert(key) {
                combined.push(suggestion.tag);
            }
        }

        for tag in rank_case_insensitive(property_tag_value_pool(document), query) {
            let key = canonical_tag_key(&tag);
            if seen.insert(key) {
                combined.push(tag);
            }
        }

        return combined;
    }

    rank_case_insensitive(property_value_pool(document, property_key), query)
}

fn active_query_exists_elsewhere(
    document: &Document,
    link_index: &LinkIndex,
    active_block_id: crate::core::document::BlockId,
    active_start_offset: usize,
    query: &str,
) -> bool {
    let query_key = canonical_tag_key(query);
    let backlinks = link_index.blocks_by_tag(&query_key);
    if backlinks
        .iter()
        .any(|block_id| *block_id != active_block_id)
    {
        return true;
    }

    let Some(block) = document.get_block(&active_block_id) else {
        return false;
    };
    let text = block.text_content();
    // Tags are parsed with the built-in schemes only, independent of
    // `[links.schemes]`. Accepted divergence from rendering: in the label of
    // a Markdown link whose target uses a configured scheme, e.g.
    // `[Meeting #weekly](onenote:x)` with `onenote` configured, the renderer
    // shows no tag but `#weekly` still counts as a tag here.
    parse_inline_markup(&text, crate::core::config::LinkSchemeTable::built_in())
        .into_iter()
        .any(|span| {
            span.style == crate::core::format::SpanStyle::Tag
                && span.start_byte != active_start_offset
                && extract_tag_key(&text, &span).is_some_and(|key| key == query_key)
        })
}
