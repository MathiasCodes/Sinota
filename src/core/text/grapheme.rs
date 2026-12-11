use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete, UnicodeSegmentation};

use super::TextBuffer;

pub(super) fn grapheme_step_left(buffer: &TextBuffer, byte_offset: usize) -> Option<usize> {
    if byte_offset == 0 {
        return None;
    }

    // Get the chunk containing the byte just before the current offset
    // This avoids allocating the entire text before the cursor
    let (chunk, chunk_byte_idx, _, _) = buffer.rope.chunk_at_byte(byte_offset.saturating_sub(1));

    // Calculate how many bytes into the chunk our offset is
    let offset_in_chunk = byte_offset - chunk_byte_idx;

    // Get the text within the chunk up to our offset
    let text_in_chunk = &chunk[..offset_in_chunk];

    // Find the last grapheme in this chunk portion
    let graphemes: Vec<&str> = text_in_chunk.graphemes(true).collect();

    if graphemes.is_empty() {
        return None;
    }

    // Calculate the byte offset of the previous grapheme boundary
    let last_grapheme_len = graphemes.last().unwrap().len();
    Some(byte_offset - last_grapheme_len)
}

pub(super) fn grapheme_step_right(buffer: &TextBuffer, byte_offset: usize) -> Option<usize> {
    let total_bytes = buffer.len_bytes();

    if byte_offset >= total_bytes {
        return None;
    }

    // Get the chunk containing the current byte offset
    // This avoids allocating the entire text after the cursor
    let (chunk, chunk_byte_idx, _, _) = buffer.rope.chunk_at_byte(byte_offset);

    // Calculate how many bytes into the chunk our offset is
    let offset_in_chunk = byte_offset - chunk_byte_idx;

    // Get the text within the chunk from our offset onwards
    let text_in_chunk = &chunk[offset_in_chunk..];

    // Get the first grapheme cluster
    let mut graphemes = text_in_chunk.graphemes(true);

    graphemes
        .next()
        .map(|first_grapheme| byte_offset + first_grapheme.len())
}

pub(super) fn grapheme_boundary(buffer: &TextBuffer, byte_offset: usize) -> usize {
    let total_bytes = buffer.len_bytes();

    if byte_offset == 0 || byte_offset >= total_bytes {
        return byte_offset.min(total_bytes);
    }

    let char_idx = buffer.rope.byte_to_char(byte_offset);
    let safe_offset = buffer.rope.char_to_byte(char_idx);
    if safe_offset == 0 {
        return 0;
    }

    let mut boundary_cursor = GraphemeCursor::new(safe_offset, total_bytes, true);
    let (mut boundary_chunk, mut boundary_chunk_start, _, _) =
        buffer.rope.chunk_at_byte(safe_offset);
    loop {
        match boundary_cursor.is_boundary(boundary_chunk, boundary_chunk_start) {
            Ok(true) => return safe_offset,
            Ok(false) => break,
            Err(GraphemeIncomplete::PrevChunk) => {
                if boundary_chunk_start == 0 {
                    return 0;
                }
                let prev_byte = boundary_chunk_start.saturating_sub(1);
                let (prev_chunk, prev_start, _, _) = buffer.rope.chunk_at_byte(prev_byte);
                boundary_chunk = prev_chunk;
                boundary_chunk_start = prev_start;
            }
            Err(GraphemeIncomplete::NextChunk) => {
                let next_byte = boundary_chunk_start + boundary_chunk.len();
                if next_byte >= total_bytes {
                    return safe_offset;
                }
                let (next_chunk, next_start, _, _) = buffer.rope.chunk_at_byte(next_byte);
                boundary_chunk = next_chunk;
                boundary_chunk_start = next_start;
            }
            Err(GraphemeIncomplete::PreContext(context_byte)) => {
                if context_byte == 0 {
                    return 0;
                }
                let (context_chunk, context_start, _, _) =
                    buffer.rope.chunk_at_byte(context_byte.saturating_sub(1));
                boundary_cursor.provide_context(context_chunk, context_start);
            }
            Err(GraphemeIncomplete::InvalidOffset) => return safe_offset,
        }
    }

    let mut cursor = GraphemeCursor::new(safe_offset, total_bytes, true);
    let (mut chunk, mut chunk_start, _, _) = buffer.rope.chunk_at_byte(safe_offset);

    loop {
        match cursor.prev_boundary(chunk, chunk_start) {
            Ok(Some(boundary)) => return boundary,
            Ok(None) => return 0,
            Err(GraphemeIncomplete::PrevChunk) => {
                if chunk_start == 0 {
                    return 0;
                }
                let prev_byte = chunk_start.saturating_sub(1);
                let (prev_chunk, prev_start, _, _) = buffer.rope.chunk_at_byte(prev_byte);
                chunk = prev_chunk;
                chunk_start = prev_start;
            }
            Err(GraphemeIncomplete::NextChunk) => {
                let next_byte = chunk_start + chunk.len();
                if next_byte >= total_bytes {
                    return byte_offset;
                }
                let (next_chunk, next_start, _, _) = buffer.rope.chunk_at_byte(next_byte);
                chunk = next_chunk;
                chunk_start = next_start;
            }
            Err(GraphemeIncomplete::PreContext(context_byte)) => {
                if context_byte == 0 {
                    return 0;
                }
                let (context_chunk, context_start, _, _) =
                    buffer.rope.chunk_at_byte(context_byte.saturating_sub(1));
                cursor.provide_context(context_chunk, context_start);
            }
            Err(GraphemeIncomplete::InvalidOffset) => return safe_offset,
        }
    }
}
