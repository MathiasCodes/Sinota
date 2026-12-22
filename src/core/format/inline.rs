use super::external_link::{BareLinks, bare_link_target, is_external_uri};
use super::markdown_link::{angle_bracket_target_end, target_range};
use super::{LinkTarget, Span, SpanStyle};
use crate::core::config::LinkSchemeTable;
use crate::core::document::BlockId;

pub(super) fn parse_inline_markup(text: &str, schemes: &LinkSchemeTable) -> Vec<Span> {
    let mut spans = Vec::new();
    collect_spans(text, 0, false, schemes, &mut spans);
    spans
}

fn collect_spans(
    text: &str,
    base_offset: usize,
    inside_emphasis: bool,
    schemes: &LinkSchemeTable,
    out: &mut Vec<Span>,
) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let context = ParseContext {
        schemes,
        bare_links: BareLinks::detect(text, schemes),
    };
    let mut i = 0;

    while i < len {
        if let Some((span, new_i)) =
            try_parse_markup(text, bytes, i, len, inside_emphasis, &context)
        {
            out.push(Span::new(
                span.start_byte + base_offset,
                span.end_byte + base_offset,
                span.style,
            ));

            if let Some((inner_start, inner_end)) = emphasis_inner_bounds(&span)
                && inner_start < inner_end
            {
                let inner_text = &text[inner_start..inner_end];
                collect_spans(inner_text, base_offset + inner_start, true, schemes, out);
            }

            i = new_i;
        } else {
            i += 1;
        }
    }
}

fn emphasis_inner_bounds(span: &Span) -> Option<(usize, usize)> {
    match span.style {
        SpanStyle::BoldItalic => Some((span.start_byte + 3, span.end_byte - 3)),
        SpanStyle::Bold => Some((span.start_byte + 2, span.end_byte - 2)),
        SpanStyle::Italic => Some((span.start_byte + 1, span.end_byte - 1)),
        _ => None,
    }
}

/// Per-text parser inputs shared by all positions.
struct ParseContext<'a> {
    schemes: &'a LinkSchemeTable,
    bare_links: BareLinks,
}

fn try_parse_markup(
    text: &str,
    bytes: &[u8],
    i: usize,
    len: usize,
    inside_emphasis: bool,
    context: &ParseContext<'_>,
) -> Option<(Span, usize)> {
    if let Some((span, new_i)) = try_parse_markdown_image(text, bytes, i, len) {
        return Some((span, new_i));
    }

    if let Some((span, new_i)) = try_parse_markdown_link(text, bytes, i, len, context.schemes) {
        return Some((span, new_i));
    }

    if let Some((span, new_i)) = try_parse_video_embed(text, bytes, i, len) {
        return Some((span, new_i));
    }

    if let Some((span, new_i)) = try_parse_bare_external_link(bytes, i, &context.bare_links) {
        return Some((span, new_i));
    }

    if !inside_emphasis {
        if let Some((span, new_i)) = try_parse_bold_italic(bytes, i, len) {
            return Some((span, new_i));
        }

        if i + 4 <= len && bytes[i] == b'*' && bytes[i + 1] == b'*' {
            if let Some(end) = find_closing(bytes, i + 2, len, b"**") {
                let span = Span::new(i, end + 2, SpanStyle::Bold);
                return Some((span, end + 2));
            }
            return None;
        }

        if i + 2 <= len
            && bytes[i] == b'*'
            && let Some(end) = find_closing(bytes, i + 1, len, b"*")
        {
            let span = Span::new(i, end + 1, SpanStyle::Italic);
            return Some((span, end + 1));
        }
    }

    if i + 2 <= len
        && bytes[i] == b'`'
        && let Some(end) = find_closing(bytes, i + 1, len, b"`")
    {
        let span = Span::new(i, end + 1, SpanStyle::Code);
        return Some((span, end + 1));
    }

    if i + 2 <= len
        && bytes[i] == b'#'
        && let Some(end) = find_valid_highlight_end(text, i, len)
    {
        let span = Span::new(i, end + 1, SpanStyle::Highlight);
        return Some((span, end + 1));
    }

    if let Some((span, new_i)) = try_parse_tag(text, bytes, i, len) {
        return Some((span, new_i));
    }

    if i + 4 <= len
        && bytes[i] == b'['
        && bytes[i + 1] == b'['
        && let Some(end) = find_closing(bytes, i + 2, len, b"]]")
    {
        let span = Span::new(i, end + 2, SpanStyle::PageLink);
        return Some((span, end + 2));
    }

    if i + 4 <= len
        && bytes[i] == b'('
        && bytes[i + 1] == b'('
        && let Some(end) = find_closing(bytes, i + 2, len, b"))")
    {
        let span = Span::new(i, end + 2, SpanStyle::BlockRef);
        return Some((span, end + 2));
    }

    None
}

