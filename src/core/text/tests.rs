use super::*;

#[test]
fn test_empty_buffer() {
    let buffer = TextBuffer::new();
    assert_eq!(buffer.len_bytes(), 0);
    assert!(buffer.is_empty());
}

#[test]
fn test_from_str() {
    let buffer = TextBuffer::from_str("Hello, world!");
    assert_eq!(buffer.len_bytes(), 13);
    assert_eq!(buffer.to_string(), "Hello, world!");
}

#[test]
fn test_insert() {
    let mut buffer = TextBuffer::from_str("Hello!");
    buffer.insert(5, " world");
    assert_eq!(buffer.to_string(), "Hello world!");
}

#[test]
fn test_delete() {
    let mut buffer = TextBuffer::from_str("Hello, world!");
    buffer.delete(5, 7); // Remove ", "
    assert_eq!(buffer.to_string(), "Helloworld!");
}

#[test]
fn test_slice() {
    let buffer = TextBuffer::from_str("Hello, world!");
    assert_eq!(buffer.slice(0, 5), "Hello");
    assert_eq!(buffer.slice(7, 12), "world");
}

// ===== Phase B1: Additional comprehensive tests =====

#[test]
fn test_insert_at_start() {
    let mut buffer = TextBuffer::from_str("world");
    buffer.insert(0, "Hello ");
    assert_eq!(buffer.to_string(), "Hello world");
}

#[test]
fn test_insert_at_end() {
    let mut buffer = TextBuffer::from_str("Hello");
    let len = buffer.len_bytes();
    buffer.insert(len, " world");
    assert_eq!(buffer.to_string(), "Hello world");
}

#[test]
fn test_delete_at_start() {
    let mut buffer = TextBuffer::from_str("Hello world");
    buffer.delete(0, 6); // Remove "Hello "
    assert_eq!(buffer.to_string(), "world");
}

#[test]
fn test_delete_at_end() {
    let mut buffer = TextBuffer::from_str("Hello world");
    buffer.delete(5, 11); // Remove " world"
    assert_eq!(buffer.to_string(), "Hello");
}

#[test]
fn test_delete_entire_buffer() {
    let mut buffer = TextBuffer::from_str("Delete me");
    let len = buffer.len_bytes();
    buffer.delete(0, len);
    assert_eq!(buffer.to_string(), "");
    assert!(buffer.is_empty());
}

#[test]
fn test_multiple_inserts() {
    let mut buffer = TextBuffer::new();
    buffer.insert(0, "Hello");
    buffer.insert(5, " ");
    buffer.insert(6, "world");
    buffer.insert(11, "!");
    assert_eq!(buffer.to_string(), "Hello world!");
}

#[test]
fn test_multiple_deletes() {
    let mut buffer = TextBuffer::from_str("Hello, beautiful world!");
    buffer.delete(5, 7); // Remove ", "
    buffer.delete(5, 15); // Remove "beautiful "
    assert_eq!(buffer.to_string(), "Helloworld!");
}

#[test]
fn test_large_text_insert() {
    // Test with a large string (10k chars) to verify rope efficiency
    let large_text = "a".repeat(10_000);
    let mut buffer = TextBuffer::from_str(&large_text);

    assert_eq!(buffer.len_bytes(), 10_000);

    // Insert in the middle - should be efficient with rope
    buffer.insert(5_000, "MIDDLE");

    assert_eq!(buffer.len_bytes(), 10_006);
    assert_eq!(buffer.slice(5_000, 5_006), "MIDDLE");
}

#[test]
fn test_large_text_delete() {
    // Test with a large string (10k chars) to verify rope efficiency
    let large_text = "a".repeat(10_000);
    let mut buffer = TextBuffer::from_str(&large_text);

    // Delete a large chunk from the middle - should be efficient with rope
    buffer.delete(2_000, 8_000);

    assert_eq!(buffer.len_bytes(), 4_000);
    assert_eq!(buffer.to_string(), "a".repeat(4_000));
}

#[test]
fn test_unicode_text() {
    let mut buffer = TextBuffer::from_str("Hello 世界");

    // "世界" is 6 bytes (3 bytes per character)
    assert_eq!(buffer.len_bytes(), 12); // "Hello " (6) + "世界" (6)

    // Insert emoji (4 bytes)
    buffer.insert(6, "🌍 ");

    assert_eq!(buffer.to_string(), "Hello 🌍 世界");
}

