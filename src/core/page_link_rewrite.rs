use crate::core::document::PageKey;
use crate::core::format::{SpanStyle, parse_inline_markup};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Replacement {
    start: usize,
    end: usize,
    value: String,
}

/// Text with rewritten page links, together with what was replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkRewrite {
    pub text: String,
    /// Ordered by position and not overlapping; offsets refer to the old text.
    replacements: Vec<Replacement>,
}

impl PageLinkRewrite {
    /// Position in the new text of a byte offset in the old text. An offset
    /// inside a rewritten link moves behind that link.
    pub fn map_offset(&self, offset: usize) -> usize {
        let mut old_end = 0;
        let mut new_end = 0;
        for replacement in &self.replacements {
            if offset <= replacement.start {
                break;
            }
            new_end += replacement.start - old_end + replacement.value.len();
            old_end = replacement.end;
            if offset < old_end {
                return new_end;
            }
        }
        new_end + (offset - old_end)
    }
}

fn parse_markdown_page_target(raw_span: &str) -> Option<(usize, &str)> {
    let bytes = raw_span.as_bytes();
    if bytes.first().copied() != Some(b'[') {
        return None;
    }

    let mut depth = 0usize;
    let mut display_end = None;
    for (idx, byte) in bytes.iter().enumerate().skip(1) {
        match *byte {
            b'[' => depth += 1,
            b']' => {
                if depth == 0 {
                    display_end = Some(idx);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }

    let display_end = display_end?;
    if display_end + 1 >= bytes.len() || bytes[display_end + 1] != b'(' || !raw_span.ends_with(')')
    {
        return None;
    }

    let target_start = display_end + 2;
    let target_end = raw_span.len() - 1;
    if target_start >= target_end {
        return None;
    }

    let target = &raw_span[target_start..target_end];
    if !(target.starts_with("[[") && target.ends_with("]]") && target.len() >= 4) {
        return None;
    }

    Some((display_end, &target[2..target.len() - 2]))
}

pub fn rewrite_page_link_targets(
    text: &str,
    old_key: &PageKey,
    new_display_name: &str,
) -> Option<PageLinkRewrite> {
    // Most texts have no link; a rename checks the whole document and history.
    if !text.contains("[[") {
        return None;
    }

    // Page link rewriting matches the link index, which ignores external
    // link schemes, so configured schemes must not hide page links here.
    let spans = parse_inline_markup(text, crate::core::config::LinkSchemeTable::built_in());
    let mut replacements: Option<Vec<Replacement>> = None;

    for span in spans {
        if span.style != SpanStyle::PageLink {
            continue;
        }
        if span.start_byte >= span.end_byte || span.end_byte > text.len() {
            continue;
        }

        let raw = &text[span.start_byte..span.end_byte];
        if raw.starts_with("[[") && raw.ends_with("]]") && raw.len() >= 4 {
            let target = &raw[2..raw.len() - 2];
            if PageKey::from_name(target) == *old_key {
                replacements.get_or_insert_with(Vec::new).push(Replacement {
                    start: span.start_byte,
                    end: span.end_byte,
                    value: format!("[[{}]]", new_display_name),
                });
            }
            continue;
        }

        if let Some((display_end, target)) = parse_markdown_page_target(raw)
            && PageKey::from_name(target) == *old_key
        {
            let label = &raw[..=display_end];
            replacements.get_or_insert_with(Vec::new).push(Replacement {
                start: span.start_byte,
                end: span.end_byte,
                value: format!("{}([[{}]])", label, new_display_name),
            });
        }
    }

    let mut replacements = replacements?;
    // After a rename that changes only the case, a link can already be right.
    replacements.retain(|r| r.value != text[r.start..r.end]);
    if replacements.is_empty() {
        return None;
    }

    replacements.sort_by_key(|r| r.start);

    let mut rewritten = String::with_capacity(text.len());
    let mut cursor = 0usize;
    replacements.retain(|replacement| {
        let overlaps = replacement.start < cursor;
        if !overlaps {
            rewritten.push_str(&text[cursor..replacement.start]);
            rewritten.push_str(&replacement.value);
            cursor = replacement.end;
        }
        !overlaps
    });
    rewritten.push_str(&text[cursor..]);

    Some(PageLinkRewrite {
        text: rewritten,
        replacements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_wiki_page_links() {
        let old = PageKey::from_name("Old Name");
        let updated =
            rewrite_page_link_targets("A [[Old Name]] B", &old, "New Name").expect("rewritten");
        assert_eq!(updated.text, "A [[New Name]] B");
    }

    #[test]
    fn leaves_links_with_the_new_name_alone() {
        let old = PageKey::from_name("Foo");
        assert!(rewrite_page_link_targets("[[FOO]] [x]([[FOO]])", &old, "FOO").is_none());
        let updated = rewrite_page_link_targets("[[FOO]] [[foo]]", &old, "FOO").expect("rewritten");
        assert_eq!(updated.text, "[[FOO]] [[FOO]]");
        assert_eq!(updated.map_offset(3), 3);
    }

    #[test]
    fn maps_offsets_around_and_inside_rewritten_links() {
        let old = PageKey::from_name("Old");
        let text = "ä [[Old]] ü [x]([[Old]]) ö";
        for new_name in ["Much longer ß", "N"] {
            let rewrite = rewrite_page_link_targets(text, &old, new_name).expect("rewritten");
            let new_text = &rewrite.text;
            let first = text.find("[[").unwrap();
            let first_end = first + "[[Old]]".len();
            let second = text.find("[x]").unwrap();
            let second_end = second + "[x]([[Old]])".len();
            let new_first_end = new_text.find(" ü").unwrap();
            let new_second = new_text.find("[x]").unwrap();
            let new_second_end = new_text.find(" ö").unwrap();

            assert_eq!(rewrite.map_offset(0), 0);
            assert_eq!(rewrite.map_offset(first), first);
            assert_eq!(rewrite.map_offset(first + 1), new_first_end);
            assert_eq!(rewrite.map_offset(first_end - 1), new_first_end);
            assert_eq!(rewrite.map_offset(first_end), new_first_end);
            assert_eq!(rewrite.map_offset(second), new_second);
            assert_eq!(rewrite.map_offset(second + 1), new_second_end);
            assert_eq!(rewrite.map_offset(second_end), new_second_end);
            assert_eq!(rewrite.map_offset(text.len()), new_text.len());
        }
    }

    #[test]
    fn rewrites_markdown_page_link_preserving_label() {
        let old = PageKey::from_name("Old Name");
        let updated = rewrite_page_link_targets("[Reference]([[Old Name]])", &old, "New Name")
            .expect("rewritten");
        assert_eq!(updated.text, "[Reference]([[New Name]])");
    }

    #[test]
    fn does_not_rewrite_plain_text_or_non_page_targets() {
        let old = PageKey::from_name("Old Name");
        let input = "Old Name [Reference](https://example.com) [x](((id)))";
        assert!(rewrite_page_link_targets(input, &old, "New Name").is_none());
    }
}
