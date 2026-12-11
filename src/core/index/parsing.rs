use std::collections::HashSet;

use crate::core::config::LinkSchemeTable;
use crate::core::document::{BlockId, PageKey};
use crate::core::format::{SpanStyle, extract_tag_key, parse_inline_markup};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PageLinkMention {
    pub key: PageKey,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TagMention {
    pub key: String,
    pub display_name: String,
}

fn normalize_link_display_name(content: &str) -> Option<String> {
    let normalized = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Parse page links and keep both canonical key and user-facing display text.
pub(super) fn parse_page_link_mentions(text: &str) -> Vec<PageLinkMention> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i + 1 < len {
        if bytes[i] == b'['
            && bytes[i + 1] == b'['
            && let Some(rel_end) = text[i + 2..].find("]]")
        {
            let end = i + 2 + rel_end;
            let content = &text[i + 2..end];
            if let Some(display_name) = normalize_link_display_name(content) {
                // Journal links accept both YYYY_MM_DD and YYYY-MM-DD input forms.
                // Normalize to canonical internal key (underscore format).
                let key = if let Some(date) =
                    crate::core::journal::parse_journal_link_target(&display_name)
                {
                    PageKey::from_name(&crate::core::journal::format_journal_filename(date))
                } else {
                    PageKey::from_name(&display_name)
                };
                if seen.insert(key.clone()) {
                    result.push(PageLinkMention { key, display_name });
                }
            }
            i = end + 2;
            continue;
        }
        i += 1;
    }

    result
}

/// Parse page links of the form [[Page Name]]
pub(super) fn parse_page_links(text: &str) -> Vec<PageKey> {
    parse_page_link_mentions(text)
        .into_iter()
        .map(|mention| mention.key)
        .collect()
}

/// Parse block references of the form ((block-id))
pub(super) fn parse_block_refs(text: &str) -> Vec<BlockId> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i + 1 < len {
        if bytes[i] == b'('
            && bytes[i + 1] == b'('
            && let Some(rel_end) = text[i + 2..].find("))")
        {
            let end = i + 2 + rel_end;
            let content = &text[i + 2..end];
            if let Some(block_id) = BlockId::from_str(content)
                && seen.insert(block_id)
            {
                result.push(block_id);
            }
            i = end + 2;
            continue;
        }
        i += 1;
    }

    result
}

/// Parse tags (`#tag`) using inline parser precedence/exclusion rules.
///
/// Returned mentions are de-duplicated by canonical lowercase key while
/// preserving first-seen order and display spelling.
pub(super) fn parse_tag_mentions(text: &str, schemes: &LinkSchemeTable) -> Vec<TagMention> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();

    for span in parse_inline_markup(text, schemes) {
        if span.style != SpanStyle::Tag {
            continue;
        }
        if let Some(key) = extract_tag_key(text, &span)
            && seen.insert(key.clone())
        {
            result.push(TagMention {
                key,
                display_name: text[span.start_byte + '#'.len_utf8()..span.end_byte].to_string(),
            });
        }
    }

    result
}

/// Parse tags and return canonical lowercase keys only.
pub(super) fn parse_tags(text: &str, schemes: &LinkSchemeTable) -> Vec<String> {
    parse_tag_mentions(text, schemes)
        .into_iter()
        .map(|mention| mention.key)
        .collect()
}

/// Dedupe a Vec in-place while preserving first-seen order
pub(super) fn dedupe_preserve_order<T: Eq + std::hash::Hash + Clone>(items: &mut Vec<T>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.clone()));
}
