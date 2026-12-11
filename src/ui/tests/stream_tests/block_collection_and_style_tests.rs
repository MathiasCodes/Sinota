use super::*;

#[test]
fn test_build_stream_visual_rows_uses_date_headers_not_page_headers() {
    let mut doc = Document::new();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let page_name = crate::core::journal::format_journal_filename(date);
    let page_key = PageKey::from_name(&page_name);
    doc.get_or_create_page_with_key(
        page_key.clone(),
        "Display name should not render".to_string(),
    );
    let block_id = doc.create_block_with_text("Stream content");
    doc.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_id);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = true;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let stream_blocks = vec![
        StreamBlock::date_header(date),
        StreamBlock::content_block(block_id, page_key, date),
    ];
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);

    assert!(!had_error);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].is_date_header());
    assert!(rows[0].text().contains("2025-12-26"));
    assert_eq!(rows[1].block_id(), Some(block_id));
    assert_eq!(rows[1].text(), "Stream content");
    assert_eq!(cursor_pos, Some((1, 0)));
    assert!(
        !rows
            .iter()
            .any(|row| row.text() == "Display name should not render")
    );
}

#[test]
fn test_collect_journal_stream_blocks_multiple_days() {
    use crate::core::commands::EditorMode;
    use crate::core::config::VisualConfig;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Document, PageKey};
    use crate::core::format::FormatCache;
    use crate::core::view_mode::{DateRange, StreamBlock};
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;

    let mut doc = Document::new();

    // Create three journal pages
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    doc.get_or_create_page(name_19.clone());
    doc.get_or_create_page(name_20.clone());
    doc.get_or_create_page(name_21.clone());

    let key_19 = PageKey::from_name(&name_19);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    // Create blocks for each page with content
    let block_19 = doc.create_block_with_text("Day 19");
    let block_20 = doc.create_block_with_text("Day 20");
    let block_21 = doc.create_block_with_text("Day 21");

    doc.add_root_block_to_page(&key_19, block_19);
    doc.add_root_block_to_page(&key_20, block_20);
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    // Collect newest-first
    let blocks = renderer.collect_journal_stream_blocks(&date_range, true, today);

    // Should have: DateHeader(21), Block(21), DateHeader(20), Block(20), DateHeader(19), Block(19)
    assert_eq!(blocks.len(), 6);

    // First day: 2025-12-21
    assert!(
        matches!(&blocks[0], StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap())
    );
    assert_eq!(blocks[1].block_id(), Some(block_21));

    // Second day: 2025-12-20
    assert!(
        matches!(&blocks[2], StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap())
    );
    assert_eq!(blocks[3].block_id(), Some(block_20));

    // Third day: 2025-12-19
    assert!(
        matches!(&blocks[4], StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap())
    );
    assert_eq!(blocks[5].block_id(), Some(block_19));
}
#[test]
fn test_collect_journal_stream_blocks_oldest_first() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::{DateRange, StreamBlock};

    let mut doc = Document::new();

    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    doc.get_or_create_page(name_20.clone());
    doc.get_or_create_page(name_21.clone());

    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    let block_20 = doc.create_block_with_text("Day 20");
    let block_21 = doc.create_block_with_text("Day 21");

    doc.add_root_block_to_page(&key_20, block_20);
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = crate::core::cursor::Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    // Collect oldest-first
    let blocks = renderer.collect_journal_stream_blocks(&date_range, false, today);

    assert_eq!(blocks.len(), 4);

    // First day: 2025-12-20 (oldest)
    assert!(
        matches!(&blocks[0], StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap())
    );
    assert_eq!(blocks[1].block_id(), Some(block_20));

    // Second day: 2025-12-21 (newest)
    assert!(
        matches!(&blocks[2], StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap())
    );
    assert_eq!(blocks[3].block_id(), Some(block_21));
}

#[test]
fn test_collect_journal_stream_blocks_missing_day() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::DateRange;

    let mut doc = Document::new();

    // Only create page for day 21, not 20
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_21 = crate::core::journal::format_journal_filename(date_21);
    doc.get_or_create_page(name_21.clone());
    let key_21 = PageKey::from_name(&name_21);
    let block_21 = doc.create_block_with_text("Day 21");
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = crate::core::cursor::Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    // Range includes day 20 which doesn't exist
    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let blocks = renderer.collect_journal_stream_blocks(&date_range, true, today);

    // Should only have blocks for day 21 (day 20 doesn't exist)
    assert_eq!(blocks.len(), 2); // DateHeader + 1 content block
    assert!(blocks[0].is_date_header());
    assert_eq!(blocks[1].block_id(), Some(block_21));
}

