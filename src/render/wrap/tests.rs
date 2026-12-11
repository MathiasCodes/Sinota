use super::*;
use crate::core::config::LinkSchemeTable;
use crate::core::format::{build_display_mapping, parse_block_format};

#[test]
fn test_wrapped_row_creation() {
    let row = WrappedRow::new(0, 10);
    assert_eq!(row.start_byte, 0);
    assert_eq!(row.end_byte, 10);
}

#[test]
fn test_wrap_basic_breaks_on_width() {
    // Word-aware wrapping: breaks at word boundaries
    let text = "hello world";
    let wrapped = wrap_text(text, 5);

    // With word-aware wrapping:
    // - "hello" fits on line 1 (width 5)
    // - " world" doesn't fit, so we break before the space
    // - "world" goes on line 2 (width 5)
    assert_eq!(
        wrapped,
        vec![
            WrappedRow::new(0, 5),  // "hello"
            WrappedRow::new(6, 11), // "world" (space skipped)
        ]
    );
}

#[test]
fn test_wrap_handles_unicode_width() {
    // Word-aware wrapping treats emojis as a single "word"
    let text = "😃😃a";
    let wrapped = wrap_text(text, 3); // emoji width=2

    // With word-aware wrapping:
    // - "😃😃a" is treated as one word (no whitespace)
    // - Width is 5 (2+2+1), exceeds limit of 3
    // - Falls back to grapheme-based breaking
    // - First emoji (width 2) fits alone
    // - Second emoji (width 2) + 'a' (width 1) = width 3, fits together!
    assert_eq!(
        wrapped,
        vec![
            WrappedRow::new(0, "😃".len()),          // first emoji (width 2)
            WrappedRow::new("😃".len(), text.len())  // second emoji + 'a' (width 3)
        ]
    );
}

#[test]
fn test_wrap_respects_newlines() {
    let text = "line1\nline2";
    let wrapped = wrap_text(text, 80);

    assert_eq!(
        wrapped,
        vec![
            WrappedRow::new(0, 5),  // "line1"
            WrappedRow::new(6, 11), // "line2"
        ]
    );
}

#[test]
fn wrapped_block_handles_whitespace_prefixed_line_after_hard_break_at_width_one() {
    let text = "\n a";
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 1, RenderMode::FocusedRaw, text, None).unwrap();

    assert_eq!(
        wrapped.rows,
        vec![
            WrappedRow::new(0, 0),
            WrappedRow::new(1, 1),
            WrappedRow::new(2, 3),
        ]
    );
    assert_eq!(
        &text[wrapped.rows[2].start_byte..wrapped.rows[2].end_byte],
        "a"
    );
}

#[test]
fn wrapped_row_validation_rejects_malformed_ranges() {
    let cases = [
        ("abc", vec![WrappedRow::new(2, 1)], "inverted range"),
        ("abc", vec![WrappedRow::new(0, 4)], "exceeds text length"),
        ("é", vec![WrappedRow::new(0, 1)], "not on UTF-8 boundaries"),
        (
            "abc",
            vec![WrappedRow::new(0, 2), WrappedRow::new(1, 3)],
            "non-monotonic",
        ),
    ];

    for (text, rows, expected_reason) in cases {
        let error = validate_wrapped_rows(BlockId::new(), 7, text, &rows)
            .expect_err("range should be rejected");
        assert_eq!(error.revision, 7);
        assert!(
            error.reason.contains(expected_reason),
            "unexpected reason: {}",
            error.reason
        );
    }
}

#[test]
fn byte_offset_to_visual_pos_handles_newline_boundary() {
    // Offset pointing at the '\n' byte should map to the preceding row, not panic
    let text = "line1\nline2";
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 80, RenderMode::FocusedRaw, text, None).unwrap();

    let (line, x) = wrapped.byte_offset_to_visual_pos(5).unwrap(); // '\n' at index 5
    assert_eq!(line, 0);
    assert_eq!(x, 5); // cursor at end of first line
}

#[test]
fn byte_offset_prefers_next_row_at_wrap_boundary() {
    // Soft wrap boundary should map to the next visual row (column 0)
    let text = "abcdefghijabcdefghijabcdefghij"; // 30 chars
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 10, RenderMode::FocusedRaw, text, None).unwrap();

    // Offset exactly at the wrap split (byte 10) should land on line 1, col 0
    let (line, x) = wrapped.byte_offset_to_visual_pos(10).unwrap();
    assert_eq!((line, x), (1, 0));
}

#[test]
fn test_wrap_empty_text_yields_single_row() {
    let wrapped = wrap_text("", 10);
    assert_eq!(wrapped, vec![WrappedRow::new(0, 0)]);
}

#[test]
fn test_mapping_roundtrip_basic() {
    // Word-aware wrapping: "hello world" at width 5 wraps as:
    // Row 0: bytes 0-5 ("hello")
    // Row 1: bytes 6-11 ("world")
    // The space at byte 5 is at the end of row 0, but row 1 starts at byte 6
    let text = "hello world";
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 5, RenderMode::FocusedRaw, text, None).unwrap();

    // Test non-whitespace offsets for perfect roundtrip
    for offset in [0, 1, 6, 10, text.len()] {
        let (line, x) = wrapped.byte_offset_to_visual_pos(offset).unwrap();
        let back = wrapped.visual_pos_to_byte_offset(line, x).unwrap();
        assert_eq!(back, offset, "Roundtrip failed for offset {}", offset);
    }

    // Test the space offset (byte 5) - it's at row.end_byte of row 0
    // According to byte_offset_to_visual_pos logic, offset at row.end_byte
    // prefers the next row (soft wrap boundary), so it maps to (1, 0)
    let (line, x) = wrapped.byte_offset_to_visual_pos(5).unwrap();
    assert_eq!((line, x), (1, 0)); // Start of next row (soft wrap boundary)
    // Mapping back from (1, 0) gives us offset 6 (start of "world")
    let back = wrapped.visual_pos_to_byte_offset(line, x).unwrap();
    assert_eq!(back, 6);
}

