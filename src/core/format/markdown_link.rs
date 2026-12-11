//! Markdown link target bounds, including angle-bracket targets `(<URI>)`
//! (`spec/60-content-formatting.md` §4.4.3).

/// Index of the closing `)` of an angle-bracket target whose `(` is at
/// `open_paren`. The target runs from the `<` directly after `(` to the first
/// following `>`, which must be immediately followed by `)`. A `<` or a line
/// break before that `>` means the text is not an angle-bracket target.
pub(super) fn angle_bracket_target_end(bytes: &[u8], open_paren: usize) -> Option<usize> {
    if bytes.get(open_paren).copied() != Some(b'(')
        || bytes.get(open_paren + 1).copied() != Some(b'<')
    {
        return None;
    }

    for (offset, byte) in bytes.iter().enumerate().skip(open_paren + 2) {
        match byte {
            b'<' | b'\n' | b'\r' => return None,
            b'>' => return (bytes.get(offset + 1).copied() == Some(b')')).then_some(offset + 1),
            _ => {}
        }
    }

    None
}

/// Byte range of the target between the parentheses at `open_paren` and
/// `close_paren`, without the angle brackets of an angle-bracket target.
pub(super) fn target_range(bytes: &[u8], open_paren: usize, close_paren: usize) -> (usize, usize) {
    let inner_start = open_paren + 1;
    if close_paren >= inner_start + 2
        && bytes.get(inner_start).copied() == Some(b'<')
        && bytes.get(close_paren - 1).copied() == Some(b'>')
    {
        return (inner_start + 1, close_paren - 1);
    }
    (inner_start, close_paren)
}
