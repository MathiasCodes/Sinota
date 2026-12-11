use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::FormatCache;
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_filename;
use crate::core::text::TextBuffer;
use crate::core::view_mode::{DateRange, StreamBlock, ViewMode};
use crate::render::viewport::Viewport;
use crate::render::wrap::WrapCache;
use crate::ui::page_search::PageSearchState;
use crate::ui::renderer::{StreamViewportWidget, SyntaxHighlightCache, ViewportRenderer};
use crate::ui::test_utils::{
    create_config_with_bullet, render_page_to_buffer_with_search, setup_page_with_blocks,
};
use chrono::NaiveDate;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::prelude::Widget;
use ratatui::style::Color;
use std::cell::RefCell;
use std::rc::Rc;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn add_journal_page(
    executor: &mut CommandExecutor,
    date: NaiveDate,
    blocks: &[&str],
) -> Vec<BlockId> {
    let page_name = format_journal_filename(date);
    let page_key = PageKey::from_name(&page_name);
    executor.document.get_or_create_page(page_name);

    let mut block_ids = Vec::new();
    for text in blocks {
        let block_id = executor.document.create_block();
        executor
            .document
            .add_root_block_to_page(&page_key, block_id);
        executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
        block_ids.push(block_id);
    }

    block_ids
}

fn render_stream_to_buffer_with_search(
    executor: &CommandExecutor,
    width: u16,
    height: u16,
    page_search: &PageSearchState,
) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = create_config_with_bullet("• ");

    if let Some(cursor) = executor.editor_mode().cursor() {
        viewport.set_focus(cursor.block_id);
    }

    let link_index = executor.link_index().borrow();
    let editor_mode = executor.editor_mode();
    let mut renderer = ViewportRenderer::new(
        &executor.document,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        width as usize,
        &config,
        &link_index,
    );
    renderer.set_page_search(page_search);

    let stream_blocks = match &executor.view_mode {
        ViewMode::JournalStream { loaded_range, .. } => loaded_range
            .iter_newest_first()
            .flat_map(|date| {
                let page_name = format_journal_filename(date);
                let page_key = PageKey::from_name(&page_name);
                let mut blocks = vec![StreamBlock::date_header(date)];
                if let Some(page) = executor.document.get_page(&page_key) {
                    blocks.extend(page.root_blocks.iter().map(|block_id| {
                        StreamBlock::content_block(*block_id, page_key.clone(), date)
                    }));
                }
                blocks
            })
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };

    let (stream_rows, cursor_pos, _had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    let widget = StreamViewportWidget::new(stream_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    buffer
}

fn count_cells_with_bg(buffer: &Buffer, color: Color) -> usize {
    let area = buffer.area();
    let mut count = 0;
    for y in 0..area.height {
        for x in 0..area.width {
            if buffer[(x, y)].bg == color {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn page_search_highlights_active_and_passive_matches() {
    let (mut executor, _, _) = setup_page_with_blocks(&["alpha beta alpha"]);
    let mut search = PageSearchState::default();
    assert!(search.open(&mut executor));
    for ch in "alpha".chars() {
        search.insert_char(ch, &mut executor);
    }

    let config = create_config_with_bullet("• ");
    let buffer = render_page_to_buffer_with_search(&executor, 40, 5, &config, &search);

    let mut active_cells = 0;
    let mut passive_cells = 0;
    for x in 0..40 {
        let cell = &buffer[(x, 0)];
        if cell.bg == Color::Yellow {
            active_cells += 1;
        }
        if cell.bg == Color::DarkGray {
            passive_cells += 1;
        }
    }

    assert!(active_cells > 0, "expected active search highlight");
    assert!(passive_cells > 0, "expected passive search highlight");
}

#[test]
fn journal_stream_search_highlights_rendered_matches_and_follows_navigation() {
    let newest = date(2026, 1, 3);
    let older = date(2026, 1, 2);
    let unloaded = date(2026, 1, 1);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.document = Document::new();
    let newest_blocks = add_journal_page(&mut executor, newest, &["alpha newest alpha"]);
    let older_blocks = add_journal_page(&mut executor, older, &["alpha older"]);
    add_journal_page(&mut executor, unloaded, &["alpha unloaded"]);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newest,
        loaded_range: DateRange::new(older, newest),
    };
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(newest_blocks[0], 0),
        char_selection: None,
    });

    let mut search = PageSearchState::default();
    assert!(search.open(&mut executor));
    for ch in "alpha".chars() {
        search.insert_char(ch, &mut executor);
    }

    assert_eq!(search.match_count(), 4);
    assert_eq!(search.active_match_display_index(), Some(1));
    assert_eq!(search.active_match().unwrap().block_id, newest_blocks[0]);
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 30, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 4);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 10);

    assert!(search.find_next(&mut executor));
    assert_eq!(search.active_match_display_index(), Some(2));
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 30, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 4);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 10);

    assert!(search.find_next(&mut executor));
    assert_eq!(search.active_match_display_index(), Some(3));
    assert_eq!(search.active_match().unwrap().block_id, older_blocks[0]);
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 30, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 4);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 10);

    assert!(search.find_previous(&mut executor));
    assert_eq!(search.active_match_display_index(), Some(2));
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 30, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 4);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 10);
}

#[test]
fn journal_stream_search_close_clears_rendered_highlights() {
    let day = date(2026, 1, 3);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.document = Document::new();
    let blocks = add_journal_page(&mut executor, day, &["alpha day alpha"]);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: day,
        loaded_range: DateRange::single(day),
    };
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(blocks[0], 0),
        char_selection: None,
    });

    let mut search = PageSearchState::default();
    assert!(search.open(&mut executor));
    for ch in "alpha".chars() {
        search.insert_char(ch, &mut executor);
    }
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 12, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 4);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 5);

    search.close();
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 8, &search);
    assert_eq!(count_cells_with_bg(&buffer, Color::Yellow), 0);
    assert_eq!(count_cells_with_bg(&buffer, Color::DarkGray), 0);
}

#[test]
fn journal_stream_search_does_not_highlight_virtual_backlink_repetitions() {
    let host_date = date(2026, 1, 3);
    let source_date = date(2026, 1, 2);
    let host_name = format_journal_filename(host_date);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.document = Document::new();
    let host_blocks = add_journal_page(&mut executor, host_date, &["host day"]);
    let source_blocks = add_journal_page(
        &mut executor,
        source_date,
        &[&format!("alpha [[{}]] backlink", host_name)],
    );
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: DateRange::new(source_date, host_date),
    };
    executor.set_editor_mode_for_test(EditorMode::Edit {
        cursor: Cursor::new(host_blocks[0], 0),
        char_selection: None,
    });

    let mut search = PageSearchState::default();
    assert!(search.open(&mut executor));
    for ch in "alpha".chars() {
        search.insert_char(ch, &mut executor);
    }

    assert_eq!(search.match_count(), 1);
    assert_eq!(search.active_match().unwrap().block_id, source_blocks[0]);
    let buffer = render_stream_to_buffer_with_search(&executor, 80, 30, &search);
    assert_eq!(
        count_cells_with_bg(&buffer, Color::Yellow),
        4,
        "only the real journal content row should be highlighted, not its virtual backlink repetition"
    );
}