fn try_parse_bold_italic(bytes: &[u8], i: usize, len: usize) -> Option<(Span, usize)> {
    if i + 7 > len {
        return None;
    }
    if bytes[i] != b'*' || bytes[i + 1] != b'*' || bytes[i + 2] != b'*' {
        return None;
    }
    if bytes[i + 3] == b'*' {
        return None;
    }

    let end = find_closing(bytes, i + 3, len, b"***")?;
    if end <= i + 3 || bytes[end - 1] == b'*' {
        return None;
    }

    let span = Span::new(i, end + 3, SpanStyle::BoldItalic);
    Some((span, end + 3))
}

fn try_parse_tag(text: &str, bytes: &[u8], i: usize, len: usize) -> Option<(Span, usize)> {
    if bytes.get(i).copied()? != b'#' {
        return None;
    }
    if i > 0 {
        let prev = text[..i].chars().next_back()?;
        if !prev.is_whitespace() {
            return None;
        }
    }

    let mut end = i + 1;
    if end >= len || !text.is_char_boundary(end) {
        return None;
    }

    let first = text[end..].chars().next()?;
    if !is_tag_body_char(first) {
        return None;
    }

    while end < len {
        let Some(ch) = text[end..].chars().next() else {
            break;
        };
        if !is_tag_body_char(ch) {
            break;
        }
        end += ch.len_utf8();
    }

    let span = Span::new(i, end, SpanStyle::Tag);
    Some((span, end))
}

fn is_valid_tag_start_at(text: &str, idx: usize, len: usize) -> bool {
    if idx >= len || !text.is_char_boundary(idx) {
        return false;
    }
    let bytes = text.as_bytes();
    if bytes.get(idx).copied() != Some(b'#') {
        return false;
    }
    if idx > 0 {
        let Some(prev) = text[..idx].chars().next_back() else {
            return false;
        };
        if !prev.is_whitespace() {
            return false;
        }
    }
    let body_start = idx + '#'.len_utf8();
    if body_start >= len || !text.is_char_boundary(body_start) {
        return false;
    }
    text[body_start..]
        .chars()
        .next()
        .is_some_and(is_tag_body_char)
}

fn is_tag_body_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-'
}

/// Bare external link starting at `i` (§4.4.2). A bare link directly after
/// `](` is not detected, so an unrecognised Markdown link target stays plain.
fn try_parse_bare_external_link(
    bytes: &[u8],
    i: usize,
    bare_links: &BareLinks,
) -> Option<(Span, usize)> {
    let end = bare_links.link_end_at(i)?;
    if i >= 2 && bytes[i - 1] == b'(' && bytes[i - 2] == b']' {
        return None;
    }
    Some((Span::new(i, end, SpanStyle::ExternalLink), end))
}