#[test]
fn test_mapping_roundtrip_unicode() {
    let text = "😃😃a";
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 3, RenderMode::FocusedRaw, text, None).unwrap();

    for offset in [0, "😃".len(), "😃😃".len(), text.len()] {
        let (line, x) = wrapped.byte_offset_to_visual_pos(offset).unwrap();
        let back = wrapped.visual_pos_to_byte_offset(line, x).unwrap();
        assert_eq!(back, offset);
    }
}

#[test]
fn test_mapping_snaps_to_row_end_when_x_beyond_width() {
    let text = "hello";
    let wrapped =
        WrappedBlock::from_text(BlockId::new(), 1, 5, RenderMode::FocusedRaw, text, None).unwrap();

    // x larger than row width should snap to end of row
    let offset = wrapped.visual_pos_to_byte_offset(0, 10).unwrap();
    assert_eq!(offset, text.len());
}

#[test]
fn test_wrap_cache() {
    let mut cache = WrapCache::new();
    let block_id = BlockId::new();

    let wrapped =
        WrappedBlock::from_text(block_id, 1, 80, RenderMode::FocusedRaw, "hello", None).unwrap();
    cache.insert(wrapped);

    assert!(cache.get(block_id, 80, 1, RenderMode::FocusedRaw).is_some());
    assert!(cache.get(block_id, 80, 2, RenderMode::FocusedRaw).is_none()); // Different revision
    assert!(
        cache
            .get(block_id, 100, 1, RenderMode::FocusedRaw)
            .is_none()
    ); // Different width
}

#[test]
fn wrap_cache_keeps_text_variants_apart_under_one_key() {
    use crate::core::cache::RenderTextVariant::{Source, TaskCockpit, TaskCockpitCompact};

    let mut cache = WrapCache::new();
    let block_id = BlockId::new();
    let mode = RenderMode::NonFocusedDisplay;
    let wrap = |text| WrappedBlock::from_text(block_id, 1, 80, mode, text, None).unwrap();

    cache.insert_with_freshness(wrap("TODO task\ndue:: 2026-10-27"), 0, Source);
    assert!(
        cache
            .get_with_freshness(block_id, 80, 1, mode, 0, TaskCockpit)
            .is_none()
    );
    cache.insert_with_freshness(wrap("task"), 0, TaskCockpit);

    let text_of = |cache: &WrapCache, variant| {
        cache
            .get_with_freshness(block_id, 80, 1, mode, 0, variant)
            .map(|wrapped| wrapped.text.clone())
    };
    assert_eq!(
        text_of(&cache, Source).as_deref(),
        Some("TODO task\ndue:: 2026-10-27")
    );
    assert_eq!(text_of(&cache, TaskCockpit).as_deref(), Some("task"));
    assert_eq!(text_of(&cache, TaskCockpitCompact), None);
    cache.insert_with_freshness(wrap("TODO task"), 0, TaskCockpitCompact);
    assert_eq!(
        text_of(&cache, TaskCockpitCompact).as_deref(),
        Some("TODO task")
    );
    assert_eq!(text_of(&cache, TaskCockpit).as_deref(), Some("task"));
    assert!(cache.get(block_id, 80, 1, mode).is_some());

    cache.invalidate_block(block_id);
    assert_eq!(text_of(&cache, Source), None);
    assert_eq!(text_of(&cache, TaskCockpit), None);
    assert_eq!(text_of(&cache, TaskCockpitCompact), None);
}

#[test]
fn test_cache_invalidation() {
    let mut cache = WrapCache::new();
    let block_id = BlockId::new();

    cache.insert(
        WrappedBlock::from_text(block_id, 1, 80, RenderMode::FocusedRaw, "abc", None).unwrap(),
    );
    cache.insert(
        WrappedBlock::from_text(block_id, 2, 80, RenderMode::FocusedRaw, "def", None).unwrap(),
    );

    assert!(cache.get(block_id, 80, 1, RenderMode::FocusedRaw).is_some());
    assert!(cache.get(block_id, 80, 2, RenderMode::FocusedRaw).is_some());

    cache.invalidate_block(block_id);
    assert!(cache.get(block_id, 80, 1, RenderMode::FocusedRaw).is_none());
    assert!(cache.get(block_id, 80, 2, RenderMode::FocusedRaw).is_none());
}

#[test]
fn test_cache_invalidate_width_change_preserves_existing_width_entries() {
    let mut cache = WrapCache::new();
    let block_id = BlockId::new();

    let wrapped =
        WrappedBlock::from_text(block_id, 1, 80, RenderMode::FocusedRaw, "hello", None).unwrap();
    cache.insert(wrapped);

    assert!(cache.get(block_id, 80, 1, RenderMode::FocusedRaw).is_some());

    cache.invalidate_width_change();

    assert!(cache.get(block_id, 80, 1, RenderMode::FocusedRaw).is_some());
}

