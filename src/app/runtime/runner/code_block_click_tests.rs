// Clicks on displayed code blocks (`spec/40-rendering-pipeline.md` §17).

use super::{dispatch_primary_click, wrapped_block_for_click};
use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::{AppConfig, BorderStyle};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, StreamBlock, ViewMode};
use crate::render::wrap::{RenderMode, WrapCache};
use crate::ui::renderer::{PageViewportWidget, StreamViewportWidget, ViewportRenderer};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

pub(super) const WIDTH: u16 = 48;
const HEIGHT: u16 = 40;
const SNIPPET: &str = "Intro\n```rust\nlet alpha = 1;\nlet beta = alpha + alpha + alpha + alpha + gamma_end;\n```\nOutro";

pub(super) struct Fixture {
    pub(super) executor: CommandExecutor,
    runtime: AppRuntimeState,
    pub(super) config: AppConfig,
    anchor: BlockId,
    pub(super) code: BlockId,
}

pub(super) fn fixture(source: &str, numbered: bool, borders: bool, line_numbers: bool) -> Fixture {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page = PageKey::from_name("default");
    let anchor = executor.cursor_block_id();
    let anchor_text = if numbered {
        "Title\nlist:: numbered"
    } else {
        "anchor"
    };
    executor
        .document
        .get_block_mut(&anchor)
        .unwrap()
        .insert_text(0, anchor_text);
    let code = executor.document.create_block_with_text(source);
    if numbered {
        assert!(executor.document.set_parent(&code, Some(anchor)));
    } else {
        executor.document.add_root_block_to_page(&page, code);
    }
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(anchor, 0),
        char_selection: None,
    });

    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    if !borders {
        config.visual.code_block.border_style = BorderStyle::None;
    } else {
        config.visual.code_block.border_style = BorderStyle::Single;
    }
    config.visual.code_block.show_line_numbers = line_numbers;
    let mut runtime = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime.last_viewport_area = Rect::new(0, 0, WIDTH, HEIGHT);
    Fixture {
        executor,
        runtime,
        config,
        anchor,
        code,
    }
}