fn try_parse_video_embed(text: &str, bytes: &[u8], i: usize, len: usize) -> Option<(Span, usize)> {
    const PREFIX: &[u8] = b"{{video ";
    const SUFFIX: &[u8] = b"}}";

    if i + PREFIX.len() + SUFFIX.len() > len || &bytes[i..i + PREFIX.len()] != PREFIX {
        return None;
    }

    let end = find_closing(bytes, i + PREFIX.len(), len, SUFFIX)?;
    if end <= i + PREFIX.len() {
        return None;
    }

    let url = &text[i + PREFIX.len()..end];
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }

    Some((
        Span::new(i, end + SUFFIX.len(), SpanStyle::VideoEmbed),
        end + SUFFIX.len(),
    ))
}

pub(super) fn find_closing(bytes: &[u8], start: usize, len: usize, marker: &[u8]) -> Option<usize> {
    let marker_len = marker.len();
    let mut i = start;

    while i + marker_len <= len {
        if &bytes[i..i + marker_len] == marker {
            return Some(i);
        }
        i += 1;
    }

    None
}

fn find_valid_highlight_end(text: &str, start: usize, len: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if start > 0 {
        let previous = text[..start].chars().next_back()?;
        if !previous.is_whitespace() && !is_highlight_opening_punctuation(previous) {
            return None;
        }
    }
    let first = text.get(start + 1..)?.chars().next()?;
    if first.is_whitespace() || first == '#' {
        return None;
    }
    let mut i = start + 1;
    while i < len {
        match bytes[i] {
            b'#' => {
                if text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| !ch.is_whitespace())
                    && text
                        .get(i + 1..)
                        .and_then(|s| s.chars().next())
                        .is_none_or(is_highlight_closing_boundary)
                {
                    return Some(i);
                }
                return None;
            }
            b'\n' => return None,
            _ => i += 1,
        }
    }
    None
}

fn is_highlight_opening_punctuation(ch: char) -> bool {
    matches!(ch, '(' | '[' | '{' | '\"' | '„' | '“' | '\'' | '‚' | '‘')
}

fn is_highlight_closing_boundary(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            ')' | ']'
                | '}'
                | '\"'
                | '”'
                | '“'
                | '’'
                | '\''
                | '‘'
                | ','
                | '.'
                | ';'
                | ':'
                | '!'
                | '?'
        )
}