#[test]
fn test_resize_recomputes_wrap_and_keeps_byte_offset_valid() {
    let text = "hello world";
    let block_id = BlockId::new();

    // Initial wrap at width 5
    let wrapped_w5 =
        WrappedBlock::from_text(block_id, 1, 5, RenderMode::FocusedRaw, text, None).unwrap();
    let offset = 6; // byte offset at 'w'
    let (line_w5, x_w5) = wrapped_w5.byte_offset_to_visual_pos(offset).unwrap();

    // Simulate resize: invalidate cache and rewrap at width 3
    let wrapped_w3 =
        WrappedBlock::from_text(block_id, 1, 3, RenderMode::FocusedRaw, text, None).unwrap();
    let (line_w3, x_w3) = wrapped_w3.byte_offset_to_visual_pos(offset).unwrap();

    // Byte offset is unchanged and still round-trips after resize
    let back_w3 = wrapped_w3.visual_pos_to_byte_offset(line_w3, x_w3).unwrap();

    assert_eq!(offset, back_w3);

    // Visual position changed due to narrower width
    assert_ne!((line_w5, x_w5), (line_w3, x_w3));
}

#[test]
fn test_wrap_width_minimum_enforced() {
    // wrap_width=0 should behave like width=1 to avoid division by zero behavior
    let text = "abc";
    let rows = wrap_text(text, 0);

    // With width=1, each grapheme becomes a row
    assert_eq!(
        rows,
        vec![
            WrappedRow::new(0, 1),
            WrappedRow::new(1, 2),
            WrappedRow::new(2, 3)
        ]
    );
}

#[test]
fn test_apply_invalidations_block() {
    use crate::core::commands::{Invalidation, InvalidationSet};

    let mut cache = WrapCache::new();
    let block1 = BlockId::new();
    let block2 = BlockId::new();

    cache.insert(WrappedBlock::new(block1, 1, 80, RenderMode::FocusedRaw));
    cache.insert(WrappedBlock::new(block2, 1, 80, RenderMode::FocusedRaw));

    // Invalidate only block1
    let mut inv_set = InvalidationSet::new();
    inv_set.add(Invalidation::Block(block1));

    let count = cache.apply_invalidations(&inv_set);
    assert_eq!(count, 1);

    // block1 should be invalidated, block2 should remain
    assert!(cache.get(block1, 80, 1, RenderMode::FocusedRaw).is_none());
    assert!(cache.get(block2, 80, 1, RenderMode::FocusedRaw).is_some());
}

#[test]
fn test_apply_invalidations_viewport_clears_all() {
    use crate::core::commands::InvalidationSet;

    let mut cache = WrapCache::new();
    let block1 = BlockId::new();
    let block2 = BlockId::new();

    cache.insert(WrappedBlock::new(block1, 1, 80, RenderMode::FocusedRaw));
    cache.insert(WrappedBlock::new(block2, 1, 80, RenderMode::FocusedRaw));

    // Viewport invalidation clears all
    let mut inv_set = InvalidationSet::new();
    inv_set.add_viewport();

    let count = cache.apply_invalidations(&inv_set);
    assert_eq!(count, 1);

    // Both should be invalidated
    assert!(cache.get(block1, 80, 1, RenderMode::FocusedRaw).is_none());
    assert!(cache.get(block2, 80, 1, RenderMode::FocusedRaw).is_none());
}

#[test]
fn test_apply_invalidations_layout_preserves_cached_width_entries() {
    use crate::core::commands::InvalidationSet;

    let mut cache = WrapCache::new();
    let block1 = BlockId::new();

    cache.insert(WrappedBlock::new(block1, 1, 80, RenderMode::FocusedRaw));

    // Layout invalidation keeps width-keyed entries for potential reuse
    let mut inv_set = InvalidationSet::new();
    inv_set.add_layout();

    let count = cache.apply_invalidations(&inv_set);
    assert_eq!(count, 1);

    assert!(cache.get(block1, 80, 1, RenderMode::FocusedRaw).is_some());
}

#[test]
fn wrap_cache_capacity_is_bounded() {
    let mut cache = WrapCache::new();

    for i in 0..(MAX_WRAP_CACHE_ENTRIES + 32) {
        let block_id = BlockId::new();
        cache.insert(WrappedBlock::new(
            block_id,
            i as u64,
            80 + (i % 3),
            RenderMode::FocusedRaw,
        ));
    }

    assert_eq!(cache.len(), MAX_WRAP_CACHE_ENTRIES);
}

#[test]
fn test_apply_invalidations_block_and_viewport_clears_all_once_each() {
    use crate::core::commands::{Invalidation, InvalidationSet};

    let mut cache = WrapCache::new();
    let block1 = BlockId::new();
    let block2 = BlockId::new();

    cache.insert(WrappedBlock::new(block1, 1, 80, RenderMode::FocusedRaw));
    cache.insert(WrappedBlock::new(block2, 1, 80, RenderMode::FocusedRaw));

    let mut inv_set = InvalidationSet::new();
    inv_set.add(Invalidation::Block(block1));
    inv_set.add_viewport(); // should clear all

    let count = cache.apply_invalidations(&inv_set);
    assert_eq!(count, 2);

    assert!(cache.get(block1, 80, 1, RenderMode::FocusedRaw).is_none());
    assert!(cache.get(block2, 80, 1, RenderMode::FocusedRaw).is_none());
}

#[test]
fn invalidate_focus_change_only_touches_two_blocks() {
    let mut cache = WrapCache::new();
    let block_prev = BlockId::new();
    let block_new = BlockId::new();
    let block_other = BlockId::new();

    cache.insert(
        WrappedBlock::from_text(block_prev, 1, 80, RenderMode::FocusedRaw, "prev", None).unwrap(),
    );
    cache.insert(
        WrappedBlock::from_text(block_new, 1, 80, RenderMode::FocusedRaw, "new", None).unwrap(),
    );
    cache.insert(
        WrappedBlock::from_text(block_other, 1, 80, RenderMode::FocusedRaw, "other", None).unwrap(),
    );

    cache.invalidate_focus_change(Some(block_prev), Some(block_new));

    assert!(
        cache
            .get(block_prev, 80, 1, RenderMode::FocusedRaw)
            .is_none()
    );
    assert!(
        cache
            .get(block_new, 80, 1, RenderMode::FocusedRaw)
            .is_none()
    );
    assert!(
        cache
            .get(block_other, 80, 1, RenderMode::FocusedRaw)
            .is_some()
    );
}