impl Fixture {
    /// Build and paint the page as the render cycle does.
    pub(super) fn render(&mut self) -> Buffer {
        let width =
            effective_wrap_width(self.runtime.last_viewport_area.width, &self.config.editor);
        let editor_mode = self.executor.editor_mode();
        let index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &self.executor.document,
            &editor_mode,
            &mut self.runtime.wrap_cache,
            &mut self.runtime.format_cache,
            &mut self.runtime.highlight_cache,
            &mut self.runtime.viewport,
            width,
            &self.config.visual,
            &index,
        );
        let (rows, _, error) =
            renderer.build_page_visual_rows(Some(&PageKey::from_name("default")));
        assert!(!error);
        drop(renderer);
        let mut buffer = Buffer::empty(self.runtime.last_viewport_area);
        PageViewportWidget::new(rows.clone(), None, false, &self.config.visual, 0)
            .render(self.runtime.last_viewport_area, &mut buffer);
        self.runtime.last_page_rows = rows.into();
        buffer
    }

    pub(super) fn show_journal_stream(&mut self) {
        let today = chrono::Utc::now().date_naive();
        self.executor.view_mode = ViewMode::JournalStream {
            anchor_date: today,
            loaded_range: DateRange::new(today, today),
        };
    }

    /// Like [`Self::render`] for the block as content of today's journal.
    pub(super) fn render_stream(&mut self) -> Buffer {
        let width =
            effective_wrap_width(self.runtime.last_viewport_area.width, &self.config.editor);
        let blocks = [StreamBlock::content_block(
            self.code,
            PageKey::from_name("default"),
            chrono::Utc::now().date_naive(),
        )];
        let editor_mode = self.executor.editor_mode();
        let index = LinkIndex::new();
        let mut renderer = ViewportRenderer::new(
            &self.executor.document,
            &editor_mode,
            &mut self.runtime.wrap_cache,
            &mut self.runtime.format_cache,
            &mut self.runtime.highlight_cache,
            &mut self.runtime.viewport,
            width,
            &self.config.visual,
            &index,
        );
        let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        drop(renderer);
        let mut buffer = Buffer::empty(self.runtime.last_viewport_area);
        StreamViewportWidget::new(rows.clone(), None, false, &self.config.visual, 0)
            .render(self.runtime.last_viewport_area, &mut buffer);
        self.runtime.last_stream_rows = rows.into();
        buffer
    }

    /// Move the focus off the block under test, so that it shows its display
    /// text.
    fn focus_anchor(&mut self) {
        self.executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(self.anchor, 0),
            char_selection: None,
        });
    }

    /// [`Self::render`] after a click left the block under test focused.
    pub(super) fn render_unfocused(&mut self) -> Buffer {
        self.focus_anchor();
        self.render()
    }

    pub(super) fn click(&mut self, column: u16, row: u16) {
        self.focus_anchor();
        // As in the app, render before the next click: the previous one
        // invalidated the rows of the blocks it touched.
        match self.executor.view_mode {
            ViewMode::JournalStream { .. } => self.render_stream(),
            _ => self.render(),
        };
        dispatch_primary_click(
            &mut self.executor,
            &mut self.runtime,
            &self.config,
            column,
            row,
        );
    }

    pub(super) fn cursor(&self) -> (BlockId, usize) {
        let cursor = self.executor.editor_mode().cursor().unwrap().clone();
        (cursor.block_id, cursor.byte_offset)
    }

    /// Click the painted cell where `needle` starts and expect the cursor at
    /// the start of `needle` in the stored text.
    pub(super) fn assert_click_on(&mut self, buffer: &Buffer, needle: &str) {
        let (column, row) = find(buffer, needle);
        self.click(column, row);
        let text = self
            .executor
            .document
            .get_block(&self.code)
            .unwrap()
            .text_content();
        assert_eq!(
            self.cursor(),
            (self.code, text.find(needle).unwrap()),
            "needle {needle:?} at {column},{row}"
        );
    }
}

pub(super) fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    let area = buffer.area;
    for y in 0..area.height {
        for x in 0..area.width {
            let tail: String = (x..area.width)
                .map(|column| buffer[(column, y)].symbol())
                .collect();
            if tail.starts_with(needle) {
                return (x, y);
            }
        }
    }
    panic!("{needle:?} is not painted");
}

#[test]
fn click_on_a_code_row_places_the_cursor_at_the_clicked_character() {
    for numbered in [false, true] {
        for borders in [true, false] {
            for line_numbers in [false, true] {
                let mut fixture = fixture(SNIPPET, numbered, borders, line_numbers);
                let buffer = fixture.render();
                // `gamma_end` lies on a continuation row of the long line.
                assert_ne!(find(&buffer, "gamma_end").1, find(&buffer, "beta").1);
                for needle in ["pha = 1", "beta", "gamma_end", "Intro"] {
                    fixture.assert_click_on(&buffer, needle);
                }
                fixture.assert_click_on(&buffer, "Outro");
            }
        }
    }
}

