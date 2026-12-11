use std::ops::Range;

pub(crate) fn apply_table_segment_replacement(
    block_text: &str,
    byte_range: Range<usize>,
    new_text: &str,
) -> Option<String> {
    if byte_range.start > byte_range.end || byte_range.end > block_text.len() {
        return None;
    }
    if !block_text.is_char_boundary(byte_range.start)
        || !block_text.is_char_boundary(byte_range.end)
    {
        return None;
    }

    let mut replaced = String::with_capacity(
        block_text.len() - (byte_range.end - byte_range.start) + new_text.len(),
    );
    replaced.push_str(&block_text[..byte_range.start]);
    replaced.push_str(new_text);
    replaced.push_str(&block_text[byte_range.end..]);
    Some(replaced)
}