#[test]
fn focused_raw_has_identity_mapping() {
    let block_id = BlockId::new();
    let wrapped =
        WrappedBlock::from_text(block_id, 1, 10, RenderMode::FocusedRaw, "abc", None).unwrap();
    // identity: raw offset equals display offset
    let (line, x) = wrapped.byte_offset_to_visual_pos(2).unwrap();
    assert_eq!((line, x), (0, 2));
    let back = wrapped.visual_pos_to_byte_offset(line, x).unwrap();
    assert_eq!(back, 2);
    assert!(wrapped.display_mapping.is_none());
}

#[test]
fn render_mode_separates_cache_entries() {
    let mut cache = WrapCache::new();
    let block_id = BlockId::new();

    let focused =
        WrappedBlock::from_text(block_id, 1, 10, RenderMode::FocusedRaw, "**bold**", None).unwrap();
    cache.insert(focused);

    // Non-focused entry should be a miss until inserted
    assert!(
        cache
            .get(block_id, 10, 1, RenderMode::NonFocusedDisplay)
            .is_none()
    );

    let parsed = crate::core::format::parse_block_format(
        block_id,
        1,
        "**bold**",
        &LinkSchemeTable::default(),
    );
    let mapping = build_display_mapping("**bold**", &parsed, None, false);
    let non_focused = WrappedBlock::from_text(
        block_id,
        1,
        10,
        RenderMode::NonFocusedDisplay,
        &mapping.display_text.clone(),
        Some(mapping),
    )
    .unwrap();
    cache.insert(non_focused);

    assert!(cache.get(block_id, 10, 1, RenderMode::FocusedRaw).is_some());
    assert!(
        cache
            .get(block_id, 10, 1, RenderMode::NonFocusedDisplay)
            .is_some()
    );
}

#[test]
fn non_focused_mapping_roundtrip() {
    let block_id = BlockId::new();
    let raw = "**bold**";
    let parsed = parse_block_format(block_id, 1, raw, &LinkSchemeTable::default());
    let mapping = build_display_mapping(raw, &parsed, None, false);
    let wrapped = WrappedBlock::from_text(
        block_id,
        1,
        10,
        RenderMode::NonFocusedDisplay,
        &mapping.display_text.clone(),
        Some(mapping),
    )
    .unwrap();

    // raw offset at 'b' (index 2) should map to display x=0
    let (line, x) = wrapped.byte_offset_to_visual_pos(2).unwrap();
    assert_eq!((line, x), (0, 0));

    // display pos x=3 should map back to raw offset 5 ('d')
    let raw_back = wrapped.visual_pos_to_byte_offset(0, 3).unwrap();
    assert_eq!(raw_back, 5);
}

#[test]
fn wrap_uses_display_text_for_non_focused() {
    let block_id = BlockId::new();
    let raw = "**abcd**";
    let parsed = parse_block_format(block_id, 1, raw, &LinkSchemeTable::default());
    let mapping = build_display_mapping(raw, &parsed, None, false);

    // Wrap width 3 should wrap display text "abcd" into 2 rows, not 3 rows based on raw len
    let wrapped = WrappedBlock::from_text(
        block_id,
        1,
        3,
        RenderMode::NonFocusedDisplay,
        &mapping.display_text.clone(),
        Some(mapping),
    )
    .unwrap();

    assert_eq!(wrapped.rows.len(), 2);
    // Focused (raw) would still wrap, but row widths are derived from display text
    let first_row_text = &wrapped.text[wrapped.rows[0].start_byte..wrapped.rows[0].end_byte];
    assert_eq!(first_row_text, "abc");
}

// ========================================================================
// WLB-1: Word Boundary Detection Helpers Tests
// ========================================================================

#[test]
fn test_is_cjk_char_chinese() {
    // CJK Unified Ideographs
    assert!(is_cjk_char('中')); // U+4E2D
    assert!(is_cjk_char('文')); // U+6587
    assert!(is_cjk_char('测')); // U+6D4B
    assert!(is_cjk_char('试')); // U+8BD5
}

#[test]
fn test_is_cjk_char_japanese_hiragana() {
    // Hiragana
    assert!(is_cjk_char('あ')); // U+3042
    assert!(is_cjk_char('い')); // U+3044
    assert!(is_cjk_char('う')); // U+3046
    assert!(is_cjk_char('ん')); // U+3093
}

#[test]
fn test_is_cjk_char_japanese_katakana() {
    // Katakana
    assert!(is_cjk_char('ア')); // U+30A2
    assert!(is_cjk_char('イ')); // U+30A4
    assert!(is_cjk_char('ウ')); // U+30A6
    assert!(is_cjk_char('ン')); // U+30F3
}

#[test]
fn test_is_cjk_char_korean() {
    // Hangul Syllables
    assert!(is_cjk_char('가')); // U+AC00
    assert!(is_cjk_char('나')); // U+B098
    assert!(is_cjk_char('다')); // U+B2E4
    assert!(is_cjk_char('한')); // U+D55C
}

