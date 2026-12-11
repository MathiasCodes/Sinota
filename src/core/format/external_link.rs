//! External link detection (`spec/60-content-formatting.md` §4.4.2, §4.4.3).
//!
//! Bare external links come from two sources:
//! - the scheme rule for `mailto:`, `tel:` and configured schemes;
//! - the `linkify` crate for `<scheme>://` URLs and bare e-mail addresses.
//!
//! The recognised schemes are passed in explicitly as a [`LinkSchemeTable`].

use std::ops::Range;

use crate::core::config::LinkSchemeTable;

/// Scheme used for bare e-mail addresses (target and symbol lookup).
const EMAIL_SCHEME: &str = "mailto";

/// Kind of a bare external link candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BareLinkSource {
    SchemeRule,
    Linkify,
}

/// Bare external link candidates of one text, sorted by start offset.
///
/// Candidates may overlap; the parser consumes them left to right and skips
/// candidates that start inside text it has already consumed. At equal start
/// offsets, scheme-rule candidates come first, so they win (§4.4.2
/// precedence).
#[derive(Debug, Default)]
pub(super) struct BareLinks {
    candidates: Vec<(Range<usize>, BareLinkSource)>,
}

impl BareLinks {
    /// Detect all bare external link candidates in `text`.
    pub(super) fn detect(text: &str, schemes: &LinkSchemeTable) -> Self {
        let mut candidates: Vec<(Range<usize>, BareLinkSource)> = scheme_rule_links(text, schemes)
            .into_iter()
            .map(|range| (range, BareLinkSource::SchemeRule))
            .collect();
        candidates.extend(
            linkify_links(text)
                .into_iter()
                .map(|range| (range, BareLinkSource::Linkify)),
        );
        candidates.sort_by_key(|(range, source)| {
            (range.start, matches!(source, BareLinkSource::Linkify))
        });
        Self { candidates }
    }

    /// End offset of the preferred bare link candidate starting at `start`.
    pub(super) fn link_end_at(&self, start: usize) -> Option<usize> {
        let index = self
            .candidates
            .partition_point(|(range, _)| range.start < start);
        self.candidates
            .get(index)
            .filter(|(range, _)| range.start == start)
            .map(|(range, _)| range.end)
    }
}

/// Links found by `linkify`: `<scheme>://` URLs and bare e-mail addresses.
fn linkify_links(text: &str) -> Vec<Range<usize>> {
    use linkify::{LinkFinder, LinkKind};

    let mut finder = LinkFinder::new();
    finder.kinds(&[LinkKind::Url, LinkKind::Email]);
    finder
        .links(text)
        .filter_map(|link| match link.kind() {
            LinkKind::Email => narrow_email(text, link.start()..link.end()),
            _ => Some(link.start()..link.end()),
        })
        .collect()
}

/// Narrow a `linkify` e-mail match (§4.4.2 item 3) so surrounding markup and
/// quotes are not part of the link.
fn narrow_email(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let at = range.start + text[range.clone()].find('@')?;

    let start = text[range.start..at]
        .char_indices()
        .find(|(_, ch)| is_email_local_start_char(*ch))
        .map(|(offset, _)| range.start + offset)?;

    let mut end = range.end;
    while end > at + 1 {
        let last = text[at + 1..end].chars().next_back()?;
        if is_email_domain_end_char(last) && last != '.' {
            break;
        }
        end -= last.len_utf8();
    }
    if end <= at + 1 {
        return None;
    }

    let mut after = text[end..].chars();
    if after.next() == Some(':') && after.next().is_some_and(|ch| !ch.is_whitespace()) {
        return None;
    }

    Some(start..end)
}

/// Characters an e-mail link may start with: ASCII letters and digits,
/// `._%+-`, non-ASCII letters and digits.
fn is_email_local_start_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '.' | '_' | '%' | '+' | '-')
}

/// Characters an e-mail link may end with before trailing-`.` trimming:
/// ASCII letters and digits, `.`, `-`, non-ASCII letters and digits.
fn is_email_domain_end_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '.' | '-')
}

