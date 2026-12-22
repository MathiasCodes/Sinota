use super::external_link::{bare_link_target, target_scheme};
use super::markdown_link::target_range;
use super::{
    DisplayImage, DisplayMapping, DisplaySpan, HeadingInfo, ParsedBlock, ResolvedBlockRef, Span,
    SpanStyle,
};
use crate::core::config::{LinkSchemeTable, LinkTargetMarkerVisibilityConfig};
use crate::core::document::BlockId;

impl DisplayMapping {
    /// Turn the mapping of a text with a part left out into the mapping of the
    /// full source text, which has `len` more bytes at raw offset `at`. The
    /// display text is unchanged; raw offsets in the hidden part map to what is
    /// displayed where it was left out.
    ///
    /// `line_follows` says that the hidden part ends with a line break, so what
    /// was displayed at `at` is a line behind it, possibly an empty last one.
    /// Otherwise the hidden part ends the source, and the display position of
    /// `at` keeps mapping to `at`, the end of the last visible text.
    pub fn insert_hidden_raw(&mut self, at: usize, len: usize, line_follows: bool) {
        let Some(&display) = self.raw_to_display.get(at) else {
            return;
        };
        if line_follows {
            for raw in &mut self.display_to_raw {
                if *raw >= at {
                    *raw += len;
                }
            }
        }
        self.raw_to_display
            .splice(at..at, std::iter::repeat_n(display, len));
    }

    /// Replace the display text of the raw prefix `[0, raw_prefix_len)` with
    /// `replacement`, which is inserted display text: every byte of it maps to
    /// the first raw byte after the prefix. Raw offsets inside the prefix map
    /// to the end of the replacement. Spans and images move with the text.
    ///
    /// The prefix must be displayed at the start of the display text (not
    /// hidden), as callout markers are.
    pub fn replace_raw_prefix(&mut self, raw_prefix_len: usize, replacement: &str) {
        let Some(&cut) = self.raw_to_display.get(raw_prefix_len) else {
            return;
        };
        if cut > self.display_text.len()
            || !self.display_text.is_char_boundary(cut)
            || cut >= self.display_to_raw.len()
        {
            return;
        }
        let inserted = replacement.len();
        let shift = |offset: usize| offset.max(cut) - cut + inserted;

        self.display_text.replace_range(..cut, replacement);
        let mut display_to_raw = vec![raw_prefix_len; inserted];
        display_to_raw.extend_from_slice(&self.display_to_raw[cut..]);
        self.display_to_raw = display_to_raw;
        for display in &mut self.raw_to_display {
            *display = shift(*display);
        }
        self.display_spans.retain_mut(|span| {
            if span.end <= cut {
                return false;
            }
            span.start = shift(span.start);
            span.end = shift(span.end);
            true
        });
        self.display_images.retain_mut(|image| {
            let zero_width_at_cut = image.start == cut && image.end == cut;
            if image.end < cut || (image.end == cut && !zero_width_at_cut) {
                return false;
            }
            image.start = shift(image.start);
            image.end = shift(image.end);
            true
        });
    }
}

pub(super) fn resolve_block_refs_in_text<F>(
    text: &str,
    resolver: F,
    show_markers: bool,
) -> (String, Vec<ResolvedBlockRef>)
where
    F: Fn(&BlockId) -> Option<String>,
{
    let mut result = String::with_capacity(text.len());
    let mut resolved_refs = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if i + 4 <= len && bytes[i] == b'(' && bytes[i + 1] == b'(' {
            if (i > 0 && bytes[i - 1] == b']')
                || (i > 1 && bytes[i - 2] == b']' && bytes[i - 1] == b'(')
            {
                let ch = text[i..].chars().next().expect("valid utf8");
                result.push(ch);
                i += ch.len_utf8();
                continue;
            }

            if let Some(end) = super::inline::find_closing(bytes, i + 2, len, b"))") {
                let block_id_str = &text[i + 2..end];

                if let Ok(uuid) = block_id_str.parse::<uuid::Uuid>() {
                    let block_id = BlockId::from_uuid(uuid);

                    let start_pos = result.len();
                    let resolved_text =
                        resolver(&block_id).unwrap_or_else(|| "[Block not found]".to_string());
                    if show_markers {
                        result.push_str("((");
                    }
                    result.push_str(&resolved_text);
                    if show_markers {
                        result.push_str("))");
                    }

                    let end_pos = result.len();
                    resolved_refs.push(ResolvedBlockRef {
                        source_start: i,
                        source_end: end + 2,
                        start: start_pos,
                        end: end_pos,
                    });

                    i = end + 2;
                    continue;
                }
            }
        }

        let ch = text[i..].chars().next().expect("valid utf8");
        result.push(ch);
        i += ch.len_utf8();
    }

    (result, resolved_refs)
}