#[test]
fn test_is_cjk_char_non_cjk() {
    // Latin characters
    assert!(!is_cjk_char('a'));
    assert!(!is_cjk_char('Z'));
    assert!(!is_cjk_char('0'));
    assert!(!is_cjk_char('9'));

    // Punctuation
    assert!(!is_cjk_char('.'));
    assert!(!is_cjk_char(','));
    assert!(!is_cjk_char('!'));
    assert!(!is_cjk_char('?'));

    // Whitespace
    assert!(!is_cjk_char(' '));
    assert!(!is_cjk_char('\t'));
    assert!(!is_cjk_char('\n'));

    // Special characters
    assert!(!is_cjk_char('@'));
    assert!(!is_cjk_char('#'));
    assert!(!is_cjk_char('$'));
}

#[test]
fn test_is_non_breaking_space_nbsp() {
    // Non-breaking space (NBSP)
    assert!(is_non_breaking_space('\u{00A0}'));
}

#[test]
fn test_is_non_breaking_space_nnbsp() {
    // Narrow no-break space (NNBSP)
    assert!(is_non_breaking_space('\u{202F}'));
}

#[test]
fn test_is_non_breaking_space_wj() {
    // Word joiner (WJ)
    assert!(is_non_breaking_space('\u{2060}'));
}

#[test]
fn test_is_non_breaking_space_regular_space() {
    // Regular space is NOT a non-breaking space
    assert!(!is_non_breaking_space(' '));
    assert!(!is_non_breaking_space('\t'));
    assert!(!is_non_breaking_space('\n'));
}

#[test]
fn test_is_non_breaking_space_other_chars() {
    // Other characters are NOT non-breaking spaces
    assert!(!is_non_breaking_space('a'));
    assert!(!is_non_breaking_space('Z'));
    assert!(!is_non_breaking_space('0'));
    assert!(!is_non_breaking_space('.'));
    assert!(!is_non_breaking_space('中'));
}

// ========================================================================
// WLB-2: Trailing Whitespace Handling Tests
// ========================================================================

#[test]
fn test_skip_trailing_whitespace_no_whitespace() {
    let text = "hello";
    assert_eq!(skip_trailing_whitespace(text, 0), 0);
    assert_eq!(skip_trailing_whitespace(text, 2), 2);
    assert_eq!(skip_trailing_whitespace(text, 5), 5);
}

#[test]
fn test_skip_trailing_whitespace_single_space() {
    let text = "hello world";
    assert_eq!(skip_trailing_whitespace(text, 5), 6); // Skip space after "hello"
}

#[test]
fn test_skip_trailing_whitespace_multiple_spaces() {
    let text = "hello   world";
    assert_eq!(skip_trailing_whitespace(text, 5), 8); // Skip 3 spaces
}

#[test]
fn test_skip_trailing_whitespace_mixed_whitespace() {
    let text = "hello \t\n world";
    assert_eq!(skip_trailing_whitespace(text, 5), 9); // Skip space, tab, newline
}

#[test]
fn test_skip_trailing_whitespace_at_end() {
    let text = "hello   ";
    assert_eq!(skip_trailing_whitespace(text, 5), 8); // Skip to end
}

#[test]
fn test_skip_trailing_whitespace_non_breaking_space() {
    let text = "hello\u{00A0}world"; // NBSP between hello and world
    assert_eq!(skip_trailing_whitespace(text, 5), 5); // Don't skip NBSP
}

#[test]
fn test_skip_trailing_whitespace_mixed_with_nbsp() {
    let text = "hello  \u{00A0}world"; // 2 spaces + NBSP
    assert_eq!(skip_trailing_whitespace(text, 5), 7); // Skip 2 spaces, stop at NBSP
}

#[test]
fn test_skip_leading_whitespace_no_whitespace() {
    let text = "hello";
    assert_eq!(skip_leading_whitespace(text, 5, 0), 5);
    assert_eq!(skip_leading_whitespace(text, 3, 0), 3);
    assert_eq!(skip_leading_whitespace(text, 0, 0), 0);
}

#[test]
fn test_skip_leading_whitespace_single_space() {
    let text = "hello world";
    assert_eq!(skip_leading_whitespace(text, 6, 0), 5); // Skip space before "world"
}

#[test]
fn test_skip_leading_whitespace_multiple_spaces() {
    let text = "hello   world";
    assert_eq!(skip_leading_whitespace(text, 8, 0), 5); // Skip 3 spaces back to "hello"
}

#[test]
fn test_skip_leading_whitespace_mixed_whitespace() {
    let text = "hello \t\n world";
    assert_eq!(skip_leading_whitespace(text, 9, 0), 5); // Skip newline, tab, space
    assert_eq!(skip_leading_whitespace(text, 9, 8), 8); // Do not cross logical-line start
}

#[test]
fn test_skip_leading_whitespace_at_start() {
    let text = "   hello";
    assert_eq!(skip_leading_whitespace(text, 3, 0), 0); // Skip to start
}

#[test]
fn test_skip_leading_whitespace_non_breaking_space() {
    let text = "hello\u{00A0}world"; // NBSP between hello and world
    let nbsp_pos = 5 + '\u{00A0}'.len_utf8();
    assert_eq!(skip_leading_whitespace(text, nbsp_pos, 0), nbsp_pos); // Don't skip NBSP
}

#[test]
fn test_skip_leading_whitespace_mixed_with_nbsp() {
    let text = "hello\u{00A0}  world"; // NBSP + 2 spaces
    let after_spaces = 5 + '\u{00A0}'.len_utf8() + 2;
    assert_eq!(
        skip_leading_whitespace(text, after_spaces, 0),
        5 + '\u{00A0}'.len_utf8()
    ); // Skip 2 spaces, stop at NBSP
}

// ========================================================================
// WLB-3: Non-Breaking Space Support Tests
// ========================================================================
//
// Note: These tests verify that non-breaking spaces are NOT treated as
// regular whitespace by the helper functions. Full word-aware wrapping
// with NBSP support will be tested in WLB-5.