#[test]
fn test_collect_journal_stream_blocks_shows_days_after_missing_day() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::DateRange;

    let mut doc = Document::new();

    // Create day 19 and 21, but not 20 (missing day in the middle)
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    doc.get_or_create_page(name_19.clone());
    doc.get_or_create_page(name_21.clone());

    let key_19 = PageKey::from_name(&name_19);
    let key_21 = PageKey::from_name(&name_21);

    let block_19 = doc.create_block_with_text("Day 19 content");
    let block_21 = doc.create_block_with_text("Day 21 content");

    doc.add_root_block_to_page(&key_19, block_19);
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = crate::core::cursor::Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    // Range includes all three days (19, 20, 21), but 20 doesn't exist
    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let blocks = renderer.collect_journal_stream_blocks(&date_range, true, today);

    // Should have blocks for both day 21 and day 19 (day 20 is skipped)
    // newest_first=true means: day 21 first, then day 19
    assert_eq!(blocks.len(), 4); // 2 DateHeaders + 2 content blocks

    // Day 21 first (newest)
    assert!(blocks[0].is_date_header());
    assert_eq!(
        blocks[0].date(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()
    );
    assert_eq!(blocks[1].block_id(), Some(block_21));

    // Day 19 second (older, after skipping missing day 20)
    assert!(blocks[2].is_date_header());
    assert_eq!(
        blocks[2].date(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap()
    );
    assert_eq!(blocks[3].block_id(), Some(block_19));
}

#[test]
fn test_collect_journal_stream_blocks_shows_empty_past_days_with_file() {
    // Per spec 11.5: Days with existing page files are shown even if empty.
    // Only days with NO file are skipped.
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::DateRange;

    let mut doc = Document::new();

    // Create three days: 19 has content, 20 is empty (but has file), 21 has content
    let date_19 = chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_19 = crate::core::journal::format_journal_filename(date_19);
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    doc.get_or_create_page(name_19.clone());
    doc.get_or_create_page(name_20.clone());
    doc.get_or_create_page(name_21.clone());

    let key_19 = PageKey::from_name(&name_19);
    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    // Day 19: has content
    let block_19 = doc.create_block_with_text("Day 19 content");
    doc.add_root_block_to_page(&key_19, block_19);

    // Day 20: empty block (no content, but page exists)
    let block_20 = doc.create_block();
    doc.add_root_block_to_page(&key_20, block_20);

    // Day 21: has content
    let block_21 = doc.create_block_with_text("Day 21 content");
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = crate::core::cursor::Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let blocks = renderer.collect_journal_stream_blocks(&date_range, true, today);

    // Should include all three days (empty day 20 has a page file)
    // Expected: DateHeader(21), Block(21), DateHeader(20), Block(20), DateHeader(19), Block(19)
    assert_eq!(
        blocks.len(),
        6,
        "All three days should be shown including empty day 20"
    );

    // Day 21 (newest first)
    assert!(blocks[0].is_date_header());
    assert_eq!(
        blocks[0].date(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()
    );
    assert_eq!(blocks[1].block_id(), Some(block_21));

    // Day 20 (empty but has file)
    assert!(blocks[2].is_date_header());
    assert_eq!(
        blocks[2].date(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap()
    );
    assert_eq!(blocks[3].block_id(), Some(block_20));

    // Day 19
    assert!(blocks[4].is_date_header());
    assert_eq!(
        blocks[4].date(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap()
    );
    assert_eq!(blocks[5].block_id(), Some(block_19));
}

#[test]
fn test_collect_journal_stream_blocks_shows_empty_today() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::DateRange;

    let mut doc = Document::new();

    // Create two days: 20 has content, 21 (today) is empty
    let date_20 = chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let date_21 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let name_20 = crate::core::journal::format_journal_filename(date_20);
    let name_21 = crate::core::journal::format_journal_filename(date_21);

    doc.get_or_create_page(name_20.clone());
    doc.get_or_create_page(name_21.clone());

    let key_20 = PageKey::from_name(&name_20);
    let key_21 = PageKey::from_name(&name_21);

    // Day 20: has content
    let block_20 = doc.create_block_with_text("Day 20 content");
    doc.add_root_block_to_page(&key_20, block_20);

    // Day 21 (today): empty block
    let block_21 = doc.create_block();
    doc.add_root_block_to_page(&key_21, block_21);

    let cursor = crate::core::cursor::Cursor::new(block_21, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_21);

    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let date_range = DateRange::new(
        chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap(),
    );
    let today = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();

    let blocks = renderer.collect_journal_stream_blocks(&date_range, true, today);

    // Today should be shown even if empty
    // Expected: DateHeader(21), Block(21), DateHeader(20), Block(20)
    assert_eq!(blocks.len(), 4);
    assert!(
        matches!(&blocks[0], crate::core::view_mode::StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap())
    );
    assert_eq!(blocks[1].block_id(), Some(block_21));
    assert!(
        matches!(&blocks[2], crate::core::view_mode::StreamBlock::DateHeader(d) if *d == chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap())
    );
    assert_eq!(blocks[3].block_id(), Some(block_20));
}

#[test]
fn test_date_header_style_default_colors() {
    use crate::core::config::DateHeaderConfig;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let config = DateHeaderConfig::test_default();

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Test config has no separators or spacing, just date text
    assert_eq!(rows.len(), 1);

    // Check that style has no colors set (Default variant)
    if let StreamVisualRow::DateHeader { style, .. } = &rows[0] {
        assert!(style.fg.is_none());
        assert!(style.bg.is_none());
    } else {
        panic!("Expected DateHeader variant");
    }
}

#[test]
fn test_date_header_style_foreground_color() {
    use crate::core::config::{DateHeaderColor, DateHeaderConfig};
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let mut config = DateHeaderConfig::test_default();
    config.foreground_color = DateHeaderColor::Named(Color::Cyan);

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Check that style has foreground color set
    if let StreamVisualRow::DateHeader { style, .. } = &rows[0] {
        assert_eq!(style.fg, Some(Color::Cyan));
        assert!(style.bg.is_none());
    } else {
        panic!("Expected DateHeader variant");
    }
}

#[test]
fn test_date_header_style_background_color() {
    use crate::core::config::{DateHeaderColor, DateHeaderConfig};
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let mut config = DateHeaderConfig::test_default();
    config.background_color = Some(DateHeaderColor::Rgb(50, 50, 50));

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Check that style has background color set
    if let StreamVisualRow::DateHeader { style, .. } = &rows[0] {
        assert!(style.fg.is_none());
        assert_eq!(style.bg, Some(Color::Rgb(50, 50, 50)));
    } else {
        panic!("Expected DateHeader variant");
    }
}

#[test]
fn test_date_header_style_both_colors() {
    use crate::core::config::{DateHeaderColor, DateHeaderConfig};
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let mut config = DateHeaderConfig::test_default();
    config.foreground_color = DateHeaderColor::Named(Color::Yellow);
    config.background_color = Some(DateHeaderColor::Named(Color::Blue));

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Check that style has both colors set
    if let StreamVisualRow::DateHeader { style, .. } = &rows[0] {
        assert_eq!(style.fg, Some(Color::Yellow));
        assert_eq!(style.bg, Some(Color::Blue));
    } else {
        panic!("Expected DateHeader variant");
    }
}

#[test]
fn test_date_header_style_separators_use_default_style() {
    use crate::core::config::DateHeaderConfig;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let mut config = DateHeaderConfig::test_default();
    config.separator_above = true;
    config.separator_below = true;

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // Should have 3 rows: separator, date text, separator
    assert_eq!(rows.len(), 3);

    // Check that separators have default style (no colors)
    if let StreamVisualRow::DateHeader {
        style, row_type, ..
    } = &rows[0]
    {
        assert!(matches!(row_type, DateHeaderRow::Separator));
        assert!(style.fg.is_none());
        assert!(style.bg.is_none());
    } else {
        panic!("Expected DateHeader variant");
    }

    if let StreamVisualRow::DateHeader {
        style, row_type, ..
    } = &rows[2]
    {
        assert!(matches!(row_type, DateHeaderRow::Separator));
        assert!(style.fg.is_none());
        assert!(style.bg.is_none());
    } else {
        panic!("Expected DateHeader variant");
    }
}

#[test]
fn test_date_header_style_ascii_art_uses_colors() {
    use crate::core::config::{AsciiArtStyle, DateHeaderColor, DateHeaderConfig};
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 26).unwrap();
    let config = DateHeaderConfig {
        ascii_art_style: AsciiArtStyle::Standard,
        foreground_color: DateHeaderColor::Named(Color::Green),
        ..Default::default()
    };

    let rows = StreamVisualRow::date_header(date, &config, 80);

    // ASCII art should have multiple rows
    assert!(rows.len() > 1);

    // Check that all ASCII art rows have the configured color
    for row in &rows {
        if let StreamVisualRow::DateHeader {
            style, row_type, ..
        } = row
            && matches!(row_type, DateHeaderRow::AsciiArtLine(_))
        {
            assert_eq!(style.fg, Some(Color::Green));
        }
    }
}