pub(super) fn build_display_mapping(
    raw_text: &str,
    parsed: &ParsedBlock,
    resolved_refs: Option<&[ResolvedBlockRef]>,
    link_schemes: Option<&LinkSchemeTable>,
    video_embed_symbol: &str,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> DisplayMapping {
    let mut hide_segments: Vec<(usize, usize)> = Vec::new();

    if let Some(heading) = &parsed.heading {
        hide_segments.push((0, heading.content_start));
    }

    for span in &parsed.spans {
        hide_segments.extend(marker_ranges(span, raw_text, marker_visibility));
    }

    hide_segments.sort_by_key(|(s, _)| *s);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in hide_segments {
        if let Some((_ms, me)) = merged.last_mut() {
            if *me >= s {
                *me = (*me).max(e);
            } else {
                merged.push((s, e));
            }
        } else {
            merged.push((s, e));
        }
    }

    let mut display_text = String::new();
    let mut display_to_raw = Vec::new();
    let mut raw_to_display = Vec::with_capacity(raw_text.len() + 1);

    let mut hide_idx = 0;
    let mut current_hide = merged.first().copied();
    let mut display_pos = 0usize;

    let mut i = 0;
    while i < raw_text.len() {
        if let Some((hs, he)) = current_hide {
            if i >= he {
                hide_idx += 1;
                current_hide = merged.get(hide_idx).copied();
                continue;
            }
            if i >= hs && i < he {
                raw_to_display.push(display_pos);
                i += 1;
                continue;
            }
        }

        let ch = raw_text[i..].chars().next().expect("valid utf8");
        let ch_len = ch.len_utf8();
        for _ in 0..ch_len {
            raw_to_display.push(display_pos);
        }
        display_text.push(ch);
        for j in 0..ch_len {
            display_to_raw.push(i + j);
        }
        display_pos += ch_len;
        i += ch_len;
    }

    raw_to_display.push(display_pos);
    display_to_raw.push(raw_text.len());

    let mut display_spans = Vec::new();
    let mut display_images = Vec::new();
    for span in &parsed.spans {
        if span.style == SpanStyle::BlockRef && resolved_refs.is_some_and(|refs| !refs.is_empty()) {
            continue;
        }
        if let Some((cs, ce)) =
            content_range(span, parsed.heading.as_ref(), raw_text, marker_visibility)
        {
            let start = *raw_to_display.get(cs).unwrap_or(&display_pos);
            let end = *raw_to_display.get(ce).unwrap_or(&display_pos);
            if span.style == SpanStyle::Image {
                if let Some(target) = super::inline::extract_markdown_image_target(raw_text, span) {
                    // Keep image placements even when alt text is empty (`![](path)`),
                    // so renderer can reserve placeholder rows without visible label text.
                    display_images.push(DisplayImage::new(start, end, target));
                }
            } else if start < end {
                display_spans.push(DisplaySpan::new(start, end, span.style));
            }
        }
    }

    if let Some(refs) = resolved_refs {
        for resolved_ref in refs {
            let start = *raw_to_display
                .get(resolved_ref.start)
                .unwrap_or(&display_pos);
            let end = *raw_to_display.get(resolved_ref.end).unwrap_or(&display_pos);
            if start < end {
                display_spans.push(DisplaySpan::new(start, end, SpanStyle::BlockRef));
            }
        }
    }

    let symbol_insertions = collect_symbol_insertions(
        raw_text,
        parsed,
        &raw_to_display,
        link_schemes,
        video_embed_symbol,
        marker_visibility,
    );

    insert_symbol_prefixes(
        symbol_insertions,
        &mut display_text,
        &mut display_to_raw,
        &mut raw_to_display,
        &mut display_spans,
    );
    restyle_video_embed_spans_as_external_links(&mut display_spans);

    DisplayMapping {
        display_text,
        display_to_raw,
        raw_to_display,
        display_spans,
        display_images,
    }
}

fn insert_symbol_prefixes(
    mut insertions: Vec<(usize, String)>,
    display_text: &mut String,
    display_to_raw: &mut Vec<usize>,
    raw_to_display: &mut [usize],
    display_spans: &mut [DisplaySpan],
) {
    insertions.sort_by_key(|(pos, _)| *pos);
    insertions.reverse();

    for (insert_pos, prefix) in insertions {
        let prefix_len = prefix.len();
        display_text.insert_str(insert_pos, &prefix);

        let raw_pos = display_to_raw.get(insert_pos).copied().unwrap_or(0);
        for _ in 0..prefix_len {
            display_to_raw.insert(insert_pos, raw_pos);
        }

        for val in raw_to_display.iter_mut() {
            if *val >= insert_pos {
                *val += prefix_len;
            }
        }

        for span in display_spans.iter_mut() {
            if span.start > insert_pos {
                span.start += prefix_len;
                span.end += prefix_len;
            } else if span.end > insert_pos {
                span.end += prefix_len;
            }
        }
    }
}

fn collect_symbol_insertions(
    raw_text: &str,
    parsed: &ParsedBlock,
    raw_to_display: &[usize],
    link_schemes: Option<&LinkSchemeTable>,
    video_embed_symbol: &str,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> Vec<(usize, String)> {
    let mut insertions = Vec::new();

    for span in &parsed.spans {
        let Some((content_start, _)) =
            content_range(span, parsed.heading.as_ref(), raw_text, marker_visibility)
        else {
            continue;
        };
        let insert_pos = *raw_to_display.get(content_start).unwrap_or(&0);

        match span.style {
            SpanStyle::VideoEmbed if !video_embed_symbol.is_empty() => {
                insertions.push((insert_pos, format!("{video_embed_symbol}\u{00A0}")));
            }
            SpanStyle::ExternalLink => {
                let Some(target) = extract_external_link_target(raw_text, span) else {
                    continue;
                };
                let symbol = if is_known_video_host(&target) {
                    video_embed_symbol
                } else {
                    scheme_symbol(&target, link_schemes)
                };

                if !symbol.is_empty() {
                    insertions.push((insert_pos, format!("{symbol}\u{00A0}")));
                }
            }
            _ => {}
        }
    }

    insertions
}

/// Symbol for an external link target, looked up by its scheme (§4.4.2).
fn scheme_symbol<'a>(target: &str, link_schemes: Option<&'a LinkSchemeTable>) -> &'a str {
    match (link_schemes, target_scheme(target)) {
        (Some(table), Some(scheme)) => table.symbol(scheme),
        _ => "",
    }
}