#[test]
fn test_nbsp_not_treated_as_whitespace() {
    // Test that NBSP is not skipped by skip_trailing_whitespace
    let text = "hello\u{00A0}world";
    assert_eq!(skip_trailing_whitespace(text, 5), 5); // Don't skip NBSP
}

#[test]
fn test_nnbsp_not_treated_as_whitespace() {
    // Test that NNBSP is not skipped by skip_trailing_whitespace
    let text = "hello\u{202F}world";
    assert_eq!(skip_trailing_whitespace(text, 5), 5); // Don't skip NNBSP
}

#[test]
fn test_word_joiner_not_treated_as_whitespace() {
    // Test that WJ is not skipped by skip_trailing_whitespace
    let text = "hello\u{2060}world";
    assert_eq!(skip_trailing_whitespace(text, 5), 5); // Don't skip WJ
}

#[test]
fn test_nbsp_treated_as_regular_char_in_wrapping() {
    // Test that NBSP is treated as a regular character (width 1) in current wrapping
    // This verifies NBSP doesn't cause breaks like regular spaces would
    let text = "100\u{00A0}km"; // "100 km" with NBSP (width 6)
    let rows = wrap_text(text, 6); // Width 6 (exactly fits)

    // Should be one row (NBSP is just a character, not a break point)
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].start_byte, 0);
    assert_eq!(rows[0].end_byte, text.len());
}

#[test]
fn test_nbsp_wraps_like_regular_char_when_too_long() {
    // Test that NBSP wraps at grapheme boundary when text is too long
    let text = "100\u{00A0}km"; // "100 km" with NBSP (width 6)
    let rows = wrap_text(text, 5); // Width 5 (too narrow)

    // Current grapheme-based wrapping will break at grapheme boundaries
    // NBSP is treated as a regular character
    assert_eq!(rows.len(), 2);

    // First row should fit 5 characters
    let row1_text = &text[rows[0].start_byte..rows[0].end_byte];
    assert_eq!(UnicodeWidthStr::width(row1_text), 5);
}

#[test]
fn test_multiple_nbsp_types_treated_as_chars() {
    // Test all three non-breaking space types are treated as regular characters
    let text = "A\u{00A0}B\u{202F}C\u{2060}D"; // A B C D with different NBSPs (width 7)
    let rows = wrap_text(text, 7); // Width 7 (exactly fits)

    // Should be one row (all NBSPs are just characters)
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].start_byte, 0);
    assert_eq!(rows[0].end_byte, text.len());
}

#[test]
fn test_nbsp_vs_regular_space_in_wrapping() {
    // Compare NBSP vs regular space behavior
    let text_nbsp = "100\u{00A0}km"; // NBSP (width 6)
    let text_space = "100 km"; // Regular space (width 6)

    let rows_nbsp = wrap_text(text_nbsp, 6);
    let rows_space = wrap_text(text_space, 6);

    // Both should fit in one row (width 6)
    assert_eq!(rows_nbsp.len(), 1);
    assert_eq!(rows_space.len(), 1);

    // Both should have same byte length
    assert_eq!(rows_nbsp[0].end_byte, text_nbsp.len());
    assert_eq!(rows_space[0].end_byte, text_space.len());
}

// ========================================================================
// WLB-4: CJK Character Detection Tests
// ========================================================================
//
// Note: These tests verify that CJK characters are correctly identified.
// Full CJK-aware line breaking (breaking between CJK characters) will be
// implemented in WLB-5.

#[test]
fn test_cjk_chinese_text_wrapping() {
    // Test Chinese text wrapping
    let text = "这是中文文本"; // "This is Chinese text" (6 CJK chars, width 12)
    let rows = wrap_text(text, 8); // Width 8 (fits 4 CJK chars)

    // Current grapheme-based wrapping will break at grapheme boundaries
    // Each CJK character is width 2
    assert!(rows.len() >= 2); // Should wrap

    // Verify all characters are recognized as CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch), "Character '{}' should be CJK", ch);
    }
}

#[test]
fn test_cjk_japanese_hiragana_wrapping() {
    // Test Japanese Hiragana text wrapping
    let text = "これはひらがな"; // "This is Hiragana" (7 Hiragana chars, width 14)
    let rows = wrap_text(text, 10); // Width 10 (fits 5 Hiragana chars)

    // Should wrap
    assert!(rows.len() >= 2);

    // Verify all characters are recognized as CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch), "Character '{}' should be CJK", ch);
    }
}

#[test]
fn test_cjk_japanese_katakana_wrapping() {
    // Test Japanese Katakana text wrapping
    let text = "カタカナテキスト"; // "Katakana text" (8 Katakana chars, width 16)
    let rows = wrap_text(text, 10); // Width 10 (fits 5 Katakana chars)

    // Should wrap
    assert!(rows.len() >= 2);

    // Verify all characters are recognized as CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch), "Character '{}' should be CJK", ch);
    }
}

#[test]
fn test_cjk_korean_hangul_wrapping() {
    // Test Korean Hangul text wrapping
    let text = "한글텍스트입니다"; // "This is Hangul text" (8 Hangul chars, width 16)
    let rows = wrap_text(text, 10); // Width 10 (fits 5 Hangul chars)

    // Should wrap
    assert!(rows.len() >= 2);

    // Verify all characters are recognized as CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch), "Character '{}' should be CJK", ch);
    }
}

