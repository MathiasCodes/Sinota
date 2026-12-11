use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencedCodeSnippet {
    pub full_range: Range<usize>,
    pub content_range: Range<usize>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeOccurrenceKind {
    Inline,
    Fenced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeOccurrence {
    pub kind: CodeOccurrenceKind,
    pub full_range: Range<usize>,
    pub content_range: Range<usize>,
    pub language: Option<String>,
    pub closed: bool,
}

impl CodeOccurrence {
    pub fn payload_range(&self, source: &str) -> Range<usize> {
        let mut range = self.content_range.clone();
        if self.kind == CodeOccurrenceKind::Fenced && self.closed {
            if source[range.clone()].ends_with("\r\n") {
                range.end -= 2;
            } else if source[range.clone()].ends_with('\n') {
                range.end -= 1;
            }
        }
        range
    }

    pub fn payload<'a>(&self, source: &'a str) -> &'a str {
        &source[self.payload_range(source)]
    }
}

/// Match a cursor offset to its code occurrence, including an EOF cursor on a
/// closing fence (the only position equal to an exclusive range end).
pub fn code_occurrence_at_offset<'a>(
    occurrences: &'a [CodeOccurrence],
    source: &str,
    byte_offset: usize,
) -> Option<&'a CodeOccurrence> {
    occurrences.iter().find(|occurrence| {
        occurrence.full_range.contains(&byte_offset)
            || (occurrence.kind == CodeOccurrenceKind::Fenced
                && byte_offset == source.len()
                && occurrence.full_range.end == source.len())
    })
}

/// Return inline and fenced code occurrences in stored-source order.
/// Backticks within fenced source are not interpreted as inline delimiters.
pub fn code_occurrences(source: &str) -> Vec<CodeOccurrence> {
    let mut occurrences = Vec::new();
    let mut offset = 0;
    let mut open: Option<(usize, usize, Option<String>)> = None;
    let mut fenced_ranges = Vec::new();
    for line in source.split_inclusive('\n') {
        let start = offset;
        let end = start + line.len();
        offset = end;
        let trimmed = line.trim_start();
        if !trimmed.starts_with("```") {
            continue;
        }
        if let Some((full_start, content_start, language)) = open.take() {
            occurrences.push(CodeOccurrence {
                kind: CodeOccurrenceKind::Fenced,
                full_range: full_start..end,
                content_range: content_start..start,
                language,
                closed: true,
            });
            fenced_ranges.push(full_start..end);
        } else {
            open = Some((start, end, extract_language(trimmed)));
        }
    }
    if let Some((full_start, content_start, language)) = open {
        occurrences.push(CodeOccurrence {
            kind: CodeOccurrenceKind::Fenced,
            full_range: full_start..source.len(),
            content_range: content_start..source.len(),
            language,
            closed: false,
        });
        fenced_ranges.push(full_start..source.len());
    }

    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(range) = fenced_ranges.iter().find(|range| range.contains(&i)) {
            i = range.end;
            continue;
        }
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let region_end = fenced_ranges
            .iter()
            .filter(|range| range.start > i)
            .map(|range| range.start)
            .min()
            .unwrap_or(source.len());
        if let Some(relative_end) = source[i + 1..region_end].find('`') {
            let content_start = i + 1;
            let content_end = content_start + relative_end;
            let full_end = content_end + 1;
            occurrences.push(CodeOccurrence {
                kind: CodeOccurrenceKind::Inline,
                full_range: i..full_end,
                content_range: content_start..content_end,
                language: None,
                closed: true,
            });
            i = full_end;
        } else {
            i += 1;
        }
    }
    occurrences.sort_by_key(|occurrence| occurrence.full_range.start);
    occurrences
}

/// Extract language identifier from an opening fence.
///
/// Accepts strings that start with ``` and returns the trimmed text that
/// follows. Empty remainder yields `None`.
pub fn extract_language(text: &str) -> Option<String> {
    let remainder = text.trim().strip_prefix("```")?;
    let lang = remainder.trim();
    if lang.is_empty() {
        None
    } else {
        Some(lang.to_lowercase())
    }
}