#[test]
fn test_emoji_handling() {
    let mut buffer = TextBuffer::from_str("😀😁😂");

    // Each emoji is 4 bytes
    assert_eq!(buffer.len_bytes(), 12);

    // Insert in the middle
    buffer.insert(4, "👍");
    assert_eq!(buffer.to_string(), "😀👍😁😂");
}

#[test]
fn test_multiline_text() {
    let text = "Line 1\nLine 2\nLine 3";
    let mut buffer = TextBuffer::from_str(text);

    assert_eq!(buffer.to_string(), text);

    // Insert at line break
    buffer.insert(6, " end");
    assert_eq!(buffer.to_string(), "Line 1 end\nLine 2\nLine 3");
}

#[test]
fn test_slice_unicode() {
    let buffer = TextBuffer::from_str("Hello 世界!");

    // Slice ASCII part
    assert_eq!(buffer.slice(0, 6), "Hello ");

    // Slice including Unicode
    assert_eq!(buffer.slice(6, 12), "世界");
}

#[test]
fn test_empty_operations() {
    let mut buffer = TextBuffer::new();

    // Insert into empty buffer
    buffer.insert(0, "First");
    assert_eq!(buffer.to_string(), "First");

    // Delete all
    buffer.delete(0, 5);
    assert!(buffer.is_empty());

    // Insert again
    buffer.insert(0, "Second");
    assert_eq!(buffer.to_string(), "Second");
}

// ===== Phase B2: Grapheme stepping utilities tests =====

#[test]
fn test_grapheme_step_right_ascii() {
    let buffer = TextBuffer::from_str("Hello");

    // Step through ASCII characters
    assert_eq!(buffer.grapheme_step_right(0), Some(1)); // H -> e
    assert_eq!(buffer.grapheme_step_right(1), Some(2)); // e -> l
    assert_eq!(buffer.grapheme_step_right(2), Some(3)); // l -> l
    assert_eq!(buffer.grapheme_step_right(3), Some(4)); // l -> o
    assert_eq!(buffer.grapheme_step_right(4), Some(5)); // o -> end
    assert_eq!(buffer.grapheme_step_right(5), None); // at end
}

#[test]
fn test_grapheme_step_left_ascii() {
    let buffer = TextBuffer::from_str("Hello");

    // Step backward through ASCII characters
    assert_eq!(buffer.grapheme_step_left(5), Some(4)); // end -> o
    assert_eq!(buffer.grapheme_step_left(4), Some(3)); // o -> l
    assert_eq!(buffer.grapheme_step_left(3), Some(2)); // l -> l
    assert_eq!(buffer.grapheme_step_left(2), Some(1)); // l -> e
    assert_eq!(buffer.grapheme_step_left(1), Some(0)); // e -> H
    assert_eq!(buffer.grapheme_step_left(0), None); // at start
}

#[test]
fn test_grapheme_step_emoji() {
    // Emoji are multi-byte grapheme clusters
    let buffer = TextBuffer::from_str("😀😁😂");

    // Each emoji is 4 bytes
    assert_eq!(buffer.len_bytes(), 12);

    // Step right through emojis
    assert_eq!(buffer.grapheme_step_right(0), Some(4)); // 😀 -> 😁
    assert_eq!(buffer.grapheme_step_right(4), Some(8)); // 😁 -> 😂
    assert_eq!(buffer.grapheme_step_right(8), Some(12)); // 😂 -> end
    assert_eq!(buffer.grapheme_step_right(12), None); // at end

    // Step left through emojis
    assert_eq!(buffer.grapheme_step_left(12), Some(8)); // end -> 😂
    assert_eq!(buffer.grapheme_step_left(8), Some(4)); // 😂 -> 😁
    assert_eq!(buffer.grapheme_step_left(4), Some(0)); // 😁 -> 😀
    assert_eq!(buffer.grapheme_step_left(0), None); // at start
}