#[test]
fn test_cjk_mixed_scripts_wrapping() {
    // Test mixed CJK scripts (Chinese + Hiragana + Katakana)
    let text = "中文ひらがなカタカナ"; // Mixed CJK (12 chars, width 24)
    let rows = wrap_text(text, 16); // Width 16 (fits 8 CJK chars)

    // Should wrap
    assert!(rows.len() >= 2);

    // Verify all characters are recognized as CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch), "Character '{}' should be CJK", ch);
    }
}

#[test]
fn test_cjk_latin_mixed_text_wrapping() {
    // Test mixed CJK and Latin text
    let text = "Hello世界World"; // "Hello" + "World" (Chinese) + "World"
    let rows = wrap_text(text, 10); // Width 10

    // Should wrap (total width > 10)
    assert!(rows.len() >= 2);

    // Verify CJK characters are recognized
    assert!(is_cjk_char('世'));
    assert!(is_cjk_char('界'));

    // Verify Latin characters are NOT recognized as CJK
    assert!(!is_cjk_char('H'));
    assert!(!is_cjk_char('e'));
    assert!(!is_cjk_char('W'));
}

#[test]
fn test_cjk_with_punctuation() {
    // Test CJK text with punctuation
    let text = "你好，世界！"; // "Hello, World!" in Chinese with punctuation
    let rows = wrap_text(text, 8); // Width 8

    // Should wrap
    assert!(rows.len() >= 2);

    // Verify CJK characters are recognized
    assert!(is_cjk_char('你'));
    assert!(is_cjk_char('好'));
    assert!(is_cjk_char('世'));
    assert!(is_cjk_char('界'));

    // Verify punctuation is NOT recognized as CJK
    assert!(!is_cjk_char('，')); // Chinese comma
    assert!(!is_cjk_char('！')); // Chinese exclamation mark
}

#[test]
fn test_cjk_all_scripts_coverage() {
    // Test that all CJK scripts are recognized
    let chinese = '中'; // CJK Unified Ideograph
    let hiragana = 'あ'; // Hiragana
    let katakana = 'ア'; // Katakana
    let hangul = '한'; // Hangul Syllable

    assert!(is_cjk_char(chinese), "Chinese character should be CJK");
    assert!(is_cjk_char(hiragana), "Hiragana character should be CJK");
    assert!(is_cjk_char(katakana), "Katakana character should be CJK");
    assert!(is_cjk_char(hangul), "Hangul character should be CJK");
}

#[test]
fn test_cjk_boundary_detection() {
    // Test CJK/Latin boundary detection
    // Verify boundaries between Latin and CJK characters
    assert!(!is_cjk_char('A'));
    assert!(!is_cjk_char('B'));
    assert!(!is_cjk_char('C'));
    assert!(is_cjk_char('中'));
    assert!(is_cjk_char('文'));
    assert!(!is_cjk_char('D'));
    assert!(!is_cjk_char('E'));
    assert!(!is_cjk_char('F'));
}

#[test]
fn test_acceptance_wb5_cjk_wrapping() {
    // Acceptance test WB5 from spec (simplified for current implementation)
    // Text: "这是中文" (4 CJK chars, width 8)
    // Wrap width: 6 (fits 3 CJK chars)
    // Expected: Should wrap (current grapheme-based wrapping)

    let text = "这是中文";
    let rows = wrap_text(text, 6);

    // Should wrap (width 8 > 6)
    assert!(rows.len() >= 2);

    // Verify all characters are CJK
    for ch in text.chars() {
        assert!(is_cjk_char(ch));
    }
}

// ========================================================================
// WLB-5: Word-Aware Wrap Algorithm Acceptance Tests
// ========================================================================
//
// These tests verify the 8 acceptance criteria from spec section 4.2a.9

#[test]
fn test_wb1_word_boundary_breaking() {
    // WB1 — Word Boundary Breaking
    // Given: Text: "hello world test", Wrap width: 10
    // Then: Line 1: "hello", Line 2: "world test", No mid-word breaks

    let text = "hello world test";
    let rows = wrap_text(text, 10);

    assert_eq!(rows.len(), 2);
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "hello");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "world test");
}

#[test]
fn test_wb2_trailing_whitespace_removal() {
    // WB2 — Trailing Whitespace Removal
    // Given: Text: "hello   world" (3 spaces), Wrap width: 6
    // Then: Line 1: "hello" (no trailing spaces), Line 2: "world" (starts at 'w')

    let text = "hello   world";
    let rows = wrap_text(text, 6);

    assert_eq!(rows.len(), 2);
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "hello");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "world");
}

#[test]
fn test_wb3_non_breaking_space() {
    // WB3 — Non-Breaking Space
    // Given: Text: "100\u{00A0}km per hour", Wrap width: 6
    // Then: Line 1: "100 km" (NBSP prevents break), Line 2: "per", Line 3: "hour"

    let text = "100\u{00A0}km per hour";
    let rows = wrap_text(text, 6);

    assert_eq!(rows.len(), 3);
    // First row should contain "100 km" (NBSP displayed as space)
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "100\u{00A0}km");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "per");
    assert_eq!(&text[rows[2].start_byte..rows[2].end_byte], "hour");
}

#[test]
fn test_wb3b_word_joiner_prevents_break_inside_token() {
    // Word joiner (\u{2060}) should behave like NBSP for wrap opportunities.
    let text = "foo\u{2060}bar baz";
    let rows = wrap_text(text, 7);

    assert_eq!(rows.len(), 2);
    assert_eq!(
        &text[rows[0].start_byte..rows[0].end_byte],
        "foo\u{2060}bar"
    );
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "baz");
}