#[test]
fn clicks_on_gutter_and_borders_follow_the_mapping_rules() {
    let mut fixture = fixture(SNIPPET, false, true, true);
    let buffer = fixture.render();
    let at = |needle: &str| SNIPPET.find(needle).unwrap();
    let text_x = find(&buffer, "let alpha").0;
    let (_, alpha_y) = find(&buffer, "let alpha");
    let (_, beta_y) = find(&buffer, "let beta");
    let (_, gamma_y) = find(&buffer, "gamma_end");
    let left = find(&buffer, "│ 1 │").0;

    // Left border and line number: start of the visual row.
    for column in [left, left + 2] {
        fixture.click(column, beta_y);
        assert_eq!(fixture.cursor(), (fixture.code, at("let beta")));
    }

    // The blank gutter of a continuation row: start of that visual row.
    let continuation: String = (text_x..WIDTH)
        .map(|x| buffer[(x, gamma_y)].symbol())
        .collect();
    let continuation = continuation.trim_end_matches(['│', ' ']);
    fixture.click(left + 2, gamma_y);
    assert_eq!(fixture.cursor(), (fixture.code, at(continuation)));

    // Right of the text, on the right border: end of the visual row.
    let right = (0..WIDTH)
        .rev()
        .find(|x| buffer[(*x, alpha_y)].symbol() == "│")
        .unwrap();
    fixture.click(right, alpha_y);
    assert_eq!(
        fixture.cursor(),
        (fixture.code, at("let alpha = 1;") + "let alpha = 1;".len())
    );

    // Top and bottom border: start of the adjacent code row.
    let (top_x, top_y) = find(&buffer, "┌");
    fixture.click(top_x + 4, top_y);
    assert_eq!(fixture.cursor(), (fixture.code, at("let alpha")));
    let (bottom_x, bottom_y) = find(&buffer, "└");
    fixture.click(bottom_x + 4, bottom_y);
    assert_eq!(fixture.cursor(), (fixture.code, at(continuation)));
}

#[test]
fn click_on_a_code_row_in_the_journal_stream() {
    let mut fixture = fixture(SNIPPET, false, true, true);
    fixture.show_journal_stream();
    let buffer = fixture.render_stream();

    fixture.assert_click_on(&buffer, "pha = 1");
}

#[test]
fn clicks_around_a_hidden_numbering_line_hit_the_clicked_character() {
    for source in [
        "Überschrift 漢字\nlist:: numbered\nzweite ＡＢ Zeile",
        "# Überschrift 漢字\nlist:: numbered\nzweite ＡＢ Zeile",
        "Überschrift 漢字\nlist:: numbered\n```rust\nlet zweite = \"ＡＢ Zeile\";\n```",
    ] {
        let mut fixture = fixture(source, false, true, true);
        let buffer = fixture.render();
        for needle in ["字", "zweite", "Ｂ", "Zeile"] {
            fixture.assert_click_on(&buffer, needle);
        }
    }
}

#[test]
fn clicks_behind_a_hidden_line_hit_wrapped_table_and_callout_text() {
    let wrapped = "Über 漢字\nlist:: numbered\n\
        ein langer Satz mit vielen Wörtern, der umbrochen wird bis zum Zielwort";
    let table = "Über 漢字\nlist:: numbered\n| a | b |\n|---|---|\n| 表 | Zelle |";
    let callout = "WARNING: Über 漢字\nlist:: numbered\nzweite ＡＢ Zielwort";
    for (source, needles) in [
        (wrapped, &["ein", "Zielwort"][..]),
        (table, &["表", "Zelle"]),
        (callout, &["zweite", "Zielwort"]),
    ] {
        let mut fixture = fixture(source, false, true, true);
        let buffer = fixture.render();
        for needle in needles {
            fixture.assert_click_on(&buffer, needle);
        }
        if source == wrapped {
            // The word lies on a continuation row.
            assert_ne!(find(&buffer, "ein").1, find(&buffer, "Zielwort").1);
        }
    }
}

#[test]
fn a_click_behind_the_last_visible_line_stays_before_the_hidden_line() {
    let source = "erste 漢字\nlist:: numbered";
    let mut fixture = fixture(source, false, true, true);
    let buffer = fixture.render();
    let (_, row) = find(&buffer, "erste");

    fixture.click(WIDTH - 1, row);

    assert_eq!(fixture.cursor(), (fixture.code, source.find('\n').unwrap()));
}

#[test]
fn a_click_on_an_empty_last_line_lands_behind_the_hidden_line() {
    let source = "erste\nlist:: numbered\n";
    let mut fixture = fixture(source, false, true, true);
    let buffer = fixture.render();
    let (column, row) = find(&buffer, "erste");

    fixture.click(column, row + 1);

    assert_eq!(fixture.cursor(), (fixture.code, source.len()));
}