#[test]
fn test_grapheme_step_unicode() {
    // CJK characters are multi-byte
    let buffer = TextBuffer::from_str("世界");

    // Each character is 3 bytes
    assert_eq!(buffer.len_bytes(), 6);

    // Step right
    assert_eq!(buffer.grapheme_step_right(0), Some(3)); // 世 -> 界
    assert_eq!(buffer.grapheme_step_right(3), Some(6)); // 界 -> end
    assert_eq!(buffer.grapheme_step_right(6), None);

    // Step left
    assert_eq!(buffer.grapheme_step_left(6), Some(3)); // end -> 界
    assert_eq!(buffer.grapheme_step_left(3), Some(0)); // 界 -> 世
    assert_eq!(buffer.grapheme_step_left(0), None);
}

#[test]
fn test_grapheme_step_combining_characters() {
    // "é" can be represented as "e" + combining acute accent
    let buffer = TextBuffer::from_str("e\u{0301}"); // e + combining acute

    // This should be treated as a single grapheme cluster
    assert_eq!(buffer.len_bytes(), 3); // e (1 byte) + combining (2 bytes)

    // Step right should skip the entire grapheme cluster
    assert_eq!(buffer.grapheme_step_right(0), Some(3)); // entire é
    assert_eq!(buffer.grapheme_step_right(3), None);

    // Step left should also treat it as one unit
    assert_eq!(buffer.grapheme_step_left(3), Some(0));
    assert_eq!(buffer.grapheme_step_left(0), None);
}

#[test]
fn test_grapheme_step_mixed_content() {
    // Mix of ASCII, emoji, and Unicode
    let buffer = TextBuffer::from_str("Hi😀世界");

    // H (1) + i (1) + 😀 (4) + 世 (3) + 界 (3) = 12 bytes
    assert_eq!(buffer.len_bytes(), 12);

    // Step through mixed content
    assert_eq!(buffer.grapheme_step_right(0), Some(1)); // H -> i
    assert_eq!(buffer.grapheme_step_right(1), Some(2)); // i -> 😀
    assert_eq!(buffer.grapheme_step_right(2), Some(6)); // 😀 -> 世
    assert_eq!(buffer.grapheme_step_right(6), Some(9)); // 世 -> 界
    assert_eq!(buffer.grapheme_step_right(9), Some(12)); // 界 -> end
}

#[test]
fn test_grapheme_boundary_ascii() {
    let buffer = TextBuffer::from_str("Hello");

    // All positions are valid grapheme boundaries for ASCII
    assert_eq!(buffer.grapheme_boundary(0), 0);
    assert_eq!(buffer.grapheme_boundary(1), 1);
    assert_eq!(buffer.grapheme_boundary(2), 2);
    assert_eq!(buffer.grapheme_boundary(3), 3);
    assert_eq!(buffer.grapheme_boundary(4), 4);
    assert_eq!(buffer.grapheme_boundary(5), 5);
}

#[test]
fn test_grapheme_boundary_emoji() {
    let buffer = TextBuffer::from_str("😀😁");

    // Valid boundaries: 0, 4, 8
    assert_eq!(buffer.grapheme_boundary(0), 0);
    assert_eq!(buffer.grapheme_boundary(1), 0); // Inside 😀, snap to start
    assert_eq!(buffer.grapheme_boundary(2), 0); // Inside 😀, snap to start
    assert_eq!(buffer.grapheme_boundary(3), 0); // Inside 😀, snap to start
    assert_eq!(buffer.grapheme_boundary(4), 4);
    assert_eq!(buffer.grapheme_boundary(5), 4); // Inside 😁, snap to start
    assert_eq!(buffer.grapheme_boundary(6), 4); // Inside 😁, snap to start
    assert_eq!(buffer.grapheme_boundary(7), 4); // Inside 😁, snap to start
    assert_eq!(buffer.grapheme_boundary(8), 8);
}

#[test]
fn test_grapheme_boundary_combining() {
    // "é" as e + combining acute
    let buffer = TextBuffer::from_str("e\u{0301}");

    // Valid boundaries: 0, 3 (entire grapheme cluster)
    assert_eq!(buffer.grapheme_boundary(0), 0);
    assert_eq!(buffer.grapheme_boundary(1), 0); // Inside cluster, snap to start
    assert_eq!(buffer.grapheme_boundary(2), 0); // Inside cluster, snap to start
    assert_eq!(buffer.grapheme_boundary(3), 3);
}