fn find_closing_bracket(bytes: &[u8], start: usize, len: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = start;

    while i < len {
        match bytes[i] {
            b'[' => depth += 1,
            b']' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }

    None
}

fn find_closing_paren(bytes: &[u8], start: usize, len: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = start;

    while i < len {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }

    None
}

fn try_parse_markdown_image(
    text: &str,
    bytes: &[u8],
    i: usize,
    len: usize,
) -> Option<(Span, usize)> {
    if i + 6 > len || bytes[i] != b'!' || bytes[i + 1] != b'[' {
        return None;
    }

    let alt_end = find_closing_bracket(bytes, i + 2, len)?;

    if alt_end + 1 >= len || bytes[alt_end + 1] != b'(' {
        return None;
    }

    let target_start = alt_end + 2;
    let target_end = find_closing_paren(bytes, target_start, len)?;

    if target_start >= target_end || target_end + 1 > text.len() {
        return None;
    }

    let span = Span::new(i, target_end + 1, SpanStyle::Image);
    Some((span, target_end + 1))
}

fn try_parse_markdown_link(
    text: &str,
    bytes: &[u8],
    i: usize,
    len: usize,
    schemes: &LinkSchemeTable,
) -> Option<(Span, usize)> {
    if i + 5 > len || bytes[i] != b'[' {
        return None;
    }

    let display_end = find_closing_bracket(bytes, i + 1, len)?;

    if display_end + 1 >= len || bytes[display_end + 1] != b'(' {
        return None;
    }

    let target_start = display_end + 1;
    if bytes.get(target_start + 1).copied() == Some(b'<') {
        // Angle-bracket target (§4.4.3): external URIs only.
        let target_end = angle_bracket_target_end(bytes, target_start)?;
        let (uri_start, uri_end) = target_range(bytes, target_start, target_end);
        if !is_external_uri(&text[uri_start..uri_end], schemes) {
            return None;
        }
        let span = Span::new(i, target_end + 1, SpanStyle::ExternalLink);
        return Some((span, target_end + 1));
    }

    let paren_search_start = display_end + 2;
    let target_end = find_closing_paren(bytes, paren_search_start, len)?;

    if target_end + 1 > text.len() || target_start > target_end {
        return None;
    }
    let target_full = &text[target_start..=target_end];
    if target_full.len() < 2 || !target_full.starts_with('(') || !target_full.ends_with(')') {
        return None;
    }
    let target_inner = &target_full[1..target_full.len() - 1];

    let style = if target_full.starts_with("((") && target_full.ends_with("))") {
        SpanStyle::BlockRef
    } else if is_external_uri(target_inner, schemes) {
        SpanStyle::ExternalLink
    } else if target_inner.starts_with("[[") && target_inner.ends_with("]]") {
        SpanStyle::PageLink
    } else {
        return None;
    };

    let span = Span::new(i, target_end + 1, style);
    Some((span, target_end + 1))
}

pub(super) fn extract_markdown_link_target(text: &str, span: &Span) -> Option<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();

    if span.start_byte >= len || bytes[span.start_byte] != b'[' {
        return None;
    }

    if let Some(sep_pos) = find_markdown_separator(text, span) {
        let target_start = sep_pos + 1;
        let target_end = span.end_byte.checked_sub(1)?;
        if target_start >= target_end || target_end >= len {
            return None;
        }
        let target_full = &text[target_start..=target_end];

        if target_full.starts_with("((") && target_full.ends_with("))") {
            return Some(target_full.to_string());
        }
        if target_full.len() >= 2 && target_full.starts_with('(') && target_full.ends_with(')') {
            let (uri_start, uri_end) = target_range(bytes, target_start, target_end);
            return Some(text[uri_start..uri_end].to_string());
        }
    }

    None
}

pub(super) fn extract_markdown_link_label(text: &str, span: &Span) -> Option<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();

    if span.start_byte >= len || bytes[span.start_byte] != b'[' {
        return None;
    }

    let sep_pos = find_markdown_separator(text, span)?;
    let display_start = span.start_byte + 1;
    if display_start > sep_pos || sep_pos > text.len() {
        return None;
    }

    let label = &text[display_start..sep_pos];
    if !label.is_empty() {
        return Some(label.to_string());
    }

    let open_paren = sep_pos + 1;
    let close_paren = span.end_byte.checked_sub(1)?;
    if open_paren >= close_paren || close_paren >= text.len() {
        return None;
    }
    let (target_start, target_end) = target_range(bytes, open_paren, close_paren);

    Some(text[target_start..target_end].to_string())
}

pub(super) fn extract_markdown_image_target(text: &str, span: &Span) -> Option<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();

    if span.start_byte + 2 >= len
        || bytes[span.start_byte] != b'!'
        || bytes[span.start_byte + 1] != b'['
    {
        return None;
    }

    let sep_pos = find_markdown_separator(text, span)?;
    let target_start = sep_pos + 1;
    let target_end = span.end_byte.checked_sub(1)?;
    if target_start >= target_end || target_end >= len {
        return None;
    }
    let target_full = &text[target_start..=target_end];
    if target_full.len() < 2 || !target_full.starts_with('(') || !target_full.ends_with(')') {
        return None;
    }

    Some(target_full[1..target_full.len() - 1].to_string())
}

pub(super) fn extract_video_embed_url(text: &str, span: &Span) -> Option<String> {
    const PREFIX: &str = "{{video ";
    const SUFFIX: &str = "}}";

    if span.style != SpanStyle::VideoEmbed {
        return None;
    }
    if span.start_byte > span.end_byte || span.end_byte > text.len() {
        return None;
    }

    let raw = &text[span.start_byte..span.end_byte];
    if !raw.starts_with(PREFIX) || !raw.ends_with(SUFFIX) {
        return None;
    }

    let url = &raw[PREFIX.len()..raw.len() - SUFFIX.len()];
    (url.starts_with("http://") || url.starts_with("https://")).then(|| url.to_string())
}