/// Links found by the scheme rule for `mailto:`, `tel:` and configured
/// schemes.
fn scheme_rule_links(text: &str, schemes: &LinkSchemeTable) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut links = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let at_left_boundary = i == 0 || !is_scheme_byte(bytes[i - 1]);
        if at_left_boundary
            && bytes[i].is_ascii_alphabetic()
            && let Some(end) = scheme_rule_link_end(text, i, schemes)
        {
            links.push(i..end);
            i = end;
            continue;
        }
        i += 1;
    }

    links
}

/// End offset of a scheme-rule link starting at `start`, if any.
fn scheme_rule_link_end(text: &str, start: usize, schemes: &LinkSchemeTable) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut colon = start + 1;
    while colon < bytes.len() && is_scheme_byte(bytes[colon]) {
        colon += 1;
    }
    if bytes.get(colon) != Some(&b':') {
        return None;
    }
    if !schemes.is_recognised_by_scheme_rule(&text[start..colon]) {
        return None;
    }

    let body_start = colon + 1;
    let first = text[body_start..].chars().next()?;
    if first.is_whitespace() || first == ':' {
        return None;
    }

    let raw_end = text[body_start..]
        .char_indices()
        .find(|(_, ch)| ch.is_whitespace() || matches!(ch, '<' | '>' | '"'))
        .map_or(text.len(), |(offset, _)| body_start + offset);
    let end = trim_trailing_punctuation(text, start, raw_end);

    (end > body_start).then_some(end)
}

/// Trim trailing punctuation and unmatched closing brackets (§4.4.2).
fn trim_trailing_punctuation(text: &str, start: usize, mut end: usize) -> usize {
    loop {
        let link = &text[start..end];
        let Some(last) = link.chars().next_back() else {
            return end;
        };
        let trim = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' => true,
            ')' => has_unmatched_closing(link, '(', ')'),
            ']' => has_unmatched_closing(link, '[', ']'),
            '}' => has_unmatched_closing(link, '{', '}'),
            _ => false,
        };
        if !trim {
            return end;
        }
        end -= last.len_utf8();
    }
}

fn has_unmatched_closing(link: &str, open: char, close: char) -> bool {
    let opening = link.chars().filter(|ch| *ch == open).count();
    let closing = link.chars().filter(|ch| *ch == close).count();
    closing > opening
}

/// `[A-Za-z0-9+.-]`
fn is_scheme_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-')
}

/// `[A-Za-z][A-Za-z0-9+.-]*`
fn is_scheme_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.iter().all(|b| is_scheme_byte(*b))
}

/// Whether a Markdown link target is an external URI (§4.4.3): either
/// `<scheme>://…` with any syntactically valid scheme, or `<scheme>:…` with at
/// least one further character for a scheme-rule scheme.
pub(super) fn is_external_uri(target: &str, schemes: &LinkSchemeTable) -> bool {
    let Some((scheme, rest)) = target.split_once(':') else {
        return false;
    };
    if !is_scheme_name(scheme) {
        return false;
    }
    rest.starts_with("//") || (!rest.is_empty() && schemes.is_recognised_by_scheme_rule(scheme))
}

/// Target URI of a bare external link: the link text, or `mailto:` followed
/// by the address for a bare e-mail address.
pub(super) fn bare_link_target(link_text: &str) -> String {
    if is_bare_email(link_text) {
        format!("{EMAIL_SCHEME}:{link_text}")
    } else {
        link_text.to_string()
    }
}

/// Bare links detected as e-mail addresses never contain `:`; scheme-rule
/// links and `linkify` URLs always do.
fn is_bare_email(link_text: &str) -> bool {
    !link_text.contains(':')
}

/// Scheme of an external link target URI (the part before the first `:`).
pub(super) fn target_scheme(target: &str) -> Option<&str> {
    target.split_once(':').map(|(scheme, _)| scheme)
}