/// Target URI of an external link span (bare e-mail addresses get `mailto:`).
fn extract_external_link_target(raw_text: &str, span: &Span) -> Option<String> {
    if span.style != SpanStyle::ExternalLink {
        return None;
    }

    if is_markdown_link(raw_text, span) {
        return super::inline::extract_markdown_link_target(raw_text, span);
    }

    (span.start_byte < span.end_byte && span.end_byte <= raw_text.len())
        .then(|| bare_link_target(&raw_text[span.start_byte..span.end_byte]))
}

fn is_known_video_host(target: &str) -> bool {
    matches!(
        extract_host_from_http_target(target).as_deref(),
        Some(
            "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "youtu.be"
                | "vimeo.com"
                | "www.vimeo.com"
        )
    )
}

fn extract_host_from_http_target(target: &str) -> Option<String> {
    let after_scheme = target
        .strip_prefix("https://")
        .or_else(|| target.strip_prefix("http://"))?;
    let host_port = after_scheme
        .split(['/', '?', '#'])
        .next()
        .filter(|segment| !segment.is_empty())?;
    let host = host_port
        .rsplit('@')
        .next()
        .unwrap_or(host_port)
        .split(':')
        .next()
        .unwrap_or(host_port)
        .trim_end_matches('.')
        .to_ascii_lowercase();

    (!host.is_empty()).then_some(host)
}

fn restyle_video_embed_spans_as_external_links(display_spans: &mut [DisplaySpan]) {
    for span in display_spans.iter_mut() {
        if span.style == SpanStyle::VideoEmbed {
            span.style = SpanStyle::ExternalLink;
        }
    }
}

fn is_markdown_link(text: &str, span: &Span) -> bool {
    if span.start_byte >= text.len() {
        return false;
    }
    let bytes = text.as_bytes();
    bytes[span.start_byte] == b'['
}