pub(super) fn extract_tag_key(text: &str, span: &Span) -> Option<String> {
    if span.style != SpanStyle::Tag {
        return None;
    }
    if span.start_byte + 1 > span.end_byte || span.end_byte > text.len() {
        return None;
    }
    let raw = &text[span.start_byte..span.end_byte];
    if !raw.starts_with('#') || raw.len() <= 1 {
        return None;
    }
    Some(raw[1..].to_lowercase())
}

pub(super) fn detect_link_at_cursor(
    text: &str,
    cursor_offset: usize,
    schemes: &LinkSchemeTable,
) -> Option<LinkTarget> {
    let spans = parse_inline_markup(text, schemes);

    for span in spans {
        if cursor_offset >= span.start_byte && cursor_offset < span.end_byte {
            if let Some(target) = extract_markdown_link_target(text, &span) {
                if is_external_uri(&target, schemes) {
                    return Some(LinkTarget::HttpLink(target));
                } else if target.starts_with("[[") && target.ends_with("]]") {
                    let page_name = target[2..target.len() - 2].to_string();
                    return Some(LinkTarget::PageLink(page_name));
                } else if target.starts_with("(((") && target.ends_with(")))") {
                    let block_id_str = &target[3..target.len() - 3];
                    if let Some(block_id) = BlockId::from_str(block_id_str) {
                        return Some(LinkTarget::BlockRef(block_id));
                    }
                } else if target.starts_with("((") && target.ends_with("))") {
                    let block_id_str = &target[2..target.len() - 2];
                    if let Some(block_id) = BlockId::from_str(block_id_str) {
                        return Some(LinkTarget::BlockRef(block_id));
                    }
                }
            }

            match span.style {
                SpanStyle::PageLink => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    if content_start < content_end && content_end <= text.len() {
                        let page_name = text[content_start..content_end].to_string();
                        return Some(LinkTarget::PageLink(page_name));
                    }
                }
                SpanStyle::BlockRef => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    if content_start < content_end && content_end <= text.len() {
                        let block_id_str = &text[content_start..content_end];
                        if let Some(block_id) = BlockId::from_str(block_id_str) {
                            return Some(LinkTarget::BlockRef(block_id));
                        }
                    }
                }
                SpanStyle::ExternalLink => {
                    if span.start_byte < span.end_byte && span.end_byte <= text.len() {
                        let url = bare_link_target(&text[span.start_byte..span.end_byte]);
                        return Some(LinkTarget::HttpLink(url));
                    }
                }
                SpanStyle::VideoEmbed => {
                    if let Some(url) = extract_video_embed_url(text, &span) {
                        return Some(LinkTarget::Video(url));
                    }
                }
                _ => continue,
            }
        }
    }

    None
}

pub(super) fn find_first_link_in_block(
    text: &str,
    schemes: &LinkSchemeTable,
) -> Option<LinkTarget> {
    find_links_in_block(text, schemes).into_iter().next()
}