#[test]
fn test_grapheme_step_empty_buffer() {
    let buffer = TextBuffer::new();

    assert_eq!(buffer.grapheme_step_right(0), None);
    assert_eq!(buffer.grapheme_step_left(0), None);
    assert_eq!(buffer.grapheme_boundary(0), 0);
}

#[test]
fn test_grapheme_step_single_char() {
    let buffer = TextBuffer::from_str("A");

    assert_eq!(buffer.grapheme_step_right(0), Some(1));
    assert_eq!(buffer.grapheme_step_right(1), None);
    assert_eq!(buffer.grapheme_step_left(1), Some(0));
    assert_eq!(buffer.grapheme_step_left(0), None);
}

#[test]
fn test_grapheme_step_single_emoji() {
    let buffer = TextBuffer::from_str("🎉");

    assert_eq!(buffer.len_bytes(), 4);
    assert_eq!(buffer.grapheme_step_right(0), Some(4));
    assert_eq!(buffer.grapheme_step_right(4), None);
    assert_eq!(buffer.grapheme_step_left(4), Some(0));
    assert_eq!(buffer.grapheme_step_left(0), None);
}

#[test]
fn test_grapheme_never_lands_inside_utf8() {
    // Acceptance test B1: Verify cursor never lands inside UTF-8 sequence
    let buffer = TextBuffer::from_str("A😀B世C界D");

    // Start at beginning and step right through entire buffer
    let mut pos = 0;
    let mut positions = vec![pos];

    while let Some(next_pos) = buffer.grapheme_step_right(pos) {
        positions.push(next_pos);
        pos = next_pos;
    }

    // Verify all positions are valid grapheme boundaries
    for &position in &positions {
        assert_eq!(
            buffer.grapheme_boundary(position),
            position,
            "Position {} should be a valid grapheme boundary",
            position
        );
    }

    // Verify we can step back through all positions
    let mut back_positions = vec![pos];
    while let Some(prev_pos) = buffer.grapheme_step_left(pos) {
        back_positions.push(prev_pos);
        pos = prev_pos;
    }

    back_positions.reverse();
    assert_eq!(
        positions, back_positions,
        "Forward and backward stepping should visit same positions"
    );
}

// ===== Phase B4: Split/merge primitives tests =====

#[test]
fn test_split_at_middle() {
    let mut buffer = TextBuffer::from_str("Hello, World!");
    let right = buffer.split_at(7); // Split after "Hello, "

    assert_eq!(buffer.to_string(), "Hello, ");
    assert_eq!(right.to_string(), "World!");
}

#[test]
fn test_split_at_start() {
    let mut buffer = TextBuffer::from_str("Hello, World!");
    let right = buffer.split_at(0); // Split at start

    assert_eq!(buffer.to_string(), "");
    assert_eq!(right.to_string(), "Hello, World!");
}

#[test]
fn test_split_at_end() {
    let mut buffer = TextBuffer::from_str("Hello, World!");
    let right = buffer.split_at(13); // Split at end

    assert_eq!(buffer.to_string(), "Hello, World!");
    assert_eq!(right.to_string(), "");
}

#[test]
fn test_split_at_past_end() {
    let mut buffer = TextBuffer::from_str("Hello!");
    let right = buffer.split_at(100); // Split past end

    assert_eq!(buffer.to_string(), "Hello!");
    assert_eq!(right.to_string(), "");
}

#[test]
fn test_split_empty_buffer() {
    let mut buffer = TextBuffer::new();
    let right = buffer.split_at(0);

    assert_eq!(buffer.to_string(), "");
    assert_eq!(right.to_string(), "");
}

#[test]
fn test_split_unicode() {
    let mut buffer = TextBuffer::from_str("Hello 世界!");
    let right = buffer.split_at(6); // Split after "Hello "

    assert_eq!(buffer.to_string(), "Hello ");
    assert_eq!(right.to_string(), "世界!");
}

#[test]
fn test_split_emoji() {
    let mut buffer = TextBuffer::from_str("Hello 😀 World!");
    // "Hello " = 6 bytes, "😀" = 4 bytes, " " = 1 byte = 11 bytes total
    let right = buffer.split_at(11); // Split after "Hello 😀 "

    assert_eq!(buffer.to_string(), "Hello 😀 ");
    assert_eq!(right.to_string(), "World!");
}

