use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageCandidateOrigin {
    Existing,
    Virtual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageCandidate {
    pub page_key: PageKey,
    pub display_name: String,
    pub origin: PageCandidateOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageMatchTier {
    Exact = 0,
    Prefix = 1,
    Substring = 2,
}

impl PageMatchTier {
    fn from_flags(exact: bool, prefix: bool) -> Option<Self> {
        if exact {
            Some(Self::Exact)
        } else if prefix {
            Some(Self::Prefix)
        } else {
            Some(Self::Substring)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageMatchSource {
    Name,
    Alias,
    NameAndAlias,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageQueryMatch {
    pub page_key: PageKey,
    pub display_name: String,
    pub tier: PageMatchTier,
    pub source: PageMatchSource,
    pub origin: PageCandidateOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageQueryResolution {
    pub selected: Option<PageQueryMatch>,
    pub all_matches: Vec<PageQueryMatch>,
    pub top_tier_matches: Vec<PageQueryMatch>,
    pub is_ambiguous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageQueryOptions {
    pub include_default_page: bool,
    pub include_journal_pages: bool,
    pub include_virtual_targets: bool,
    pub include_tag_targets: bool,
}

impl Default for PageQueryOptions {
    fn default() -> Self {
        Self {
            include_default_page: true,
            include_journal_pages: true,
            include_virtual_targets: false,
            include_tag_targets: false,
        }
    }
}

pub fn existing_page_candidates(
    document: &Document,
    options: PageQueryOptions,
) -> Vec<PageCandidate> {
    document
        .pages()
        .filter(|page| options.include_default_page || !page.is_default())
        .filter(|page| options.include_journal_pages || !page.key.is_journal())
        .map(|page| PageCandidate {
            page_key: page.key.clone(),
            display_name: page.display_name.clone(),
            origin: PageCandidateOrigin::Existing,
        })
        .collect()
}

pub fn page_candidates(
    document: &Document,
    link_index: Option<&LinkIndex>,
    options: PageQueryOptions,
) -> Vec<PageCandidate> {
    let mut candidates = existing_page_candidates(document, options);
    if !options.include_virtual_targets {
        return candidates;
    }

    let Some(index) = link_index else {
        return candidates;
    };

    let existing_keys: HashSet<PageKey> = document.pages().map(|page| page.key.clone()).collect();

    candidates.extend(
        index
            .namespace_targets()
            .into_iter()
            .filter(|key| options.include_default_page || key.as_str() != "default")
            .filter(|key| options.include_journal_pages || !key.is_journal())
            .map(|key| PageCandidate {
                display_name: key.as_str().to_string(),
                page_key: key,
                origin: PageCandidateOrigin::Virtual,
            }),
    );

    candidates.extend(
        index
            .virtual_page_targets(&existing_keys)
            .into_iter()
            .filter(|key| options.include_default_page || key.as_str() != "default")
            .filter(|key| options.include_journal_pages || !key.is_journal())
            .map(|key| PageCandidate {
                display_name: index
                    .display_name_for_page_target(&key)
                    .unwrap_or_else(|| key.as_str().to_string()),
                page_key: key,
                origin: PageCandidateOrigin::Virtual,
            }),
    );

    if options.include_tag_targets {
        candidates.extend(
            index
                .tag_targets()
                .into_iter()
                .map(|tag_key| {
                    let target_display = format!("tag:{}", tag_key);
                    let page_key = PageKey::from_name(&target_display);
                    (page_key, target_display)
                })
                .filter(|(page_key, _)| !existing_keys.contains(page_key))
                .map(|(page_key, display_name)| PageCandidate {
                    display_name,
                    page_key,
                    origin: PageCandidateOrigin::Virtual,
                }),
        );
    }
    candidates
}

/// Format status-bar warning for ambiguous query matches.
pub fn format_ambiguity_warning(query: &str) -> String {
    format!("Ambiguous page match for '{}'", query.trim())
}

/// Format status-bar warning for ambiguous query matches with chosen page.
pub fn format_ambiguity_opening_warning(query: &str, selected_display_name: &str) -> String {
    format!(
        "{}: opening '{}'",
        format_ambiguity_warning(query),
        selected_display_name
    )
}

/// Return true if ambiguity should surface as a user-facing warning.
///
/// We warn only for exact-tier alias/name collisions. Prefix/substring ties are
/// common during interactive search and should not emit persistent warnings.
pub fn should_warn_on_ambiguity(resolution: &PageQueryResolution) -> bool {
    if resolution.top_tier_matches.len() <= 1 {
        return false;
    }

    if !matches!(
        resolution.top_tier_matches.first().map(|m| m.tier),
        Some(PageMatchTier::Exact)
    ) {
        return false;
    }

    resolution.top_tier_matches.iter().any(|m| {
        matches!(
            m.source,
            PageMatchSource::Alias | PageMatchSource::NameAndAlias
        )
    })
}

#[derive(Debug, Clone)]
struct WorkingMatch {
    page_key: PageKey,
    display_name: String,
    canonical_display_key: PageKey,
    display_name_lower: String,
    tier: PageMatchTier,
    name_hit: bool,
    alias_hit: bool,
    origin: PageCandidateOrigin,
}

fn classify_match(candidate: &str, query: &str) -> Option<PageMatchTier> {
    let exact = candidate == query;
    let prefix = candidate.starts_with(query);
    let substring = candidate.contains(query);

    if !substring {
        return None;
    }

    PageMatchTier::from_flags(exact, prefix)
}

fn source_from_hits(name_hit: bool, alias_hit: bool) -> PageMatchSource {
    match (name_hit, alias_hit) {
        (true, true) => PageMatchSource::NameAndAlias,
        (true, false) => PageMatchSource::Name,
        (false, true) => PageMatchSource::Alias,
        (false, false) => PageMatchSource::Name,
    }
}

/// Resolve a page query using name + alias matching with deterministic ranking.
///
/// Ranking:
/// - Exact name == exact alias
/// - Prefix name == prefix alias
/// - Substring name == substring alias
///
/// Tie-break (within same tier):
/// - Alphabetical by display name (canonicalized, then lowercased display name)
pub fn resolve_page_query(
    document: &Document,
    query: &str,
    options: PageQueryOptions,
) -> PageQueryResolution {
    resolve_page_query_with_index(document, None, query, options)
}

pub fn resolve_page_query_with_index(
    document: &Document,
    link_index: Option<&LinkIndex>,
    query: &str,
    options: PageQueryOptions,
) -> PageQueryResolution {
    let canonical_query = PageKey::from_name(query);
    let query_key = canonical_query.as_str();
    if query_key.is_empty() {
        return PageQueryResolution {
            selected: None,
            all_matches: Vec::new(),
            top_tier_matches: Vec::new(),
            is_ambiguous: false,
        };
    }

    let mut working: Vec<WorkingMatch> = Vec::new();

    for candidate in page_candidates(document, link_index, options) {
        let mut best_tier: Option<PageMatchTier> = None;
        let mut name_hit = false;
        let mut alias_hit = false;

        if let Some(name_tier) = classify_match(candidate.page_key.as_str(), query_key) {
            best_tier = Some(name_tier);
            name_hit = true;
        }

        if candidate.origin == PageCandidateOrigin::Existing {
            for alias in document.get_aliases_for_lookup(&candidate.page_key) {
                if let Some(alias_tier) = classify_match(alias.as_str(), query_key) {
                    alias_hit = true;
                    best_tier = match best_tier {
                        Some(existing) if (existing as u8) <= (alias_tier as u8) => Some(existing),
                        _ => Some(alias_tier),
                    };
                }
            }
        }

        if let Some(tier) = best_tier {
            let display_name_lower = candidate.display_name.to_lowercase();
            working.push(WorkingMatch {
                page_key: candidate.page_key.clone(),
                display_name: candidate.display_name.clone(),
                canonical_display_key: PageKey::from_name(&candidate.display_name),
                display_name_lower,
                tier,
                name_hit,
                alias_hit,
                origin: candidate.origin,
            });
        }
    }

    working.sort_by(|a, b| {
        (a.tier as u8)
            .cmp(&(b.tier as u8))
            .then_with(|| {
                let a_origin = if a.origin == PageCandidateOrigin::Existing {
                    0u8
                } else {
                    1u8
                };
                let b_origin = if b.origin == PageCandidateOrigin::Existing {
                    0u8
                } else {
                    1u8
                };
                a_origin.cmp(&b_origin)
            })
            .then_with(|| {
                a.canonical_display_key
                    .as_str()
                    .cmp(b.canonical_display_key.as_str())
            })
            .then_with(|| a.display_name_lower.cmp(&b.display_name_lower))
    });

    let all_matches: Vec<PageQueryMatch> = working
        .iter()
        .map(|m| PageQueryMatch {
            page_key: m.page_key.clone(),
            display_name: m.display_name.clone(),
            tier: m.tier,
            source: source_from_hits(m.name_hit, m.alias_hit),
            origin: m.origin,
        })
        .collect();

    let selected = all_matches.first().cloned();
    let top_tier_matches = if let Some(top) = all_matches.first() {
        all_matches
            .iter()
            .filter(|m| m.tier == top.tier)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    PageQueryResolution {
        selected,
        all_matches,
        is_ambiguous: top_tier_matches.len() > 1,
        top_tier_matches,
    }
}