fn marker_ranges(
    span: &Span,
    text: &str,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> Vec<(usize, usize)> {
    if matches!(
        span.style,
        SpanStyle::ExternalLink | SpanStyle::PageLink | SpanStyle::BlockRef
    ) && is_markdown_link(text, span)
        && let Some(sep_pos) = super::inline::find_markdown_separator(text, span)
    {
        if sep_pos == span.start_byte + 1 {
            // Empty label: the target is shown, so hide only the markers
            // around it, including the angle brackets of `(<URI>)`.
            let (target_start, target_end) =
                target_range(text.as_bytes(), sep_pos + 1, span.end_byte - 1);
            return vec![
                (span.start_byte, span.start_byte + 1),
                (sep_pos, target_start),
                (target_end, span.end_byte),
            ];
        }
        return vec![
            (span.start_byte, span.start_byte + 1),
            (sep_pos, span.end_byte),
        ];
    }

    match span.style {
        SpanStyle::Image => {
            if let Some(sep_pos) = super::inline::find_markdown_separator(text, span) {
                vec![
                    (span.start_byte, span.start_byte + 2),
                    (sep_pos, span.end_byte),
                ]
            } else {
                Vec::new()
            }
        }
        SpanStyle::Bold => vec![
            (span.start_byte, span.start_byte + 2),
            (span.end_byte - 2, span.end_byte),
        ],
        SpanStyle::Italic => vec![
            (span.start_byte, span.start_byte + 1),
            (span.end_byte - 1, span.end_byte),
        ],
        SpanStyle::BoldItalic => vec![
            (span.start_byte, span.start_byte + 3),
            (span.end_byte - 3, span.end_byte),
        ],
        SpanStyle::Code => vec![
            (span.start_byte, span.start_byte + 1),
            (span.end_byte - 1, span.end_byte),
        ],
        SpanStyle::Highlight => vec![
            (span.start_byte, span.start_byte + 1),
            (span.end_byte - 1, span.end_byte),
        ],
        SpanStyle::Tag => Vec::new(),
        SpanStyle::PageLink if marker_visibility.page_link => Vec::new(),
        SpanStyle::PageLink => vec![
            (span.start_byte, span.start_byte + 2),
            (span.end_byte - 2, span.end_byte),
        ],
        SpanStyle::BlockRef if marker_visibility.block_ref => Vec::new(),
        SpanStyle::BlockRef => vec![
            (span.start_byte, span.start_byte + 2),
            (span.end_byte - 2, span.end_byte),
        ],
        SpanStyle::ExternalLink => Vec::new(),
        SpanStyle::VideoEmbed => vec![
            (span.start_byte, span.start_byte + "{{video ".len()),
            (span.end_byte - "}}".len(), span.end_byte),
        ],
        SpanStyle::Heading(_) => Vec::new(),
        SpanStyle::Plain => Vec::new(),
    }
}

fn content_range(
    span: &Span,
    heading: Option<&HeadingInfo>,
    text: &str,
    marker_visibility: &LinkTargetMarkerVisibilityConfig,
) -> Option<(usize, usize)> {
    if matches!(
        span.style,
        SpanStyle::ExternalLink | SpanStyle::PageLink | SpanStyle::BlockRef
    ) && is_markdown_link(text, span)
        && let Some(sep_pos) = super::inline::find_markdown_separator(text, span)
    {
        let display_start = span.start_byte + 1;
        if display_start < sep_pos {
            return Some((display_start, sep_pos));
        }

        return Some(target_range(
            text.as_bytes(),
            sep_pos + 1,
            span.end_byte - 1,
        ));
    }

    match span.style {
        SpanStyle::Image => {
            let sep_pos = super::inline::find_markdown_separator(text, span)?;
            Some((span.start_byte + 2, sep_pos))
        }
        SpanStyle::Bold => Some((span.start_byte + 2, span.end_byte - 2)),
        SpanStyle::Italic => Some((span.start_byte + 1, span.end_byte - 1)),
        SpanStyle::BoldItalic => Some((span.start_byte + 3, span.end_byte - 3)),
        SpanStyle::Code => Some((span.start_byte + 1, span.end_byte - 1)),
        SpanStyle::Highlight => Some((span.start_byte + 1, span.end_byte - 1)),
        SpanStyle::Tag => Some((span.start_byte, span.end_byte)),
        SpanStyle::PageLink if marker_visibility.page_link => {
            Some((span.start_byte, span.end_byte))
        }
        SpanStyle::BlockRef if marker_visibility.block_ref => {
            Some((span.start_byte, span.end_byte))
        }
        SpanStyle::PageLink => Some((span.start_byte + 2, span.end_byte - 2)),
        SpanStyle::BlockRef => Some((span.start_byte + 2, span.end_byte - 2)),
        SpanStyle::ExternalLink => Some((span.start_byte, span.end_byte)),
        SpanStyle::VideoEmbed => Some((
            span.start_byte + "{{video ".len(),
            span.end_byte - "}}".len(),
        )),
        SpanStyle::Heading(_) => heading.map(|h| (h.content_start, span.end_byte)),
        SpanStyle::Plain => None,
    }
}