/// Screen text of the page rendered at `width` with the fixture's caches.
fn painted_at(fixture: &mut Fixture, width: u16) -> Vec<String> {
    fixture.runtime.last_viewport_area.width = width;
    let buffer = fixture.render();
    (0..HEIGHT)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

#[test]
fn unchanged_code_block_reuses_its_cached_rows() {
    let mut fixture = fixture(SNIPPET, false, true, true);
    fixture.render();
    let revision = fixture
        .executor
        .document
        .get_block(&fixture.code)
        .unwrap()
        .revision;
    // Mark the cached entry: only a cache hit paints the marker.
    let mut cached = wrapped_block_for_click(
        &fixture.runtime,
        &fixture.config.editor,
        fixture.code,
        revision,
        RenderMode::NonFocusedDisplay,
    )
    .expect("clicks find the rows the renderer cached")
    .clone();
    cached.text = cached.text.replace("Intro", "CACHE");
    fixture.runtime.wrap_cache.insert(cached);

    let painted = painted_at(&mut fixture, WIDTH);
    assert!(painted.iter().any(|line| line.contains("CACHE")));
}

/// Render a block that references another one, change the first line of the
/// referenced block, and expect the same screen as without cached rows.
fn assert_follows_the_referenced_block(source_after_reference: &str) {
    let mut fixture = fixture("", false, true, true);
    let target = fixture.executor.document.create_block_with_text("short");
    fixture
        .executor
        .document
        .get_block_mut(&fixture.code)
        .unwrap()
        .insert_text(0, &format!("(({target})){source_after_reference}"));
    let before = painted_at(&mut fixture, WIDTH);

    fixture
        .executor
        .document
        .get_block_mut(&target)
        .unwrap()
        .insert_text(0, "a much longer first line, ");
    let cached = painted_at(&mut fixture, WIDTH);

    fixture.runtime.wrap_cache = WrapCache::new();
    assert_ne!(cached, before);
    assert_eq!(cached, painted_at(&mut fixture, WIDTH));
}

#[test]
fn code_block_with_a_reference_follows_the_referenced_block() {
    assert_follows_the_referenced_block("\n```rust\nlet alpha = 1;\nlet beta = 2;\n```");
}

#[test]
fn plain_block_with_a_reference_follows_the_referenced_block() {
    assert_follows_the_referenced_block(" and some words that follow the reference");
}

#[test]
fn click_on_a_code_row_with_wide_characters() {
    let source = "```rust\nlet 漢字 = \"ＡＢ\"; tail\n```";
    let mut fixture = fixture(source, false, true, true);
    let buffer = fixture.render();

    for needle in ["字", "Ｂ", "tail"] {
        fixture.assert_click_on(&buffer, needle);
    }
    // The second cell of a wide character belongs to that character.
    let (column, row) = find(&buffer, "字");
    fixture.click(column + 1, row);
    assert_eq!(fixture.cursor(), (fixture.code, source.find('字').unwrap()));
}

#[test]
fn rows_wrapped_for_another_decoration_width_are_not_reused() {
    // Borders (4) and a one-digit line-number gutter (4).
    const DECORATION: u16 = 8;

    let mut reused = fixture(SNIPPET, false, true, true);
    reused.render();
    let narrower = painted_at(&mut reused, WIDTH - DECORATION);
    let mut fresh = fixture(SNIPPET, false, true, true);
    assert_eq!(narrower, painted_at(&mut fresh, WIDTH - DECORATION));

    // The same width with other decorations.
    reused.config.visual.code_block.show_line_numbers = false;
    let without_numbers = painted_at(&mut reused, WIDTH - DECORATION);
    let mut fresh = fixture(SNIPPET, false, true, false);
    assert_eq!(without_numbers, painted_at(&mut fresh, WIDTH - DECORATION));
}