#[test]
fn test_wb4_long_word_fallback() {
    // WB4 — Long Word Fallback
    // Given: Text: "short verylongwordexceedingwidth end", Wrap width: 10
    // Then: Line 1: "short", Line 2: "verylongwo", Line 3: "rdexceedin", Line 4: "gwidth end"

    let text = "short verylongwordexceedingwidth end";
    let rows = wrap_text(text, 10);

    assert_eq!(rows.len(), 4);
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "short");
    // Second row should be grapheme-based break of the long word
    let row2_text = &text[rows[1].start_byte..rows[1].end_byte];
    assert_eq!(UnicodeWidthStr::width(row2_text), 10);
    assert!(row2_text.starts_with("verylongwo"));
}

#[test]
fn test_wb5_cjk_character_breaking() {
    // WB5 — CJK Character Breaking
    // Given: Text: "这是一个测试文本" (Chinese: "This is a test text"), Wrap width: 8 (4 CJK chars)
    // Then: Line 1: "这是一个" (4 chars), Line 2: "测试文本" (4 chars)

    let text = "这是一个测试文本";
    let rows = wrap_text(text, 8);

    assert_eq!(rows.len(), 2);
    // Each CJK character has width 2, so 4 chars = width 8
    let row1_text = &text[rows[0].start_byte..rows[0].end_byte];
    let row2_text = &text[rows[1].start_byte..rows[1].end_byte];

    assert_eq!(UnicodeWidthStr::width(row1_text), 8);
    assert_eq!(UnicodeWidthStr::width(row2_text), 8);
}

#[test]
fn test_wb6_mixed_cjk_and_latin() {
    // WB6 — Mixed CJK and Latin
    // Given: Text: "hello世界world", Wrap width: 10
    // Then: Valid breaks: after "hello", between "世" and "界", before "world"

    let text = "hello世界world";
    let rows = wrap_text(text, 10);

    // Should wrap (total width > 10)
    assert!(rows.len() >= 2);

    // Verify that breaks occur at valid boundaries
    for row in &rows {
        let row_text = &text[row.start_byte..row.end_byte];
        let row_width = UnicodeWidthStr::width(row_text);
        assert!(row_width <= 10, "Row width {} exceeds limit 10", row_width);
    }
}

#[test]
fn test_wb7_performance_budget() {
    // WB7 — Performance Budget
    // Given: Text: 5000 characters (typical long block)
    // Then: Wrapping completes in < 4ms

    use std::time::Instant;

    // Create a 5000 character text (mix of words and spaces)
    let mut text = String::new();
    for i in 0..500 {
        text.push_str(&format!("word{} ", i));
    }
    text.truncate(5000);

    let start = Instant::now();
    let _rows = wrap_text(&text, 80);
    let duration = start.elapsed();

    // Should complete in < 4ms
    assert!(
        duration.as_millis() < 4,
        "Wrapping took {}ms, expected < 4ms",
        duration.as_millis()
    );
}

#[test]
fn test_wb8_hard_line_breaks_preserved() {
    // WB8 — Hard Line Breaks Preserved
    // Given: Text: "line1\nline2\nline3", Wrap width: 80
    // Then: Line 1: "line1", Line 2: "line2", Line 3: "line3"

    let text = "line1\nline2\nline3";
    let rows = wrap_text(text, 80);

    assert_eq!(rows.len(), 3);
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "line1");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "line2");
    assert_eq!(&text[rows[2].start_byte..rows[2].end_byte], "line3");
}

#[test]
fn test_wrap_line_with_trailing_space_before_newline() {
    // Bug scenario: First row ends with space, then newline
    // "word \nline2"
    // Expected: Two rows
    // Row 1: "word " (bytes 0..5), text = "word "
    // Row 2: "line2" (bytes 6..11), text = "line2"

    let text = "word \nline2";
    let rows = wrap_text(text, 80);

    assert_eq!(rows.len(), 2, "Should have 2 rows");

    // First row
    assert_eq!(rows[0].start_byte, 0);
    assert_eq!(rows[0].end_byte, 5);
    let row1_text = &text[rows[0].start_byte..rows[0].end_byte];
    assert_eq!(row1_text, "word ", "First row should be 'word '");

    // Second row
    assert_eq!(rows[1].start_byte, 6);
    assert_eq!(rows[1].end_byte, 11);
    let row2_text = &text[rows[1].start_byte..rows[1].end_byte];
    assert_eq!(row2_text, "line2", "Second row should be 'line2'");
}

#[test]
fn test_wrap_line_with_multiple_spaces_before_newline() {
    // Edge case: Multiple spaces before newline
    let text = "word   \nline2";
    let rows = wrap_text(text, 80);

    assert_eq!(rows.len(), 2, "Should have 2 rows");
    let row1_text = &text[rows[0].start_byte..rows[0].end_byte];
    assert_eq!(
        row1_text, "word   ",
        "First row should include trailing spaces"
    );
    let row2_text = &text[rows[1].start_byte..rows[1].end_byte];
    assert_eq!(row2_text, "line2", "Second row should be 'line2'");
}

#[test]
fn test_wrap_line_with_only_newline() {
    // Edge case: Just a newline (empty lines)
    let text = "line1\n\nline3";
    let rows = wrap_text(text, 80);

    assert_eq!(rows.len(), 3, "Should have 3 rows");
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "line1");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], ""); // Empty line
    assert_eq!(&text[rows[2].start_byte..rows[2].end_byte], "line3");
}

#[test]
fn test_wrap_line_newline_at_start() {
    // Edge case: Newline at the start
    let text = "\nline2";
    let rows = wrap_text(text, 80);

    assert_eq!(rows.len(), 2, "Should have 2 rows");
    assert_eq!(&text[rows[0].start_byte..rows[0].end_byte], "");
    assert_eq!(&text[rows[1].start_byte..rows[1].end_byte], "line2");
}