/// Find the fenced code snippet addressed by the given byte offset.
///
/// The offset matches when it falls on a snippet content line or either fence
/// line belonging to that snippet. Text outside fenced snippets does not match.
pub fn find_fenced_code_snippet_at_offset(
    text: &str,
    byte_offset: usize,
) -> Option<FencedCodeSnippet> {
    let mut offset = 0usize;
    let mut current_open_start = None;
    let mut current_open_end = 0usize;
    let mut current_content_start = None;
    let mut current_content_end = None;
    let mut current_language = None;
    let mut cursor_matches_current = false;

    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;

        let trimmed = line.trim_start();
        let is_fence = trimmed.starts_with("```");

        if current_open_start.is_none() {
            if is_fence {
                current_open_start = Some(start);
                current_open_end = end;
                current_content_start = None;
                current_content_end = None;
                current_language = extract_language(trimmed);
                cursor_matches_current = offset_matches_line(byte_offset, start, end, text.len());
            }
            continue;
        }

        if is_fence {
            let open_start = current_open_start.expect("open fence must exist");
            cursor_matches_current |= offset_matches_line(byte_offset, start, end, text.len());

            let content_range = match (current_content_start, current_content_end) {
                (Some(content_start), Some(content_end)) => content_start..content_end,
                _ => current_open_end..current_open_end,
            };

            let snippet = FencedCodeSnippet {
                full_range: open_start..end,
                content_range,
                language: current_language.clone(),
            };

            current_open_start = None;
            current_content_start = None;
            current_content_end = None;
            current_language = None;

            if cursor_matches_current {
                return Some(snippet);
            }

            cursor_matches_current = false;
            continue;
        }

        if current_content_start.is_none() {
            current_content_start = Some(start);
        }
        current_content_end = Some(end);
        cursor_matches_current |= offset_matches_line(byte_offset, start, end, text.len());
    }

    let open_start = current_open_start?;
    if !cursor_matches_current {
        return None;
    }

    let content_range = match (current_content_start, current_content_end) {
        (Some(content_start), Some(content_end)) => content_start..content_end,
        _ => current_open_end..current_open_end,
    };

    Some(FencedCodeSnippet {
        full_range: open_start..text.len(),
        content_range,
        language: current_language,
    })
}

fn offset_matches_line(byte_offset: usize, start: usize, end: usize, text_len: usize) -> bool {
    (byte_offset >= start && byte_offset < end) || (byte_offset == end && end == text_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_code_snippet_for_cursor_on_content_line() {
        let text = "before\n```rust\nlet x = 1;\n```\nafter";
        let cursor = text.find("x").expect("snippet content should exist");
        let snippet =
            find_fenced_code_snippet_at_offset(text, cursor).expect("snippet should match");

        assert_eq!(&text[snippet.content_range], "let x = 1;\n");
        assert_eq!(snippet.language.as_deref(), Some("rust"));
    }

    #[test]
    fn finds_code_snippet_for_cursor_on_fence_line() {
        let text = "```python\nprint('hi')\n```";
        let cursor = text.find("```").expect("opening fence should exist");
        let snippet = find_fenced_code_snippet_at_offset(text, cursor).expect("fence should match");

        assert_eq!(&text[snippet.content_range], "print('hi')\n");
        assert_eq!(snippet.language.as_deref(), Some("python"));
    }

    #[test]
    fn ignores_text_outside_snippets() {
        let text = "before\n```js\nconsole.log('hi');\n```\nafter";
        let cursor = text.find("after").expect("plain text should exist");
        assert!(find_fenced_code_snippet_at_offset(text, cursor).is_none());
    }

    #[test]
    fn finds_inline_and_fenced_occurrences_in_source_order_without_fenced_backticks() {
        let source = "`é`\n```rust\n`inside`\n```\n`last`";
        let occurrences = code_occurrences(source);
        assert_eq!(occurrences.len(), 3);
        assert_eq!(occurrences[0].payload(source), "é");
        assert_eq!(occurrences[1].payload(source), "`inside`");
        assert_eq!(occurrences[2].payload(source), "last");
        assert_eq!(occurrences[1].language.as_deref(), Some("rust"));
    }

    #[test]
    fn unmatched_inline_backtick_does_not_pair_with_fence_marker() {
        let source = "`orphan\n```rust\ncode\n```\n`after`";
        let occurrences = code_occurrences(source);
        assert_eq!(occurrences.len(), 2);
        assert_eq!(occurrences[0].kind, CodeOccurrenceKind::Fenced);
        assert_eq!(occurrences[0].payload(source), "code");
        assert_eq!(occurrences[1].kind, CodeOccurrenceKind::Inline);
        assert_eq!(occurrences[1].payload(source), "after");
    }

    #[test]
    fn eof_cursor_matches_last_of_two_fenced_occurrences() {
        let source = "```rust\nfirst\n```\n```rust\nsecond\n```";
        let occurrences = code_occurrences(source);
        let occurrence = code_occurrence_at_offset(&occurrences, source, source.len())
            .expect("EOF should match the closing fence of the last occurrence");
        assert_eq!(occurrence.payload(source), "second");
    }

    #[test]
    fn eof_cursor_does_not_match_inline_occurrence_after_closing_backtick() {
        let source = "`one` and `two`";
        let occurrences = code_occurrences(source);
        assert!(code_occurrence_at_offset(&occurrences, source, source.len()).is_none());
    }

    #[test]
    fn fenced_payload_removes_only_one_closing_line_ending() {
        let lf = "```\na\n\n```";
        let crlf = "```\r\na\r\n\r\n```";
        let unclosed = "```\na\n";
        assert_eq!(code_occurrences(lf)[0].payload(lf), "a\n");
        assert_eq!(code_occurrences(crlf)[0].payload(crlf), "a\r\n");
        assert_eq!(code_occurrences(unclosed)[0].payload(unclosed), "a\n");
    }
}