pub(super) fn find_links_in_block(text: &str, schemes: &LinkSchemeTable) -> Vec<LinkTarget> {
    let spans = parse_inline_markup(text, schemes);

    let mut links = Vec::new();

    for span in spans {
        if !matches!(
            span.style,
            SpanStyle::PageLink
                | SpanStyle::BlockRef
                | SpanStyle::ExternalLink
                | SpanStyle::VideoEmbed
        ) {
            continue;
        }

        let link_target = if let Some(target) = extract_markdown_link_target(text, &span) {
            if is_external_uri(&target, schemes) {
                Some(LinkTarget::HttpLink(target))
            } else if target.starts_with("[[") && target.ends_with("]]") {
                let page_name = target[2..target.len() - 2].to_string();
                Some(LinkTarget::PageLink(page_name))
            } else if target.starts_with("(((") && target.ends_with(")))") {
                let block_id_str = &target[3..target.len() - 3];
                BlockId::from_str(block_id_str).map(LinkTarget::BlockRef)
            } else if target.starts_with("((") && target.ends_with("))") {
                let block_id_str = &target[2..target.len() - 2];
                BlockId::from_str(block_id_str).map(LinkTarget::BlockRef)
            } else {
                None
            }
        } else {
            match span.style {
                SpanStyle::PageLink => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    if content_start < content_end && content_end <= text.len() {
                        let page_name = text[content_start..content_end].to_string();
                        Some(LinkTarget::PageLink(page_name))
                    } else {
                        None
                    }
                }
                SpanStyle::BlockRef => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    if content_start < content_end && content_end <= text.len() {
                        let block_id_str = &text[content_start..content_end];
                        BlockId::from_str(block_id_str).map(LinkTarget::BlockRef)
                    } else {
                        None
                    }
                }
                SpanStyle::ExternalLink => {
                    if span.start_byte < span.end_byte && span.end_byte <= text.len() {
                        let url = bare_link_target(&text[span.start_byte..span.end_byte]);
                        Some(LinkTarget::HttpLink(url))
                    } else {
                        None
                    }
                }
                SpanStyle::VideoEmbed => {
                    extract_video_embed_url(text, &span).map(LinkTarget::Video)
                }
                _ => None,
            }
        };

        if let Some(target) = link_target {
            links.push(target);
        }
    }

    links
}

pub(super) fn single_bare_external_link_target(
    text: &str,
    schemes: &LinkSchemeTable,
) -> Option<String> {
    let mut spans = parse_inline_markup(text, schemes)
        .into_iter()
        .filter(|span| span.style != SpanStyle::Plain);
    let span = spans.next()?;
    if spans.next().is_some()
        || span.style != SpanStyle::ExternalLink
        || span.start_byte != 0
        || span.end_byte != text.len()
        || extract_markdown_link_target(text, &span).is_some()
    {
        return None;
    }
    Some(bare_link_target(text))
}

pub(super) fn find_link_labels_in_block(text: &str, schemes: &LinkSchemeTable) -> Vec<String> {
    let spans = parse_inline_markup(text, schemes);

    spans
        .into_iter()
        .filter(|span| {
            matches!(
                span.style,
                SpanStyle::PageLink
                    | SpanStyle::BlockRef
                    | SpanStyle::ExternalLink
                    | SpanStyle::VideoEmbed
            )
        })
        .filter_map(|span| {
            if let Some(label) = extract_markdown_link_label(text, &span) {
                return Some(label);
            }

            match span.style {
                SpanStyle::PageLink => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    (content_start < content_end && content_end <= text.len())
                        .then(|| text[content_start..content_end].to_string())
                }
                SpanStyle::BlockRef => {
                    let content_start = span.start_byte + 2;
                    let content_end = span.end_byte - 2;
                    (content_start < content_end && content_end <= text.len())
                        .then(|| text[content_start..content_end].to_string())
                }
                SpanStyle::ExternalLink => (span.start_byte < span.end_byte
                    && span.end_byte <= text.len())
                .then(|| text[span.start_byte..span.end_byte].to_string()),
                SpanStyle::VideoEmbed => extract_video_embed_url(text, &span),
                _ => None,
            }
        })
        .collect()
}

pub(super) fn find_markdown_separator(text: &str, span: &Span) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut open = span.start_byte;
    if bytes.get(open) == Some(&b'!') {
        open += 1;
    }
    if bytes.get(open) != Some(&b'[') {
        return None;
    }
    let end = span.end_byte.min(bytes.len());
    let close = find_closing_bracket(bytes, open + 1, end)?;
    (close + 1 < end && bytes[close + 1] == b'(').then_some(close)
}