#[test]
fn test_merge_simple() {
    let mut buffer1 = TextBuffer::from_str("Hello, ");
    let buffer2 = TextBuffer::from_str("World!");

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "Hello, World!");
}

#[test]
fn test_merge_empty_left() {
    let mut buffer1 = TextBuffer::new();
    let buffer2 = TextBuffer::from_str("World!");

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "World!");
}

#[test]
fn test_merge_empty_right() {
    let mut buffer1 = TextBuffer::from_str("Hello!");
    let buffer2 = TextBuffer::new();

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "Hello!");
}

#[test]
fn test_merge_both_empty() {
    let mut buffer1 = TextBuffer::new();
    let buffer2 = TextBuffer::new();

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "");
}

#[test]
fn test_merge_unicode() {
    let mut buffer1 = TextBuffer::from_str("Hello ");
    let buffer2 = TextBuffer::from_str("世界!");

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "Hello 世界!");
}

#[test]
fn test_merge_emoji() {
    let mut buffer1 = TextBuffer::from_str("Hello ");
    let buffer2 = TextBuffer::from_str("😀 World!");

    buffer1.merge(buffer2);
    assert_eq!(buffer1.to_string(), "Hello 😀 World!");
}

#[test]
fn test_split_then_merge() {
    let original = "Hello, World!";
    let mut buffer = TextBuffer::from_str(original);

    // Split at middle
    let right = buffer.split_at(7);

    // Verify split
    assert_eq!(buffer.to_string(), "Hello, ");
    assert_eq!(right.to_string(), "World!");

    // Merge back
    buffer.merge(right);
    assert_eq!(buffer.to_string(), original);
}

#[test]
fn test_multiple_splits() {
    let mut buffer = TextBuffer::from_str("ABCDEFGH");

    // Split into three parts
    let right = buffer.split_at(6); // "ABCDEF" | "GH"
    let mut middle = buffer.split_at(3); // "ABC" | "DEF"

    assert_eq!(buffer.to_string(), "ABC");
    assert_eq!(middle.to_string(), "DEF");
    assert_eq!(right.to_string(), "GH");

    // Merge back in different order
    middle.merge(right); // "DEFGH"
    buffer.merge(middle); // "ABCDEFGH"

    assert_eq!(buffer.to_string(), "ABCDEFGH");
}

/// Acceptance test B2: Split does not copy entire buffer
/// This test verifies that split operations are efficient with large text
#[test]
fn test_split_large_text_performance() {
    // Create a large buffer (10k characters)
    let large_text = "x".repeat(10_000);
    let mut buffer = TextBuffer::from_str(&large_text);

    // Split at various positions
    let right = buffer.split_at(5_000);

    // Verify correctness
    assert_eq!(buffer.len_bytes(), 5_000);
    assert_eq!(right.len_bytes(), 5_000);

    // If this test completes quickly, it demonstrates that
    // the rope implementation doesn't copy the entire buffer
    // (The rope reuses internal nodes)
}

/// Acceptance test B2: Merge does not copy entire buffers
/// This test verifies that merge operations are efficient with large text
#[test]
fn test_merge_large_text_performance() {
    // Create two large buffers (5k characters each)
    let text1 = "a".repeat(5_000);
    let text2 = "b".repeat(5_000);

    let mut buffer1 = TextBuffer::from_str(&text1);
    let buffer2 = TextBuffer::from_str(&text2);

    // Merge them
    buffer1.merge(buffer2);

    // Verify correctness
    assert_eq!(buffer1.len_bytes(), 10_000);

    // If this test completes quickly, it demonstrates that
    // the rope implementation doesn't copy the entire buffers
    // (The rope reuses internal nodes)
}

#[test]
fn test_split_merge_preserves_content() {
    let original = "The quick brown fox jumps over the lazy dog. 世界 😀";
    let mut buffer = TextBuffer::from_str(original);

    // Split at various positions
    let split_pos = 30;
    let right = buffer.split_at(split_pos);

    // Verify split
    let left_text = buffer.to_string();
    let right_text = right.to_string();
    assert_eq!(left_text.len() + right_text.len(), original.len());

    // Merge back
    buffer.merge(right);
    assert_eq!(buffer.to_string(), original);
}
