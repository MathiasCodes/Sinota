use super::WrappedRow;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) fn is_cjk_char(c: char) -> bool {
    matches!(
        c,
        '\u{4E00}'..='\u{9FFF}' // CJK Unified Ideographs
        | '\u{3040}'..='\u{309F}' // Hiragana
        | '\u{30A0}'..='\u{30FF}' // Katakana
        | '\u{AC00}'..='\u{D7AF}' // Hangul Syllables
    )
}

pub(super) fn is_non_breaking_space(c: char) -> bool {
    matches!(
        c,
        '\u{00A0}' // Non-breaking space (NBSP)
        | '\u{202F}' // Narrow no-break space (NNBSP)
        | '\u{2060}' // Word joiner (WJ)
    )
}

pub(super) fn skip_trailing_whitespace(text: &str, pos: usize) -> usize {
    let bytes = text.as_bytes();
    let mut current = pos;

    while current < bytes.len() {
        let ch = match text[current..].chars().next() {
            Some(c) => c,
            None => break,
        };

        if is_non_breaking_space(ch) {
            break;
        }

        if !ch.is_whitespace() {
            break;
        }

        current += ch.len_utf8();
    }

    current
}

pub(super) fn skip_leading_whitespace(text: &str, pos: usize, lower_bound: usize) -> usize {
    let lower_bound = lower_bound.min(pos);
    if pos == lower_bound {
        return lower_bound;
    }

    let mut current = pos;

    while current > lower_bound {
        let mut prev_pos = current - 1;
        while prev_pos > lower_bound && !text.is_char_boundary(prev_pos) {
            prev_pos -= 1;
        }

        let ch = match text[prev_pos..].chars().next() {
            Some(c) => c,
            None => break,
        };

        if is_non_breaking_space(ch) {
            break;
        }

        if !ch.is_whitespace() {
            break;
        }

        current = prev_pos;
    }

    current
}

pub(super) fn wrap_text(text: &str, wrap_width: usize) -> Vec<WrappedRow> {
    let effective_width = wrap_width.max(1);
    let mut rows = Vec::new();
    let mut current_start = 0;
    let mut current_width = 0;

    let mut byte_idx = 0;
    while byte_idx < text.len() {
        if let Some(ch) = text[byte_idx..].chars().next()
            && ch == '\n'
        {
            rows.push(WrappedRow::new(current_start, byte_idx));
            current_start = byte_idx + ch.len_utf8();
            current_width = 0;
            byte_idx = current_start;
            continue;
        }

        let word_end = find_word_boundary(text, byte_idx);
        let word = &text[byte_idx..word_end];
        let word_width = display_width(word);
        let is_whitespace = word
            .chars()
            .all(|c| c.is_whitespace() && !is_non_breaking_space(c));

        if is_whitespace {
            if current_width + word_width <= effective_width {
                current_width += word_width;
            } else {
                rows.push(WrappedRow::new(current_start, byte_idx));
                let next_start = skip_trailing_whitespace(text, byte_idx);
                current_start = next_start;
                current_width = 0;
                byte_idx = next_start;
                continue;
            }
        } else {
            if current_width > 0 && current_width + word_width > effective_width {
                let line_end = skip_leading_whitespace(text, byte_idx, current_start);
                rows.push(WrappedRow::new(current_start, line_end));
                current_start = byte_idx;
                current_width = 0;
            }

            if word_width > effective_width {
                if word.is_ascii() {
                    let mut cursor = byte_idx;
                    while cursor < word_end {
                        let remaining = word_end - cursor;
                        let available = effective_width.saturating_sub(current_width);
                        let take = remaining.min(available.max(1));
                        let chunk_end = cursor + take;
                        current_width += take;
                        cursor = chunk_end;

                        if current_width >= effective_width && cursor < word_end {
                            rows.push(WrappedRow::new(current_start, cursor));
                            current_start = cursor;
                            current_width = 0;
                        }
                    }
                    byte_idx = word_end;
                    continue;
                }

                for (g_idx, grapheme) in text[byte_idx..word_end].grapheme_indices(true) {
                    let g_width = UnicodeWidthStr::width(grapheme);
                    let g_byte_idx = byte_idx + g_idx;

                    if current_width > 0 && current_width + g_width > effective_width {
                        rows.push(WrappedRow::new(current_start, g_byte_idx));
                        current_start = g_byte_idx;
                        current_width = 0;
                    }

                    if current_width == 0 && g_width > effective_width {
                        let g_end = g_byte_idx + grapheme.len();
                        rows.push(WrappedRow::new(current_start, g_end));
                        current_start = g_end;
                        current_width = 0;
                        continue;
                    }

                    current_width += g_width;
                }
                byte_idx = word_end;
                continue;
            }

            current_width += word_width;
        }

        byte_idx = word_end;
    }

    rows.push(WrappedRow::new(current_start, text.len()));
    rows
}

pub(super) fn display_width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        UnicodeWidthStr::width(text)
    }
}

pub(super) fn find_word_boundary(text: &str, start: usize) -> usize {
    if start >= text.len() {
        return text.len();
    }

    let mut chars = text[start..].chars();
    let first_char = match chars.next() {
        Some(c) => c,
        None => return text.len(),
    };

    let first_char_len = first_char.len_utf8();

    if is_cjk_char(first_char) {
        return start + first_char_len;
    }

    // Newlines are never grouped with other whitespace - they're handled separately
    // by the main wrap_text loop as hard line breaks
    if first_char == '\n' {
        return start + first_char_len;
    }

    if first_char.is_whitespace() && !is_non_breaking_space(first_char) {
        let mut end = start + first_char_len;
        for ch in chars {
            // Stop at newlines - they're hard breaks, not regular whitespace
            if ch == '\n' {
                break;
            }
            if !ch.is_whitespace() || is_non_breaking_space(ch) {
                break;
            }
            end += ch.len_utf8();
        }
        return end;
    }

    let mut end = start + first_char_len;
    for ch in chars {
        if ch.is_whitespace() && !is_non_breaking_space(ch) {
            break;
        }
        if is_cjk_char(ch) {
            break;
        }
        end += ch.len_utf8();
    }

    end
}
